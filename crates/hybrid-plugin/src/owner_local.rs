//! [`OwnerLocal`]: state per owner for concurrent plugins.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use crate::ctx::{Ctx, Owner};
use crate::error::Result;

/// A value per owner: handlers of a concurrent plugin that run on different owners at once
/// each get their owner's value, without contention between owners.
#[derive(Debug, Default)]
pub struct OwnerLocal<T> {
    values: RwLock<HashMap<OwnerKey, Arc<Mutex<T>>>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum OwnerKey {
    Global,
    Exclusive,
    World(u32),
    Entity(u128),
    Background,
}

impl From<Owner> for OwnerKey {
    fn from(owner: Owner) -> OwnerKey {
        match owner {
            Owner::Global => OwnerKey::Global,
            Owner::Exclusive => OwnerKey::Exclusive,
            Owner::World(w) | Owner::Region(w, _) => OwnerKey::World(w.index),
            Owner::Entity(e) => OwnerKey::Entity(e.to_u128()),
            Owner::Background => OwnerKey::Background,
        }
    }
}

impl<T: Default + Send> OwnerLocal<T> {
    /// An empty map.
    pub fn new() -> Self {
        OwnerLocal {
            values: RwLock::new(HashMap::new()),
        }
    }

    /// Runs `f` with the value of the context's owner (a default one the first time).
    pub fn with<R>(&self, ctx: &Ctx<'_>, f: impl FnOnce(&mut T) -> R) -> Result<R> {
        let key = OwnerKey::from(ctx.owner()?);
        let found = self
            .values
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .cloned();
        let value = match found {
            Some(value) => value,
            None => Arc::clone(
                self.values
                    .write()
                    .unwrap_or_else(PoisonError::into_inner)
                    .entry(key)
                    .or_default(),
            ),
        };
        let mut value = value.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(f(&mut value))
    }
}
