//! The control socket's requests to the running server ([`ServerHandle::control`]; the
//! socket itself is in the server binary, `admin.control-socket`), and the IP address
//! filter of console lines (`log-ips=false`).

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::commands::RconOutput;
use crate::server::{Server, ServerHandle};

/// The longest command line the control socket takes.
pub const MAX_LINE: usize = 1000;

/// A console line as the control socket runs it: one line, control characters removed, at
/// most [`MAX_LINE`] characters. Spaces at its end stay: Vanilla rejects them like any
/// unread input (and `"gamerule "` asks the suggestions for the rules).
pub fn clean_line(line: &str) -> String {
    line.chars()
        .filter(|c| !c.is_control())
        .take(MAX_LINE)
        .collect::<String>()
        .trim_start()
        .to_owned()
}

/// What an IP address in a console line becomes.
pub const HIDDEN_IP: &str = "<ip hidden>";

/// A console or log line without IP addresses (IPv4 with its port, IPv6), for servers with
/// `log-ips=false`: also in what commands answer (`ban-ip`, `banlist ips`) and plugins log.
pub fn redact_ips(line: &str) -> std::borrow::Cow<'_, str> {
    let ip_char = |c: char| c.is_ascii_hexdigit() || c == '.' || c == ':';
    let bytes = line.as_bytes();
    let mut out = String::new();
    let mut copied = 0;
    let mut i = 0;
    while i < bytes.len() {
        let c = char::from(bytes[i]);
        let boundary = i == 0 || {
            let p = char::from(bytes[i - 1]);
            !(p.is_ascii_alphanumeric() || p == '.' || p == ':' || p == '_')
        };
        if !boundary || !(c.is_ascii_hexdigit() || c == ':') {
            i += 1;
            continue;
        }
        let end = line[i..]
            .find(|c: char| !ip_char(c))
            .map_or(line.len(), |n| i + n);
        // Followed by a letter, the run is part of a word.
        let next_alnum = line[end..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        let run = line[i..end].trim_end_matches(['.', ':']);
        match ip_length(run).filter(|_| !next_alnum) {
            Some(len) => {
                out.push_str(&line[copied..i]);
                out.push_str(HIDDEN_IP);
                copied = i + len;
                i = copied;
            }
            None => i = end.max(i + 1),
        }
    }
    if copied == 0 {
        return std::borrow::Cow::Borrowed(line);
    }
    out.push_str(&line[copied..]);
    std::borrow::Cow::Owned(out)
}

/// The length of the IP address (with a port after an IPv4 address) `run` is, or `None`.
fn ip_length(run: &str) -> Option<usize> {
    if run.parse::<std::net::Ipv4Addr>().is_ok() {
        return Some(run.len());
    }
    if let Some((ip, port)) = run.rsplit_once(':')
        && ip.parse::<std::net::Ipv4Addr>().is_ok()
        && port.parse::<u16>().is_ok()
    {
        return Some(run.len());
    }
    let hex = run.bytes().any(|b| b.is_ascii_hexdigit());
    (hex && run.contains(':') && run.parse::<std::net::Ipv6Addr>().is_ok()).then_some(run.len())
}

/// Gets the answer to a request of the control socket: an object with `ok` and its fields.
pub type ControlReply = Box<dyn FnOnce(Value) + Send>;

fn error(why: impl Into<String>) -> Value {
    json!({"ok": false, "error": why.into()})
}

impl ServerHandle {
    /// Answers a request of the control socket (`run`, `suggest`, `state`, `query`, `save`,
    /// `backup`, `export`, `move_out`) between the ticks. `reply` is dropped without an
    /// answer when the server stops first.
    pub fn control(&self, request: &Value, reply: ControlReply) {
        let text = |key: &str| request.get(key).and_then(Value::as_str).map(str::to_owned);
        match request
            .get("op")
            .and_then(Value::as_str)
            .unwrap_or_default()
        {
            "run" => {
                let line = clean_line(&text("line").unwrap_or_default());
                let admin = text("source").as_deref() == Some("admin");
                let colors = request.get("colors").and_then(Value::as_bool) == Some(true);
                if line.is_empty() {
                    return reply(error("empty command"));
                }
                self.run_global(move |server| server.control_run(line, admin, colors, reply));
            }
            "suggest" => {
                let line = clean_line(&text("line").unwrap_or_default());
                let level = if text("source").as_deref() == Some("admin") {
                    crate::commands::BLOCKED_LEVEL
                } else {
                    4
                };
                self.run_global(move |server| {
                    let (start, list) = crate::commands::suggestions_at(
                        &server.global().parts(),
                        &**server.frame(),
                        &line,
                        level,
                    );
                    let start = line.get(..start).map_or(0, |s| s.chars().count());
                    reply(json!({"ok": true, "start": start, "suggestions": list}));
                });
            }
            "state" => self.run_global(move |server| server.control_state(reply)),
            "query" => {
                let what = text("what").unwrap_or_default();
                self.run_global(move |server| reply(server.control_query(&what)));
            }
            "save" => self.run_global(move |server| {
                server.save_everything(
                    true,
                    true,
                    Some(Box::new(move |saved| {
                        reply(if saved {
                            json!({"ok": true})
                        } else {
                            error("World save failed")
                        });
                    })),
                );
            }),
            "backup" => match text("name").map(|n| backup_name(&n)) {
                Some(Err(why)) => reply(error(why)),
                Some(Ok(name)) => self.run_global(move |server| server.control_backup(name, reply)),
                None => self.run_global(move |server| server.control_backup(None, reply)),
            },
            "export" => match text("path").map(PathBuf::from) {
                Some(path) if path.is_absolute() => {
                    self.run_global(move |server| server.control_export(path, reply));
                }
                _ => reply(error("export needs an absolute path")),
            },
            "move_out" => self.run_global(move |server| server.control_move_out(reply)),
            other => reply(error(format!("unknown op {other:?}"))),
        }
    }
}

