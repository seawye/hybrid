//! `[worlds]`: a server of its own for every player who asks for one, started on demand from a
//! template folder (`/world`), with invited friends.

use std::path::PathBuf;
use std::time::Duration;

use toml::{Table, Value};

use super::{Action, OnDemand, boolean, int, no_unknown, string};

/// Personal worlds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worlds {
    /// Offer `/world`. Default false.
    pub enabled: bool,
    /// Folder with one folder per world. Default `worlds`.
    pub folder: PathBuf,
    /// Folder copied into a new world's folder (empty = none). Default empty.
    pub template: Option<PathBuf>,
    /// Host the world servers listen on. Default `127.0.0.1`.
    pub host: String,
    /// Ports handed to running worlds (inclusive). Default 26000-26099.
    pub ports: (u16, u16),
    /// Worlds running at once (also bounded by the ports). Default 10.
    pub max_running: usize,
    /// Worlds in total. Default 1000.
    pub max_worlds: usize,
    /// Worlds nobody joined for this long are deleted (zero = never). Default never.
    pub delete_after: Duration,
    /// Friends a world owner may invite. Default 20.
    pub max_invites: usize,
    /// Worlds a player may create and delete within an hour together (zero = no limit).
    /// Default 10.
    pub max_changes_per_hour: usize,
    /// Server `/lobby` sends to (empty = the first of `try`). Default empty.
    pub lobby: String,
    /// Chat lines for players who arrive on the lobby (empty = none).
    pub lobby_message: String,
    /// How a world is started and stopped (`start` must be a command).
    pub on_demand: std::sync::Arc<OnDemand>,
}

impl Default for Worlds {
    fn default() -> Self {
        Self {
            enabled: false,
            folder: PathBuf::from("worlds"),
            template: None,
            host: "127.0.0.1".to_owned(),
            ports: (26000, 26099),
            max_running: 10,
            max_worlds: 1000,
            delete_after: Duration::ZERO,
            max_invites: 20,
            max_changes_per_hour: 10,
            lobby: String::new(),
            lobby_message: String::new(),
            on_demand: std::sync::Arc::new(OnDemand {
                start: Action::Input(String::new()),
                stop: None,
                stop_after_idle: Duration::ZERO,
                start_timeout: Duration::from_secs(60),
                stop_timeout: Duration::from_secs(60),
                starting_message: String::new(),
                offline_motd: String::new(),
            }),
        }
    }
}

impl Worlds {
    /// Parses `[worlds]`; an absent or disabled table needs nothing else.
    pub(super) fn parse(mut t: Table) -> Result<Self, String> {
        let d = Self::default();
        let enabled = boolean(&mut t, "enabled", false)?;
        let ports = string(&mut t, "ports", "26000-26099")?;
        let ports = ports
            .split_once('-')
            .and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)))
            .filter(|(a, b): &(u16, u16)| *a > 0 && a <= b)
            .ok_or_else(|| {
                format!("worlds.ports must be a range such as \"26000-26099\", got {ports:?}")
            })?;
        let template = string(&mut t, "template", "")?;
        let days = int(&mut t, "delete-after-days", 0, 0, 36_500)?;
        let on_demand = match t.remove("on-demand") {
            Some(Value::Table(od)) => Some(OnDemand::parse(od, "worlds.on-demand")?),
            Some(_) => return Err("[worlds.on-demand] must be a table".to_owned()),
            None => None,
        };
        let worlds = Self {
            enabled,
            folder: PathBuf::from(string(&mut t, "folder", "worlds")?),
            template: (!template.is_empty()).then(|| PathBuf::from(template)),
            host: string(&mut t, "host", &d.host)?,
            ports,
            max_running: super::usize_of(int(&mut t, "max-running", 10, 1, 10_000)?),
            max_worlds: super::usize_of(int(&mut t, "max-worlds", 1000, 1, 1_000_000)?),
            delete_after: Duration::from_secs(
                u64::try_from(days).unwrap_or(0).saturating_mul(86_400),
            ),
            max_invites: super::usize_of(int(&mut t, "max-invites", 20, 0, 1000)?),
            max_changes_per_hour: super::usize_of(int(
                &mut t,
                "max-changes-per-hour",
                10,
                0,
                1000,
            )?),
            lobby: string(&mut t, "lobby", "")?,
            lobby_message: string(&mut t, "lobby-message", "")?,
            on_demand: on_demand.map_or(d.on_demand, std::sync::Arc::new),
        };
        no_unknown(&t, "worlds")?;
        if worlds.enabled && !matches!(worlds.on_demand.start, Action::Command { .. }) {
            return Err(
                "worlds.on-demand.start must be a command such as { command = \"./hybrid\" }"
                    .to_owned(),
            );
        }
        Ok(worlds)
    }

    /// Worlds that may run at once: `max-running`, bounded by the ports.
    pub fn slots(&self) -> usize {
        let (first, last) = self.ports;
        usize::from(last.saturating_sub(first))
            .saturating_add(1)
            .min(self.max_running)
    }
}

#[cfg(test)]
mod tests {
    fn parse(text: &str) -> Result<super::Worlds, String> {
        super::Worlds::parse(text.parse().unwrap())
    }

    #[test]
    fn parses_and_refuses() {
        let w = parse("").unwrap();
        assert!(!w.enabled);
        let w = parse(
            "enabled = true\nports = \"30000-30004\"\nmax-running = 9\ndelete-after-days = 2\n\
             max-changes-per-hour = 5\n[on-demand]\nstart = { command = \"./run\" }\nstop = { input = \"stop\" }\n",
        )
        .unwrap();
        assert_eq!(w.slots(), 5);
        assert_eq!(w.delete_after.as_secs(), 172_800);
        assert_eq!(w.max_changes_per_hour, 5);
        assert_eq!(w.on_demand.stop_after_idle.as_secs(), 300);
        for bad in [
            "enabled = true",
            "enabled = true\n[on-demand]\nstart = { docker = \"x\" }",
            "ports = \"5-1\"",
            "ports = \"x\"",
            "tyop = 1",
        ] {
            assert!(parse(bad).is_err(), "{bad:?} must be refused");
        }
    }
}
