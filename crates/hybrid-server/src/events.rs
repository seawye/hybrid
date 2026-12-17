//! Status events for the program around an embedded server (a browser page, a panel): what a
//! user interface shows without reading the log. The embedder registers one callback
//! ([`ServerBuilder::events`](crate::ServerBuilder::events)); without one nothing is built or
//! sent, so native servers pay nothing.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use hybrid_net::tunnel::TunnelState;

/// What the server tells its embedder.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ServerEvent {
    /// A step of the start finished: `step` names it, `percent` of the start's steps are done
    /// (approximate; `Ready` follows the last one).
    Starting {
        /// The step that finished.
        step: &'static str,
        /// Steps done, in percent of all (at most 99).
        percent: u8,
    },
    /// The start is done (Vanilla's `Done (…)! For help, type "help"`).
    Ready,
    /// The tunnel to the relay changed its state.
    Tunnel {
        /// Where it stands.
        state: TunnelStatus,
        /// The address players join (online only, else empty).
        address: String,
        /// Why it is not online (the last error or the relay's message; may be empty).
        message: String,
    },
    /// The relay wants a captcha solved once before the tunnel opens: the user opens `url`.
    Captcha {
        /// The relay's captcha page for this server (empty when the relay named none).
        url: String,
    },
    /// The players online changed (checked once a second).
    Players {
        /// Players online.
        online: usize,
        /// `max-players`.
        max: usize,
        /// Their names.
        names: Vec<String>,
    },
    /// A save of every world finished: with `flushed` (`save-all flush`, a pause, the stop)
    /// everything is on disk.
    Saved {
        /// Counts the finished saves of this run, from 1.
        generation: u64,
        /// Whether the files were flushed.
        flushed: bool,
    },
    /// The server is stopping: it saves and ends.
    Stopping,
    /// Storage cannot write (a full disk or quota): `unwritten` records are kept in memory
    /// and retried; a stop before they are written loses them.
    StorageFull {
        /// Records and files kept so far.
        unwritten: usize,
        /// The error of the write, e.g. "No space left on device".
        message: String,
    },
    /// Every kept record is written again.
    StorageRecovered,
    /// How the server runs, every 20 ticks (a second at the normal tick rate) while it ticks:
    /// figures it measures anyway, read without adding work to the tick.
    Stats(ServerStats),
}

/// The figures of [`ServerEvent::Stats`].
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct ServerStats {
    /// Ticks per second over the last 20 ticks (at most the tick rate).
    pub tps: f64,
    /// Mean milliseconds per tick over the last 20 ticks.
    pub mspt: f64,
    /// The longest of the last 20 ticks in milliseconds.
    pub mspt_max: f64,
    /// The milliseconds of each of the last 20 ticks, oldest first (for a curve).
    pub ticks: Vec<f32>,
    /// Chunks loaded in all worlds.
    pub chunks: usize,
    /// Entities in all worlds.
    pub entities: usize,
    /// Players online.
    pub players: usize,
    /// `max-players`.
    pub max_players: usize,
}

/// Where the tunnel stands ([`ServerEvent::Tunnel`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TunnelStatus {
    /// The first attempt to reach the relay.
    Connecting,
    /// Players can join.
    Online,
    /// The connection failed or ended; the next attempt follows by itself.
    Reconnecting,
    /// Waiting for the captcha ([`ServerEvent::Captcha`]).
    Captcha,
    /// Off, or refused in a way only the operator can change.
    Offline,
}

impl TunnelStatus {
    /// The status as a lowercase word (`connecting`, `online`, …).
    pub fn name(self) -> &'static str {
        match self {
            TunnelStatus::Connecting => "connecting",
            TunnelStatus::Online => "online",
            TunnelStatus::Reconnecting => "reconnecting",
            TunnelStatus::Captcha => "captcha",
            TunnelStatus::Offline => "offline",
        }
    }
}

/// The embedder's callback for [`ServerEvent`]s. It runs on the thread where the event happens
/// (the server thread, a world thread, the network runtime) and must return quickly.
pub type EventSink = Arc<dyn Fn(&ServerEvent) + Send + Sync>;

