//! No player names in the server list while a plugin that answers it is away.
//!
//! A `SERVER_LIST_PING` handler may leave players out who are hidden. While its plugin is
//! disabled or swapped, and once the server stops, nobody does that, so the host takes the
//! names out of the answer itself. They come back when the plugin runs again or an operator
//! turned it off for good. The player count stays the server's.

use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use hybrid_abi::events::event;

use super::bus::{Slot, Subscriber};
use crate::lockcheck::CheckedMutex;
use crate::{Inner, Plugin, PluginHost};

/// Why the answer has no names.
#[derive(Debug, Default)]
pub(crate) struct PingNames {
    /// Counts the changes: an answer during which a plugin went or came has no names either.
    /// 0 until a plugin with a handler went for the first time.
    changes: AtomicU64,
    /// The server stops.
    stopping: AtomicBool,
    /// The keys of the plugins that are away.
    away: CheckedMutex<Vec<String>>,
}

impl PingNames {
    /// The changes so far, and whether names are withheld now.
    fn state(&self) -> (u64, bool) {
        let changes = self.changes.load(Ordering::SeqCst);
        let withheld = changes != 0
            && (self.stopping.load(Ordering::SeqCst)
                || !self
                    .away
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .is_empty());
        (changes, withheld)
    }
}

impl Inner {
    /// The armed handlers of the server list for which `is` holds.
    fn any_ping_handler(&self, is: impl Fn(&Subscriber) -> bool) -> bool {
        Slot::of(event::SERVER_LIST_PING)
            .and_then(|slot| {
                self.events.with_list(slot, |list| {
                    list.iter()
                        .any(|s| s.armed.load(Ordering::Relaxed) && is(s))
                })
            })
            .unwrap_or(false)
    }

    /// `plugin` is about to stop answering: without names from now on if it handles the server
    /// list. Called before it is disabled or loses its handlers.
    pub(crate) fn withhold_names(&self, plugin: &Plugin) {
        if !self.any_ping_handler(|s| s.plugin == plugin.local) {
            return;
        }
        let names = &self.events.ping_names;
        let mut away = names.away.lock().unwrap_or_else(PoisonError::into_inner);
        let key = plugin.key();
        if !away.contains(&key) {
            away.push(key);
            names.changes.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// The plugin of `key` runs again, or an operator turned it off.
    pub(crate) fn release_names(&self, key: &str) {
        let names = &self.events.ping_names;
        if names.changes.load(Ordering::SeqCst) == 0 {
            return;
        }
        let mut away = names.away.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = away.iter().position(|k| k == key) {
            away.swap_remove(at);
            names.changes.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// Runs `answer`, which asks the plugins; whether its result must have no player names.
    pub(crate) fn names_withheld<R>(&self, answer: impl FnOnce() -> R) -> (R, bool) {
        let names = &self.events.ping_names;
        let before = names.state();
        let result = answer();
        // Also a handler whose plugin does not run: it crashed.
        let silent = self.any_ping_handler(|s| {
            self.plugin(s.plugin)
                .is_none_or(|plugin| !plugin.takes_calls())
        });
        let after = names.state();
        (result, silent || before.1 || after.1 || before.0 != after.0)
    }
}

impl PluginHost {
    /// Whether [`Self::server_list_ping`] has a say in the answer to a status request.
    #[inline]
    pub fn wants_server_list_ping(&self) -> bool {
        // The handlers first: they go after the change is counted.
        self.wants(event::SERVER_LIST_PING)
            || self.inner.events.ping_names.changes.load(Ordering::SeqCst) != 0
    }

    /// The server begins to stop: from now on the server list has no player names if a plugin
    /// handles it. [`Self::disable_all`] does the same.
    pub fn stopping(&self) {
        let names = &self.inner.events.ping_names;
        if self.wants_server_list_ping() && !names.stopping.swap(true, Ordering::SeqCst) {
            names.changes.fetch_add(1, Ordering::SeqCst);
        }
    }
}
