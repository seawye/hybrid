//! The plugin events of a digging or building player (`BLOCK_DAMAGE`, `BLOCK_DAMAGE_ABORT`,
//! `BLOCK_BREAK_PROGRESS`, `BLOCK_CAN_BUILD`), fired only when a plugin listens, and the spawn
//! protection message.

use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;
use hybrid_protocol::packets::play::serverbound::Hand;

use super::{PlayContext, held};
use crate::hooks::EventKind;
use crate::sink::PacketSink;

/// Fires a block event of a digging player when a plugin listens: the event after the handlers.
fn dig_event(
    ctx: &mut PlayContext<'_>,
    kind: crate::hooks::EventKind,
    pos: BlockPos,
    fill: impl FnOnce(&mut crate::hooks::Event),
) -> Option<crate::hooks::Event> {
    if !ctx.hooks.wants(kind) {
        return None;
    }
    let mut ev = crate::hooks::Event {
        player: ctx.actor.uuid,
        entity: ctx.actor.uuid,
        pos,
        state: Some(ctx.level.block(pos)),
        ..crate::hooks::Event::new(kind)
    };
    fill(&mut ev);
    if matches!(
        kind,
        EventKind::BlockDamage | EventKind::BlockDamageAbort | EventKind::BlockCanBuild
    ) {
        ctx.lend_event(&mut ev);
    } else {
        ctx.hooks.event(ctx.hook_world(), &mut ev);
    }
    Some(ev)
}

/// `BLOCK_BREAK_PROGRESS` (Paper's `BlockBreakProgressUpdateEvent`).
pub(super) fn progress(ctx: &mut PlayContext<'_>, pos: BlockPos, progress: f32) {
    dig_event(ctx, EventKind::BlockBreakProgress, pos, |ev| {
        ev.amount = f64::from(progress.min(1.0));
    });
}

/// `BLOCK_DAMAGE` (Bukkit's `BlockDamageEvent`) as a dig starts: the progress to go on with
/// (a plugin may make it break at once), `None` when cancelled (the dig does not start).
pub(super) fn damage(
    ctx: &mut PlayContext<'_>,
    pos: BlockPos,
    direction: u8,
    progress: f32,
) -> Option<f32> {
    if !ctx.hooks.wants(EventKind::BlockDamage) {
        return Some(progress);
    }
    let item = crate::hooks::item_snbt(held(ctx, Hand::MainHand));
    let ev = dig_event(ctx, EventKind::BlockDamage, pos, |ev| {
        ev.cause = u32::from(direction % 6);
        ev.item = item;
        ev.flags = u32::from(progress >= 1.0);
    })?;
    match (ev.cancelled, ev.flags & 1 != 0) {
        (true, _) => None,
        (false, true) => Some(progress.max(1.0)),
        (false, false) => Some(progress),
    }
}

/// `BLOCK_DAMAGE_ABORT` (Paper's `BlockDamageAbortEvent`).
pub(super) fn abort(ctx: &mut PlayContext<'_>, pos: BlockPos) {
    if !ctx.hooks.wants(EventKind::BlockDamageAbort) {
        return;
    }
    let item = crate::hooks::item_snbt(held(ctx, Hand::MainHand));
    dig_event(ctx, EventKind::BlockDamageAbort, pos, |ev| {
        ev.item = item;
    });
}

/// `BLOCK_CAN_BUILD` (Bukkit's `BlockCanBuildEvent`): whether `state` may be placed at
/// `target`; plugins may allow or deny what the rules decided (`buildable`).
pub(super) fn can_build(
    ctx: &mut PlayContext<'_>,
    target: BlockPos,
    state: BlockState,
    hand: u32,
    buildable: bool,
) -> Option<bool> {
    dig_event(ctx, EventKind::BlockCanBuild, target, |ev| {
        ev.state = Some(state);
        ev.cause = hand;
        ev.flags = u32::from(buildable);
    })
    .map(|ev| ev.flags & 1 != 0)
}

/// The `build.spawn_protection` message of a denied place or break at `pos`.
pub(super) fn spawn_protection_message(sink: &dyn PacketSink, pos: BlockPos) {
    use hybrid_protocol::text::{Arg, Color, Component, NamedColor};
    sink.send(
        &hybrid_protocol::packets::play::clientbound::SystemChat {
            content: Component::translatable_args(
                "build.spawn_protection",
                vec![Arg::String(format!("{}, {}, {}", pos.x, pos.y, pos.z))],
            )
            .color(Color::Named(NamedColor::Red)),
            overlay: true,
        },
    );
}
