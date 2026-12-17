//! `hybrid.commands`: the host side of [`hybrid_abi::commands`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the types of the definition"
)]
use hybrid_abi::commands::*;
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

hybrid_abi::hybrid_commands!(crate::api::generate::host_interface {
    global CommandsGlobal, read CommandsRead, write CommandsWrite, host CommandsHost;
});

use std::sync::PoisonError;

use hybrid_abi::status;

use crate::Inner;
use crate::api::{Error, HostCall, Result};

/// The longest permission node in bytes.
const MAX_NODE: usize = 256;

impl Inner {
    /// Registers who has a permission node when no provider decides.
    pub(crate) fn register_permission(&self, node: &str, fallback: u32) -> Result<()> {
        if node.is_empty() || node.len() > MAX_NODE {
            return Err(Error::invalid("a permission node has 1 to 256 bytes"));
        }
        if fallback > permission_default::NOT_OP {
            return Err(Error::invalid("unknown permission default"));
        }
        self.permission_defaults
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(node.to_owned(), fallback);
        Ok(())
    }
}

impl CommandsHost for HostCall<'_> {
    fn add(&self, spec: &CommandSpec) -> Result<()> {
        // Also after `load`: the server adds the tree in its next tick.
        if !self.inner.may_register(self.plugin) && !self.inner.is_running() {
            return Err(Error::wrong_phase());
        }
        self.inner.commands.register(self.inner, self.plugin, spec)
    }

    fn register_permission(&self, node: &str, fallback: u32) -> Result<()> {
        self.inner.register_permission(node, fallback)
    }

    fn has_permission(&self, player: Uuid, node: &str) -> Result<bool> {
        let server = self.inner.server().ok_or_else(Error::wrong_phase)?;
        let player = player.to_u128();
        let operator = server.is_operator(player);
        Ok(crate::permissions::has_permission(
            self.inner, player, node, operator, None,
        ))
    }

    fn remove(&self, name: &str) -> Result<bool> {
        Ok(self.inner.commands.remove(self.plugin.local, name))
    }
}

/// Unused: keeps the status module named for the definition's documentation.
const _: i32 = status::OK;
