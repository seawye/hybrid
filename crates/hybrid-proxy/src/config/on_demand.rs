//! `[servers.<name>.on-demand]`: a backend the proxy starts when a player wants to join it and
//! stops again when it has been empty for a while.

use std::path::PathBuf;
use std::time::Duration;

use toml::{Table, Value};

use super::{int, no_unknown, secs, string};

/// Starting and stopping one backend on demand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnDemand {
    /// How the server is started.
    pub start: Action,
    /// How it is stopped; `None`: the proxy never stops it.
    pub stop: Option<Action>,
    /// Time without players before it is stopped (zero = never). Default 300 s with `stop`.
    pub stop_after_idle: Duration,
    /// Time the server has to answer a status ping after the start. Default 60 s.
    pub start_timeout: Duration,
    /// Time the server has to stop answering after the stop. Default 60 s.
    pub stop_timeout: Duration,
    /// Chat line for players who switch to the server while it starts (`{server}` = its name,
    /// `&` colour codes; empty = none).
    pub starting_message: String,
    /// Server list text while the server is stopped (empty = the proxy's `motd`).
    pub offline_motd: String,
}

/// One way to start or stop a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// A shell command the proxy runs: the server itself or a script that launches it.
    Command {
        command: String,
        /// Working folder; `None` = the proxy's.
        dir: Option<PathBuf>,
        /// File the command's output is appended to; `None` = discarded.
        output: Option<PathBuf>,
        /// Extra environment variables of the process (set by the proxy, not configurable).
        env: Vec<(&'static str, String)>,
    },
    /// Stop only: a console line written to the process the `command` start launched.
    Input(String),
    /// A Docker container started or stopped through the Docker Engine API.
    Docker { container: String, socket: PathBuf },
    /// An HTTP request (for example a hosting panel's power API).
    Http {
        url: String,
        method: Method,
        body: String,
        /// Environment variable holding a bearer token (empty = no `Authorization` header).
        token_env: String,
    },
}

/// HTTP method of an [`Action::Http`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
}

const DEFAULT_STARTING_MESSAGE: &str = "&7Starting {server}, please wait...";

impl OnDemand {
    /// Parses an `on-demand` table; `key` names it in errors.
    pub(super) fn parse(mut t: Table, key: &str) -> Result<Self, String> {
        let start = match t.remove("start") {
            Some(v) => action(v, &format!("{key}.start"), false)?,
            None => return Err(format!("{key}.start is missing")),
        };
        let stop = t
            .remove("stop")
            .map(|v| action(v, &format!("{key}.stop"), true))
            .transpose()?;
        if matches!(stop, Some(Action::Input(_))) && !matches!(start, Action::Command { .. }) {
            return Err(format!(
                "{key}.stop = {{ input = ... }} needs a start = {{ command = ... }}"
            ));
        }
        let idle_default = if stop.is_some() { 300 } else { 0 };
        let stop_after_idle = secs(int(&mut t, "stop-after-idle", idle_default, 0, 604_800)?);
        if stop.is_none() && !stop_after_idle.is_zero() {
            return Err(format!("{key}.stop-after-idle needs {key}.stop"));
        }
        let config = Self {
            start,
            stop,
            stop_after_idle,
            start_timeout: secs(int(&mut t, "start-timeout", 60, 1, 600)?),
            stop_timeout: secs(int(&mut t, "stop-timeout", 60, 1, 600)?),
            starting_message: string(&mut t, "starting-message", DEFAULT_STARTING_MESSAGE)?,
            offline_motd: string(&mut t, "offline-motd", "")?,
        };
        no_unknown(&t, key)?;
        Ok(config)
    }
}

