//! Child plugins (`hybrid.hosting` 1.1): plugins a plugin runs inside itself (a sandboxed
//! layer), each with an identity of its own. A child is an entry of the plugin list without a
//! library: the host attributes its calls (timings, crash state, `/plugins`, its registrations)
//! like a native plugin's, while its hosting plugin runs its lifecycle and calls into the host
//! with the child's id. Removing a child drops what it registered as an unload does.

use crate::lockcheck::CheckedMutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};

use hybrid_abi::hosting::{ChildPlugin, child_state, hosting_limits};
use hybrid_abi::{self as abi, status};

use crate::api::generate::str_arg;
use crate::api::{Error, Result};
use crate::loader::{Manifest, Threading};
use crate::{Inner, Plugin, PluginEntry, crash, entry, hang_report, timing};

/// The longest name, version, group or website of a child.
const MAX_SHORT: usize = 256;
/// The longest description or author list of a child.
const MAX_LONG: usize = 4096;

/// A string of the record, checked and copied.
fn text(s: abi::Str, max: usize, what: &str) -> Result<String> {
    // SAFETY: the plugin's strings are valid for the call (the contract of the ABI).
    let s = unsafe { str_arg(s) }?;
    if s.len() > max {
        return Err(Error::invalid(format!("the child's {what} is too long")));
    }
    Ok(s.to_owned())
}

/// The manifest of a child from its record.
fn manifest(spec: &ChildPlugin) -> Result<Manifest> {
    if (spec.size as usize) < size_of::<ChildPlugin>() {
        return Err(Error::invalid("the child record is too small"));
    }
    let id = text(spec.id, 64, "id")?;
    if !crate::loader::valid_id(&id) {
        return Err(Error::invalid(
            "a child's id is 1 to 64 of a-z, 0-9, _ and -",
        ));
    }
    let authors = text(spec.authors, MAX_LONG, "author list")?;
    Ok(Manifest {
        name: text(spec.name, MAX_SHORT, "name")?,
        version: text(spec.version, MAX_SHORT, "version")?,
        api: (abi::ABI_MAJOR, abi::ABI_MINOR),
        library: String::new(),
        depends: Vec::new(),
        soft_depends: Vec::new(),
        threading: Threading::Concurrent,
        uses: Vec::new(),
        provides: Vec::new(),
        description: text(spec.description, MAX_LONG, "description")?,
        authors: authors
            .split(", ")
            .filter(|a| !a.is_empty())
            .map(str::to_owned)
            .collect(),
        website: text(spec.website, MAX_SHORT, "website")?,
        id,
        sleep_safe: false,
    })
}

impl Inner {
    /// `add_child`: a new child of `parent` in the state `LOADING`.
    pub(crate) fn add_child(
        &self,
        parent: &Arc<Plugin>,
        spec: &ChildPlugin,
    ) -> Result<abi::PluginId> {
        if parent.parent.is_some() {
            return Err(Error::new(
                status::UNSUPPORTED,
                "a child plugin has no children",
            ));
        }
        let manifest = manifest(spec)?;
        let group = text(spec.group, MAX_SHORT, "group")?;
        let sha256 = text(spec.sha256, 64, "SHA-256")?;
        let mut plugins = self.plugins.write().unwrap_or_else(PoisonError::into_inner);
        let live = |p: &&Arc<Plugin>| !p.removed.load(Ordering::Acquire);
        if plugins.iter().filter(live).any(|p| p.id() == manifest.id) {
            return Err(Error::invalid(format!(
                "the plugin id {} is in use",
                manifest.id
            )));
        }
        let children = plugins
            .iter()
            .filter(live)
            .filter(|p| p.parent.as_ref().is_some_and(|q| q.local == parent.local))
            .count();
        if children >= hosting_limits::MAX_HOSTED_PLUGINS as usize {
            return Err(Error::new(status::LIMIT, "too many child plugins"));
        }
        let local = u32::try_from(plugins.len())
            .ok()
            .filter(|l| *l <= 0xffff)
            .ok_or_else(|| Error::new(status::LIMIT, "too many plugins"))?;
        let data_dir = parent.data_dir.join(&manifest.id);
        hybrid_platform::fs::create_dir_all(&data_dir)
            .map_err(|e| Error::new(status::ERROR, format!("{}: {e}", data_dir.display())))?;
        let tag = crash::Tag::new(&manifest.id, &sha256);
        plugins.push(Arc::new(Plugin {
            local,
            abi_id: (u32::from(self.index) << 16) | local,
            data_dir,
            sha256,
            info: entry::Entry::child(spec.flags),
            tag,
            serialized: None,
            enabled: AtomicBool::new(true),
            config: CheckedMutex::new("host.config", None),
            refused: CheckedMutex::new("host.refused", std::collections::HashSet::new()),
            timing: timing::Timing::default(),
            parent: Some(Arc::clone(parent)),
            group: (!group.is_empty()).then_some(group),
            child_loading: AtomicBool::new(true),
            removed: AtomicBool::new(false),
            writes: std::sync::atomic::AtomicU64::new(0),
            keeps_awake: AtomicBool::new(false),
            manifest,
        }));
        Ok((u32::from(self.index) << 16) | local)
    }

