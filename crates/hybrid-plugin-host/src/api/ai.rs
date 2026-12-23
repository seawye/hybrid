//! `hybrid.ai`: the host side of [`hybrid_abi::ai`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::ai::*;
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

hybrid_abi::hybrid_ai!(crate::api::generate::host_interface {
    global AiGlobal, read AiRead, write AiWrite, host AiHost;
});

/// `ai.spawn_npc`, queued as [`super::entities::spawn_or_draft`]: the NPC's UUID is the one
/// the spec names, or a new one the world draws now.
pub(crate) fn spawn_npc_or_draft(
    raw: Ctx,
    world: WorldHandle,
    spec: &NpcSpec,
) -> super::Result<Uuid> {
    use super::write_behind::{self, keep::Keep};
    write_behind::draft_or_queue(
        raw,
        super::Subject::World(world),
        |w| AiWrite::spawn_npc(w, world, spec),
        |args, w| {
            if (spec.size as usize) < size_of::<NpcSpec>() {
                return Err(super::Error::invalid("the NPC spec is too small"));
            }
            let mut kept = spec.keep(args)?;
            if kept.uuid.to_u128() == 0 {
                kept.uuid = w.new_uuid().ok_or_else(super::Error::wrong_owner)?;
            }
            let entity = kept.uuid;
            let write: write_behind::QueuedWrite = Box::new(move |w: &mut dyn super::World| {
                AiWrite::spawn_npc(w, world, &NpcSpec::lend(&kept)).map(drop)
            });
            Ok((entity, None, write))
        },
    )
}
