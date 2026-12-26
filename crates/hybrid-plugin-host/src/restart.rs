//! Restarting a plugin that hosts plugins while the server runs (`hybrid plugins reload`),
//! and the plugin manager such a plugin offers as the service [`MANAGER_SERVICE`].
//!
//! A restart disables the plugin on the global owner, drops what it registered (event
//! handlers, packet listeners, tasks, services, channels, its hosted plugins, the permission
//! provider and its command trees), calls its `load` again on a background thread (the slow
//! part: the plugin reads its plugins from disk) and enables it in the server's next tick
//! after that. Its generators stay registered: worlds that use one keep it. Unlike the
//! development reload the library is not replaced: the plugin starts anew in the same one.

use crate::lockcheck::CheckedMutex;
use hybrid_platform::time::{Duration, Instant};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};

use hybrid_abi::{self as abi, Status, status};

use crate::{GlobalWorlds, Inner, Plugin, PluginHost, Sender, context};

/// Name of the service a plugin that hosts plugins offers to manage them (version 1:
/// [`ManagerTable`]). Offering it also tells the server that the plugin can be restarted.
pub const MANAGER_SERVICE: &str = "hybrid.plugin-manager";

/// The table of [`MANAGER_SERVICE`] (version 1).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ManagerTable {
    /// Size of this record in bytes.
    pub size: u32,
    /// Starts an operation of [`manager_op`] on a hosted plugin, from any thread. The plugin
    /// answers the sender itself, also later; it returns [`status::OK`] once it took the
    /// request, an error status when it cannot.
    pub run: unsafe extern "C" fn(request: *const ManagerRequest) -> Status,
}

/// A request to the plugin manager; valid for the call.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ManagerRequest {
    /// Size of this record in bytes.
    pub size: u32,
    /// One of [`manager_op`].
    pub op: u32,
    /// The hosted plugin's name, or the file name of a jar for [`manager_op::LOAD`].
    pub name: abi::Str,
    /// Who asked; the plugin answers it.
    pub sender: *const abi::commands::Sender,
}

/// The operations of [`ManagerRequest::op`].
pub mod manager_op {
    /// Enables a disabled plugin (loads it first when it is not loaded).
    pub const ENABLE: u32 = 1;
    /// Disables a plugin and the plugins that need it.
    pub const DISABLE: u32 = 2;
    /// Loads a plugin, and the plugins that need it, anew from disk.
    pub const RELOAD: u32 = 3;
    /// Loads and enables a plugin file that is not loaded yet.
    pub const LOAD: u32 = 4;
}

/// A finished restart.
#[derive(Debug)]
pub struct RestartDone {
    /// The id of the restarted plugin.
    pub plugin: String,
    /// `Err` with the reason when the plugin failed to load or enable; it is disabled then.
    pub result: Result<(), String>,
    /// From the start of the restart to the end of `enable`.
    pub elapsed: Duration,
}

/// The state of the running restart.
#[derive(Default)]
pub(crate) struct Restart {
    /// Set when the background `load` returned; read once per tick.
    loaded: AtomicBool,
    running: CheckedMutex<Option<Running>>,
}

impl Restart {
    /// The local index of the plugin that is being restarted, and for how long.
    pub(crate) fn reloading(&self) -> Option<(u32, Duration)> {
        self.running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|r| (r.plugin.local, r.started.elapsed()))
    }

    #[cfg(test)]
    pub(crate) fn begin_for_test(&self, plugin: Arc<Plugin>, started: Instant) {
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) = Some(Running {
            plugin,
            started,
            status: None,
        });
    }

    #[cfg(test)]
    pub(crate) fn end_for_test(&self) {
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

struct Running {
    plugin: Arc<Plugin>,
    started: Instant,
    /// The status of `load` once it returned.
    status: Option<Status>,
}

impl Inner {
    /// Drops what a restarted plugin registered; its generators and populators stay.
    fn drop_registrations(&self, local: u32) {
        if let Some(plugin) = self.plugin(local) {
            crate::hang_report::remove_plugin(plugin.abi_id);
            if let Some(server) = self.server() {
                server.plugin_disabled(plugin.id());
            }
        }
        self.events.remove_plugin(self, local);
        self.packets.forget_plugin(local);
        self.translations_of_restarted(local);
        self.tasks.drop_plugin(self, local);
        self.clicks.drop_plugin(local);
        self.services
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|s| s.plugin != local);
        self.contracts.remove_plugin(self, local);
        self.channels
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
        drop(permission);
        self.commands.drop_plugin(local);
    }
}

impl PluginHost {
    /// The folder the plugins are loaded from.
    pub fn dir(&self) -> &std::path::Path {
        &self.inner.dir
    }

    /// The id of the enabled plugin that offers [`MANAGER_SERVICE`], if any.
    pub fn plugin_manager(&self) -> Option<String> {
        let local = self.manager_table().map(|(local, _)| local)?;
        self.inner.plugin(local).map(|p| p.id().to_owned())
    }

    fn manager_table(&self) -> Option<(u32, ManagerTable)> {
        let services = self
            .inner
            .services
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let service = services
            .iter()
            .find(|s| s.name == MANAGER_SERVICE && s.version >= 1)?;
        let plugin = self.inner.plugin(service.plugin)?;
        if !plugin.enabled.load(Ordering::Acquire) {
            return None;
        }
        // SAFETY: the plugin offers a table of this layout under this name and version; the
        // size is checked before the function is read.
        let size = unsafe { service.table.0.cast::<u32>().read() };
        if (size as usize) < size_of::<ManagerTable>() {
            return None;
        }
        // SAFETY: as above, the table is large enough.
        let table = unsafe { service.table.0.cast::<ManagerTable>().read() };
        Some((service.plugin, table))
    }

