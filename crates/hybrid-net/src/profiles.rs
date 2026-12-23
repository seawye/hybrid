//! Profile lookups for plugins (Paper's `PlayerProfile.complete`): a name to its UUID through
//! the account service, a UUID to its name and properties (the skin) through the session
//! server. Answers are cached, requests are rate-limited, and nothing is sent before the first
//! lookup that needs it.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use hybrid_platform::http;
use hybrid_platform::time::Instant;
use hybrid_protocol::types::{GameProfile, Uuid};

/// Where authlib's session service fetches a profile with its properties.
pub const SESSION_PROFILE_URL: &str = "https://sessionserver.mojang.com/session/minecraft/profile/";

/// How long a found profile stays cached (authlib caches session profiles six hours).
const FOUND_FOR: Duration = Duration::from_hours(6);
/// How long "no such account" stays cached.
const MISSING_FOR: Duration = Duration::from_mins(10);
/// Cached answers of each kind at most.
const CACHE_SIZE: usize = 1000;
/// Requests in a burst.
const BURST: f64 = 60.0;
/// Requests per second in the long run (600 per ten minutes, the services' limit per address).
const PER_SECOND: f64 = 1.0;
/// No request for this long after the services answered "too many requests".
const BACK_OFF: Duration = Duration::from_secs(60);
/// The timeout of one request.
const TIMEOUT: Duration = Duration::from_secs(5);

/// What a lookup found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched<T> {
    /// The answer.
    Found(T),
    /// No account has it.
    Missing,
    /// The service did not answer usably.
    Unavailable,
    /// Too many requests: the rate limit or the service refused it.
    Limited,
}

/// Where profiles come from (Mojang's services; tests bring their own).
pub trait ProfileSource: Send + Sync {
    /// The UUID and the account's spelling of a name.
    fn by_name(&self, name: &str) -> Fetched<(u128, String)>;
    /// The profile of a UUID with its signed properties.
    fn by_id(&self, id: u128) -> Fetched<GameProfile>;
}

/// Mojang's account and session services.
#[derive(Debug)]
pub struct Mojang {
    client: OnceLock<http::Client>,
    timeout: Duration,
}

impl Default for Mojang {
    fn default() -> Self {
        Self::with_timeout(TIMEOUT)
    }
}

impl Mojang {
    /// Waits at most `timeout` for an answer.
    fn with_timeout(timeout: Duration) -> Self {
        Self {
            client: OnceLock::new(),
            timeout,
        }
    }

    fn get(&self, url: String) -> Fetched<String> {
        let client = self.client.get_or_init(|| {
            http::Client::new(&http::Config {
                timeout: Some(self.timeout),
                any_status: true,
                ..http::Config::default()
            })
        });
        let Ok(response) = client.get(url).call() else {
            return Fetched::Unavailable;
        };
        match response.status() {
            200 => response
                .read_to_string(64 * 1024)
                .map_or(Fetched::Unavailable, Fetched::Found),
            204 | 404 => Fetched::Missing,
            429 => Fetched::Limited,
            _ => Fetched::Unavailable,
        }
    }
}

impl ProfileSource for Mojang {
    fn by_name(&self, name: &str) -> Fetched<(u128, String)> {
        if !crate::services::account_name(name) {
            return Fetched::Missing;
        }
        match self.get(format!("{}{name}", crate::services::PROFILE_LOOKUP_URL)) {
            Fetched::Found(body) => {
                crate::services::parse_lookup(&body).map_or(Fetched::Unavailable, Fetched::Found)
            }
            Fetched::Missing => Fetched::Missing,
            Fetched::Unavailable => Fetched::Unavailable,
            Fetched::Limited => Fetched::Limited,
        }
    }

    fn by_id(&self, id: u128) -> Fetched<GameProfile> {
        let url = format!("{SESSION_PROFILE_URL}{}?unsigned=false", Uuid(id).simple());
        match self.get(url) {
            Fetched::Found(body) => match crate::auth::parse_profile(&body) {
                Some(profile) if profile.id.0 == id => Fetched::Found(profile),
                _ => Fetched::Unavailable,
            },
            Fetched::Missing => Fetched::Missing,
            Fetched::Unavailable => Fetched::Unavailable,
            Fetched::Limited => Fetched::Limited,
        }
    }
}

/// A cached answer: `None` for "no such account".
#[derive(Debug, Clone)]
struct Entry<T> {
    value: Option<T>,
    until: Instant,
}

