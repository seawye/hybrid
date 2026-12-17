//! The tab-list numbers plugin: live server numbers (RAM, CPU, tick time) in the footer of
//! every player's tab list, updated on a timer and sent to each player who joins.
//!
//! It only reads the server (its control group or process, `stats`) and sends what only
//! clients see (the tab-list header and footer), so it changes nothing a session replay
//! compares. Between updates it does nothing: no work per tick.

mod usage;

use std::fmt::Write as _;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hybrid_plugin::prelude::*;
use hybrid_plugin::scheduler::{self, TaskId};
use hybrid_plugin::{Concurrent, ConcurrentPlugin, Config};

use crate::usage::{Sample, Source};

/// Ticks per second at the normal tick rate: the timer counts ticks.
const TICKS_PER_SECOND: u64 = 20;
/// Seconds between updates without `interval`: short enough that the numbers follow load changes.
const DEFAULT_INTERVAL_SECONDS: u64 = 10;
/// Seconds from the start to the first update: the CPU needs a span to measure.
const FIRST_UPDATE_SECONDS: u64 = 5;

/// What the footer shows, from `config.toml`.
#[derive(Clone, Debug)]
struct Settings {
    interval_seconds: u64,
    ram: bool,
    cpu: bool,
    mspt: bool,
    header: Text,
}

impl Settings {
    fn read(config: Config) -> Settings {
        let interval_seconds = match config.int("interval") {
            Ok(v) if (5..=3600).contains(&v) => v.unsigned_abs(),
            Ok(v) => {
                hybrid_plugin::warn!(
                    "interval = {v} is not within 5 to 3600, using {DEFAULT_INTERVAL_SECONDS}"
                );
                DEFAULT_INTERVAL_SECONDS
            }
            Err(_) => DEFAULT_INTERVAL_SECONDS,
        };
        let header = config.string_or("header", "");
        Settings {
            interval_seconds,
            ram: config.bool_or("ram", true),
            cpu: config.bool_or("cpu", true),
            mspt: config.bool_or("mspt", false),
            header: if header.is_empty() {
                Text::plain("")
            } else {
                Text::mini(&header)
            },
        }
    }
}

/// What the timer and the join handler share.
#[derive(Debug)]
struct Shared {
    settings: Settings,
    source: Source,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// The CPU time of the last update (or of the start).
    last: Option<Sample>,
    /// The footer of the last update; `None` before the first.
    footer: Option<Text>,
    task: Option<TaskId>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads the numbers, keeps the footer for players who join and sends it to everyone.
    fn update(&self) -> Result<()> {
        let footer = {
            let mut state = self.state();
            let sample = self.source.sample();
            let cpu = match (state.last, sample) {
                (Some(old), Some(new)) => usage::cpu_between(old, new),
                _ => None,
            };
            if sample.is_some() {
                state.last = sample;
            }
            let footer = self.footer(cpu);
            state.footer.clone_from(&footer);
            footer
        };
        if let Some(footer) = footer {
            for player in Player::online()? {
                // A player who just left is no error.
                let _ = player.tab_list(&self.settings.header, &footer);
            }
        }
        Ok(())
    }

    /// The footer: the configured numbers that can be read here, `None` without any.
    fn footer(&self, cpu: Option<f64>) -> Option<Text> {
        let mut parts = Vec::new();
        if self.settings.ram
            && let Some((used, limit)) = self.source.memory()
        {
            let mut ram = format!("{}", used >> 20);
            if let Some(limit) = limit {
                let _ = write!(ram, " / {}", limit >> 20);
            }
            parts.push(("RAM", ram + " MiB"));
        }
        if self.settings.cpu
            && let Some(cpu) = cpu
        {
            parts.push(("CPU", format!("{cpu:.1} / {} cores", self.source.cores())));
        }
        // Without RAM and CPU (not Linux) the tick time stands in, so the footer is not empty.
        if (self.settings.mspt || parts.is_empty())
            && let Ok(stats) = hybrid_plugin::server::stats()
        {
            parts.push(("MSPT", format!("{:.1}", stats.mspt)));
        }
        (!parts.is_empty()).then(|| Text::mini(&markup(&parts)))
    }
}

/// `<gold>RAM </gold><white>812 MiB</white><dark_gray> · </dark_gray>...`
fn markup(parts: &[(&str, String)]) -> String {
    let mut out = String::new();
    for (i, (label, value)) in parts.iter().enumerate() {
        if i > 0 {
            out.push_str("<dark_gray> · </dark_gray>");
        }
        let _ = write!(out, "<gold>{label} </gold><white>{value}</white>");
    }
    out
}

struct TabListPlugin {
    shared: Arc<Shared>,
}

impl ConcurrentPlugin for TabListPlugin {
    fn load(load: &mut Load<Self, Concurrent>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let shared = Arc::new(Shared {
            settings: Settings::read(config),
            source: Source::find(),
            state: Mutex::new(State::default()),
        });
        load.on::<event::PlayerJoin>().handle(|this, _ctx, e| {
            let footer = this.shared.state().footer.clone();
            if let Some(footer) = footer {
                let _ = Player::new(e.player()).tab_list(&this.shared.settings.header, &footer);
            }
            Ok(())
        })?;
        Ok(TabListPlugin { shared })
    }

    fn enable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        let shared = Arc::clone(&self.shared);
        let task = scheduler::every(
            Owner::Global,
            FIRST_UPDATE_SECONDS * TICKS_PER_SECOND,
            self.shared.settings.interval_seconds * TICKS_PER_SECOND,
            move |_ctx| shared.update(),
        )?;
        let mut state = self.shared.state();
        state.last = self.shared.source.sample();
        state.task = Some(task);
        Ok(())
    }

    fn disable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        let mut state = self.shared.state();
        if let Some(task) = state.task.take() {
            let _ = task.cancel();
        }
        state.last = None;
        state.footer = None;
        Ok(())
    }
}

hybrid_plugin::export_plugin!(concurrent TabListPlugin);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_labelled_and_separated() {
        let parts = [
            ("RAM", "812 MiB".to_owned()),
            ("CPU", "0.4 / 2 cores".to_owned()),
        ];
        assert_eq!(
            markup(&parts),
            "<gold>RAM </gold><white>812 MiB</white><dark_gray> · </dark_gray>\
             <gold>CPU </gold><white>0.4 / 2 cores</white>"
        );
    }
}
