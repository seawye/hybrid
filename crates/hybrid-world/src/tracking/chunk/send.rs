//! [`send_changes`]: Vanilla's `ServerEntity.sendChanges` and its pieces.

use hybrid_base::Vec3;
use hybrid_base::math::{java_round, pack_degrees};

use super::{FORCE_POS_INTERVAL, MIN_MOVE_SQR, Spans, SyncState, TELEPORT_DELAY, Tracked, sends};
use hybrid_data::entity::{EntityTypeId, ids as entity_ids};

use crate::entity::{CoreColumns, EntityFlags, EntityId, NetworkId, Rotation};
use crate::tracking::{EntityUpdate, PathStep, TrackerOutput, ViewerSpan};

/// The position sync of an entity with [`EntityFlags::POSITION_SYNC`].
#[inline]
pub(super) fn position_sync(
    entry: &mut Tracked,
    seen_by: &[EntityId],
    core: &CoreColumns,
    row: usize,
    flags: EntityFlags,
    out: &mut TrackerOutput,
) {
    // `syncPacketPositionCodec(x, y, z)` and `ClientboundEntityPositionSyncPacket.of` to the
    // tracking players, whether or not the update interval sends this tick.
    let pos = core.pos[row];
    let rot = core.rot[row];
    let span = TrackerOutput::seen_by_span(seen_by);
    let update = EntityUpdate::Sync {
        pos,
        velocity: core.velocity[row],
        y_rot: rot.y_rot,
        x_rot: rot.x_rot,
        y_head_rot: core.head_rot(row),
        on_ground: flags.contains(EntityFlags::ON_GROUND),
        step: None,
    };
    out.push(entry.id, entry.network_id, update, span);
    entry.sync.base = pos;
}

/// Living entities (`stepped`) track their path (`SteppedInterpolationTracker.updateTracking`):
/// counts the tick and returns `stepped`.
#[inline]
pub(super) fn count_step(sync: &mut SyncState, stepped: bool) -> bool {
    if stepped {
        sync.since_step = sync.since_step.saturating_add(1);
    }
    stepped
}

/// `getPositionPath` of a living entity: one step after the ticks since the last update,
/// then `clear`.
#[inline]
pub(super) fn take_step(
    sync: &mut SyncState,
    stepped: bool,
    flags: EntityFlags,
) -> Option<PathStep> {
    if !stepped {
        return None;
    }
    let step = (sync.since_step > 0).then_some(PathStep {
        ticks: sync.since_step,
        start_immediately: flags.contains(EntityFlags::HAS_IMPULSE),
    });
    sync.since_step = 0;
    step
}

/// What [`move_packet`] reads of the entity this tick.
#[derive(Clone, Copy)]
pub(super) struct Now {
    pub(super) pos: Vec3,
    pub(super) rot: Rotation,
    pub(super) on_ground: bool,
    pub(super) y_rot: i8,
    pub(super) x_rot: i8,
    pub(super) rot_changed: bool,
    /// The step of a living entity's path.
    pub(super) step: Option<PathStep>,
}

