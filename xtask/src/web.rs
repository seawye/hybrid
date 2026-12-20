//! `cargo xtask web`: builds the web shell (`hybrid-web` for `wasm32-wasip1-threads` and
//! its JavaScript host) into `target/web/`, serves it locally with the headers its threads need,
//! and runs the host's smoke test under Node, if asked several times with a fresh world each,
//! or in a headless Chrome/Chromium (`--smoke-browser`) with the tab's own file system (OPFS).
//! Both print the time each start took to "Done"; the browser smoke fails above its limits.
//! `--e2e <relay>` runs the runtime's end-to-end test in a headless Chrome/Chromium
//! (`web_e2e.rs`).

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use crate::Result;

const TARGET: &str = "wasm32-wasip1-threads";
/// The host's files copied next to the module.
const HOST_FILES: [&str; 15] = [
    "index.html",
    "style.css",
    "app.js",
    "runtime.js",
    "store.js",
    "mirror.js",
    "files-worker.js",
    "host.js",
    "kernel.js",
    "thread.js",
    "wasi.js",
    "zip.js",
    "storage-opfs.js",
    "storage-node.js",
    "package.json",
];

/// The longest a first start in the browser smoke may take to "Done" (it downloads the Vanilla
/// data), and the longest the second start may take.
const BROWSER_FIRST_LIMIT: Duration = Duration::from_mins(1);
const BROWSER_SECOND_LIMIT: Duration = Duration::from_secs(30);
/// The longest the whole browser smoke may take before it counts as hung.
const BROWSER_TIMEOUT: Duration = Duration::from_mins(25);

/// `web [--serve <addr>] [--smoke <server folder> [--runs <n>]] [--smoke-browser [<chrome>]]
/// [--e2e <relay binary> [--chrome <chrome>]]`.
pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    let mut serve = None;
    let mut smoke = None;
    let mut browser = None;
    let mut e2e = None;
    let mut chrome = None;
    let mut runs = 1;
    let mut it = args.iter().peekable();
    while let Some(arg) = it.next() {
        match *arg {
            "--serve" => serve = Some(it.next().copied().unwrap_or("127.0.0.1:8080")),
            "--smoke" => smoke = Some(*it.next().ok_or("--smoke needs a server folder")?),
            "--smoke-browser" => {
                browser = Some(it.next_if(|a| !a.starts_with("--")).copied());
            }
            "--e2e" => e2e = Some(*it.next().ok_or("--e2e needs the relay binary")?),
            "--chrome" => chrome = Some(*it.next().ok_or("--chrome needs a browser")?),
            "--runs" => {
                runs = it
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or("--runs needs a number")?;
            }
            other => return Err(format!("web: unknown argument {other}")),
        }
    }
    let out = build(root)?;
    println!("web: the page is in {}", out.display());
    if let Some(folder) = smoke {
        smoke_runs(
            root,
            &out.join("hybrid-web.wasm"),
            Path::new(folder),
            runs,
        )?;
    }
    if let Some(chrome) = browser {
        smoke_browser(root, &out, chrome)?;
    }
    if let Some(relay) = e2e {
        crate::web_e2e::run(root, &out, Path::new(relay), chrome)?;
    }
    if let Some(addr) = serve {
        serve_dir(&out, addr)?;
    }
    Ok(())
}

/// Runs the smoke test `runs` times: the first in `folder`, the others each in a fresh world in
/// `folder/again/` with the Vanilla data the first run left in `folder/server/cache` (no new
/// download). Every run goes on after a failed one, so the count shows how often it fails.
fn smoke_runs(root: &Path, wasm: &Path, folder: &Path, runs: u32) -> Result<()> {
    let again = folder.join("again");
    let mut failed = 0;
    for run in 1..=runs {
        let dir = if run == 1 {
            folder.to_owned()
        } else {
            fresh_world(folder, &again)?;
            again.clone()
        };
        let status = Command::new("node")
            .arg(root.join("crates/hybrid-web/web/test/smoke.mjs"))
            .arg(wasm)
            .arg(&dir)
            .status()
            .map_err(|e| format!("node: {e}"))?;
        if !status.success() {
            failed += 1;
            eprintln!("web: smoke run {run} of {runs} failed ({status})");
        }
    }
    if runs > 1 {
        let _ = std::fs::remove_dir_all(&again);
    }
    match failed {
        0 => Ok(()),
        _ => Err(format!("web: {failed} of {runs} smoke runs failed")),
    }
}

