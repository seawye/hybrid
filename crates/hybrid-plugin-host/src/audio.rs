//! The handles of `hybrid.audio`: the channels and codecs consumers opened and the volume
//! categories they added, each bound to the provider registration that serves it. State owner:
//! the host; the table is only locked to look a handle up or change it, never while a provider
//! runs. A consumer's handles are closed with their provider when the consumer is disabled; the
//! handles of a provider that went away are forgotten (calls answer `NOT_FOUND`).

use std::collections::HashMap;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicU64, Ordering};

use hybrid_abi::Str;
use hybrid_abi::audio::AudioSpec;

use crate::Inner;
use crate::lockcheck::CheckedRwLock;
use crate::services::List;

/// Most channels one plugin may have open at once.
pub(crate) const MAX_CHANNELS: usize = 256;
/// Most codecs one plugin may have open at once.
pub(crate) const MAX_CODECS: usize = 256;
/// Most volume categories one plugin may add.
pub(crate) const MAX_CATEGORIES: usize = 64;

/// What a handle is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Channel,
    Codec,
}

/// One open channel or codec.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Handle {
    /// The plugin that opened it.
    pub(crate) consumer: u32,
    /// The registration of the provider that serves it.
    pub(crate) provider: u64,
    /// The provider's own handle.
    pub(crate) remote: u64,
    pub(crate) kind: Kind,
}

/// A volume category a consumer added.
#[derive(Clone, Debug)]
struct Category {
    consumer: u32,
    provider: u64,
    id: String,
}

#[derive(Default)]
struct Table {
    handles: HashMap<u64, Handle>,
    categories: Vec<Category>,
}

/// The audio handles of every plugin.
pub(crate) struct Handles {
    next: AtomicU64,
    table: CheckedRwLock<Table>,
}

impl Handles {
    pub(crate) fn new() -> Self {
        Handles {
            next: AtomicU64::new(1),
            table: CheckedRwLock::new("host.services.audio_handles", Table::default()),
        }
    }

    /// The handle `id` of `consumer`.
    pub(crate) fn get(&self, consumer: u32, id: u64) -> Option<Handle> {
        let table = self.table.read().unwrap_or_else(PoisonError::into_inner);
        table
            .handles
            .get(&id)
            .filter(|h| h.consumer == consumer)
            .copied()
    }

    /// How many handles of `kind` `consumer` has open.
    pub(crate) fn count(&self, consumer: u32, kind: Kind) -> usize {
        let table = self.table.read().unwrap_or_else(PoisonError::into_inner);
        table
            .handles
            .values()
            .filter(|h| h.consumer == consumer && h.kind == kind)
            .count()
    }

    /// Records a handle; its id.
    pub(crate) fn insert(&self, handle: Handle) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.table
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .handles
            .insert(id, handle);
        id
    }

    /// Forgets the handle `id` of `consumer`; it, when there was one.
    pub(crate) fn remove(&self, consumer: u32, id: u64) -> Option<Handle> {
        let mut table = self.table.write().unwrap_or_else(PoisonError::into_inner);
        if table
            .handles
            .get(&id)
            .is_some_and(|h| h.consumer == consumer)
        {
            table.handles.remove(&id)
        } else {
            None
        }
    }

    /// Records a category of `consumer`; `false` when it has too many (an existing one with
    /// the id is replaced).
    pub(crate) fn add_category(&self, consumer: u32, provider: u64, id: &str) -> bool {
        let mut table = self.table.write().unwrap_or_else(PoisonError::into_inner);
        table
            .categories
            .retain(|c| !(c.consumer == consumer && c.id == id));
        if table
            .categories
            .iter()
            .filter(|c| c.consumer == consumer)
            .count()
            >= MAX_CATEGORIES
        {
            return false;
        }
        table.categories.push(Category {
            consumer,
            provider,
            id: id.to_owned(),
        });
        true
    }

    /// Forgets the category `id` of `consumer`; its provider, when there was one.
    pub(crate) fn remove_category(&self, consumer: u32, id: &str) -> Option<u64> {
        let mut table = self.table.write().unwrap_or_else(PoisonError::into_inner);
        let at = table
            .categories
            .iter()
            .position(|c| c.consumer == consumer && c.id == id)?;
        Some(table.categories.remove(at).provider)
    }

    /// Forgets the handles and categories of providers that are no longer registered.
    pub(crate) fn retain_providers(&self, registered: &[u64]) {
        let mut table = self.table.write().unwrap_or_else(PoisonError::into_inner);
        table
            .handles
            .retain(|_, h| registered.contains(&h.provider));
        table
            .categories
            .retain(|c| registered.contains(&c.provider));
    }

    /// Closes the handles and removes the categories of `consumer` with their providers.
    pub(crate) fn close_plugin(&self, inner: &Inner, providers: &List<AudioSpec>, consumer: u32) {
        let (handles, categories) = {
            let mut table = self.table.write().unwrap_or_else(PoisonError::into_inner);
            let handles: Vec<Handle> = table
                .handles
                .extract_if(|_, h| h.consumer == consumer)
                .map(|(_, h)| h)
                .collect();
            let categories: Vec<Category> = table
                .categories
                .extract_if(.., |c| c.consumer == consumer)
                .collect();
            (handles, categories)
        };
        for h in handles {
            if let Some(p) = providers.by_seq(inner, h.provider) {
                p.call(|spec, user| {
                    // SAFETY: the provider's function with its data.
                    unsafe { (spec.close)(user, h.remote) };
                    hybrid_abi::status::OK
                });
            }
        }
        for c in categories {
            if let Some(p) = providers.by_seq(inner, c.provider) {
                p.call(|spec, user| {
                    // SAFETY: the provider's function with its data; the string is valid for
                    // the call.
                    unsafe { (spec.category_remove)(user, Str::new(&c.id)) }
                });
            }
        }
    }
}