/// The movement packet of an entity that is neither a passenger nor a minecart with steps,
/// and whether it sends the position and the rotation.
#[inline]
pub(super) fn move_packet(
    sync: &mut SyncState,
    flags: EntityFlags,
    core: &CoreColumns,
    row: usize,
    send_pos: bool,
    now: Now,
) -> (Option<EntityUpdate>, bool, bool) {
    let Now {
        pos,
        rot,
        on_ground,
        y_rot,
        x_rot,
        rot_changed,
        step,
    } = now;
    let mut sent_pos = false;
    let mut sent_rot = false;
    let mut packet = None;
    let encode = |now: f64, base: f64| java_round(now * 4096.0) - java_round(base * 4096.0);
    let dx = encode(pos.x, sync.base.x);
    let dy = encode(pos.y, sync.base.y);
    let dz = encode(pos.z, sync.base.z);
    let short = |d: i64| i16::try_from(d).ok();
    let deltas = short(dx).zip(short(dy)).zip(short(dz));
    let sync_packet = || EntityUpdate::Sync {
        pos,
        velocity: core.velocity[row],
        y_rot: rot.y_rot,
        x_rot: rot.x_rot,
        y_head_rot: core.head_rot(row),
        on_ground,
        step,
    };
    if flags.contains(EntityFlags::PRECISE_POSITION)
        || sync.teleport_delay > TELEPORT_DELAY
        || sync.was_riding
        || sync.was_on_ground != on_ground
    {
        sync.was_on_ground = on_ground;
        sync.teleport_delay = 0;
        packet = Some(sync_packet());
        sent_pos = true;
        sent_rot = true;
    } else if send_pos {
        // `tryEncode` failed or `isFullPrecisionEncodingRequired`: the absolute position, the
        // ground flag and the teleport delay as they were.
        match deltas {
            Some(((dx, dy), dz))
                if !full_precision_required(core.kind[row], flags, pos, dx != 0, dz != 0) =>
            {
                packet = Some(if rot_changed {
                    sent_rot = true;
                    EntityUpdate::PosRot {
                        dx,
                        dy,
                        dz,
                        y_rot,
                        x_rot,
                        on_ground,
                        step,
                    }
                } else {
                    EntityUpdate::Pos {
                        dx,
                        dy,
                        dz,
                        on_ground,
                        step,
                    }
                });
            }
            _ => {
                packet = Some(sync_packet());
                sent_rot = true;
            }
        }
        sent_pos = true;
    } else if rot_changed {
        packet = Some(EntityUpdate::Rot {
            y_rot,
            x_rot,
            on_ground,
        });
        sent_rot = true;
    }
    (packet, sent_pos, sent_rot)
}

/// `ServerEntity.isFullPrecisionEncodingRequired`: an item that collided sends its absolute
/// position where a delta along the collision would lose precision.
#[inline]
fn full_precision_required(
    kind: EntityTypeId,
    flags: EntityFlags,
    pos: Vec3,
    has_dx: bool,
    has_dz: bool,
) -> bool {
    if kind != entity_ids::ITEM {
        return false;
    }
    #[allow(
        clippy::cast_precision_loss,
        reason = "Java's long to double conversion"
    )]
    let loses = |v: f64| (java_round(v * 4096.0) as f64) / 4096.0 - v != 0.0;
    (flags.contains(EntityFlags::VERTICAL_COLLISION)
        && (has_dx && loses(pos.x) || has_dz && loses(pos.z)))
        || (flags.contains(EntityFlags::HORIZONTAL_COLLISION)
            && (has_dx && loses(pos.z) || has_dz && loses(pos.x)))
}

/// `sendDirtyEntityData`: the data to its viewers, or noted as sent when there are none
/// (`packDirty` clears the dirty values without viewers too; a value that later changes back
/// is still sent to those who paired in between).
fn push_data(out: &mut TrackerOutput, id: EntityId, network_id: NetworkId, span: ViewerSpan) {
    if span.is_empty() {
        out.push_data_packed(id);
    } else {
        out.push(id, network_id, EntityUpdate::Data, span);
    }
}