/// A backup's name from the control socket: letters, digits, `-` and `_`.
fn backup_name(name: &str) -> Result<Option<String>, String> {
    if hybrid_storage::backup::valid_label(name) {
        Ok(Some(name.to_owned()))
    } else {
        Err(format!(
            "invalid backup name {name:?} (letters, digits, - and _)"
        ))
    }
}

impl Server {
    fn control_run(&mut self, line: String, admin: bool, colors: bool, reply: ControlReply) {
        let blocked = &self.config().server.commands.blocked;
        if !admin && let Some(entry) = crate::commands::blocked_by(&line, blocked) {
            return reply(error(format!(
                "blocked on this server (commands.blocked: {entry:?})"
            )));
        }
        let level = if admin {
            crate::commands::BLOCKED_LEVEL
        } else {
            4
        };
        let answer: crate::commands::RconReply = Box::new(move |text: String| {
            let feedback: Vec<&str> = text.lines().collect();
            reply(json!({"ok": true, "feedback": feedback}));
        });
        let id = self.global().systems.answers.new_id();
        self.run_remote_command(line, RconOutput::control(level, colors, id), answer);
    }

    /// The state with the tick figures of the last 100 ticks and what the worlds hold
    /// (counted in each world's own thread).
    fn control_state(&mut self, reply: ControlReply) {
        let global = self.global();
        let window = global
            .ticking
            .tick_times
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .window(100);
        let round = |v: f64| (v * 100.0).round() / 100.0;
        let (tps, mean, p95) = window.map_or((0.0, 0.0, 0.0), |w| (w.tps, w.mean, w.p95));
        let mut state = json!({
            "ok": true,
            "state": "awake",
            "players": global.roster.players.count(),
            "max_players": self.config().properties.max_players,
            "version": global.edge.version,
            "mc_version": hybrid_data::version::VERSION_ID,
            "tps": round(tps.min(f64::from(global.ticking.tick_rate().tick_rate()))),
            "mspt_ms": round(mean),
            "tick_p95_ms": round(p95),
        });
        self.gather_worlds(
            |w| {
                let level = w.level();
                (level.chunks.loaded(), level.entities.store.len())
            },
            move |counts| {
                let (chunks, entities) = counts
                    .iter()
                    .fold((0usize, 0usize), |(c, e), (wc, we)| (c + wc, e + we));
                state["chunks"] = json!(chunks);
                state["entities"] = json!(entities);
                reply(state);
            },
        );
    }

    fn control_query(&self, what: &str) -> Value {
        let global = self.global();
        let access = &global.roster.access;
        let data = match what {
            "ops" => Value::from(
                access
                    .ops()
                    .into_iter()
                    .map(|o| json!({"name": o.name, "level": o.level}))
                    .collect::<Vec<_>>(),
            ),
            "whitelist" => json!({
                "enabled": access.whitelist_enabled(),
                "names": access.whitelisted_names(),
            }),
            "bans" => Value::from(
                access
                    .bans()
                    .into_iter()
                    .map(|b| b.name)
                    .collect::<Vec<_>>(),
            ),
            "difficulty" => Value::from(crate::level::difficulty_name(
                global.world.level.values().difficulty(),
            )),
            "gamerules" => {
                let rules = global.world.level.values().rules.to_nbt();
                let map: serde_json::Map<String, Value> = rules
                    .iter()
                    .map(|(key, tag)| {
                        let name = key.strip_prefix("minecraft:").unwrap_or(key).to_owned();
                        let value = match tag {
                            hybrid_nbt::Tag::Byte(b) => Value::from(*b != 0),
                            other => other.as_i64().map_or(Value::Null, Value::from),
                        };
                        (name, value)
                    })
                    .collect();
                Value::Object(map)
            }
            other => return error(format!("unknown query {other:?}")),
        };
        json!({"ok": true, "data": data})
    }