    /// A child of `parent` by its id.
    fn child_of(&self, parent: &Plugin, child: abi::PluginId) -> Result<Arc<Plugin>> {
        let same_host = usize::try_from(child >> 16).ok() == Some(usize::from(self.index));
        same_host
            .then(|| self.plugin(child & 0xffff))
            .flatten()
            .filter(|p| p.parent.as_ref().is_some_and(|q| q.local == parent.local))
            .filter(|p| !p.removed.load(Ordering::Acquire))
            .ok_or_else(|| Error::not_found("no child plugin of this plugin with that id"))
    }

    /// `remove_child`.
    pub(crate) fn remove_child(&self, parent: &Plugin, child: abi::PluginId) -> Result<()> {
        let child = self.child_of(parent, child)?;
        self.drop_child(&child);
        Ok(())
    }

    /// `set_child_state`.
    pub(crate) fn set_child_state(
        &self,
        parent: &Plugin,
        child: abi::PluginId,
        state: u32,
    ) -> Result<()> {
        let child = self.child_of(parent, child)?;
        let (loading, enabled) = match state {
            child_state::LOADING => (true, true),
            child_state::ENABLED => (false, true),
            child_state::DISABLED => (false, false),
            _ => return Err(Error::invalid("unknown child state")),
        };
        child.child_loading.store(loading, Ordering::Release);
        child.enabled.store(enabled, Ordering::Release);
        Ok(())
    }

    /// Removes the children of a plugin that is removed itself.
    pub(crate) fn remove_children(&self, local: u32) {
        let children: Vec<Arc<Plugin>> = self
            .plugins
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|p| p.parent.as_ref().is_some_and(|q| q.local == local))
            .filter(|p| !p.removed.load(Ordering::Acquire))
            .cloned()
            .collect();
        for child in children {
            self.drop_child(&child);
        }
    }

    /// Disables a child, drops its registrations and its commands, and refuses its id.
    fn drop_child(&self, child: &Plugin) {
        child.child_loading.store(false, Ordering::Release);
        child.enabled.store(false, Ordering::Release);
        self.forget(child.local);
        self.commands.drop_plugin(child.local);
        self.commands.request_rebuild();
        child.removed.store(true, Ordering::Release);
        // Again after the flag: a report set meanwhile got in before `set` saw it.
        hang_report::remove_plugin(child.abi_id);
    }

    /// Replaces the plugins `local` hosts.
    pub(crate) fn set_hosted(&self, local: u32, entries: Vec<PluginEntry>) {
        let mut hosted = self.hosted.write().unwrap_or_else(PoisonError::into_inner);
        hosted.retain(|(p, _)| *p != local);
        if !entries.is_empty() {
            hosted.push((local, entries));
        }
    }

    /// Removes everything a plugin registered (after a failed load or enable).
    pub(crate) fn forget(&self, local: u32) {
        self.remove_children(local);
        if let Some(plugin) = self.plugin(local) {
            hang_report::remove_plugin(plugin.abi_id);
            if let Some(server) = self.server() {
                server.plugin_disabled(plugin.id());
            }
        }
        self.populators
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(p, _)| *p != local);
        self.events.remove_plugin(self, local);
        self.registry_modifiers.remove_plugin(local);
        self.packets.remove(local, None);
        self.packets.remove_transactions(local, None);
        self.tasks.drop_plugin(self, local);
        self.clicks.drop_plugin(local);
        self.services
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|s| s.plugin != local);
        self.contracts.remove_plugin(local);
        self.channels
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(p, _)| *p != local);
        self.config_channels
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(p, _)| *p != local);
        self.set_hosted(local, Vec::new());
        let mut permission = self
            .permission
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if permission.as_ref().is_some_and(|p| p.plugin == local) {
            *permission = None;
        }
    }
}
