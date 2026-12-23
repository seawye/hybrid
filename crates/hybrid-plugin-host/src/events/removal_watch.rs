//! Entities whose removal plugins watch (`entities.watch_removal`): their `REMOVE_FROM_WORLD`
//! event is fired while every handler of `ENTITY_WORLD_CHANGE` rests, so a layer keeps the
//! last state of an entity it handed out without hearing every removal of the world. A watch
//! ends with that event, when its plugin stops it or when its plugin is unloaded.

use std::collections::HashMap;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::lockcheck::CheckedMutex;

/// Shards of the watched entities: world threads remove entities at once.
const SHARDS: usize = 16;

/// The most entities watched at once.
const MAX_WATCHED: usize = 1 << 20;

/// The watched entities of all plugins.
pub(crate) struct RemovalWatch {
    /// How many entities are watched: the check of a removal is one load while none is.
    count: AtomicUsize,
    /// Entity → the plugins that watch it.
    shards: [CheckedMutex<HashMap<u128, Vec<u32>>>; SHARDS],
}

impl Default for RemovalWatch {
    fn default() -> Self {
        Self {
            count: AtomicUsize::new(0),
            shards: std::array::from_fn(|_| {
                CheckedMutex::new("host.removal_watch", HashMap::new())
            }),
        }
    }
}

impl std::fmt::Debug for RemovalWatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemovalWatch")
            .field("count", &self.count.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl RemovalWatch {
    fn shard(&self, entity: u128) -> &CheckedMutex<HashMap<u128, Vec<u32>>> {
        // the low bits of a random UUID are spread evenly
        #[allow(clippy::as_conversions, reason = "the remainder is below SHARDS")]
        let i = (entity % SHARDS as u128) as usize;
        &self.shards[i]
    }

    /// Starts (`on`) or stops the plugin's watch of `entity`; false when too many entities are
    /// watched already.
    pub(crate) fn set(&self, plugin: u32, entity: u128, on: bool) -> bool {
        let mut map = self
            .shard(entity)
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if on {
            let plugins = map.entry(entity).or_default();
            if !plugins.contains(&plugin) {
                if plugins.is_empty() && self.count.load(Ordering::Relaxed) >= MAX_WATCHED {
                    map.remove(&entity);
                    return false;
                }
                if plugins.is_empty() {
                    self.count.fetch_add(1, Ordering::Release);
                }
                plugins.push(plugin);
            }
        } else if let Some(plugins) = map.get_mut(&entity) {
            plugins.retain(|p| *p != plugin);
            if plugins.is_empty() {
                map.remove(&entity);
                self.count.fetch_sub(1, Ordering::Release);
            }
        }
        true
    }

    /// Whether a plugin watches the removal of `entity`.
    #[inline]
    pub(crate) fn watched(&self, entity: u128) -> bool {
        self.count.load(Ordering::Acquire) != 0
            && self
                .shard(entity)
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains_key(&entity)
    }

    /// Ends the watches of `entity`: its removal event was fired.
    pub(crate) fn fired(&self, entity: u128) {
        if self.count.load(Ordering::Acquire) == 0 {
            return;
        }
        let mut map = self
            .shard(entity)
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if map.remove(&entity).is_some() {
            self.count.fetch_sub(1, Ordering::Release);
        }
    }

    /// Ends every watch of an unloaded plugin.
    pub(crate) fn drop_plugin(&self, plugin: u32) {
        for shard in &self.shards {
            let mut map = shard.lock().unwrap_or_else(PoisonError::into_inner);
            let before = map.len();
            map.retain(|_, plugins| {
                plugins.retain(|p| *p != plugin);
                !plugins.is_empty()
            });
            self.count.fetch_sub(before - map.len(), Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RemovalWatch;

    #[test]
    fn a_watch_ends_with_its_removal_event_its_stop_or_its_plugin() {
        let w = RemovalWatch::default();
        assert!(!w.watched(7));
        assert!(w.set(1, 7, true) && w.set(2, 7, true) && w.set(1, 9, true) && w.set(1, 11, true));
        assert!(w.watched(7) && w.watched(9));
        w.fired(7);
        assert!(!w.watched(7));
        assert!(w.set(1, 9, false));
        assert!(!w.watched(9));
        w.drop_plugin(1);
        assert!(!w.watched(11));
        assert_eq!(w.count.load(std::sync::atomic::Ordering::Relaxed), 0);
    }
}
