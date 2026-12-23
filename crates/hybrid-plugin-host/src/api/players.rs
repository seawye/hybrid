//! `hybrid.players`: the host side of [`hybrid_abi::players`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::players::*;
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

hybrid_abi::hybrid_players!(crate::api::generate::host_interface {
    global PlayersGlobal, read PlayersRead, write PlayersWrite, host PlayersHost;
});

/// The worlds a call may move players and entities between.
pub(super) fn transfer_worlds<'c, 'w>(
    ctx: &'c mut crate::context::CallCtx<'w, '_>,
) -> crate::api::Result<&'c mut (dyn crate::GlobalWorlds + 'w)> {
    if ctx.allow_transfer {
        ctx.worlds
            .as_deref_mut()
            .ok_or_else(crate::api::Error::wrong_owner)
    } else {
        ctx.exclusive()
    }
}

impl PlayersHost for crate::api::HostCall<'_> {
    fn click_callback(&self, spec: &ClickCallbackSpec) -> crate::api::Result<u64> {
        self.inner.clicks.register(self.plugin, spec)
    }

    fn move_now(
        &self,
        ctx: &mut crate::context::CallCtx<'_, '_>,
        player: Uuid,
        to: &Location,
    ) -> crate::api::Result<()> {
        transfer_worlds(ctx)?
            .move_player_now(player.to_u128(), to)
            .map_err(crate::api::Error::from)
    }
}
