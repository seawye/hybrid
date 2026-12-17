//! The combat trackers of mobs (`LivingEntity.combatTracker`), kept beside them in
//! [`Entities::combat`] while plugins can read them.

use hybrid_world::entity::EntityId;

use crate::state::Entities;
use crate::state::damage::DamageSource;
use crate::survival::combat::{CombatEntry, CombatTracker, FallLocation};
use crate::survival::player::{self, Env};

/// `CombatTracker.recordDamage` of a mob's `actuallyHurt` (before its health drops by
/// `damage`). Only while plugins listen to damage: nothing else reads a mob's tracker.
pub(super) fn record(
    ents: &mut Entities,
    env: &Env<'_>,
    target: EntityId,
    source: DamageSource,
    damage: f32,
    alive: bool,
) {
    if !player::wants_attackers(env.hooks) {
        return;
    }
    let names = super::source_names(ents, env, &source);
    let Some(m) = ents.mob(target) else {
        return;
    };
    let entry = CombatEntry {
        source,
        damage,
        // `FallLocation.getCurrentFallLocation`: mobs keep no climbable, only water counts.
        fall_location: m.fluids.in_water().then_some(FallLocation::Water),
        #[allow(
            clippy::cast_possible_truncation,
            reason = "Vanilla stores `(float)fallDistance`"
        )]
        fall_distance: m.fall_distance as f32,
        names,
    };
    let tick_count = m.tick_count;
    if let Some(kinds) = ents.kinds_of_mut(target) {
        kinds.combat.entry(target).or_default().record_damage(
            entry,
            tick_count,
            alive,
            source.cause.is_some(),
        );
    }
}

/// A mob's tracker as `recheckStatus` leaves it now, `None` without entries or state.
pub fn current(ents: &Entities, id: EntityId) -> Option<CombatTracker> {
    let m = ents.mob(id)?;
    let mut tracker = ents.kinds_of(id).and_then(|p| p.combat.get(&id))?.clone();
    tracker.recheck_status(m.tick_count, m.health > 0.0 && !m.dead);
    Some(tracker)
}