/// Makes `again` an empty server folder with a copy of `folder`'s Vanilla data cache.
fn fresh_world(folder: &Path, again: &Path) -> Result<()> {
    if again.exists() {
        std::fs::remove_dir_all(again).map_err(|e| format!("{}: {e}", again.display()))?;
    }
    copy_tree(&folder.join("server/cache"), &again.join("server/cache"))
}

/// Copies the folder `from` with everything in it to `to`.
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let entries = std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", from.display()))?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            copy_tree(&source, &target)?;
        } else {
            copy(&source, &target)?;
        }
    }
    Ok(())
}

/// Builds the module with the WASI SDK (`WASI_SDK_PATH`) and copies the page next to it.
pub(crate) fn build(root: &Path) -> Result<PathBuf> {
    let sdk = std::env::var_os("WASI_SDK_PATH")
        .map(PathBuf::from)
        .ok_or("web: set WASI_SDK_PATH to the WASI SDK (wasi-sdk-34 or newer)")?;
    let sysroot = sdk.join("share/wasi-sysroot");
    let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .current_dir(root)
        .args(["build", "--locked", "--profile", "web", "--target", TARGET])
        .args(["-p", "hybrid-web"])
        .env("CC_wasm32_wasip1_threads", sdk.join("bin/clang"))
        .env("AR_wasm32_wasip1_threads", sdk.join("bin/llvm-ar"))
        .env(
            "CFLAGS_wasm32_wasip1_threads",
            format!("--sysroot={} -pthread", sysroot.display()),
        )
        .status()
        .map_err(|e| format!("cargo: {e}"))?;
    if !status.success() {
        return Err(format!("web: the build failed ({status})"));
    }
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    let out = target.join("web");
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let module = target.join(TARGET).join("web/hybrid-web.wasm");
    copy(&module, &out.join("hybrid-web.wasm"))?;
    let host = root.join("crates/hybrid-web/web");
    for name in HOST_FILES {
        copy(&host.join(name), &out.join(name))?;
    }
    Ok(out)
}

pub(crate) fn copy(from: &Path, to: &Path) -> Result<()> {
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("{} -> {}: {e}", from.display(), to.display()))
}

/// Serves `dir` on `addr` with cross-origin isolation (the threads need `SharedArrayBuffer`).
fn serve_dir(dir: &Path, addr: &str) -> Result<()> {
    let listener = TcpListener::bind(addr).map_err(|e| format!("{addr}: {e}"))?;
    println!("web: serving http://{addr}/ (Ctrl-C ends)");
    for stream in listener.incoming().flatten() {
        let dir = dir.to_owned();
        std::thread::spawn(move || {
            let _ = answer(&dir, &stream);
        });
    }
    Ok(())
}

fn answer(dir: &Path, stream: &TcpStream) -> std::io::Result<()> {
    let mut request = String::new();
    BufReader::new(stream).read_line(&mut request)?;
    let path = request.split_whitespace().nth(1).unwrap_or("/");
    serve_file(dir, path, stream)
}

/// Answers a GET of `path` with the file of `dir`.
pub(crate) fn serve_file(dir: &Path, path: &str, mut stream: &TcpStream) -> std::io::Result<()> {
    let path = path
        .split('?')
        .next()
        .unwrap_or("/")
        .trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let file = (!path.contains("..")).then(|| dir.join(path));
    let Some(body) = file.as_ref().and_then(|f| std::fs::read(f).ok()) else {
        return stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
    };
    let kind = match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    };
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
         Cross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Embedder-Policy: require-corp\r\n\
         Cache-Control: no-cache\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&body)
}

/// The browser smoke: serves the page with `test/smoke.html` on a free port, opens it in a
/// headless `chrome` (else the first of Chrome and Chromium on the `PATH`) with an empty
/// profile, prints the server's console and the time of each start to "Done", and fails when
/// a start failed or took longer than its limit.
fn smoke_browser(root: &Path, out: &Path, chrome: Option<&str>) -> Result<()> {
    let test = out.join("test");
    std::fs::create_dir_all(&test).map_err(|e| format!("{}: {e}", test.display()))?;
    for name in ["smoke.html", "smoke-browser.js"] {
        copy(
            &root.join("crates/hybrid-web/web/test").join(name),
            &test.join(name),
        )?;
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("smoke: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("smoke: {e}"))?
        .port();
    let (results, result) = mpsc::channel();
    let dir = out.to_owned();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (dir, results) = (dir.clone(), results.clone());
            std::thread::spawn(move || {
                let _ = answer_smoke(&dir, &stream, &results);
            });
        }
    });
    let profile = out.join("smoke-profile");
    let _ = std::fs::remove_dir_all(&profile);
    let chrome = find_chrome(chrome)?;
    let mut browser = Command::new(&chrome)
        .args([
            "--headless",
            "--no-sandbox",
            "--disable-gpu",
            "--no-first-run",
        ])
        .args(["--no-default-browser-check", "--disable-extensions"])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("http://127.0.0.1:{port}/test/smoke.html"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{chrome}: {e}"))?;
    let answer = result.recv_timeout(BROWSER_TIMEOUT);
    let _ = browser.kill();
    let _ = browser.wait();
    let _ = std::fs::remove_dir_all(&profile);
    let answer = answer.map_err(|_| {
        format!(
            "smoke: the browser did not finish within {} s",
            BROWSER_TIMEOUT.as_secs()
        )
    })?;
    browser_verdict(&answer)
}

