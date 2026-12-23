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

use super::write_behind;

impl EntitiesHost for crate::api::HostCall<'_> {
    fn move_now(
        &self,
        ctx: &mut crate::context::CallCtx<'_, '_>,
        entity: Uuid,
        to: &Location,
        flags: u32,
    ) -> crate::api::Result<()> {
        super::players::transfer_worlds(ctx)?
            .move_entity_now(entity.to_u128(), to, flags)
            .map_err(crate::api::Error::from)
    }

    fn watch_removal(&self, entity: Uuid, watch: bool) -> crate::api::Result<()> {
        if self
            .inner
            .events
            .removal_watch
            .set(self.plugin.local, entity.to_u128(), watch)
        {
            Ok(())
        } else {
            Err(crate::api::Error::new(
                hybrid_abi::status::ERROR,
                "too many entities have their removal watched",
            ))
        }
    }
}

pub(crate) fn set_property(raw: Ctx, entity: Uuid, prop: u32, value: &Value) -> super::Result<()> {
    let subject = super::Subject::Entity(entity);
    let queue = |args: &write_behind::keep::CallArgs,
                 _: &dyn super::World|
     -> super::Result<((), write_behind::Queued)> {
        let seen = write_behind::overlay::seen_of_set(entity, prop, value);
        let kept = write_behind::keep::Keep::keep(value, args)?;
        let write: write_behind::QueuedWrite = Box::new(move |world: &mut dyn super::World| {
            EntitiesWrite::set(world, entity, prop, &write_behind::keep::Keep::lend(&kept))
        });
        Ok(((), (None, seen, write)))
    };
    if prop != prop::PLAYER_GAME_MODE {
        return super::write_or_queue(
            raw,
            subject,
            |world| EntitiesWrite::set(world, entity, prop, value),
            queue,
            Ok,
        );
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
        super::on_owner_or_queue(
            ctx,
            &subject,
            |world| EntitiesWrite::set(world, entity, prop, value),
            queue,
        )
    })
}

/// `entities.spawn`. On a view that queues it ([`write_behind`]), the spawn answers the UUID it
/// gives the entity at once: the one its data names, or a new one the world draws now and
/// puts into its data.
pub(crate) fn spawn_or_draft(
    raw: Ctx,
    world: WorldHandle,
    spec: &SpawnSpec,
) -> super::Result<Uuid> {
    write_behind::draft_or_queue(
        raw,
        super::Subject::World(world),
        |w| EntitiesWrite::spawn(w, world, spec),
        |args, w| {
            let (entity, kept) = kept_spawn(args, spec, || {
                w.new_uuid().ok_or_else(super::Error::wrong_owner)
            })?;
            let write: write_behind::QueuedWrite = Box::new(move |w: &mut dyn super::World| {
                EntitiesWrite::spawn(w, world, &write_behind::keep::Keep::lend(&kept)).map(drop)
            });
            Ok((entity, None, write))
        },
    )
}

/// `entities.spawn_prepared`, queued as [`spawn_or_draft`]: the spec names the UUID.
pub(crate) fn spawn_prepared_or_draft(
    raw: Ctx,
    world: WorldHandle,
    draft: u64,
    spec: &SpawnSpec,
) -> super::Result<Uuid> {
    write_behind::draft_or_queue(
        raw,
        super::Subject::World(world),
        |w| EntitiesWrite::spawn_prepared(w, world, draft, spec),
        |args, _| {
            let (entity, kept) = kept_spawn(args, spec, || {
                Err(super::Error::invalid("the spawn spec names no UUID"))
            })?;
            let write: write_behind::QueuedWrite = Box::new(move |w: &mut dyn super::World| {
                let spec = write_behind::keep::Keep::lend(&kept);
                EntitiesWrite::spawn_prepared(w, world, draft, &spec).map(drop)
            });
            Ok((entity, None, write))
        },
    )
}

