//! Mirrors the backup folder to S3-compatible storage (AWS S3, `MinIO`, Backblaze B2, Cloudflare
//! R2): plain HTTP requests signed with AWS Signature Version 4.
//!
//! After each backup the objects and backups not uploaded yet are uploaded (objects first, so a
//! backup on the remote is always complete), and what the rotation deleted locally is deleted
//! there too. What is uploaded is recorded in [`STATE_FILE`] after every file, so an interrupted
//! upload goes on where it stopped. Failed requests are retried with growing pauses; a sync that
//! still fails is done again after the next backup. Credentials never appear in messages.

use hybrid_platform::fs::{self, File, OpenOptions};
use hybrid_platform::http;
use hybrid_platform::time::{Duration, UNIX_EPOCH};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use super::store::{self, OBJECTS, hex};

/// The file in the backup folder listing what is on the remote.
pub const STATE_FILE: &str = "remote-state.txt";

/// Files up to this size are uploaded with one request, bigger ones in parts of this size.
const PART_SIZE: u64 = 64 * 1024 * 1024;

/// Attempts of a request before the sync gives up.
const ATTEMPTS: u32 = 5;

/// An S3-compatible bucket (`backup.remote`).
#[derive(Clone, Default)]
pub struct Remote {
    /// `https://host[:port]` (or `http://` for a local `MinIO`).
    pub endpoint: String,
    pub bucket: String,
    /// Put before every key, e.g. `hybrid/`.
    pub prefix: String,
    /// Signing region; `auto` for R2.
    pub region: String,
    /// `endpoint/bucket/key` instead of `bucket.endpoint/key`.
    pub path_style: bool,
    pub access_key: String,
    pub secret_key: String,
}

impl fmt::Debug for Remote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Remote")
            .field("endpoint", &self.endpoint)
            .field("bucket", &self.bucket)
            .field("prefix", &self.prefix)
            .field("region", &self.region)
            .field("path_style", &self.path_style)
            .finish_non_exhaustive()
    }
}

impl Remote {
    /// Why the remote cannot be used, if it cannot.
    pub fn check(&self) -> Result<(), String> {
        if !(self.endpoint.starts_with("https://") || self.endpoint.starts_with("http://")) {
            return Err("backup.remote.endpoint must start with https:// or http://".to_owned());
        }
        if self.bucket.is_empty() {
            return Err("backup.remote.bucket is empty".to_owned());
        }
        if self.access_key.is_empty() || self.secret_key.is_empty() {
            return Err("backup.remote has no access key or secret key".to_owned());
        }
        Ok(())
    }

    /// The line identifying the remote in the state file.
    fn identity(&self) -> String {
        format!("remote {} {} {}", self.endpoint, self.bucket, self.prefix)
    }
}

/// What a sync did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncStats {
    /// Files uploaded.
    pub uploaded: u64,
    /// Bytes uploaded.
    pub bytes: u64,
    /// Files deleted on the remote.
    pub deleted: u64,
}

/// Uploads what the remote lacks of the backup folder `dir` and deletes there what `dir` no
/// longer has. Stops early (with an error) once `stop` is set.
pub fn sync(dir: &Path, remote: &Remote, stop: &AtomicBool) -> io::Result<SyncStats> {
    sync_parts(dir, remote, stop, PART_SIZE)
}

pub(super) fn sync_parts(
    dir: &Path,
    remote: &Remote,
    stop: &AtomicBool,
    part_size: u64,
) -> io::Result<SyncStats> {
    remote.check().map_err(io::Error::other)?;
    let client = Client::new(remote, stop)?;
    let local = local_files(dir)?;
    let state_path = dir.join(STATE_FILE);
    let mut uploaded = read_state(&state_path, remote);
    let mut record = State::open(&state_path, remote, &uploaded)?;
    let mut stats = SyncStats::default();
    // Objects first: a backup on the remote never lacks one of its objects.
    let order = local
        .iter()
        .filter(|(k, _)| k.starts_with(OBJECTS))
        .chain(local.iter().filter(|(k, _)| !k.starts_with(OBJECTS)));
    for (key, path) in order {
        if uploaded.contains(key) {
            continue;
        }
        stats.bytes += client.upload(key, path, part_size)?;
        stats.uploaded += 1;
        record.add(key)?;
        uploaded.insert(key.clone());
    }
    // Backups first, then the objects only they needed.
    let gone: Vec<String> = uploaded
        .iter()
        .filter(|k| !local.contains_key(*k))
        .cloned()
        .collect();
    let order = gone
        .iter()
        .filter(|k| !k.starts_with(OBJECTS))
        .chain(gone.iter().filter(|k| k.starts_with(OBJECTS)));
    for key in order {
        client.delete(key)?;
        uploaded.remove(key);
        stats.deleted += 1;
    }
    if stats.deleted > 0 {
        State::rewrite(&state_path, remote, &uploaded)?;
    }
    Ok(stats)
}

