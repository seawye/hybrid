//! `hybrid.slots`: the host side of [`hybrid_abi::slots`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the types of the definition"
)]
use hybrid_abi::slots::*;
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

hybrid_abi::hybrid_slots!(crate::api::generate::host_interface {
    global SlotsGlobal, read SlotsRead, write SlotsWrite, host SlotsHost;
});

use std::ffi::c_void;
use std::sync::PoisonError;

use hybrid_abi::status;

use crate::api::{Error, HostCall, Result};
use crate::{Inner, PermissionCheck, PermissionProvider, Plugin, Shared};

impl Inner {
    /// Refuses a registration of a provider outside `load`; `Ok(false)` during a development
    /// reload, where the old build's provider stays until a restart.
    fn may_provide(&self, plugin: &Plugin, what: &str) -> Result<bool> {
        if self.is_reloading(plugin) {
            log::warn!(
                "[{}] a new {what} takes effect after a restart",
                plugin.id()
            );
            return Ok(false);
        }
        if !self.may_register(plugin) {
            return Err(Error::wrong_phase());
        }
        Ok(true)
    }

    /// Fills the `chunk-generator` slot.
    pub(crate) fn provide_generator(&self, plugin: &Plugin, spec: &GeneratorSpec) -> Result<()> {
        if !self.may_provide(plugin, "chunk generator")? {
            return Ok(());
        }
        if !plugin
            .manifest
            .provides
            .iter()
            .any(|p| p == "chunk-generator")
        {
            log::error!(
                "Plugin {} provides a chunk generator but does not declare it: add \
                 provides = [\"chunk-generator\"] to its plugin.toml",
                plugin.id()
            );
            return Err(Error::new(status::UNSUPPORTED, "the slot is not declared"));
        }
        let mut slot = self
            .generator
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((other, _)) = slot.as_ref() {
            let other = self
                .plugin(*other)
                .map(|p| p.id().to_owned())
                .unwrap_or_default();
            log::error!(
                "Slot chunk-generator is already filled by plugin {other}; plugin {} cannot replace it",
                plugin.id()
            );
            return Err(Error::new(status::ERROR, "the slot is taken"));
        }
        *slot = Some((plugin.local, Shared(*spec)));
        Ok(())
    }

    /// Fills the `player-data` slot.
    pub(crate) fn provide_player_data(&self, plugin: &Plugin, spec: &PlayerDataSpec) -> Result<()> {
        if !self.may_provide(plugin, "player data store")? {
            return Ok(());
        }
        if !plugin.manifest.provides.iter().any(|p| p == "player-data") {
            log::error!(
                "Plugin {} provides a player data store but does not declare it: add \
                 provides = [\"player-data\"] to its plugin.toml",
                plugin.id()
            );
            return Err(Error::new(status::UNSUPPORTED, "the slot is not declared"));
        }
        let mut slot = self
            .player_data
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((other, _)) = slot.as_ref() {
            let other = self
                .plugin(*other)
                .map(|p| p.id().to_owned())
                .unwrap_or_default();
            log::error!(
                "Slot player-data is already filled by plugin {other}; plugin {} cannot replace it",
                plugin.id()
            );
            return Err(Error::new(status::ERROR, "the slot is taken"));
        }
        *slot = Some((plugin.local, Shared(*spec)));
        Ok(())
    }

    /// Adds a named generator.
    pub(crate) fn add_generator(
        &self,
        plugin: &Plugin,
        name: &str,
        spec: &GeneratorSpec,
    ) -> Result<()> {
        if !self.may_provide(plugin, &format!("generator {name}"))? {
            return Ok(());
        }
        if !crate::generator::valid_generator_name(name) {
            return Err(Error::invalid(format!("{name:?} is no generator name")));
        }
        let mut named = self
            .named_generators
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((_, other, kept)) = named.iter_mut().find(|(n, _, _)| n == name) {
            // A restarted plugin registers its generator again: worlds that use it keep it.
            if *other == plugin.local && self.is_restarting(plugin) {
                *kept = Shared(*spec);
                return Ok(());
            }
            let other = self
                .plugin(*other)
                .map(|p| p.id().to_owned())
                .unwrap_or_default();
            log::error!(
                "Generator {name} is already registered by plugin {other}; plugin {} cannot \
                 register it too",
                plugin.id()
            );
            return Err(Error::new(status::ERROR, "the name is taken"));
        }
        named.push((name.to_owned(), plugin.local, Shared(*spec)));
        Ok(())
    }