    fn control_backup(&mut self, name: Option<String>, reply: ControlReply) {
        self.start_backup_then(
            name,
            Some(Box::new(move |archive| {
                reply(match archive {
                    Ok(path) => json!({"ok": true, "path": path.display().to_string()}),
                    Err(e) => error(e),
                });
            })),
        );
    }

    /// A backup of the world (all dimensions, `level.dat`, player data), moved to `path` as one
    /// zip archive, in the world's format (`storage.world-format`: `anvil` for Vanilla's).
    fn control_export(&mut self, path: PathBuf, reply: ControlReply) {
        let zip = self.config().server.backup.format == hybrid_config::BackupFormat::Zip;
        let level = self.config().server.backup.compression_level;
        self.start_backup_then(
            Some(format!("export-{}", hybrid_platform::process::id())),
            Some(Box::new(move |archive| {
                let moved = archive.and_then(|backup| {
                    if let Some(parent) = path.parent() {
                        hybrid_platform::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    let result = if zip {
                        hybrid_platform::fs::rename(&backup, &path).or_else(|_| {
                            hybrid_platform::fs::copy(&backup, &path).map(|_| ())?;
                            hybrid_platform::fs::remove_file(&backup)
                        })
                    } else {
                        hybrid_storage::backup::export(&backup, &path, level)
                            .and_then(|_| hybrid_platform::fs::remove_file(&backup))
                    };
                    result.map_err(|e| format!("{}: {e}", path.display()))
                });
                reply(match moved {
                    Ok(()) => json!({"ok": true, "path": path.display().to_string()}),
                    Err(e) => error(e),
                });
            })),
        );
    }

    /// Sends every player to the address they joined with (Vanilla's transfer: a proxy or
    /// router in front of the server takes them to where the server runs next), then stops;
    /// the stop saves.
    fn control_move_out(&mut self, reply: ControlReply) {
        use hybrid_protocol::packets::play::clientbound::Transfer;
        let mut transferred = 0;
        for player in self.global().roster.players.snapshot() {
            let Some((host, port)) = player
                .details
                .as_ref()
                .and_then(|d| d.virtual_host())
                .and_then(|h| h.rsplit_once(':'))
                .and_then(|(host, port)| Some((host.to_owned(), port.parse::<u16>().ok()?)))
            else {
                continue;
            };
            player.sink.send(&Transfer {
                host,
                port: i32::from(port),
                properties: Vec::new(),
            });
            transferred += 1;
        }
        log::info!("Moving out: {transferred} players transferred, stopping");
        reply(json!({"ok": true, "transferred": transferred}));
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_lines() {
        assert_eq!(clean_line("say a\u{7}b\n"), "say ab");
        assert_eq!(clean_line(&"x".repeat(2000)).len(), MAX_LINE);
        // A trailing space reaches the parser, which rejects it like Vanilla.
        assert_eq!(clean_line("say hi "), "say hi ");
        assert_eq!(
            crate::commands::command_text("/summon minecraft:pig 1 2 3 \r\n"),
            "summon minecraft:pig 1 2 3 "
        );
        assert_eq!(crate::commands::command_text("//pos1"), "/pos1");
    }

    #[test]
    fn hides_ip_addresses() {
        let hidden = |line: &str| redact_ips(line).into_owned();
        assert_eq!(
            hidden("Alex[/203.0.113.9:51234] logged in"),
            "Alex[/<ip hidden>] logged in"
        );
        assert_eq!(hidden("Banned IP 10.0.0.1"), "Banned IP <ip hidden>");
        assert_eq!(
            hidden("from /[2001:db8::7]:25565 and fe80::1"),
            "from /[<ip hidden>]:25565 and <ip hidden>"
        );
        for kept in [
            "[10:51:02] [Server thread/INFO]: Done (1.234s)!",
            "Minecraft 26.3, Hybrid 0.1.0-beta.25",
            "seed 1.2.3.4.5 and cafe::beef_x",
            "UUID 069a79f4-44e9-4726-a5be-fca90e38aaf5",
        ] {
            assert_eq!(hidden(kept), kept);
        }
    }

    #[test]
    fn backup_names() {
        assert_eq!(backup_name("last-sleep"), Ok(Some("last-sleep".to_owned())));
        assert!(backup_name("../x").is_err() && backup_name("").is_err());
    }
}
