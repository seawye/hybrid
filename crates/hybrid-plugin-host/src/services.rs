//! The providers of the standard contracts (`hybrid.services`): per contract a list ordered
//! by priority, the later registration first among equal priorities (as Bukkit's services
//! manager). State owner: the host; the lists are only locked to copy a provider out, never
//! while a provider runs. Passive: nothing runs until a plugin calls.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError};

use hybrid_abi::audio::AudioSpec;
use hybrid_abi::services::{
    EconomySpec, GroupsListener, GroupsSpec, PlaceholderSpec, ProtectionSpec, service_priority,
};
use hybrid_abi::status;

use crate::lockcheck::CheckedRwLock;
use crate::user::UserData;
use crate::{Inner, Plugin, Shared};

/// One registered provider of a contract.
pub(crate) struct Provider<S> {
    pub(crate) plugin: u32,
    pub(crate) priority: u32,
    seq: u64,
    /// The placeholder namespace (lower case); empty for the other contracts.
    pub(crate) name: String,
    pub(crate) spec: Shared<S>,
    pub(crate) user: Arc<UserData>,
}

/// A provider copied out of its list for a call: the list's lock is not held while it runs.
pub(crate) struct Called<S> {
    pub(crate) plugin: Arc<Plugin>,
    pub(crate) spec: S,
    pub(crate) user: Arc<UserData>,
}

impl<S> Called<S> {
    /// Calls the provider as a call of its plugin (providers are thread-safe by contract).
    pub(crate) fn call(&self, f: impl FnOnce(&S, *mut std::ffi::c_void) -> i32) -> i32 {
        self.plugin.call_provider(|| f(&self.spec, self.user.ptr()))
    }
}

/// The providers of one contract.
pub(crate) struct List<S>(CheckedRwLock<Vec<Provider<S>>>);

impl<S: Copy> List<S> {
    fn new(name: &'static str) -> Self {
        List(CheckedRwLock::new(name, Vec::new()))
    }

    /// Adds a provider in its place; replaces the plugin's earlier one of the same name.
    fn add(&self, provider: Provider<S>) {
        let mut list = self.0.write().unwrap_or_else(PoisonError::into_inner);
        let old = list
            .iter()
            .position(|p| p.plugin == provider.plugin && p.name == provider.name)
            .map(|i| list.remove(i));
        let at = list
            .iter()
            .position(|p| (p.priority, p.seq) < (provider.priority, provider.seq))
            .unwrap_or(list.len());
        list.insert(at, provider);
        drop(list);
        // Freed after the lock: the plugin's drop may call the host.
        drop(old);
    }

    /// Removes the plugin's provider of `name`; whether there was one.
    fn remove(&self, plugin: u32, name: &str) -> bool {
        let mut list = self.0.write().unwrap_or_else(PoisonError::into_inner);
        let old = list
            .iter()
            .position(|p| p.plugin == plugin && p.name == name)
            .map(|i| list.remove(i));
        drop(list);
        old.is_some()
    }

    fn remove_plugin(&self, plugin: u32) {
        let mut list = self.0.write().unwrap_or_else(PoisonError::into_inner);
        let old: Vec<_> = list.extract_if(.., |p| p.plugin == plugin).collect();
        drop(list);
        drop(old);
    }

    /// The providers (of `name`, when given) in the order they answer. A provider registered in
    /// `load` answers before its plugin's `enable`; a disabled plugin has none.
    pub(crate) fn ordered(&self, inner: &Inner, name: Option<&str>) -> Vec<Called<S>> {
        let list = self.0.read().unwrap_or_else(PoisonError::into_inner);
        list.iter()
            .filter(|p| name.is_none_or(|n| p.name == n))
            .filter_map(|p| {
                Some(Called {
                    plugin: inner.plugin(p.plugin)?,
                    spec: p.spec.0,
                    user: Arc::clone(&p.user),
                })
            })
            .collect()
    }

    /// The provider that answers.
    pub(crate) fn first(&self, inner: &Inner, name: Option<&str>) -> Option<Called<S>> {
        let list = self.0.read().unwrap_or_else(PoisonError::into_inner);
        list.iter()
            .filter(|p| name.is_none_or(|n| p.name == n))
            .find_map(|p| {
                Some(Called {
                    plugin: inner.plugin(p.plugin)?,
                    spec: p.spec.0,
                    user: Arc::clone(&p.user),
                })
            })
    }

    /// The provider of registration `seq`, while it is registered and its plugin exists.
    pub(crate) fn by_seq(&self, inner: &Inner, seq: u64) -> Option<Called<S>> {
        let list = self.0.read().unwrap_or_else(PoisonError::into_inner);
        let p = list.iter().find(|p| p.seq == seq)?;
        Some(Called {
            plugin: inner.plugin(p.plugin)?,
            spec: p.spec.0,
            user: Arc::clone(&p.user),
        })
    }

