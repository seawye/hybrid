//! The hook points of a ticking mob's health, fire and block changes (Bukkit's
//! `EntityRegainHealthEvent`, `EntityCombustEvent`, `EntityChangeBlockEvent`).

use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;
use hybrid_world::entity::EntityId;

use crate::hook_events::Combuster;
use crate::mob::Tick;

/// `LivingEntity.heal(amount, reason)` with Bukkit's `EntityRegainHealthEvent`
/// (`crate::hook_events::regain_reason`).
pub fn heal_for(t: &mut Tick<'_, '_>, amount: f32, reason: u32) {
    if t.mob_ref().health <= 0.0 {
        return;
    }
    let id = t.id;
    let Some(amount) = regain(t, id, amount, reason) else {
        return;
    };
    let m = t.mob();
    let max = m.max_health();
    m.health = (m.health + amount).clamp(0.0, max);
    t.core_mut().mark_data_dirty();
}

/// Bukkit's `EntityRegainHealthEvent` of the living entity `id` (the world of `t` lent to the
/// plugins): the amount to heal, `None` when cancelled.
pub fn regain(t: &mut Tick<'_, '_>, id: EntityId, amount: f32, reason: u32) -> Option<f32> {
    crate::hook_events::regain_of(t.level, t.ents, id, amount, reason)
}

/// `igniteForTicks` of the ticking mob behind Bukkit's `EntityCombustEvent` (`by`).
pub fn ignite_self(t: &mut Tick<'_, '_>, ticks: i32, by: Combuster) {
    let id = t.id;
    let Some(ticks) = crate::hook_events::combust_of(Some(t.level), t.ents, id, ticks, by) else {
        return;
    };
    if crate::mob::attack::ignite_mob(t.level.game_data(), t.mob(), ticks) {
        t.core_mut().mark_data_dirty();
    }
}

/// `igniteForTicks` of `id` set by the entity `by` (Bukkit's `EntityCombustByEntityEvent`).
pub fn ignite_by(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut crate::state::Entities,
    id: EntityId,
    ticks: i32,
    by: Option<EntityId>,
) {
    let by = Combuster::of(ents, by);
    if let Some(ticks) = crate::hook_events::combust_of(None, ents, id, ticks, by) {
        crate::mob::attack::ignite(data, ents, id, ticks);
    }
}

/// `heal` of the living entity `id` outside its tick, after Bukkit's `EntityRegainHealthEvent`.
pub fn heal_entity(
    level: &crate::state::Level,
    ents: &mut crate::state::Entities,
    id: EntityId,
    amount: f32,
    reason: u32,
) {
    if !ents.mob(id).is_some_and(|m| m.health > 0.0) {
        return;
    }
    let Some(amount) = crate::hook_events::regain_of(level, ents, id, amount, reason) else {
        return;
    };
    if let Some(m) = ents.mob_mut(id) {
        let max = m.max_health();
        m.health = (m.health + amount).clamp(0.0, max);
        if let Some(mut e) = ents.store.get_mut(id) {
            e.mark_data_dirty();
        }
    }
}

impl Tick<'_, '_> {
    /// Bukkit's `EntityChangeBlockEvent` of the ticking entity about to set `pos` to
    /// `state`: whether it may.
    pub fn may_change_block(&mut self, pos: BlockPos, state: BlockState) -> bool {
        crate::hook_events::change_block_of(self.level, self.ents, self.id, pos, state)
    }

    /// The default state of the block `name` when the ticking entity may set `pos` to it
    /// ([`Self::may_change_block`]).
    pub fn may_place(&mut self, pos: BlockPos, name: &str) -> Option<BlockState> {
        hybrid_data::block::BlockId::by_name(name)
            .map(hybrid_data::block::BlockId::default_state)
            .filter(|&s| self.may_change_block(pos, s))
    }
}
