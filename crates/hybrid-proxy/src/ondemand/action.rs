//! The proxy's way to start and stop servers: shell commands, the Docker Engine API and HTTP
//! requests.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::{BoxFuture, Exited, Ops};
use crate::config::{Action, Method};

/// Time an HTTP or Docker request may take.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
/// Seconds Docker gives a container to stop before it kills it.
const DOCKER_STOP_SECONDS: u32 = 60;

/// Starts processes, talks to Docker and HTTP endpoints, pings with the status ping.
#[derive(Debug, Default)]
pub(crate) struct System {
    /// Console input of the processes `command` starts launched, by server.
    inputs: Mutex<HashMap<String, ChildStdin>>,
    /// Process ids of the processes `command` starts launched that still run, by server.
    children: Arc<Mutex<HashMap<String, u32>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a process still reads the pipe `stdin` writes to (also a process a previous proxy
/// process started): the write end reports an error once every reader has closed it.
#[cfg(unix)]
fn has_reader(stdin: &ChildStdin) -> bool {
    use nix::poll::{PollFd, PollFlags};
    use std::os::fd::AsFd as _;
    let mut fds = [PollFd::new(stdin.as_fd(), PollFlags::POLLOUT)];
    let ready = nix::poll::poll(&mut fds, 0_u16);
    !(ready == Ok(1)
        && fds[0]
            .revents()
            .is_some_and(|r| r.intersects(PollFlags::POLLERR | PollFlags::POLLHUP)))
}

impl Ops for System {
    fn run(
        &self,
        name: &str,
        action: &Action,
        start: bool,
        exited: Exited,
    ) -> BoxFuture<Result<(), String>> {
        match action {
            Action::Command {
                command,
                dir,
                output,
                env,
            } => {
                let result = self.spawn(
                    name,
                    command,
                    (dir.as_deref(), output.as_deref()),
                    env,
                    exited,
                );
                Box::pin(std::future::ready(result))
            }
            Action::Input(line) => Box::pin(std::future::ready(self.input(name, line))),
            Action::Docker { container, socket } => {
                let path = if start {
                    format!("/containers/{container}/start")
                } else {
                    format!("/containers/{container}/stop?t={DOCKER_STOP_SECONDS}")
                };
                Box::pin(docker(socket.clone(), path))
            }
            Action::Http {
                url,
                method,
                body,
                token_env,
            } => {
                let (url, method, body) = (url.clone(), *method, body.clone());
                let token = if token_env.is_empty() {
                    None
                } else if let Ok(t) = std::env::var(token_env) {
                    Some(t)
                } else {
                    let e = format!("the environment variable {token_env} is not set");
                    return Box::pin(std::future::ready(Err(e)));
                };
                Box::pin(async move {
                    tokio::task::spawn_blocking(move || http(&url, method, &body, token))
                        .await
                        .unwrap_or_else(|e| Err(format!("request task failed: {e}")))
                })
            }
        }
    }

    fn console(&self, name: &str, line: &str) -> Result<(), String> {
        let mut inputs = self
            .inputs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(stdin) = inputs.get_mut(name) else {
            return Err("the proxy did not start its process".to_owned());
        };
        writeln!(stdin, "{line}")
            .and_then(|()| stdin.flush())
            .map_err(|e| format!("cannot write to its console: {e}"))
    }

    fn alive(&self, address: &str) -> BoxFuture<bool> {
        let address = address.to_owned();
        Box::pin(async move { super::ping(&address).await })
    }

    fn running(&self, name: &str) -> Option<bool> {
        if lock(&self.children).contains_key(name) {
            return Some(true);
        }
        #[cfg(unix)]
        {
            let mut inputs = lock(&self.inputs);
            let reader = has_reader(inputs.get(name)?);
            if !reader {
                inputs.remove(name);
            }
            Some(reader)
        }
        #[cfg(not(unix))]
        None
    }

    fn kill(&self, name: &str, force: bool) {
        let Some(pid) = lock(&self.children).get(name).copied() else {
            return;
        };
        #[cfg(unix)]
        {
            use nix::sys::signal::{Signal, kill};
            let Ok(pid) = libc::pid_t::try_from(pid) else {
                return;
            };
            let signal = if force {
                Signal::SIGKILL
            } else {
                Signal::SIGTERM
            };
            // The process is still in `children`, so its waiting thread has not reaped it and
            // its id cannot belong to another process.
            if let Err(e) = kill(nix::unistd::Pid::from_raw(pid), signal) {
                log::debug!("Cannot signal {name}: {e}");
            }
        }
        #[cfg(not(unix))]
        let _ = (pid, force);
    }

    #[cfg(unix)]
    fn inputs(&self) -> Vec<(String, std::os::fd::OwnedFd)> {
        use std::os::fd::AsFd;
        let inputs = self
            .inputs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inputs
            .iter()
            .filter_map(|(name, stdin)| {
                Some((name.clone(), stdin.as_fd().try_clone_to_owned().ok()?))
            })
            .collect()
    }
}

impl System {
    /// Takes over the console input of a server a previous proxy process started.
    pub(crate) fn adopt(&self, name: String, input: ChildStdin) {
        self.inputs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(name, input);
    }

    /// Launches `command` through the shell; its end is reported to `exited`.
    fn spawn(
        &self,
        name: &str,
        command: &str,
        (dir, output): (Option<&Path>, Option<&Path>),
        env: &[(&'static str, String)],
        exited: Exited,
    ) -> Result<(), String> {
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.arg("/C");
            c
        } else {
            let mut c = Command::new("sh");
            c.arg("-c");
            c
        };
        cmd.arg(command)
            .env("HYBRID_PROXY_SERVER", name)
            .env_remove(crate::handover::ENV)
            .envs(env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::piped());
        if let Some(dir) = dir {
            cmd.current_dir(dir);
        }
        match output {
            Some(path) => {
                let file = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
                let copy = file
                    .try_clone()
                    .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
                cmd.stdout(file).stderr(copy);
            }
            None => {
                cmd.stdout(Stdio::null()).stderr(Stdio::null());
            }
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("cannot run {command:?}: {e}"))?;
        if let Some(stdin) = child.stdin.take() {
            lock(&self.inputs).insert(name.to_owned(), stdin);
        }
        let pid = child.id();
        lock(&self.children).insert(name.to_owned(), pid);
        let children = Arc::clone(&self.children);
        let server = name.to_owned();
        // One waiting thread per started process: it reaps the process and reports its end.
        hybrid_platform::thread::named(format!("on-demand {name}"))
            .spawn(move || {
                let status = child.wait();
                {
                    let mut children = lock(&children);
                    if children.get(&server) == Some(&pid) {
                        children.remove(&server);
                    }
                }
                exited(match status {
                    Ok(status) if status.success() => Ok(()),
                    Ok(status) => Err(status.to_string()),
                    Err(e) => Err(e.to_string()),
                });
            })
            .map_err(|e| format!("cannot watch the process: {e}"))?;
        Ok(())
    }

    /// Writes `line` to the console of the process that started server `name`; the input
    /// is kept, it tells when the process has ended.
    fn input(&self, name: &str, line: &str) -> Result<(), String> {
        self.console(name, line)
    }
}

/// A `POST` without body to the Docker Engine API on its Unix socket; 2xx and 304 (already
/// started or stopped) are success.
async fn docker(socket: PathBuf, path: String) -> Result<(), String> {
    #[cfg(unix)]
    {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let request = async {
            let mut stream = tokio::net::UnixStream::connect(&socket).await?;
            let head = format!(
                "POST {path} HTTP/1.1\r\nHost: docker\r\nContent-Length: 0\r\n\
                 Connection: close\r\n\r\n"
            );
            stream.write_all(head.as_bytes()).await?;
            let mut answer = Vec::new();
            stream.take(64 * 1024).read_to_end(&mut answer).await?;
            Ok::<_, std::io::Error>(answer)
        };
        let answer = tokio::time::timeout(REQUEST_TIMEOUT, request)
            .await
            .map_err(|_| "Docker did not answer in time".to_owned())?
            .map_err(|e| format!("Docker at {}: {e}", socket.display()))?;
        let status = http_status(&answer);
        if status.is_some_and(|s| (200..300).contains(&s) || s == 304) {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&answer);
        let body = text.split_once("\r\n\r\n").map_or("", |(_, b)| b).trim();
        Err(format!("Docker answered {}: {body}", status.unwrap_or(0)))
    }
    #[cfg(not(unix))]
    {
        let _ = (socket, path);
        Err("Docker needs a Unix socket on this system".to_owned())
    }
}

/// The status code of an HTTP/1.x answer.
fn http_status(answer: &[u8]) -> Option<u16> {
    let line = answer.split(|b| *b == b'\n').next()?;
    let line = std::str::from_utf8(line).ok()?;
    line.split_whitespace().nth(1)?.parse().ok()
}

/// One HTTP request; any 2xx answer is success.
fn http(url: &str, method: Method, body: &str, token: Option<String>) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .http_status_as_error(false)
        .build()
        .into();
    let auth = token.map(|t| format!("Bearer {t}"));
    let response = match method {
        Method::Get => {
            let mut r = agent.get(url).header("Accept", "application/json");
            if let Some(auth) = &auth {
                r = r.header("Authorization", auth);
            }
            r.call()
        }
        Method::Post | Method::Put => {
            let mut r = if method == Method::Post {
                agent.post(url)
            } else {
                agent.put(url)
            };
            r = r.header("Accept", "application/json");
            if let Some(auth) = &auth {
                r = r.header("Authorization", auth);
            }
            if body.is_empty() {
                r.send_empty()
            } else {
                r.content_type("application/json").send(body)
            }
        }
    };
    let response = response.map_err(|e| format!("{url}: {e}"))?;
    let status = response.status().as_u16();
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(format!("{url} answered {status}"))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn status_line() {
        assert_eq!(
            super::http_status(b"HTTP/1.1 204 No Content\r\n\r\n"),
            Some(204)
        );
        assert_eq!(super::http_status(b"garbage"), None);
    }
}