/// The files of the backup folder to mirror, by key: the backups and the objects they need.
fn local_files(dir: &Path) -> io::Result<BTreeMap<String, PathBuf>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().is_ok_and(|t| t.is_file())
            && (super::has_ext(&name, "manifest") || super::has_ext(&name, "zip"))
        {
            files.insert(name, entry.path());
        }
    }
    for hash in store::referenced(dir)? {
        let Some(path) = store::object_path(dir, &hash) else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("backup object {hash} is missing"),
            ));
        };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        files.insert(
            format!("{OBJECTS}/{}/{}", &hash[..2], name.unwrap_or_default()),
            path,
        );
    }
    Ok(files)
}

/// The keys on `remote` after the state file `path`; empty if it was written for another
/// remote.
fn read_state(path: &Path, remote: &Remote) -> BTreeSet<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return BTreeSet::new();
    };
    let mut lines = text.lines();
    if lines.next() != Some(remote.identity().as_str()) {
        return BTreeSet::new();
    }
    lines.filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

/// The state file, appended after every upload.
struct State(File);

impl State {
    fn open(path: &Path, remote: &Remote, keys: &BTreeSet<String>) -> io::Result<State> {
        if keys.is_empty() {
            Self::rewrite(path, remote, keys)?;
        }
        Ok(State(OpenOptions::new().append(true).open(path)?))
    }

    fn rewrite(path: &Path, remote: &Remote, keys: &BTreeSet<String>) -> io::Result<()> {
        let mut text = remote.identity();
        text.push('\n');
        for key in keys {
            text.push_str(key);
            text.push('\n');
        }
        let tmp = path.with_extension("txt.tmp");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, path)
    }

    fn add(&mut self, key: &str) -> io::Result<()> {
        writeln!(self.0, "{key}")?;
        self.0.flush()
    }
}

/// What is sent with a request.
enum Body<'a> {
    Empty,
    Bytes(&'a [u8]),
    /// `len` bytes of the file from `offset`.
    File {
        path: &'a Path,
        offset: u64,
        len: u64,
    },
}

/// An answer: status, `ETag` and the body text.
struct Answer {
    status: u16,
    etag: Option<String>,
    body: String,
}

struct Client<'a> {
    http: http::Client,
    remote: &'a Remote,
    stop: &'a AtomicBool,
    /// `https` or `http`.
    scheme: &'a str,
    /// Host and port as signed (default ports left out).
    host: String,
    /// The path in front of every key (`/bucket` in path style).
    base: String,
}

