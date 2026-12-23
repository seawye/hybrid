//! Click callbacks in texts (`players.click_callback`, Paper's `ClickEvent.callback`): a
//! custom click action `hybrid:callback/<id>` runs a plugin's function. Ids come from a keyed
//! hash of a counter, so a player cannot guess the id of a text it never got.

use hybrid_platform::time::{Duration, Instant, now as time_now};
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, PoisonError};

use hybrid_abi::players::{ClickCallbackFn, ClickCallbackSpec};
use hybrid_abi::{self as abi, status};

use crate::api::Error;
use crate::context::CallCtx;
use crate::lockcheck::CheckedMutex;
use crate::user::UserData;
use crate::{Plugin, PluginHost};

/// The custom click action id of a callback without its number.
pub const CLICK_CALLBACK_PREFIX: &str = "hybrid:callback/";

/// The most callbacks one plugin has at once.
const MAX_PER_PLUGIN: usize = 100_000;

struct Entry {
    plugin: u32,
    player: Option<u128>,
    run: ClickCallbackFn,
    user: Arc<UserData>,
    /// Runs left; `None`: any number.
    uses: Option<u32>,
    expires: Option<Instant>,
}

#[derive(Default)]
struct State {
    entries: HashMap<u64, Entry>,
    keys: RandomState,
    counter: u64,
    /// The size at which expired entries are swept next.
    sweep_at: usize,
}

/// The click callbacks of all plugins.
#[derive(Default)]
pub(crate) struct ClickCallbacks {
    state: CheckedMutex<State>,
}

impl std::fmt::Debug for ClickCallbacks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClickCallbacks").finish_non_exhaustive()
    }
}

impl ClickCallbacks {
    /// Registers the callback of a spec; its id.
    pub(crate) fn register(
        &self,
        plugin: &Arc<Plugin>,
        spec: &ClickCallbackSpec,
    ) -> crate::api::Result<u64> {
        if (spec.size as usize) < size_of::<ClickCallbackSpec>() {
            return Err(Error::invalid("the click callback spec is too small"));
        }
        let now = time_now();
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let mut ended = Vec::new();
        if state.entries.len() >= state.sweep_at {
            ended = take(&mut state.entries, |e| e.expires.is_some_and(|t| t <= now));
            state.sweep_at = (state.entries.len() * 2).max(1024);
        }
        let held = state
            .entries
            .values()
            .filter(|e| e.plugin == plugin.local)
            .count();
        if held >= MAX_PER_PLUGIN {
            drop(state);
            drop(ended);
            return Err(Error::new(status::ERROR, "too many click callbacks"));
        }
        let id = loop {
            state.counter = state.counter.wrapping_add(1);
            let id = state.keys.hash_one(state.counter);
            if !state.entries.contains_key(&id) {
                break id;
            }
        };
        let player = spec.player.to_u128();
        state.entries.insert(
            id,
            Entry {
                plugin: plugin.local,
                player: (player != 0).then_some(player),
                run: spec.run,
                user: Arc::new(UserData::new(
                    plugin,
                    spec.user,
                    spec.drop,
                    "dropping a click callback",
                )),
                uses: (spec.uses != 0).then_some(spec.uses),
                expires: (spec.ttl_seconds != 0)
                    .then(|| now + Duration::from_secs(u64::from(spec.ttl_seconds))),
            },
        );
        drop(state);
        // The plugins' `drop` runs without the lock.
        drop(ended);
        Ok(id)
    }

    /// Ends the callbacks of a plugin that is restarted or forgotten.
    pub(crate) fn drop_plugin(&self, plugin: u32) {
        let ended = {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            take(&mut state.entries, |e| e.plugin == plugin)
        };
        drop(ended);
    }

    /// Takes one run of the callback `id` for `player`: its plugin, function and data;
    /// `None` for an unknown, ended or someone else's callback.
    fn take_run(&self, id: u64, player: u128) -> Option<(u32, ClickCallbackFn, Arc<UserData>)> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = state.entries.get_mut(&id)?;
        if entry.expires.is_some_and(|t| t <= time_now()) {
            let ended = state.entries.remove(&id);
            drop(state);
            drop(ended);
            return None;
        }
        if entry.player.is_some_and(|p| p != player) {
            return None;
        }
        let run = (entry.plugin, entry.run, Arc::clone(&entry.user));
        let used_up = entry.uses.as_mut().is_some_and(|uses| {
            *uses = uses.saturating_sub(1);
            *uses == 0
        });
        if used_up {
            let ended = state.entries.remove(&id);
            drop(state);
            // The data is freed once the run lets go of it.
            drop(ended);
        }
        Some(run)
    }
}

/// Removes the entries `ended` selects (dropped by the caller, without the lock).
fn take(entries: &mut HashMap<u64, Entry>, ended: impl Fn(&Entry) -> bool) -> Vec<Entry> {
    let ids: Vec<u64> = entries
        .iter()
        .filter(|(_, e)| ended(e))
        .map(|(id, _)| *id)
        .collect();
    ids.iter().filter_map(|id| entries.remove(id)).collect()
}

impl PluginHost {
    /// A player clicked a text with a custom action: runs the click callback it names (on the
    /// player's owner, `world` its read-only view) and answers true; false for an action that
    /// names none (it goes to `PLAYER_CUSTOM_CLICK`). `payload` is the click's payload as SNBT.
    pub fn click_callback(
        &self,
        world: Option<&mut dyn crate::api::World>,
        player: u128,
        action: &str,
        payload: &str,
    ) -> bool {
        let Some(number) = action.strip_prefix(CLICK_CALLBACK_PREFIX) else {
            return false;
        };
        let Some((plugin, run, user)) = number
            .parse::<u64>()
            .ok()
            .and_then(|id| self.inner.clicks.take_run(id, player))
        else {
            return true;
        };
        if let Some(plugin) = self.inner.plugin(plugin) {
            let mut ctx = CallCtx::new(world, &plugin);
            plugin.call_in(&mut ctx, "a click callback", |ctx| {
                // SAFETY: the plugin's function with the data of its spec, alive while `user`
                // is held; the string is valid for the call.
                unsafe {
                    run(
                        user.ptr(),
                        ctx.as_raw(),
                        abi::Uuid::from_u128(player),
                        abi::Str::new(payload),
                    )
                }
            });
        }
        true
    }
}