    /// The provider that answers with the sequence number of its registration.
    pub(crate) fn first_seq(&self, inner: &Inner) -> Option<(u64, Called<S>)> {
        let list = self.0.read().unwrap_or_else(PoisonError::into_inner);
        list.iter().find_map(|p| {
            Some((
                p.seq,
                Called {
                    plugin: inner.plugin(p.plugin)?,
                    spec: p.spec.0,
                    user: Arc::clone(&p.user),
                },
            ))
        })
    }

    /// The sequence numbers of the registrations in the list.
    fn seqs(&self) -> Vec<u64> {
        let list = self.0.read().unwrap_or_else(PoisonError::into_inner);
        list.iter().map(|p| p.seq).collect()
    }

    /// Whether `plugin` has a provider in the list.
    pub(crate) fn has(&self, plugin: u32) -> bool {
        let list = self.0.read().unwrap_or_else(PoisonError::into_inner);
        list.iter().any(|p| p.plugin == plugin)
    }

    /// Plugin, priority and name of every provider, in the order they answer.
    pub(crate) fn entries(&self) -> Vec<(u32, u32, String)> {
        let list = self.0.read().unwrap_or_else(PoisonError::into_inner);
        list.iter()
            .map(|p| (p.plugin, p.priority, p.name.clone()))
            .collect()
    }
}

/// A listener for changes of groups.
pub(crate) struct Listener {
    pub(crate) plugin: u32,
    pub(crate) spec: Shared<GroupsListener>,
    pub(crate) user: Arc<UserData>,
}

/// The providers and listeners of every contract.
pub(crate) struct Services {
    seq: AtomicU64,
    pub(crate) placeholders: List<PlaceholderSpec>,
    pub(crate) economy: List<EconomySpec>,
    pub(crate) groups: List<GroupsSpec>,
    pub(crate) protection: List<ProtectionSpec>,
    pub(crate) listeners: CheckedRwLock<Vec<Listener>>,
    /// Audio providers (`hybrid.audio`).
    pub(crate) audio: List<AudioSpec>,
    /// The channels, codecs and volume categories consumers opened with them.
    pub(crate) audio_handles: crate::audio::Handles,
}

impl Services {
    pub(crate) fn new() -> Self {
        Services {
            seq: AtomicU64::new(0),
            placeholders: List::new("host.services.placeholders"),
            economy: List::new("host.services.economy"),
            groups: List::new("host.services.groups"),
            protection: List::new("host.services.protection"),
            listeners: CheckedRwLock::new("host.services.listeners", Vec::new()),
            audio: List::new("host.services.audio"),
            audio_handles: crate::audio::Handles::new(),
        }
    }

    /// A provider of `plugin` with the data of its spec, which the host owns from here on.
    fn provider<S>(
        &self,
        plugin: &Plugin,
        priority: u32,
        name: String,
        spec: S,
        user: *mut std::ffi::c_void,
        drop: Option<hybrid_abi::DropFn>,
    ) -> Provider<S> {
        Provider {
            plugin: plugin.local,
            priority,
            seq: self.seq.fetch_add(1, Ordering::Relaxed),
            name,
            spec: Shared(spec),
            user: Arc::new(UserData::contained(plugin, user, drop)),
        }
    }

    pub(crate) fn add_placeholders(
        &self,
        plugin: &Plugin,
        namespace: String,
        spec: PlaceholderSpec,
    ) {
        let p = self.provider(plugin, spec.priority, namespace, spec, spec.user, spec.drop);
        self.placeholders.add(p);
    }

    pub(crate) fn remove_placeholders(&self, plugin: &Plugin, namespace: &str) -> bool {
        self.placeholders.remove(plugin.local, namespace)
    }

    pub(crate) fn add_economy(&self, plugin: &Plugin, spec: EconomySpec) {
        let p = self.provider(
            plugin,
            spec.priority,
            String::new(),
            spec,
            spec.user,
            spec.drop,
        );
        self.economy.add(p);
    }

    pub(crate) fn add_groups(&self, plugin: &Plugin, spec: GroupsSpec) {
        let p = self.provider(
            plugin,
            spec.priority,
            String::new(),
            spec,
            spec.user,
            spec.drop,
        );
        self.groups.add(p);
    }

    pub(crate) fn add_protection(&self, plugin: &Plugin, spec: ProtectionSpec) {
        let p = self.provider(
            plugin,
            spec.priority,
            String::new(),
            spec,
            spec.user,
            spec.drop,
        );
        self.protection.add(p);
    }

    pub(crate) fn add_audio(&self, plugin: &Plugin, spec: AudioSpec) {
        let p = self.provider(
            plugin,
            spec.priority,
            String::new(),
            spec,
            spec.user,
            spec.drop,
        );
        self.audio.add(p);
        self.audio_handles.retain_providers(&self.audio.seqs());
    }

