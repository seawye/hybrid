//! `hybrid.server`: the host side of [`hybrid_abi::server`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::server::*;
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

hybrid_abi::hybrid_server!(crate::api::generate::host_interface {
    global ServerGlobal, read ServerRead, write ServerWrite, host ServerHost;
});

impl ServerHost for crate::api::HostCall<'_> {
    fn save_players_now(
        &self,
        ctx: &mut crate::context::CallCtx<'_, '_>,
    ) -> crate::api::Result<()> {
        ctx.exclusive()?
            .save_players_now()
            .map_err(crate::api::Error::from)
    }
}