    /// Hands an operation of [`manager_op`] on the hosted plugin (or jar file) `name` to the
    /// plugin manager; the manager answers `sender` itself.
    ///
    /// # Errors
    /// When no plugin offers the manager or it refused the request.
    pub fn manage(&self, op: u32, name: &str, sender: &Sender) -> Result<(), String> {
        let (local, table) = self
            .manager_table()
            .ok_or("no plugin manages plugins on this server")?;
        let plugin = self
            .inner
            .plugin(local)
            .ok_or("the plugin manager is gone")?;
        let raw_sender = crate::commands::encode_sender(&self.inner, sender);
        let request = ManagerRequest {
            size: abi::size_of::<ManagerRequest>(),
            op,
            name: abi::Str::new(name),
            sender: &raw const raw_sender,
        };
        // SAFETY: the plugin's function with a request that lives for the call.
        let result = plugin.call("the plugin manager", || unsafe {
            (table.run)(&raw const request)
        });
        if result == status::OK {
            Ok(())
        } else {
            Err(format!("the plugin manager refused it (status {result})"))
        }
    }

    /// Starts a restart of plugin `id` on the global owner: disables it and drops its
    /// registrations now and loads it again on a background thread; [`Self::finish_restart`]
    /// enables it once that is done. Callers rebuild their command tree after the restart.
    ///
    /// # Errors
    /// When there is no such enabled plugin or a restart is running.
    pub fn restart(&self, id: &str, worlds: &mut dyn GlobalWorlds) -> Result<(), String> {
        let inner = &self.inner;
        let plugin = inner
            .plugins
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|p| p.id() == id)
            .cloned()
            .ok_or_else(|| format!("no plugin {id}"))?;
        if !plugin.enabled.load(Ordering::Acquire) {
            return Err(format!("plugin {id} is disabled"));
        }
        // The restart is claimed under the lock and the lock released before the plugin runs:
        // its `disable` may call back into the host (a second restart is refused, not waited
        // for). `finish_restart` takes it only once `load` returned.
        {
            let mut running = inner
                .restart
                .running
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if running.is_some() {
                return Err("a reload is running already".into());
            }
            *running = Some(Running {
                plugin: Arc::clone(&plugin),
                started: hybrid_platform::time::now(),
                status: None,
            });
        }
        inner.withhold_names(&plugin);
        worlds.lend();
        inner.plugin_state(&plugin, false);
        {
            let mut ctx = context::CallCtx::lifecycle(worlds, &plugin);
            log::info!("Disabling plugin {id} for a reload");
            plugin.call("disable", || {
                context::open_call(&mut ctx, |raw| {
                    // SAFETY: validated entry; the context lives for the call.
                    unsafe { (plugin.info.disable)(raw) }
                })
            });
        }
        plugin.stop("it is being reloaded");
        inner.drop_registrations(plugin.local);
        inner.restarting.store(plugin.local + 1, Ordering::Release);
        let host = Arc::clone(inner);
        let job = move || {
            // SAFETY: the host table is static; `load` is the validated entry.
            let status = plugin.call_always("load", || unsafe { plugin.info.load(plugin.abi_id) });
            if let Some(r) = host
                .restart
                .running
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_mut()
            {
                r.status = Some(status);
            }
            host.restart.loaded.store(true, Ordering::Release);
        };
        match inner.server() {
            Some(server) => server.spawn_background(Box::new(job)),
            None => job(),
        }
        Ok(())
    }

    /// Ends a restart whose `load` returned: enables the plugin on the global owner. Call once
    /// per tick from the global phase; one atomic load while no restart waits.
    pub fn finish_restart(&self, worlds: &mut dyn GlobalWorlds) -> Option<RestartDone> {
        let inner = &self.inner;
        if !inner.restart.loaded.swap(false, Ordering::AcqRel) {
            return None;
        }
        let running = inner
            .restart
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        inner.restarting.store(0, Ordering::Release);
        let plugin = running.plugin;
        let id = plugin.id().to_owned();
        let loaded = running.status.unwrap_or(status::ERROR);
        let result = if loaded == status::OK {
            plugin.set_stopped(None);
            plugin.enabled.store(true, Ordering::Release);
            worlds.lend();
            let mut ctx = context::CallCtx::lifecycle(worlds, &plugin);
            let enabled = plugin.call("enable", || {
                context::open_call(&mut ctx, |raw| {
                    // SAFETY: validated entry; the context lives for the call.
                    unsafe { (plugin.info.enable)(raw) }
                })
            });
            if enabled == status::OK {
                log::info!(
                    "{} plugin {} {}",
                    crate::console::success("Enabled"),
                    crate::console::name(&id),
                    plugin.manifest.version
                );
                drop(ctx);
                inner.plugin_state(&plugin, true);
                inner.release_names(&plugin.key());
                Ok(())
            } else {
                Err(format!("enabling it failed (status {enabled})"))
            }
        } else {
            Err(format!("loading it failed (status {loaded})"))
        };
        if let Err(e) = &result {
            log::error!("Reloading plugin {id} failed: {e}; it is disabled");
            plugin.stop(e.clone());
            inner.drop_registrations(plugin.local);
        }
        Some(RestartDone {
            plugin: id,
            result,
            elapsed: running.started.elapsed(),
        })
    }
}
