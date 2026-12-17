//! Plugins' changes of data-driven registry entries while the server loads its data packs
//! (`hybrid.data` 1.7 `modify_registry`, Paper's `RegistryEntryAddEvent`). They are
//! registered in `load`, run once per start and are freed when their plugin is unloaded.

use crate::lockcheck::CheckedMutex;
use std::ffi::c_void;
use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, PoisonError, Weak};

use hybrid_abi::{self as abi, status};

use crate::user::UserData;
use crate::{Inner, Plugin, PluginHost};

/// One change a plugin registered.
pub(crate) struct Modifier {
    plugin: Weak<Plugin>,
    local: u32,
    registry: String,
    /// The one entry it changes; empty for all.
    entry: String,
    run: abi::data::RegistryEntryFn,
    user: UserData,
}

/// The registered changes, in plugin load order. Shared: a change runs outside the lock
/// (its plugin may register further changes from it).
#[derive(Default)]
pub(crate) struct Modifiers {
    list: CheckedMutex<Vec<Arc<Modifier>>>,
}

impl Modifiers {
    pub(crate) fn add(
        &self,
        plugin: &Arc<Plugin>,
        spec: &abi::data::RegistryModifierSpec,
        registries: &[String],
    ) -> crate::api::Result<()> {
        if (spec.size as usize) < size_of::<abi::data::RegistryModifierSpec>() {
            return Err(crate::api::Error::invalid("the spec is too small"));
        }
        // SAFETY: the plugin's strings are valid for the call.
        let (registry, entry) = unsafe { (spec.registry.to_str(), spec.entry.to_str()) };
        let (Some(registry), Some(entry)) = (registry, entry) else {
            return Err(crate::api::Error::invalid("registry or entry is not UTF-8"));
        };
        if !registries.iter().any(|r| r == registry) {
            return Err(crate::api::Error::not_found(format!(
                "{registry} is not a data-driven registry"
            )));
        }
        let modifier = Modifier {
            plugin: Arc::downgrade(plugin),
            local: plugin.local,
            registry: registry.to_owned(),
            entry: entry.to_owned(),
            run: spec.run,
            user: UserData::new(
                plugin,
                spec.user,
                spec.drop,
                "dropping a registry change's data",
            ),
        };
        let mut list = self.list.lock().unwrap_or_else(PoisonError::into_inner);
        // Plugins in load order; a plugin's own in registration order.
        let at = list
            .iter()
            .position(|m| m.local > modifier.local)
            .unwrap_or(list.len());
        list.insert(at, Arc::new(modifier));
        Ok(())
    }

    /// Removes (and frees) a plugin's changes.
    pub(crate) fn remove_plugin(&self, local: u32) {
        let removed: Vec<Arc<Modifier>> = {
            let mut list = self.list.lock().unwrap_or_else(PoisonError::into_inner);
            let (gone, kept) = std::mem::take(&mut *list)
                .into_iter()
                .partition(|m| m.local == local);
            *list = kept;
            gone
        };
        drop(removed);
    }

    fn wants(&self, registry: &str) -> bool {
        self.list
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|m| m.registry == registry)
    }

    fn any(&self) -> bool {
        !self
            .list
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    }

    fn modify(&self, registry: &str, id: &str, json: &str) -> Option<String> {
        // Taken out of the lock before the plugins run: a change may register another one.
        let matching: Vec<Arc<Modifier>> = self
            .list
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|m| m.registry == registry && (m.entry.is_empty() || m.entry == id))
            .cloned()
            .collect();
        let mut current: Option<String> = None;
        for m in &matching {
            let Some(plugin) = m.plugin.upgrade() else {
                continue;
            };
            let mut out = Replacement(None);
            let record = abi::TextOut {
                size: hybrid_abi::size_of::<abi::TextOut>(),
                state: std::ptr::from_mut(&mut out).cast(),
                set: set_replacement,
            };
            let seen = current.as_deref().unwrap_or(json);
            let (run, user) = (m.run, m.user.ptr());
            let code = plugin.call_always("changing a registry entry", || {
                // SAFETY: the plugin's function with its own data; the strings and the out
                // record outlive the call.
                unsafe {
                    run(
                        user,
                        abi::Str::new(registry),
                        abi::Str::new(id),
                        abi::Str::new(seen),
                        &raw const record,
                    )
                }
            });
            if code == status::OK
                && let Some(text) = out.0.filter(|t| !t.is_empty())
            {
                current = Some(text);
            }
        }
        current
    }
}

/// The text a handler set (`out.set`).
struct Replacement(Option<String>);

/// The set function of the out record of [`Modifiers::modify`]; the format is ignored.
unsafe extern "C" fn set_replacement(state: *mut c_void, text: abi::Str, _format: u32) {
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the host passes its own replacement as state for the call.
        let Some(out) = (unsafe { state.cast::<Replacement>().as_mut() }) else {
            return;
        };
        // SAFETY: the plugin's string is valid for the call.
        if let Some(text) = unsafe { text.to_str() } {
            out.0 = Some(text.to_owned());
        }
    }));
}

impl PluginHost {
    /// Whether a plugin changes entries of any data-driven registry (`modify_registry`).
    pub fn modifies_registries(&self) -> bool {
        self.inner.registry_modifiers.any()
    }

    /// Whether a plugin changes entries of the registry `registry`.
    pub fn modifies_registry(&self, registry: &str) -> bool {
        self.inner.registry_modifiers.wants(registry)
    }

    /// The entry `id` of `registry` (its merged JSON) as the plugins change it, in load order;
    /// `None` when none does.
    pub fn modify_registry_entry(&self, registry: &str, id: &str, json: &str) -> Option<String> {
        self.inner.registry_modifiers.modify(registry, id, json)
    }
}

impl Inner {
    pub(crate) fn add_registry_modifier(
        &self,
        plugin: &Arc<Plugin>,
        spec: &abi::data::RegistryModifierSpec,
    ) -> crate::api::Result<()> {
        if !self.may_register(plugin) {
            return Err(crate::api::Error::new(
                status::WRONG_PHASE,
                "registry entries are changed in load",
            ));
        }
        self.registry_modifiers
            .add(plugin, spec, &self.settings.data_registries)
    }
}
