//! `hybrid.menu_targets`: the host side of [`hybrid_abi::menu_targets`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::menu_targets::*;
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

hybrid_abi::hybrid_menu_targets!(crate::api::generate::host_interface {
    global MenuTargetsGlobal, read MenuTargetsRead, write MenuTargetsWrite, host MenuTargetsHost;
});

impl MenuTargetsHost for crate::api::HostCall<'_> {
    fn close_remote(
        &self,
        ctx: &mut crate::context::CallCtx<'_, '_>,
        player: Uuid,
        session: u64,
    ) -> crate::api::Result<bool> {
        let worlds = ctx
            .worlds
            .as_deref_mut()
            .ok_or_else(crate::api::Error::wrong_owner)?;
        Ok(worlds.close_remote(player.to_u128(), session))
    }

    fn open_remote(
        &self,
        ctx: &mut crate::context::CallCtx<'_, '_>,
        player: Uuid,
        target: &MenuTarget,
        name: &str,
        title: crate::Text<'_>,
    ) -> crate::api::Result<u32> {
        use crate::api::Error;
        if target.size < hybrid_abi::size_of::<MenuTarget>()
            || target.session == 0
            || title.as_str().len() > 32768
            || name.len() > 128
        {
            return Err(Error::invalid("invalid remote menu target"));
        }
        let worlds = ctx.worlds.as_deref_mut().ok_or_else(Error::wrong_owner)?;
        let server = self.inner.server().ok_or_else(Error::wrong_phase)?;
        let handle = crate::api::world_handle(server.api(), target.world.index);
        if handle.generation != target.world.generation {
            return Err(Error::wrong_owner());
        }
        worlds
            .open_remote(player.to_u128(), target, name, title)
            .map_err(Error::from)
    }
}
