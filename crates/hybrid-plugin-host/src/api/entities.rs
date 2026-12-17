//! `hybrid.entities`: the host side of [`hybrid_abi::entities`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::entities::*;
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

hybrid_abi::hybrid_entities!(crate::api::generate::host_interface {
    global EntitiesGlobal, read EntitiesRead, write EntitiesWrite, host EntitiesHost;
});

pub(crate) fn set_property(raw: Ctx, entity: Uuid, prop: u32, value: &Value) -> super::Result<()> {
    let subject = super::Subject::Entity(entity);
    if prop != prop::PLAYER_GAME_MODE {
        return super::write(raw, subject, |world| {
            EntitiesWrite::set(world, entity, prop, value)
        });
    }
    super::with_context(raw, |ctx| {
        ctx.plugin
            .writes
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if let Some(result) = ctx
            .worlds
            .as_deref_mut()
            .and_then(|w| w.change_mode(entity.to_u128(), value))
        {
            return result.map_err(super::Error::from);
        }
        super::on_owner(ctx, &subject, true, |world| {
            EntitiesWrite::set(world, entity, prop, value)
        })
    })
}