impl<'a> Client<'a> {
    fn new(remote: &'a Remote, stop: &'a AtomicBool) -> io::Result<Client<'a>> {
        let (scheme, rest) = remote
            .endpoint
            .split_once("://")
            .ok_or_else(|| io::Error::other("backup.remote.endpoint has no scheme"))?;
        let authority = rest.split('/').next().unwrap_or_default();
        let authority = match scheme {
            "https" => authority.strip_suffix(":443").unwrap_or(authority),
            _ => authority.strip_suffix(":80").unwrap_or(authority),
        };
        let (host, base) = if remote.path_style {
            (
                authority.to_owned(),
                format!("/{}", encode(&remote.bucket, false)),
            )
        } else {
            (format!("{}.{authority}", remote.bucket), String::new())
        };
        let http = http::Client::new(&http::Config {
            connect: Some(Duration::from_secs(30)),
            response: Some(Duration::from_secs(300)),
            body: Some(Duration::from_secs(300)),
            any_status: true,
            ..http::Config::default()
        });
        Ok(Client {
            http,
            remote,
            stop,
            scheme,
            host,
            base,
        })
    }

    /// Uploads the file `path` as `key`; returns its bytes.
    fn upload(&self, key: &str, path: &Path, part_size: u64) -> io::Result<u64> {
        let len = fs::metadata(path)?.len();
        if len <= part_size {
            let body = Body::File {
                path,
                offset: 0,
                len,
            };
            self.call("PUT", key, &[], &body)?;
            return Ok(len);
        }
        let answer = self.call("POST", key, &[("uploads", "")], &Body::Empty)?;
        let upload_id = xml_value(&answer.body, "UploadId")
            .ok_or_else(|| io::Error::other(format!("{key}: no UploadId in the answer")))?;
        let result = self.upload_parts(key, path, len, part_size, &upload_id);
        if result.is_err() {
            let _ = self.call("DELETE", key, &[("uploadId", &upload_id)], &Body::Empty);
        }
        result.map(|()| len)
    }

    fn upload_parts(
        &self,
        key: &str,
        path: &Path,
        len: u64,
        part_size: u64,
        upload_id: &str,
    ) -> io::Result<()> {
        let mut done = String::from("<CompleteMultipartUpload>");
        let mut offset = 0;
        let mut number = 1u32;
        while offset < len {
            let part = part_size.min(len - offset);
            let number_text = number.to_string();
            let body = Body::File {
                path,
                offset,
                len: part,
            };
            let query = [
                ("partNumber", number_text.as_str()),
                ("uploadId", upload_id),
            ];
            let answer = self.call("PUT", key, &query, &body)?;
            let etag = answer
                .etag
                .ok_or_else(|| io::Error::other(format!("{key}: no ETag for part {number}")))?;
            let _ = write!(
                done,
                "<Part><PartNumber>{number}</PartNumber><ETag>{etag}</ETag></Part>"
            );
            offset += part;
            number += 1;
        }
        done.push_str("</CompleteMultipartUpload>");
        let answer = self.call(
            "POST",
            key,
            &[("uploadId", upload_id)],
            &Body::Bytes(done.as_bytes()),
        )?;
        // S3 may answer 200 with an error in the body.
        if answer.body.contains("<Error>") {
            return Err(io::Error::other(format!(
                "{key}: completing the upload failed ({})",
                xml_value(&answer.body, "Code").unwrap_or_default()
            )));
        }
        Ok(())
    }

    fn delete(&self, key: &str) -> io::Result<()> {
        self.call("DELETE", key, &[], &Body::Empty).map(drop)
    }

    /// Sends a request, retried on network errors and server-side failures.
    fn call(
        &self,
        method: &str,
        key: &str,
        query: &[(&str, &str)],
        body: &Body,
    ) -> io::Result<Answer> {
        let payload = match body {
            Body::Empty => hex(&Sha256::digest(b"")),
            Body::Bytes(bytes) => hex(&Sha256::digest(bytes)),
            Body::File { path, offset, len } => {
                let mut file = File::open(path)?;
                file.seek(SeekFrom::Start(*offset))?;
                store::hash_reader(&mut file.take(*len), &mut vec![0u8; 256 * 1024])?
            }
        };
        let mut pause = Duration::from_secs(1);
        let mut attempt = 1;
        loop {
            if self.stop.load(Ordering::Relaxed) {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "the server stops",
                ));
            }
            let error = match self.send(method, key, query, body, &payload) {
                Ok(answer) if (200..300).contains(&answer.status) => return Ok(answer),
                Ok(answer) => {
                    let code = xml_value(&answer.body, "Code").unwrap_or_default();
                    let error = format!("{method} {key}: HTTP {} {code}", answer.status);
                    let retry = matches!(answer.status, 408 | 429 | 500..=599)
                        || code == "RequestTimeTooSkewed";
                    if !retry {
                        return Err(io::Error::other(error));
                    }
                    error
                }
                Err(e) => format!("{method} {key}: {e}"),
            };
            if attempt >= ATTEMPTS {
                return Err(io::Error::other(error));
            }
            log::warn!(
                "Backup upload: {error}; trying again in {} s",
                pause.as_secs()
            );
            let until = hybrid_platform::time::now() + pause;
            while hybrid_platform::time::now() < until && !self.stop.load(Ordering::Relaxed) {
                hybrid_platform::thread::sleep(Duration::from_millis(100));
            }
            pause *= 2;
            attempt += 1;
        }
    }

    fn send(
        &self,
        method: &str,
        key: &str,
        query: &[(&str, &str)],
        body: &Body,
        payload: &str,
    ) -> Result<Answer, String> {
        let path = format!(
            "{}/{}",
            self.base,
            encode(&format!("{}{key}", self.remote.prefix), true)
        );
        let mut pairs: Vec<(String, String)> = query
            .iter()
            .map(|(k, v)| (encode(k, false), encode(v, false)))
            .collect();
        pairs.sort();
        let canonical_query = pairs
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&");
        let url = if canonical_query.is_empty() {
            format!("{}://{}{path}", self.scheme, self.host)
        } else {
            format!("{}://{}{path}?{canonical_query}", self.scheme, self.host)
        };
        let now = hybrid_platform::time::wall()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let date = amz_date(now);
        let authorization = authorization(
            self.remote,
            &Signed {
                method,
                path: &path,
                query: &canonical_query,
                host: &self.host,
                payload,
                date: &date,
            },
        );
        let headers = [
            ("Authorization", authorization.as_str()),
            ("x-amz-content-sha256", payload),
            ("x-amz-date", date.as_str()),
        ];
        let with_headers = |r| with_headers(r, &headers);
        let response = match (method, body) {
            ("DELETE", _) => with_headers(self.http.delete(&url)).call(),
            (_, Body::Empty) => with_headers(self.http.post(&url)).call(),
            (_, Body::Bytes(bytes)) => {
                with_headers(self.http.post(&url)).send(http::Body::Bytes(bytes))
            }
            (_, Body::File { path, offset, len }) => {
                let mut file = File::open(path).map_err(|e| e.to_string())?;
                file.seek(SeekFrom::Start(*offset))
                    .map_err(|e| e.to_string())?;
                let mut reader = file.take(*len);
                with_headers(
                    self.http
                        .put(&url)
                        .header("Content-Length", len.to_string()),
                )
                .send(http::Body::Reader(&mut reader))
            }
        };
        let response = response.map_err(|e| e.to_string())?;
        let status = response.status();
        let etag = response.header("etag").map(str::to_owned);
        let body = response.read_to_string(10 << 20).unwrap_or_default();
        Ok(Answer { status, etag, body })
    }
}

