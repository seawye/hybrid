//! The browser's host (feature `browser`): the web shell's JavaScript host serves WASI preview 1
//! and two imports of its own, `hybrid_web.connect` (a byte stream to a host, carried over a
//! WebSocket to the relay's gateway) and `hybrid_web.http` (a request through `fetch`). Both
//! block the calling thread until the host answers, and return a WASI error number.
//!
//! The browser resolves no names: [`lookup`] hands out an address of the reserved range
//! `240.0.0.0/16` for each name, which [`connect`] turns back into the name for the host.

use std::fmt::Write as _;
use std::io::{self, Read};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::os::fd::{FromRawFd, RawFd};
use std::sync::{Mutex, PoisonError};

use super::net::TcpStream;
use crate::http::{Body, Config, Method, Request};

#[link(wasm_import_module = "hybrid_web")]
unsafe extern "C" {
    /// Opens a byte stream to `host:port`; its socket descriptor goes to `fd`.
    #[link_name = "connect"]
    fn host_connect(host: *const u8, host_len: usize, port: u32, fd: *mut u32) -> u32;
    /// Sends the request in `request` (see [`encode`]); the head of the answer (`status\n`, then
    /// `name: value\n` lines) goes to `head` (at most `head_cap` bytes, its length to
    /// `head_len`), a descriptor to read the body from to `body`.
    #[link_name = "http"]
    fn host_http(
        request: *const u8,
        request_len: usize,
        head: *mut u8,
        head_cap: usize,
        head_len: *mut usize,
        body: *mut u32,
    ) -> u32;
    /// Hands one status event (a JSON object of `len` bytes at `json`) to the page.
    #[link_name = "event"]
    fn host_event(json: *const u8, len: usize) -> u32;
}

/// The names [`lookup`] handed out addresses for; an address's last two bytes are the index.
static NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The first byte of the addresses that stand for names.
const NAME_NET: u8 = 240;

/// Hands one status event to the page (`hybrid_web.event`).
pub(crate) fn event(json: &str) -> bool {
    // SAFETY: the host reads `json.len()` bytes at `json.as_ptr()` before it returns.
    unsafe { host_event(json.as_ptr(), json.len()) == 0 }
}

/// Takes over a descriptor the host just opened for an import call.
fn adopt<T: FromRawFd>(fd: u32) -> io::Result<T> {
    let fd = RawFd::try_from(fd).map_err(|_| io::Error::other("invalid descriptor"))?;
    // SAFETY: the host opened the descriptor for the call that returned it; nothing else owns it.
    Ok(unsafe { T::from_raw_fd(fd) })
}

fn error(errno: u32) -> io::Error {
    io::Error::from_raw_os_error(i32::try_from(errno).unwrap_or(i32::MAX))
}

/// The addresses of `host` (`name:port`): the address itself, or one standing for the name.
pub(super) fn lookup(host: &str) -> io::Result<Vec<SocketAddr>> {
    let (name, port) = host
        .rsplit_once(':')
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no port"))?;
    let port: u16 = port
        .parse()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid port"))?;
    let name = name.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = name.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let mut names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    let index = names.iter().position(|n| n == name).unwrap_or_else(|| {
        names.push(name.to_owned());
        names.len() - 1
    });
    let index = u16::try_from(index).map_err(|_| io::Error::other("too many host names"))?;
    let [high, low] = index.to_be_bytes();
    Ok(vec![SocketAddr::new(
        IpAddr::V4(Ipv4Addr::new(NAME_NET, 0, high, low)),
        port,
    )])
}

/// A stream to `addr` (an address [`lookup`] handed out stands for its name). Blocks until the
/// host opened it.
pub(super) fn connect(addr: SocketAddr) -> io::Result<TcpStream> {
    let host = match addr.ip() {
        IpAddr::V4(ip) if ip.octets()[..2] == [NAME_NET, 0] => {
            let [_, _, high, low] = ip.octets();
            let names = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
            names
                .get(usize::from(u16::from_be_bytes([high, low])))
                .cloned()
                .ok_or_else(|| io::Error::from(io::ErrorKind::AddrNotAvailable))?
        }
        ip => ip.to_string(),
    };
    let mut fd = 0u32;
    // SAFETY: a valid string and a writable descriptor slot for the call.
    let errno = unsafe {
        host_connect(
            host.as_ptr(),
            host.len(),
            u32::from(addr.port()),
            &raw mut fd,
        )
    };
    if errno != 0 {
        return Err(error(errno));
    }
    let stream: std::net::TcpStream = adopt(fd)?;
    stream.set_nonblocking(true)?;
    TcpStream::from_std(stream)
}

/// The browser's HTTP client: the settings that apply to `fetch`.
#[derive(Debug, Clone)]
pub struct Client {
    timeout: Option<std::time::Duration>,
    https_only: bool,
    user_agent: Option<&'static str>,
    any_status: bool,
}

