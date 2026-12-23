//! The Java skins of all sessions, loaded once each in the background.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hybrid_platform::time::{Duration, Instant};
use rustc_hash::FxHashMap;
use tokio::sync::mpsc::Sender;

use crate::session::Event;
use crate::skin::{Skin, Texture};

/// Skins loaded at the same time.
const LOADS: usize = 4;
/// Time a load holds one of the [`LOADS`] slots at least.
const LOAD_SLOT: Duration = Duration::from_millis(200);
/// Skins kept; failed loads are retried after [`RETRY`].
const MAX_KEPT: usize = 4096;
const RETRY: Duration = Duration::from_secs(600);
/// Loads waiting or running at most (the default skins always load).
const MAX_QUEUED: usize = 256;

#[derive(Debug)]
enum State {
    /// Being loaded; these sessions hear of the result.
    Loading(Vec<Sender<Event>>),
    /// The load failed at this time.
    Failed(Instant),
    Loaded(Arc<Skin>),
}

/// What the cache knows of a skin.
#[derive(Debug)]
pub(crate) enum Lookup {
    Loaded(Arc<Skin>),
    /// The session gets an [`Event::Skin`] with the result.
    Loading,
    /// Failed a short while ago, or too many loads wait.
    Failed,
}

#[derive(Debug)]
pub(crate) struct SkinCache {
    skins: Mutex<FxHashMap<Texture, State>>,
    slots: tokio::sync::Semaphore,
    /// Loads waiting or running.
    queued: AtomicUsize,
}

impl Default for SkinCache {
    fn default() -> Self {
        Self {
            skins: Mutex::default(),
            slots: tokio::sync::Semaphore::new(LOADS),
            queued: AtomicUsize::new(0),
        }
    }
}

impl SkinCache {
    /// The skin if it is loaded.
    pub(crate) fn loaded(&self, texture: &Texture) -> Option<Arc<Skin>> {
        match self.skins.lock().ok()?.get(texture)? {
            State::Loaded(skin) => Some(Arc::clone(skin)),
            _ => None,
        }
    }

    /// The skin, or its load in the background with an event to `session` at the end.
    pub(crate) fn get(self: &Arc<Self>, texture: &Texture, session: &Sender<Event>) -> Lookup {
        if let Some(known) = self.request(texture, session, hybrid_platform::time::now()) {
            return known;
        }
        let cache = Arc::clone(self);
        let texture = texture.clone();
        tokio::spawn(async move {
            // A few loads at a time, each holding its slot for a while: a player who places
            // heads with ever new textures cannot make the server hammer the texture host.
            let permit = cache.slots.acquire().await;
            let started = hybrid_platform::time::now();
            let wanted = texture.clone();
            let skin = tokio::task::spawn_blocking(move || crate::skin::fetch_java(&wanted))
                .await
                .ok()
                .flatten();
            cache.finish(&texture, skin.map(Arc::new).as_ref());
            tokio::time::sleep(LOAD_SLOT.saturating_sub(started.elapsed())).await;
            drop(permit);
            cache.queued.fetch_sub(1, Ordering::AcqRel);
        });
        Lookup::Loading
    }

    /// What is known of a skin; `None`: the caller has to load it (counted in `queued`).
    pub(crate) fn request(
        &self,
        texture: &Texture,
        session: &Sender<Event>,
        now: Instant,
    ) -> Option<Lookup> {
        let Ok(mut skins) = self.skins.lock() else {
            return Some(Lookup::Failed);
        };
        match skins.get_mut(texture) {
            Some(State::Loaded(skin)) => return Some(Lookup::Loaded(Arc::clone(skin))),
            Some(State::Loading(waiting)) => {
                if !waiting.iter().any(|w| w.same_channel(session)) {
                    waiting.push(session.clone());
                }
                return Some(Lookup::Loading);
            }
            Some(State::Failed(at)) if now.saturating_duration_since(*at) < RETRY => {
                return Some(Lookup::Failed);
            }
            _ => {}
        }
        if self.queued.load(Ordering::Acquire) >= MAX_QUEUED && !texture.is_default() {
            return Some(Lookup::Failed);
        }
        if skins.len() >= MAX_KEPT {
            skins.retain(|_, s| !matches!(s, State::Failed(_)));
            if skins.len() >= MAX_KEPT {
                skins.retain(|_, s| matches!(s, State::Loading(_)));
            }
        }
        skins.insert(texture.clone(), State::Loading(vec![session.clone()]));
        self.queued.fetch_add(1, Ordering::AcqRel);
        None
    }

    /// Stores the result of a load and tells the sessions that wait for it.
    pub(crate) fn finish(&self, texture: &Texture, skin: Option<&Arc<Skin>>) {
        let state = skin.map_or_else(
            || State::Failed(hybrid_platform::time::now()),
            |s| State::Loaded(Arc::clone(s)),
        );
        let before = self
            .skins
            .lock()
            .ok()
            .and_then(|mut skins| skins.insert(texture.clone(), state));
        if let Some(State::Loading(waiting)) = before {
            for session in waiting {
                let _ = session.try_send(Event::Skin(texture.clone(), skin.cloned()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_waiting_session_hears_of_a_load_once() {
        let cache = SkinCache::default();
        let now = hybrid_platform::time::now();
        let texture = Texture::default_of(0);
        let (a, mut a_rx) = tokio::sync::mpsc::channel(4);
        let (b, mut b_rx) = tokio::sync::mpsc::channel(4);
        assert!(cache.request(&texture, &a, now).is_none(), "a loads it");
        for session in [&a, &b, &b] {
            let known = cache.request(&texture, session, now);
            assert!(matches!(known, Some(Lookup::Loading)));
        }
        cache.finish(&texture, Some(&Arc::new(Skin::plain())));
        for rx in [&mut a_rx, &mut b_rx] {
            assert!(matches!(rx.try_recv(), Ok(Event::Skin(t, Some(_))) if t == texture));
            assert!(rx.try_recv().is_err());
        }
        assert!(cache.loaded(&texture).is_some());

        // Without the texture server the sessions hear that too, and nobody asks again soon.
        let other = Texture::default_of(1);
        assert!(cache.request(&other, &a, now).is_none());
        cache.finish(&other, None);
        assert!(matches!(a_rx.try_recv(), Ok(Event::Skin(t, None)) if t == other));
        let now = hybrid_platform::time::now();
        let known = cache.request(&other, &a, now);
        assert!(matches!(known, Some(Lookup::Failed)));
        assert!(cache.request(&other, &a, now + RETRY).is_none());
    }
}
