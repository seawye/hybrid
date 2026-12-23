//! Keys ([`hybrid_abi::Key`]): run-scoped numbers for namespaced names (block, item and
//! entity types, effects, attributes, biomes, sounds, recipes ...), shared by every plugin and
//! the server and compared as numbers. A key never changes its name during a run; the names
//! are kept for the whole run (their number is bounded by [`MAX_KEYS`]).

use crate::lockcheck::CheckedRwLock;
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::PoisonError;

use hybrid_abi::{Key, key, status};

use super::{Error, Result};

/// The most keys a run hands out.
pub const MAX_KEYS: usize = 1 << 20;

/// The longest name of a key in bytes.
const MAX_NAME: usize = 256;

#[derive(Default)]
struct Keys {
    by_name: HashMap<&'static str, Key>,
    names: Vec<&'static str>,
}

static KEYS: CheckedRwLock<Option<Keys>> = CheckedRwLock::new("keys.keys", None);

/// The most names a thread keeps in its [`CACHE`]; it starts over when full.
const THREAD_CACHE: usize = 256;

thread_local! {
    /// The keys of the names this thread interned last, by the name as it was given: event
    /// records name the same few types again and again, and a hit takes neither the lock nor
    /// the check of the name. Keys never change during a run, so the cache cannot go stale.
    static CACHE: RefCell<FxHashMap<Box<str>, Key>> = RefCell::new(FxHashMap::default());
}

/// The key of a name; `stone` is `minecraft:stone`. Refuses names that are no resource
/// location.
pub fn intern(name: &str) -> Result<Key> {
    if let Ok(Some(key)) = CACHE.try_with(|c| c.borrow().get(name).copied()) {
        return Ok(key);
    }
    let key = intern_shared(name)?;
    // Without the cache (thread teardown) the next call asks the shared table again.
    let _ = CACHE.try_with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= THREAD_CACHE {
            c.clear();
        }
        c.insert(name.into(), key);
    });
    Ok(key)
}

/// Whether a name has a key already.
pub(crate) fn known(name: &str) -> bool {
    if CACHE.try_with(|c| c.borrow().contains_key(name)) == Ok(true) {
        return true;
    }
    let keys = KEYS.read().unwrap_or_else(PoisonError::into_inner);
    keys.as_ref()
        .zip(qualified(name).ok())
        .is_some_and(|(keys, full)| keys.by_name.contains_key(full.as_ref()))
}

/// [`intern`] through the table shared by all threads.
fn intern_shared(name: &str) -> Result<Key> {
    let full = qualified(name)?;
    if let Some(keys) = KEYS.read().unwrap_or_else(PoisonError::into_inner).as_ref()
        && let Some(&key) = keys.by_name.get(full.as_ref())
    {
        return Ok(key);
    }
    let mut guard = KEYS.write().unwrap_or_else(PoisonError::into_inner);
    let keys = guard.get_or_insert_with(Keys::default);
    if let Some(&key) = keys.by_name.get(full.as_ref()) {
        return Ok(key);
    }
    if keys.names.len() >= MAX_KEYS {
        return Err(Error::new(status::LIMIT, "too many keys in this run"));
    }
    let name: &'static str = Box::leak(full.into_owned().into_boxed_str());
    keys.names.push(name);
    let key = Key::try_from(keys.names.len()).map_err(|_| Error::code(status::LIMIT))?;
    keys.by_name.insert(name, key);
    Ok(key)
}

/// The name of a key; `None` for [`key::NONE`] and unknown keys.
pub fn name(key: Key) -> Option<&'static str> {
    if key == key::NONE {
        return None;
    }
    let index = usize::try_from(key).ok()?.checked_sub(1)?;
    KEYS.read()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()?
        .names
        .get(index)
        .copied()
}

/// The name of a key, or `NOT_FOUND`.
pub fn require(key: Key) -> Result<&'static str> {
    name(key).ok_or_else(|| Error::not_found("unknown key"))
}

/// `name` with the `minecraft` namespace when it has none or an empty one (`Identifier.parse`,
/// the rule of `hybrid_data::ident`, which this published crate cannot depend on), checked
/// as a resource location.
fn qualified(name: &str) -> Result<std::borrow::Cow<'_, str>> {
    let (namespace, path) = match name.split_once(':') {
        Some((namespace, path)) if !namespace.is_empty() => (namespace, path),
        Some((_, path)) => ("minecraft", path),
        None => ("minecraft", name),
    };
    let valid = |s: &str, extra: &[u8]| {
        !s.is_empty()
            && s.bytes().all(|b| {
                b.is_ascii_lowercase()
                    || b.is_ascii_digit()
                    || b"_-.".contains(&b)
                    || extra.contains(&b)
            })
    };
    if name.len() > MAX_NAME || !valid(namespace, b"") || !valid(path, b"/") {
        return Err(Error::invalid(format!("{name:?} is no resource location")));
    }
    Ok(if namespace.len() + 1 + path.len() == name.len() {
        name.into()
    } else {
        format!("{namespace}:{path}").into()
    })
}

#[cfg(test)]
mod tests {
    use super::qualified;

    #[test]
    fn names_take_the_minecraft_namespace_like_identifier_parse() {
        assert_eq!(qualified("stone").ok().as_deref(), Some("minecraft:stone"));
        assert_eq!(qualified(":stone").ok().as_deref(), Some("minecraft:stone"));
        assert_eq!(qualified("pack:a/b").ok().as_deref(), Some("pack:a/b"));
        assert!(qualified("Pack:a").is_err());
    }
}