/// Parses a start (`stop` false) or stop action: a table with exactly one of `command`,
/// `docker`, `http` and, for stops, `input`.
fn action(value: Value, key: &str, stop: bool) -> Result<Action, String> {
    let Value::Table(mut t) = value else {
        return Err(format!(
            "{key} must be a table such as {{ command = \"./start.sh\" }}"
        ));
    };
    let kinds: Vec<&str> = ["command", "docker", "http", "input"]
        .into_iter()
        .filter(|k| t.contains_key(*k))
        .collect();
    let required = |t: &mut Table, k: &str| match string(t, k, "")? {
        s if s.trim().is_empty() => Err(format!("{key}.{k} must not be empty")),
        s => Ok(s),
    };
    let path = |t: &mut Table, k: &str| {
        string(t, k, "").map(|s| (!s.is_empty()).then(|| PathBuf::from(s)))
    };
    let action = match kinds.as_slice() {
        ["command"] => Action::Command {
            command: required(&mut t, "command")?,
            dir: path(&mut t, "dir")?,
            output: path(&mut t, "output")?,
            env: Vec::new(),
        },
        ["input"] if stop => Action::Input(required(&mut t, "input")?),
        ["docker"] => {
            let container = required(&mut t, "docker")?;
            if !container
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
            {
                return Err(format!(
                    "{key}.docker must be a container name or id, got {container:?}"
                ));
            }
            Action::Docker {
                container,
                socket: PathBuf::from(string(&mut t, "socket", "/var/run/docker.sock")?),
            }
        }
        ["http"] => {
            let url = required(&mut t, "http")?;
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err(format!(
                    "{key}.http must be an http:// or https:// URL, got {url:?}"
                ));
            }
            let method = match string(&mut t, "method", "POST")?
                .to_ascii_uppercase()
                .as_str()
            {
                "GET" => Method::Get,
                "POST" => Method::Post,
                "PUT" => Method::Put,
                other => {
                    return Err(format!(
                        "{key}.method must be GET, POST or PUT, got {other:?}"
                    ));
                }
            };
            Action::Http {
                url,
                method,
                body: string(&mut t, "body", "")?,
                token_env: string(&mut t, "token-env", "")?,
            }
        }
        _ => {
            return Err(format!(
                "{key} needs exactly one of command, docker, http{}",
                if stop { ", input" } else { "" }
            ));
        }
    };
    no_unknown(&t, key)?;
    Ok(action)
}

#[cfg(test)]
mod tests {
    use super::{Action, Method, OnDemand};

    fn parse(text: &str) -> Result<OnDemand, String> {
        OnDemand::parse(text.parse().unwrap(), "s")
    }

    #[test]
    fn parses_actions_and_defaults() {
        let c = parse("start = { command = \"./run.sh\", dir = \"srv\" }").unwrap();
        assert!(matches!(c.start, Action::Command { ref dir, .. } if dir.is_some()));
        assert!(c.stop.is_none() && c.stop_after_idle.is_zero());
        let c = parse(
            "start = { docker = \"mc-1\" }\nstop = { docker = \"mc-1\" }\nstart-timeout = 30",
        )
        .unwrap();
        assert_eq!(c.stop_after_idle.as_secs(), 300);
        assert_eq!(c.start_timeout.as_secs(), 30);
        let c = parse(
            "start = { http = \"https://panel.example/api/power\", body = \"{}\", \
             token-env = \"PANEL_TOKEN\" }",
        )
        .unwrap();
        assert!(matches!(
            c.start,
            Action::Http {
                method: Method::Post,
                ..
            }
        ));
        assert!(parse("start = { command = \"x\" }\nstop = { input = \"stop\" }").is_ok());
    }

    #[test]
    fn rejects_mistakes() {
        for bad in [
            "",
            "start = \"./run.sh\"",
            "start = { command = \"a\", docker = \"b\" }",
            "start = { input = \"stop\" }",
            "start = { docker = \"a/b\" }",
            "start = { http = \"ftp://x\" }",
            "start = { command = \"a\", tyop = 1 }",
            "start = { docker = \"a\" }\nstop = { input = \"stop\" }",
            "start = { command = \"a\" }\nstop-after-idle = 60",
            "start = { command = \"a\" }\nunknown = 1",
        ] {
            assert!(parse(bad).is_err(), "{bad:?} must be refused");
        }
    }
}