    /// Adds a chunk populator.
    pub(crate) fn add_populator(&self, plugin: &Plugin, spec: &PopulatorSpec) -> Result<()> {
        if !self.may_provide(plugin, "chunk populator")? {
            return Ok(());
        }
        if !matches!(
            spec.stage,
            gen_stage::AFTER_SURFACE | gen_stage::AFTER_FEATURES
        ) {
            return Err(Error::invalid("invalid populator"));
        }
        self.populators
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((plugin.local, Shared(*spec)));
        Ok(())
    }

    /// Makes `plugin` the permission provider.
    pub(crate) fn set_permission_provider(
        &self,
        plugin: &Plugin,
        check: PermissionCheck,
        user: *mut c_void,
    ) -> Result<()> {
        if !self.may_register(plugin) {
            return Err(Error::wrong_phase());
        }
        let mut provider = self
            .permission
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(existing) = provider.as_ref()
            && existing.plugin != plugin.local
        {
            let other = self.plugin(existing.plugin).map(|p| p.id().to_owned());
            log::error!(
                "Plugin {} cannot become the permission provider: {} already is",
                plugin.id(),
                other.unwrap_or_default()
            );
            return Err(Error::new(
                status::ERROR,
                "another plugin is the permission provider",
            ));
        }
        *provider = Some(PermissionProvider {
            plugin: plugin.local,
            check,
            user: Shared(user),
        });
        Ok(())
    }
}

impl SlotsHost for HostCall<'_> {
    fn generator(&self, spec: &GeneratorSpec) -> Result<()> {
        // Records of plugins built before `biomes` end before it.
        let size = spec.size as usize;
        if size < std::mem::offset_of!(GeneratorSpec, biomes) {
            return Err(Error::invalid("the generator spec is too small"));
        }
        let spec = &GeneratorSpec {
            size: hybrid_abi::size_of::<GeneratorSpec>(),
            name: spec.name,
            flags: spec.flags,
            user: spec.user,
            create: spec.create,
            destroy: spec.destroy,
            steps: spec.steps,
            run_step: spec.run_step,
            biomes: if size >= std::mem::offset_of!(GeneratorSpec, populate) {
                spec.biomes
            } else {
                None
            },
            populate: if size >= std::mem::offset_of!(GeneratorSpec, populate_with_data) {
                spec.populate
            } else {
                None
            },
            populate_with_data: if size >= size_of::<GeneratorSpec>() {
                spec.populate_with_data
            } else {
                None
            },
        };
        if spec.flags & generator_flag::REPLACE != 0 {
            self.inner.provide_generator(self.plugin, spec)
        } else {
            // SAFETY: the plugin's string is valid for the call.
            let name = unsafe { crate::api::generate::str_arg(spec.name) }?;
            self.inner.add_generator(self.plugin, name, spec)
        }
    }

    fn populator(&self, spec: &PopulatorSpec) -> Result<()> {
        if (spec.size as usize) < size_of::<PopulatorSpec>() {
            return Err(Error::invalid("the populator spec is too small"));
        }
        self.inner.add_populator(self.plugin, spec)
    }

    fn permissions(&self, provider: PermissionFn, user: Ptr) -> Result<()> {
        self.inner.set_permission_provider(
            self.plugin,
            PermissionCheck::Plain(provider),
            user.cast_mut(),
        )
    }

    fn permissions_with_location(
        &self,
        provider: PermissionWithLocationFn,
        user: Ptr,
    ) -> Result<()> {
        self.inner.set_permission_provider(
            self.plugin,
            PermissionCheck::Located(provider),
            user.cast_mut(),
        )
    }

    fn player_data(&self, spec: &PlayerDataSpec) -> Result<()> {
        if (spec.size as usize) < size_of::<PlayerDataSpec>() {
            return Err(Error::invalid("the player data spec is too small"));
        }
        self.inner.provide_player_data(self.plugin, spec)
    }
}