/// `ServerEntity.sendChanges` (passengers' list and maps aside). Movement goes to `movers`
/// instead of all viewers if given (the near tier of crowd mode).
#[allow(clippy::too_many_arguments, reason = "hot path: plain inputs")]
pub(super) fn send_changes(
    entry: &mut Tracked,
    seen_by: &[EntityId],
    movers: Option<&[EntityId]>,
    core: &CoreColumns,
    row: usize,
    is_viewer: bool,
    update_scale: i32,
    out: &mut TrackerOutput,
) {
    let info = entry.kind.info();
    let flags = core.flags[row];
    let stepped = count_step(&mut entry.sync, !info.attributes.is_empty());
    let sends = sends(entry, core, row, update_scale);
    let mut spans = Spans::default();
    if flags.contains(EntityFlags::POSITION_SYNC) {
        position_sync(entry, seen_by, core, row, flags, out);
    }
    let id = entry.id;
    let network_id = entry.network_id;
    let sync = &mut entry.sync;
    let mut broadcast = |out: &mut TrackerOutput, update: EntityUpdate| {
        let span = spans.moves(out, seen_by, movers);
        out.push(id, network_id, update, span);
    };

    if sends {
        let rot = core.rot[row];
        let pos = core.pos[row];
        let on_ground = flags.contains(EntityFlags::ON_GROUND);
        let y_rot = pack_degrees(rot.y_rot);
        let x_rot = pack_degrees(rot.x_rot);
        let rot_changed = y_rot != sync.y_rot || x_rot != sync.x_rot;
        // Values set after an entity was created are dirty until its first update sends them
        // (`packDirty`), also when pairing sent them already: the encoder sends those that
        // differ from their defaults. Without viewers they count as sent all the same.
        let mut send_data = flags.contains(EntityFlags::DATA_DIRTY) || sync.tick_count == 0;
        let step = take_step(sync, stepped, flags);

        if flags.contains(EntityFlags::PASSENGER) {
            if rot_changed {
                broadcast(
                    out,
                    EntityUpdate::Rot {
                        y_rot,
                        x_rot,
                        on_ground,
                    },
                );
                sync.y_rot = y_rot;
                sync.x_rot = x_rot;
            }
            sync.base = pos;
            sync.was_riding = true;
        } else if flags.contains(EntityFlags::MINECART_STEPS) {
            // `handleMinecartPosRot`: the data first; `lastSentMovement` stays as it is.
            if send_data {
                let span = spans.with_self(out, seen_by, id, is_viewer);
                push_data(out, id, network_id, span);
                send_data = false;
            }
            let pending = flags.contains(EntityFlags::PENDING_STEPS);
            let velocity = core.velocity[row];
            let send = pending
                || (pos - sync.base).length_sqr() >= MIN_MOVE_SQR
                || sync.tick_count.wrapping_rem(FORCE_POS_INTERVAL) == 0
                || rot_changed
                || velocity.distance_to_sqr(sync.movement) > 1.0e-7;
            if send {
                let span = spans.moves(out, seen_by, movers);
                let update = EntityUpdate::MinecartMove {
                    pos,
                    velocity,
                    y_rot: rot.y_rot,
                    x_rot: rot.x_rot,
                    pending,
                };
                out.push(id, network_id, update, span);
            }
            if pending {
                out.push_steps_sent(id);
            }
            sync.y_rot = y_rot;
            sync.x_rot = x_rot;
            sync.base = pos;
        } else {
            sync.teleport_delay = sync.teleport_delay.wrapping_add(1);
            let pos_changed = (pos - sync.base).length_sqr() >= MIN_MOVE_SQR;
            let send_pos = pos_changed || sync.tick_count.wrapping_rem(FORCE_POS_INTERVAL) == 0;
            let now = Now {
                pos,
                rot,
                on_ground,
                y_rot,
                x_rot,
                rot_changed,
                step,
            };
            let (packet, sent_pos, sent_rot) = move_packet(sync, flags, core, row, send_pos, now);
            if flags.contains(EntityFlags::HAS_IMPULSE)
                || info.track_deltas
                || flags.contains(EntityFlags::FALL_FLYING)
            {
                let velocity = core.velocity[row];
                let change = velocity.distance_to_sqr(sync.movement);
                if change > 1.0e-7 || (change > 0.0 && velocity.length_sqr() == 0.0) {
                    sync.movement = velocity;
                    broadcast(out, EntityUpdate::TrackedMotion(velocity));
                }
            }
            if let Some(packet) = packet {
                broadcast(out, packet);
            }
            if send_data {
                let span = spans.with_self(out, seen_by, id, is_viewer);
                push_data(out, id, network_id, span);
                send_data = false;
            }
            if sent_pos {
                sync.base = pos;
            }
            if sent_rot {
                sync.y_rot = y_rot;
                sync.x_rot = x_rot;
            }
            sync.was_riding = false;
        }
        if send_data {
            let span = spans.with_self(out, seen_by, id, is_viewer);
            push_data(out, id, network_id, span);
        }
        if flags.contains(EntityFlags::ATTRIBUTES_DIRTY) {
            out.push_attributes_due(id);
            let span = spans.with_self(out, seen_by, id, is_viewer);
            out.push(id, network_id, EntityUpdate::Attributes, span);
        }

        let y_head_rot = pack_degrees(core.head_rot(row));
        if y_head_rot != sync.y_head_rot {
            let span = spans.moves(out, seen_by, movers);
            out.push(id, network_id, EntityUpdate::HeadRot(y_head_rot), span);
            sync.y_head_rot = y_head_rot;
        }
    }
    sync.tick_count = sync.tick_count.wrapping_add(1);
    if flags.contains(EntityFlags::HURT_MARKED) {
        let span = spans.with_self(out, seen_by, id, is_viewer);
        out.push(
            id,
            network_id,
            EntityUpdate::Motion(core.velocity[row]),
            span,
        );
    }
}