/// The server's way to send [`ServerEvent`]s: empty without an [`EventSink`].
#[derive(Clone, Default)]
pub(crate) struct Events(Option<Arc<Sink>>);

struct Sink {
    sink: EventSink,
    /// Saves finished so far ([`ServerEvent::Saved`]).
    saves: AtomicU64,
}

impl std::fmt::Debug for Events {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "Events(on)"
        } else {
            "Events(off)"
        })
    }
}

impl Events {
    pub(crate) fn new(sink: EventSink) -> Events {
        Events(Some(Arc::new(Sink {
            sink,
            saves: AtomicU64::new(0),
        })))
    }

    /// Whether an embedder listens.
    pub(crate) fn on(&self) -> bool {
        self.0.is_some()
    }

    /// Sends the event `make` builds, if an embedder listens.
    pub(crate) fn emit(&self, make: impl FnOnce() -> ServerEvent) {
        if let Some(sink) = &self.0 {
            (sink.sink)(&make());
        }
    }

    /// A save of every world finished.
    pub(crate) fn saved(&self, flushed: bool) {
        if let Some(sink) = &self.0 {
            let generation = sink.saves.fetch_add(1, Ordering::Relaxed) + 1;
            (sink.sink)(&ServerEvent::Saved {
                generation,
                flushed,
            });
        }
    }

    /// The write state of the server's storage, whose changes become events if an embedder
    /// listens.
    pub(crate) fn storage_health(&self) -> hybrid_storage::StorageHealth {
        let health = hybrid_storage::StorageHealth::default();
        if self.on() {
            let events = self.clone();
            health.set_hook(Box::new(move |event| {
                events.emit(|| match event {
                    hybrid_storage::StorageEvent::Full { unwritten, message } => {
                        ServerEvent::StorageFull {
                            unwritten: *unwritten,
                            message: message.clone(),
                        }
                    }
                    hybrid_storage::StorageEvent::Recovered => ServerEvent::StorageRecovered,
                });
            }));
        }
        health
    }

    /// The tunnel's observer that turns its states into events; `None` without an embedder.
    pub(crate) fn tunnel_observer(&self) -> Option<hybrid_net::tunnel::StateObserver> {
        let events = self.clone();
        self.on().then(|| -> hybrid_net::tunnel::StateObserver {
            Arc::new(move |state: &TunnelState| events.tunnel(state))
        })
    }

    /// The events of one tunnel state.
    pub(crate) fn tunnel(&self, state: &TunnelState) {
        let (status, address, message) = match state {
            TunnelState::Connecting { attempt: 0 } => (TunnelStatus::Connecting, "", ""),
            TunnelState::Connecting { .. } => (TunnelStatus::Reconnecting, "", ""),
            TunnelState::Online { address, .. } => (TunnelStatus::Online, address.as_str(), ""),
            TunnelState::Retrying { error, .. } => (TunnelStatus::Reconnecting, "", error.as_str()),
            TunnelState::Captcha { link, message } => {
                self.emit(|| ServerEvent::Captcha { url: link.clone() });
                (TunnelStatus::Captcha, "", message.as_str())
            }
            TunnelState::Refused { message, .. } => (TunnelStatus::Offline, "", message.as_str()),
        };
        self.emit(|| ServerEvent::Tunnel {
            state: status,
            address: address.to_owned(),
            message: message.to_owned(),
        });
    }
}

/// What [`ServerEvent::Players`] last told, to send only changes. Owned by the server thread.
#[derive(Debug, Default)]
pub(crate) struct PlayersSeen {
    names: Vec<String>,
    max: usize,
    told: bool,
}

impl PlayersSeen {
    /// Players online as last told.
    pub(crate) fn online(&self) -> usize {
        self.names.len()
    }

    /// Sends [`ServerEvent::Players`] when the names or the maximum changed since the last.
    pub(crate) fn update(&mut self, events: &Events, names: Vec<String>, max: usize) {
        if self.told && self.names == names && self.max == max {
            return;
        }
        self.told = true;
        self.max = max;
        self.names = names;
        events.emit(|| ServerEvent::Players {
            online: self.names.len(),
            max,
            names: self.names.clone(),
        });
    }
}
