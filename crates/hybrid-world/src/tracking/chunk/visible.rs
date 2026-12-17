//! `TrackedEntity.updatePlayer`'s visibility condition of one entity for one viewer.

use super::{Target, ViewerState};
use crate::entity::EntityFlags;
use crate::tracking::TrackerInput;

/// `TrackedEntity.updatePlayer`'s condition: horizontal distance within the range (capped by
/// the view distance), the entity's chunk inside the viewer's view and already sent.
#[inline]
pub(super) fn is_visible(input: &TrackerInput<'_>, target: &Target, viewer: &ViewerState) -> bool {
    let delta = viewer.pos - target.pos;
    let distance = delta.x * delta.x + delta.z * delta.z;
    let view = &viewer.view;
    let ring = (target.chunk.x - view.view_center.x)
        .abs()
        .max((target.chunk.z - view.view_center.z).abs());
    target.range > 0.0
        && broadcasts_to(input, target, viewer)
        && shown_to(input, target, viewer)
        && distance <= target.range * target.range
        && view.sees_chunk(target.chunk)
        && (ring < view.sent_radius || !(input.chunk_pending)(viewer.entity, target.chunk))
}

/// `ServerPlayer.broadcastToPlayer`: a spectating viewer sees the players whose camera is
/// their own, any other viewer only players that are not spectators.
#[inline]
fn broadcasts_to(input: &TrackerInput<'_>, target: &Target, viewer: &ViewerState) -> bool {
    let spectator = target.flags.contains(EntityFlags::SPECTATOR);
    let elsewhere = target.flags.contains(EntityFlags::CAMERA_ELSEWHERE);
    if !spectator && !elsewhere {
        return true;
    }
    let spectating = input
        .entities
        .columns()
        .flags
        .get(viewer.row as usize)
        .is_some_and(|f| f.contains(EntityFlags::SPECTATOR));
    if spectating { !elsewhere } else { !spectator }
}

/// `Player.canSee` of plugins: the entity's default, unless the viewer was told otherwise.
/// Costs a flag test while no plugin hides anything.
#[inline]
fn shown_to(input: &TrackerInput<'_>, target: &Target, viewer: &ViewerState) -> bool {
    let by_default = !target.flags.contains(EntityFlags::HIDDEN_BY_DEFAULT);
    if !viewer.filtered {
        return by_default;
    }
    let Some(&uuid) = input.entities.columns().uuid.get(target.row) else {
        return by_default;
    };
    (input.shown)(viewer.entity, uuid).unwrap_or(by_default)
}
