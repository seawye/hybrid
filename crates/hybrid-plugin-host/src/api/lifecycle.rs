//! `hybrid.lifecycle`: the host side of [`hybrid_abi::lifecycle`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the types of the definition"
)]
use hybrid_abi::lifecycle::*;
#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::{
    Aabb, BlockBox, BlockPos, BlockState, Bool, Bytes, Ctx, DataValue, Each, In, InOut, ItemStack,
    Items, ItemsMut, Key, Location, Opt, Owner, PluginId, Ptr, Str, Text, Uuid, Value, Vec3,
    WorldHandle,
};

hybrid_abi::hybrid_lifecycle!(crate::api::generate::host_interface {
    global LifecycleGlobal, read LifecycleRead, write LifecycleWrite, host LifecycleHost;
});

use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use crate::api::{Error, HostCall, Result};
use crate::{Inner, Plugin, Service, Shared};

/// The longest service name in bytes.
const MAX_SERVICE_NAME: usize = 256;

impl Inner {
    /// Offers a service of `plugin`, replacing its earlier offer of that name.
    pub(crate) fn provide_service(
        &self,
        plugin: &Plugin,
        name: &str,
        version: u32,
        table: *const std::ffi::c_void,
    ) -> Result<()> {
        if name.is_empty() || name.len() > MAX_SERVICE_NAME {
            return Err(Error::invalid("a service name has 1 to 256 bytes"));
        }
        if table.is_null() {
            return Err(Error::invalid("the service table is null"));
        }
        let mut services = self
            .services
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        services.retain(|s| !(s.plugin == plugin.local && s.name == name));
        services.push(Service {
            plugin: plugin.local,
            name: name.to_owned(),
            version,
            table: Shared(table.cast_mut()),
        });
        Ok(())
    }

    /// Withdraws a service `plugin` offered.
    pub(crate) fn withdraw_service(&self, plugin: &Plugin, name: &str) {
        self.services
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|s| !(s.plugin == plugin.local && s.name == name));
    }

    /// The newest offer of a service by an enabled plugin: its version and table.
    pub(crate) fn find_service(&self, name: &str) -> Result<(u32, *const std::ffi::c_void)> {
        let services = self.services.read().unwrap_or_else(PoisonError::into_inner);
        services
            .iter()
            .rev()
            .find(|s| {
                s.name == name
                    && self
                        .plugin(s.plugin)
                        .is_some_and(|p| p.enabled.load(Ordering::Acquire))
            })
            .map(|s| (s.version, s.table.0.cast_const()))
            .ok_or_else(|| Error::not_found(format!("no plugin offers the service {name}")))
    }
}

impl LifecycleHost for HostCall<'_> {
    fn data_dir(&self) -> Result<String> {
        Ok(self.plugin.data_dir.to_string_lossy().into_owned())
    }

    fn plugins(&self, out: &mut dyn FnMut(&PluginEntry)) -> Result<()> {
        let plugins = self
            .inner
            .plugins
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for plugin in plugins.iter().filter(|p| p.enabled.load(Ordering::Acquire)) {
            out(&PluginEntry {
                size: hybrid_abi::size_of::<PluginEntry>(),
                id: Str::new(plugin.id()),
                version: Str::new(&plugin.manifest.version),
            });
        }
        Ok(())
    }

    fn provide_service(&self, name: &str, version: u32, table: Ptr) -> Result<()> {
        self.inner
            .provide_service(self.plugin, name, version, table)
    }

    fn withdraw_service(&self, name: &str) -> Result<()> {
        self.inner.withdraw_service(self.plugin, name);
        Ok(())
    }

    fn find_service(&self, name: &str) -> Result<ServiceInfo> {
        let (version, table) = self.inner.find_service(name)?;
        Ok(ServiceInfo {
            size: hybrid_abi::size_of::<ServiceInfo>(),
            version,
            table,
        })
    }

    fn keep_awake(&self, awake: bool) -> Result<()> {
        self.plugin.keeps_awake.store(awake, Ordering::Relaxed);
        Ok(())
    }
}