/// `chrome`, else the first of Chrome and Chromium on the `PATH`.
pub(crate) fn find_chrome(chrome: Option<&str>) -> Result<String> {
    match chrome {
        Some(chrome) => Ok(chrome.to_owned()),
        None => ["google-chrome", "chromium", "chromium-browser", "chrome"]
            .into_iter()
            .find(|c| Command::new(c).arg("--version").output().is_ok())
            .map(str::to_owned)
            .ok_or_else(|| "web: no Chrome or Chromium found; name one".into()),
    }
}

/// Prints the times of the browser smoke's result `answer` and checks them.
fn browser_verdict(answer: &str) -> Result<()> {
    let value: serde_json::Value =
        serde_json::from_str(answer).map_err(|e| format!("smoke: bad result {answer}: {e}"))?;
    if let Some(error) = value.get("error").and_then(|e| e.as_str()) {
        return Err(format!("smoke: the page failed: {error}"));
    }
    let runs = value
        .get("runs")
        .and_then(|r| r.as_array())
        .ok_or_else(|| format!("smoke: bad result {answer}"))?;
    let cores = value.get("cores").and_then(serde_json::Value::as_u64);
    let mut problems = Vec::new();
    for (i, run) in runs.iter().enumerate() {
        let (name, limit) = match i {
            0 => ("first start", BROWSER_FIRST_LIMIT),
            _ => ("second start", BROWSER_SECOND_LIMIT),
        };
        let code = run.get("code").and_then(serde_json::Value::as_i64);
        let done = run.get("done").and_then(serde_json::Value::as_f64);
        match done {
            Some(secs) => println!(
                "web: browser smoke {name}: Done after {secs:.1} s (limit {} s, {} cores), exit code {}",
                limit.as_secs(),
                cores.unwrap_or(0),
                code.unwrap_or(-1)
            ),
            None => problems.push(format!("the {name} never reached Done")),
        }
        if done.is_some_and(|secs| secs > limit.as_secs_f64()) {
            problems.push(format!("the {name} took longer than {} s", limit.as_secs()));
        }
        if code != Some(0) {
            let error = run.get("error").and_then(|e| e.as_str()).unwrap_or("");
            problems.push(format!("the {name} ended with {code:?} {error}"));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("smoke: {}", problems.join("; ")))
    }
}

/// Serves `dir` like [`answer`], and takes the smoke page's console output (`POST /smoke/log`)
/// and result (`POST /smoke/result`, sent to `results`).
fn answer_smoke(dir: &Path, stream: &TcpStream, results: &mpsc::Sender<String>) -> Result<()> {
    let Some((path, body)) = read_post(dir, stream)? else {
        return Ok(());
    };
    match path.as_str() {
        "/smoke/log" => {
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(body.as_bytes());
            let _ = out.flush();
        }
        "/smoke/result" => {
            let _ = results.send(body);
        }
        _ => {}
    }
    no_content(stream)
}

/// Answers `204 No Content`.
pub(crate) fn no_content(mut stream: &TcpStream) -> Result<()> {
    stream
        .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
        .map_err(|e| format!("web: {e}"))
}

/// Reads a request of a test page: a GET is answered with the file of `dir` (`None`), a POST
/// gives its path and body.
pub(crate) fn read_post(dir: &Path, stream: &TcpStream) -> Result<Option<(String, String)>> {
    let err = |e: std::io::Error| format!("web: {e}");
    let mut reader = BufReader::new(stream);
    let mut request = String::new();
    reader.read_line(&mut request).map_err(err)?;
    let mut length = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).map_err(err)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut parts = request.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    if method != "POST" {
        serve_file(dir, path, stream).map_err(err)?;
        return Ok(None);
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).map_err(err)?;
    Ok(Some((
        path.to_owned(),
        String::from_utf8_lossy(&body).into_owned(),
    )))
}