#[derive(Debug)]
struct State {
    names: HashMap<String, Entry<(u128, String)>>,
    profiles: HashMap<u128, Entry<GameProfile>>,
    tokens: f64,
    refilled: Option<Instant>,
    blocked_until: Option<Instant>,
}

/// Profile lookups with a cache and a rate limit, shared by all plugins.
pub struct ProfileLookup {
    source: Box<dyn ProfileSource>,
    state: Mutex<State>,
}

impl std::fmt::Debug for ProfileLookup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProfileLookup").finish_non_exhaustive()
    }
}

impl Default for ProfileLookup {
    fn default() -> Self {
        Self::new(Box::new(Mojang::default()))
    }
}

impl ProfileLookup {
    /// Lookups from `source`.
    pub fn new(source: Box<dyn ProfileSource>) -> Self {
        Self {
            source,
            state: Mutex::new(State {
                names: HashMap::new(),
                profiles: HashMap::new(),
                tokens: BURST,
                refilled: None,
                blocked_until: None,
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The UUID and the account's spelling of a name; with `cached_only` from the cache alone
    /// (a miss is [`Fetched::Unavailable`]).
    pub fn by_name(&self, name: &str, cached_only: bool) -> Fetched<(u128, String)> {
        let key = name.to_ascii_lowercase();
        self.cached(&key, cached_only, |s| &mut s.names, |src| src.by_name(name))
    }

    /// The profile of a UUID with its properties; with `cached_only` from the cache alone.
    pub fn by_id(&self, id: u128, cached_only: bool) -> Fetched<GameProfile> {
        self.cached(&id, cached_only, |s| &mut s.profiles, |src| src.by_id(id))
    }

    fn cached<K: std::hash::Hash + Eq + Clone, T: Clone>(
        &self,
        key: &K,
        cached_only: bool,
        map: impl Fn(&mut State) -> &mut HashMap<K, Entry<T>>,
        fetch: impl FnOnce(&dyn ProfileSource) -> Fetched<T>,
    ) -> Fetched<T> {
        let now = hybrid_platform::time::now();
        {
            let mut state = self.lock();
            if let Some(entry) = map(&mut state).get(key).filter(|e| e.until > now) {
                return entry.value.clone().map_or(Fetched::Missing, Fetched::Found);
            }
            if cached_only {
                return Fetched::Unavailable;
            }
            if !state.take_token(now) {
                return Fetched::Limited;
            }
        }
        // The request runs without the lock: other lookups go on meanwhile.
        let fetched = fetch(&*self.source);
        let now = hybrid_platform::time::now();
        let mut state = self.lock();
        let value = match &fetched {
            Fetched::Found(v) => Some(v.clone()),
            Fetched::Missing => None,
            Fetched::Limited => {
                state.blocked_until = now.checked_add(BACK_OFF);
                return fetched;
            }
            Fetched::Unavailable => return fetched,
        };
        let until = now
            .checked_add(if value.is_some() {
                FOUND_FOR
            } else {
                MISSING_FOR
            })
            .unwrap_or(now);
        let map = map(&mut state);
        if map.len() >= CACHE_SIZE {
            map.retain(|_, e| e.until > now);
        }
        if map.len() >= CACHE_SIZE
            && let Some(oldest) = map
                .iter()
                .min_by_key(|(_, e)| e.until)
                .map(|(k, _)| k.clone())
        {
            map.remove(&oldest);
        }
        map.insert(key.clone(), Entry { value, until });
        fetched
    }
}

/// How long commands of players without operator rights may wait for one account name.
const PLAYER_TIMEOUT: Duration = Duration::from_secs(1);
/// How long they may wait together in each [`PLAYER_WINDOW`]; the lookup that uses it up ends.
const PLAYER_WAIT: Duration = Duration::from_millis(500);
const PLAYER_WINDOW: Duration = Duration::from_secs(10);

/// Account names in commands of players without operator rights. The command waits for the
/// answer on the server thread as in Vanilla, so answers (also "no such account") are kept and
/// the time all such commands wait is limited; beyond it a name counts as unknown.
#[derive(Debug)]
pub struct PlayerLookup {
    lookup: ProfileLookup,
    /// The current window's start and the time waited in it.
    waited: Mutex<(Instant, Duration)>,
}

impl Default for PlayerLookup {
    fn default() -> Self {
        Self::new(Box::new(Mojang::with_timeout(PLAYER_TIMEOUT)))
    }
}

impl PlayerLookup {
    /// Lookups from `source`.
    pub fn new(source: Box<dyn ProfileSource>) -> Self {
        Self {
            lookup: ProfileLookup::new(source),
            waited: Mutex::new((hybrid_platform::time::now(), Duration::ZERO)),
        }
    }

    /// The UUID and the account's spelling of a name.
    pub fn by_name(&self, name: &str) -> Option<(u128, String)> {
        let started = hybrid_platform::time::now();
        let mut waited = self.waited.lock().unwrap_or_else(PoisonError::into_inner);
        if started.saturating_duration_since(waited.0) >= PLAYER_WINDOW {
            *waited = (started, Duration::ZERO);
        }
        let found = self.lookup.by_name(name, waited.1 >= PLAYER_WAIT);
        waited.1 = waited.1.saturating_add(started.elapsed());
        match found {
            Fetched::Found(found) => Some(found),
            _ => None,
        }
    }
}

impl State {
    /// Takes one request from the token bucket.
    fn take_token(&mut self, now: Instant) -> bool {
        if self.blocked_until.is_some_and(|t| t > now) {
            return false;
        }
        if let Some(last) = self.refilled {
            let refill = now.saturating_duration_since(last).as_secs_f64() * PER_SECOND;
            self.tokens = (self.tokens + refill).min(BURST);
        }
        self.refilled = Some(now);
        if self.tokens < 1.0 {
            return false;
        }
        self.tokens -= 1.0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct Counting(AtomicUsize);

    impl ProfileSource for Counting {
        fn by_name(&self, name: &str) -> Fetched<(u128, String)> {
            self.0.fetch_add(1, Ordering::Relaxed);
            if name.eq_ignore_ascii_case("notch") {
                Fetched::Found((7, "Notch".to_owned()))
            } else {
                Fetched::Missing
            }
        }

        fn by_id(&self, id: u128) -> Fetched<GameProfile> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Fetched::Found(GameProfile {
                id: Uuid(id),
                name: "Notch".to_owned(),
                properties: Vec::new(),
            })
        }
    }

    struct Shared(std::sync::Arc<Counting>);
    impl ProfileSource for Shared {
        fn by_name(&self, name: &str) -> Fetched<(u128, String)> {
            self.0.by_name(name)
        }
        fn by_id(&self, id: u128) -> Fetched<GameProfile> {
            self.0.by_id(id)
        }
    }

    /// A slow service holds commands of players up for a limited time only, and an unknown
    /// name is asked for once.
    #[test]
    fn player_lookups_wait_a_limited_time() {
        struct Slow(std::sync::Arc<Counting>);
        impl ProfileSource for Slow {
            fn by_name(&self, name: &str) -> Fetched<(u128, String)> {
                std::thread::sleep(PLAYER_WAIT / 2);
                self.0.by_name(name)
            }
            fn by_id(&self, id: u128) -> Fetched<GameProfile> {
                self.0.by_id(id)
            }
        }
        let source = std::sync::Arc::new(Counting::default());
        let lookup = PlayerLookup::new(Box::new(Slow(source.clone())));
        assert_eq!(lookup.by_name("Notch"), Some((7, "Notch".into())));
        for _ in 0..3 {
            assert_eq!(lookup.by_name("nobody"), None);
        }
        assert_eq!(source.0.load(Ordering::Relaxed), 2, "asked once each");
        for n in 0..20 {
            assert_eq!(lookup.by_name(&format!("other{n}")), None);
        }
        assert_eq!(source.0.load(Ordering::Relaxed), 2, "the time is used up");
        assert!(lookup.by_name("notch").is_some(), "known names still work");
    }

    #[test]
    fn answers_are_cached_and_requests_limited() {
        let source = std::sync::Arc::new(Counting::default());
        let lookup = ProfileLookup::new(Box::new(Shared(source.clone())));
        assert_eq!(lookup.by_name("notch", true), Fetched::Unavailable);
        assert_eq!(
            source.0.load(Ordering::Relaxed),
            0,
            "cached only sends nothing"
        );
        assert_eq!(
            lookup.by_name("NOTCH", false),
            Fetched::Found((7, "Notch".into()))
        );
        assert_eq!(
            lookup.by_name("notch", false),
            Fetched::Found((7, "Notch".into()))
        );
        assert_eq!(lookup.by_name("nobody", false), Fetched::Missing);
        assert_eq!(lookup.by_name("Nobody", true), Fetched::Missing);
        assert_eq!(source.0.load(Ordering::Relaxed), 2);
        let mut limited = false;
        for id in 0..100 {
            limited |= lookup.by_id(id, false) == Fetched::Limited;
        }
        assert!(limited, "a burst is limited");
        assert!(source.0.load(Ordering::Relaxed) <= 2 + 60);
    }
}