    pub(crate) fn remove(&self, plugin: &Plugin, contract: u32) -> bool {
        use hybrid_abi::services::contract;
        match contract {
            contract::ECONOMY => self.economy.remove(plugin.local, ""),
            contract::GROUPS => self.groups.remove(plugin.local, ""),
            contract::PROTECTION => self.protection.remove(plugin.local, ""),
            contract::AUDIO => {
                let removed = self.audio.remove(plugin.local, "");
                self.audio_handles.retain_providers(&self.audio.seqs());
                removed
            }
            _ => false,
        }
    }

    pub(crate) fn listen(&self, plugin: &Plugin, spec: GroupsListener) {
        self.listeners
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Listener {
                plugin: plugin.local,
                spec: Shared(spec),
                user: Arc::new(UserData::contained(plugin, spec.user, spec.drop)),
            });
    }

    /// Removes everything `plugin` registered, and closes the audio channels and codecs it
    /// opened with their providers.
    pub(crate) fn remove_plugin(&self, inner: &Inner, plugin: u32) {
        self.audio.remove_plugin(plugin);
        self.audio_handles.retain_providers(&self.audio.seqs());
        self.audio_handles.close_plugin(inner, &self.audio, plugin);
        self.placeholders.remove_plugin(plugin);
        self.economy.remove_plugin(plugin);
        self.groups.remove_plugin(plugin);
        self.protection.remove_plugin(plugin);
        let mut listeners = self
            .listeners
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let old: Vec<_> = listeners.extract_if(.., |l| l.plugin == plugin).collect();
        drop(listeners);
        drop(old);
    }
}

/// Whether `priority` is one of [`service_priority`].
pub(crate) fn valid_priority(priority: u32) -> bool {
    priority <= service_priority::HIGHEST
}

/// Whether `namespace` is a valid placeholder namespace; returned in lower case.
pub(crate) fn namespace(namespace: &str) -> Option<String> {
    (!namespace.is_empty()
        && namespace.len() <= 64
        && namespace
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.'))
    .then(|| namespace.to_ascii_lowercase())
}

/// Replaces the placeholders of `text` between `head` and `tail`: `<namespace>_<params>` or
/// `<namespace>` alone. `resolve(namespace, params)` answers `None` for a placeholder nobody
/// resolves, which stays as it is. A space in the namespace or a missing `tail` leaves the text
/// as it is.
pub(crate) fn replace(
    text: &str,
    head: char,
    tail: char,
    mut resolve: impl FnMut(&str, &str) -> Option<String>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(head) {
        out.push_str(&rest[..start]);
        let after = &rest[start + head.len_utf8()..];
        let Some(end) = after.find(tail) else {
            out.push_str(&rest[start..]);
            return out;
        };
        let inner = &after[..end];
        let (namespace, params) = inner.split_once('_').unwrap_or((inner, ""));
        if namespace.is_empty() || namespace.contains(' ') {
            // Not a placeholder: keep the head and go on after it.
            out.push(head);
            rest = after;
            continue;
        }
        if let Some(value) = resolve(&namespace.to_ascii_lowercase(), params) {
            out.push_str(&value);
        } else {
            out.push(head);
            out.push_str(inner);
            out.push(tail);
        }
        rest = &after[end + tail.len_utf8()..];
    }
    out.push_str(rest);
    out
}

/// Reads a provider's text: the bytes it wrote, as UTF-8 (invalid sequences replaced).
pub(crate) fn text_of(f: impl FnOnce(*const hybrid_abi::ByteSink) -> i32) -> (i32, String) {
    let mut bytes = Vec::new();
    let s = crate::sink::with_byte_sink(|b: &[u8]| bytes.extend_from_slice(b), f);
    (s, String::from_utf8_lossy(&bytes).into_owned())
}

/// A provider status as a host error, `OK` as success.
pub(crate) fn check(s: i32, what: &str) -> crate::api::Result<()> {
    if s == status::OK {
        Ok(())
    } else {
        Err(crate::api::Error::new(
            s,
            format!("the {what} provider answered {s}"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::replace;

    fn resolve(ns: &str, params: &str) -> Option<String> {
        (ns == "player").then(|| format!("<{params}>"))
    }

    /// Placeholders are replaced, unknown and malformed ones stay as they are.
    #[test]
    fn replaces_known_placeholders_only() {
        assert_eq!(replace("%player_name%!", '%', '%', resolve), "<name>!");
        assert_eq!(replace("%Player%", '%', '%', resolve), "<>");
        assert_eq!(
            replace("%other_x% %player_a_b%", '%', '%', resolve),
            "%other_x% <a_b>"
        );
        assert_eq!(
            replace("100% sure %player_x", '%', '%', resolve),
            "100% sure %player_x"
        );
        assert_eq!(
            replace("50 % player_x%", '%', '%', resolve),
            "50 % player_x%"
        );
        assert_eq!(
            replace("{player_x} %player_y%", '{', '}', resolve),
            "<x> %player_y%"
        );
        assert_eq!(replace("ä%player_ö%ü", '%', '%', resolve), "ä<ö>ü");
    }
}