/// An answer: status, headers and the descriptor of its body.
#[derive(Debug)]
pub struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: std::fs::File,
}

pub(super) fn client(config: &Config) -> Client {
    let total = [config.timeout, config.connect, config.response, config.body]
        .into_iter()
        .flatten()
        .max();
    Client {
        timeout: config.timeout.or(total),
        https_only: config.https_only,
        user_agent: config.user_agent,
        any_status: config.any_status,
    }
}

/// The request for the host: `METHOD URL TIMEOUT_MS\n`, `name: value\n` lines, an empty line,
/// the body.
fn encode(client: &Client, request: &Request<'_>, body: Body<'_>) -> io::Result<Vec<u8>> {
    let method = match request.method {
        Method::Get => "GET",
        Method::Head => "HEAD",
        Method::Post => "POST",
        Method::Put => "PUT",
        Method::Delete => "DELETE",
    };
    let mut url = request.url.clone();
    for (i, (name, value)) in request.query.iter().enumerate() {
        url.push(if i == 0 && !request.url.contains('?') {
            '?'
        } else {
            '&'
        });
        percent_encode(name, &mut url);
        url.push('=');
        percent_encode(value, &mut url);
    }
    let timeout = client.timeout.map_or(0, |t| t.as_millis());
    let mut out = format!("{method} {url} {timeout}\n").into_bytes();
    if let Some(agent) = client.user_agent {
        out.extend_from_slice(format!("User-Agent: {agent}\n").as_bytes());
    }
    for (name, value) in &request.headers {
        if name.contains(['\n', ':']) || value.contains('\n') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid header",
            ));
        }
        out.extend_from_slice(format!("{name}: {value}\n").as_bytes());
    }
    out.push(b'\n');
    match body {
        Body::Empty => {}
        Body::Bytes(bytes) => out.extend_from_slice(bytes),
        Body::Reader(reader) => {
            reader.read_to_end(&mut out)?;
        }
    }
    Ok(out)
}

fn percent_encode(text: &str, out: &mut String) {
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
}

pub(super) fn send(client: &Client, request: &Request<'_>, body: Body<'_>) -> io::Result<Response> {
    if client.https_only && !request.url.starts_with("https://") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "an https address is required",
        ));
    }
    let encoded = encode(client, request, body)?;
    let mut head = vec![0u8; 64 * 1024];
    let (mut head_len, mut fd) = (0usize, 0u32);
    // SAFETY: valid buffers of the given lengths and writable slots for the call.
    let errno = unsafe {
        host_http(
            encoded.as_ptr(),
            encoded.len(),
            head.as_mut_ptr(),
            head.len(),
            &raw mut head_len,
            &raw mut fd,
        )
    };
    if errno != 0 {
        return Err(error(errno));
    }
    let body: std::fs::File = adopt(fd)?;
    head.truncate(head_len);
    let head = String::from_utf8_lossy(&head);
    let mut lines = head.lines();
    let status = lines
        .next()
        .and_then(|s| s.trim().parse().ok())
        .ok_or_else(|| io::Error::other("invalid answer"))?;
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    if !client.any_status && status >= 400 {
        return Err(io::Error::other(format!("http status: {status}")));
    }
    Ok(Response {
        status,
        headers,
        body,
    })
}

pub(super) fn status(response: &Response) -> u16 {
    response.status
}

pub(super) fn header<'a>(response: &'a Response, name: &str) -> Option<&'a str> {
    let name = name.to_ascii_lowercase();
    response
        .headers
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, v)| v.as_str())
}

pub(super) fn body(response: Response, limit: u64) -> Limited {
    Limited {
        body: response.body,
        left: limit,
    }
}

/// A body that fails when it is longer than its limit.
#[derive(Debug)]
pub struct Limited {
    body: std::fs::File,
    left: u64,
}

impl Read for Limited {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            return match self.body.read(&mut [0])? {
                0 => Ok(0),
                _ => Err(io::Error::other("the body is longer than its limit")),
            };
        }
        let max = usize::try_from(self.left)
            .unwrap_or(usize::MAX)
            .min(buf.len());
        let n = self.body.read(&mut buf[..max])?;
        self.left -= n as u64;
        Ok(n)
    }
}

/// The name ending of a folder archive (`folder_archive`): `kernel.js` serves the file
/// `<dir>.folder.zip` as the read-only folder `<dir>`.
const FOLDER_ARCHIVE: &str = ".folder.zip";

/// The archive the host serves as the folder `dir` (`hybrid_platform::fs::folder_archive`).
pub(super) fn folder_archive(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let mut name = dir.file_name()?.to_os_string();
    name.push(FOLDER_ARCHIVE);
    Some(dir.with_file_name(name))
}