/// `request` with `headers`.
fn with_headers<'r>(request: http::Request<'r>, headers: &[(&str, &str)]) -> http::Request<'r> {
    headers
        .iter()
        .fold(request, |r, &(name, value)| r.header(name, value))
}

/// The parts of a request that are signed.
struct Signed<'a> {
    method: &'a str,
    /// The encoded path.
    path: &'a str,
    /// The canonical query string.
    query: &'a str,
    host: &'a str,
    /// SHA-256 hex of the body.
    payload: &'a str,
    /// `YYYYMMDDTHHMMSSZ`.
    date: &'a str,
}

/// The `Authorization` header of AWS Signature Version 4, signing `host`,
/// `x-amz-content-sha256` and `x-amz-date`.
fn authorization(remote: &Remote, r: &Signed) -> String {
    const SIGNED: &str = "host;x-amz-content-sha256;x-amz-date";
    let canonical = format!(
        "{}\n{}\n{}\nhost:{}\nx-amz-content-sha256:{}\nx-amz-date:{}\n\n{SIGNED}\n{}",
        r.method, r.path, r.query, r.host, r.payload, r.date, r.payload
    );
    let day = r.date.get(..8).unwrap_or_default();
    let scope = format!("{day}/{}/s3/aws4_request", remote.region);
    let to_sign = format!(
        "AWS4-HMAC-SHA256\n{}\n{scope}\n{}",
        r.date,
        hex(&Sha256::digest(canonical.as_bytes()))
    );
    let key = hmac(
        format!("AWS4{}", remote.secret_key).as_bytes(),
        day.as_bytes(),
    );
    let key = hmac(&key, remote.region.as_bytes());
    let key = hmac(&key, b"s3");
    let key = hmac(&key, b"aws4_request");
    let signature = hex(&hmac(&key, to_sign.as_bytes()));
    format!(
        "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={SIGNED}, Signature={signature}",
        remote.access_key
    )
}

/// HMAC-SHA256 (RFC 2104).
fn hmac(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(block.map(|b| b ^ 0x36));
    inner.update(message);
    let mut outer = Sha256::new();
    outer.update(block.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

/// Percent-encodes everything but `A-Z a-z 0-9 - _ . ~` (and `/` with `keep_slash`).
fn encode(s: &str, keep_slash: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'.' | b'~')
            || (keep_slash && b == b'/')
        {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// `YYYYMMDDTHHMMSSZ` of Unix time `secs`.
fn amz_date(secs: u64) -> String {
    let (y, mo, d, h, mi, s) = super::utc(secs);
    format!("{y:04}{mo:02}{d:02}T{h:02}{mi:02}{s:02}Z")
}

/// The text of the first element `name` in `xml`.
fn xml_value(xml: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&format!("</{name}>"))? + start;
    Some(xml[start..end].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_matches_the_aws_example() {
        // "GET Bucket (List Objects)" of the AWS Signature Version 4 examples for S3.
        let remote = Remote {
            region: "us-east-1".to_owned(),
            access_key: "AKIAIOSFODNN7EXAMPLE".to_owned(),
            secret_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".to_owned(),
            ..Remote::default()
        };
        let payload = hex(&Sha256::digest(b""));
        let auth = authorization(
            &remote,
            &Signed {
                method: "GET",
                path: "/",
                query: "max-keys=2&prefix=J",
                host: "examplebucket.s3.amazonaws.com",
                payload: &payload,
                date: "20130524T000000Z",
            },
        );
        assert_eq!(
            auth,
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request, \
             SignedHeaders=host;x-amz-content-sha256;x-amz-date, \
             Signature=34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7"
        );
    }

    #[test]
    fn hmac_matches_rfc_4231() {
        // Test case 2.
        assert_eq!(
            hex(&hmac(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        assert_eq!(encode("a b/c~", true), "a%20b/c~");
        assert_eq!(amz_date(1_369_353_600), "20130524T000000Z");
    }
}
