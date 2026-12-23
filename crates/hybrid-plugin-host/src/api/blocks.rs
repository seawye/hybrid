//! `hybrid.blocks`: the host side of [`hybrid_abi::blocks`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::blocks::*;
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

hybrid_abi::hybrid_blocks!(crate::api::generate::host_interface {
    global BlocksGlobal, read BlocksRead, write BlocksWrite, host BlocksHost;
});

/// `blocks.set`. On a view that queues it ([`super::write_behind`]), the change answers at once
/// whether the block changes: whether the state it has after the writes queued before differs.
pub(crate) fn set_or_queue(
    raw: Ctx,
    world: WorldHandle,
    pos: BlockPos,
    state: BlockState,
    mode: u32,
) -> super::Result<bool> {
    use super::write_behind::{Aspect, QueuedWrite, Seen};
    let mut changed = false;
    super::write_or_queue(
        raw,
        super::Subject::Block(world, pos),
        |w| BlocksWrite::set(w, world, pos, state, mode),
        |_, w| {
            let aspect = Aspect::block(pos);
            let now = match queued_state(w, &aspect) {
                Some(state) => state,
                None => BlocksRead::get(w, world, pos)?,
            };
            let write: QueuedWrite = Box::new(move |w: &mut dyn super::World| {
                BlocksWrite::set(w, world, pos, state, mode).map(drop)
            });
            Ok((
                now != state,
                (None, vec![(aspect, Seen::Block(state))], write),
            ))
        },
        |answer| {
            changed = answer;
            Ok(())
        },
    )?;
    Ok(changed)
}

/// `blocks.destroy`. On a view that queues it ([`super::write_behind`]), the block answers at
/// once whether it changes: whether the state it has after the writes queued before differs
/// from the fluid it becomes (air does not change). It takes the block: the write applies only
/// while the block is as it was.
pub(crate) fn destroy_or_queue(
    raw: Ctx,
    world: WorldHandle,
    pos: BlockPos,
    tool: ItemStack,
    breaker: Uuid,
    flags: u32,
) -> super::Result<bool> {
    use super::write_behind::{Aspect, QueuedWrite, Seen, Take};
    let mut changed = false;
    super::write_or_queue(
        raw,
        super::Subject::Block(world, pos),
        |w| BlocksWrite::destroy(w, world, pos, tool, breaker, flags),
        |args, w| {
            let aspect = Aspect::block(pos);
            let now = match queued_state(w, &aspect) {
                Some(state) => state,
                None => BlocksRead::get(w, world, pos)?,
            };
            let after = w.destroyed(now).ok_or_else(super::Error::wrong_owner)?;
            let tool = args.stack(tool)?;
            let write: QueuedWrite = Box::new(move |w: &mut dyn super::World| {
                BlocksWrite::destroy(w, world, pos, tool.handle(), breaker, flags).map(drop)
            });
            let queued = (
                Some(Take::Block(world, pos)),
                vec![(aspect, Seen::Block(after))],
                write,
            );
            Ok((after != now, queued))
        },
        |answer| {
            changed = answer;
            Ok(())
        },
    )?;
    Ok(changed)
}

/// The state a queued write gives the block of `aspect`, if one does.
fn queued_state(w: &dyn super::World, aspect: &super::write_behind::Aspect) -> Option<BlockState> {
    w.write_behind()?
        .seen(aspect, |seen| match seen {
            super::write_behind::Seen::Block(state) => Some(*state),
            _ => None,
        })
        .flatten()
}

/// `blocks.dispense`. On a view that queues it ([`super::write_behind`]), it answers at once
/// whether the block dispenses (a dispenser or dropper, as the state after the writes queued
/// before gives it); it dispenses at the apply point from what the block holds then.
pub(crate) fn dispense_or_queue(
    raw: Ctx,
    world: WorldHandle,
    pos: BlockPos,
) -> super::Result<bool> {
    let mut dispenses = false;
    super::write_or_queue(
        raw,
        super::Subject::Block(world, pos),
        |w| BlocksWrite::dispense(w, world, pos),
        |_, w| {
            let aspect = super::write_behind::Aspect::block(pos);
            let now = match queued_state(w, &aspect) {
                Some(state) => state,
                None => BlocksRead::get(w, world, pos)?,
            };
            let answer = w.dispenses(now).ok_or_else(super::Error::wrong_owner)?;
            let write: super::write_behind::QueuedWrite =
                Box::new(move |w: &mut dyn super::World| {
                    BlocksWrite::dispense(w, world, pos).map(drop)
                });
            Ok((answer, (None, Vec::new(), write)))
        },
        |answer| {
            dispenses = answer;
            Ok(())
        },
    )?;
    Ok(dispenses)
}