/// `entities.drop_slot`, queued as [`spawn_or_draft`]. It takes from the player's slot: the
/// write checks at its apply point that the slot is as it was.
pub(crate) fn drop_slot_or_draft(
    raw: Ctx,
    player: Uuid,
    slot: u32,
    expected: ItemStack,
    count: u32,
    spec: &SpawnSpec,
) -> super::Result<Uuid> {
    write_behind::draft_or_queue(
        raw,
        super::Subject::Entity(player),
        |w| EntitiesWrite::drop_slot(w, player, slot, expected, count, spec),
        |args, w| {
            let (entity, kept) = kept_spawn(args, spec, || {
                w.new_uuid().ok_or_else(super::Error::wrong_owner)
            })?;
            let stack = args.stack(expected)?;
            let inventory = hybrid_abi::inventories::Holder {
                size: hybrid_abi::size_of::<hybrid_abi::inventories::Holder>(),
                kind: hybrid_abi::inventories::holder::ENTITY,
                entity: player,
                pos: BlockPos { x: 0, y: 0, z: 0 },
                world: WorldHandle {
                    index: 0,
                    generation: 0,
                },
                container: 0,
            };
            let take = write_behind::Take::Slots(inventory, slot, 1);
            let write: write_behind::QueuedWrite = Box::new(move |w: &mut dyn super::World| {
                let spec = write_behind::keep::Keep::lend(&kept);
                EntitiesWrite::drop_slot(w, player, slot, stack.handle(), count, &spec).map(drop)
            });
            Ok((entity, Some(take), write))
        },
    )
}

/// A copy of the spawn `spec` that names its entity's UUID: the one its data names, or
/// `new`'s put into its data.
fn kept_spawn(
    args: &write_behind::keep::CallArgs,
    spec: &SpawnSpec,
    new: impl FnOnce() -> super::Result<Uuid>,
) -> super::Result<(Uuid, write_behind::keep::KeptSpawn)> {
    if (spec.size as usize) < size_of::<SpawnSpec>() {
        return Err(super::Error::invalid("the spawn spec is too small"));
    }
    let mut kept: write_behind::keep::KeptSpawn = write_behind::keep::Keep::keep(spec, args)?;
    let (entity, nbt) = with_uuid(std::mem::take(&mut kept.nbt), new)?;
    kept.nbt = nbt;
    Ok((entity, kept))
}

/// The UUID the summon data `nbt` (SNBT) names, or `new`'s put into it.
fn with_uuid(
    nbt: String,
    new: impl FnOnce() -> super::Result<Uuid>,
) -> super::Result<(Uuid, String)> {
    let data = if nbt.trim().is_empty() {
        hybrid_nbt::Compound::new()
    } else {
        hybrid_nbt::snbt::parse_compound(&nbt)
            .map_err(|e| super::Error::invalid(format!("bad SNBT: {e}")))?
    };
    if let Some(given) = data.get_uuid("UUID") {
        return Ok((Uuid::from_u128(given), nbt));
    }
    let uuid = new()?;
    let [a, b, c, d] = hybrid_nbt::uuid::to_ints(uuid.to_u128());
    let tag = format!("UUID:[I;{a},{b},{c},{d}]");
    let nbt = match nbt.trim_start().strip_prefix('{') {
        Some(rest) if !data.is_empty() => format!("{{{tag},{rest}"),
        _ => format!("{{{tag}}}"),
    };
    Ok((uuid, nbt))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_spawn_names_its_uuid_in_its_data() {
        let new = || Ok(Uuid::from_u128(5));
        let (uuid, nbt) = with_uuid(String::new(), new).expect("empty");
        assert_eq!(uuid.to_u128(), 5);
        assert_eq!(nbt, "{UUID:[I;0,0,0,5]}");
        let (_, nbt) = with_uuid(" {}".to_owned(), new).expect("empty compound");
        assert_eq!(nbt, "{UUID:[I;0,0,0,5]}");
        let (_, nbt) = with_uuid(" {NoAI:1b}".to_owned(), new).expect("data");
        assert_eq!(nbt, "{UUID:[I;0,0,0,5],NoAI:1b}");
        let given = "{UUID:[I;0,0,0,9],NoAI:1b}".to_owned();
        let (uuid, nbt) = with_uuid(given.clone(), new).expect("given");
        assert_eq!((uuid.to_u128(), nbt), (9, given));
        assert!(with_uuid("{NoAI:".to_owned(), new).is_err());
    }
}
