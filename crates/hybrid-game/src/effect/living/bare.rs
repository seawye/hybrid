//! The players and mobs that effects are added to outside their ticks (beacons, conduits,
//! bosses): no level, the packets follow with the entity's next tick. Plugins read the
//! entities during the effect's event: the hosts look the entity up for every access, so its
//! data is in the entities while the event fires.

use hybrid_data::entity::EntityTypeId;

use crate::effect::attribute::Attribute;
use hybrid_world::entity::EntityId;

use crate::effect::active::{EffectChange, EffectVerdict};
use crate::effect::{ActiveEffects, EffectHost, HurtKind};
use crate::state::Entities;

/// A player as the target of effects added outside its tick and without the world's
/// environment (beacons, conduits, bosses): only effects that need no damage or food; the
/// sound is queued for the player's next sync.
pub(super) struct BareHost<'a> {
    pub(super) player: Holder<'a, crate::survival::Survival>,
    pub(super) gate: Option<Gate>,
}

/// Where a bare host finds its entity's data: the data itself while no plugin listens, else
/// the entity `id` of the entities, looked up for every access so that the plugins read the
/// entity there while its events fire. `gone` stands in for the effects of an entity that is
/// gone.
pub(super) enum Holder<'a, T> {
    Data(&'a mut T),
    Lent(&'a mut T, &'a Entities),
    Level {
        level: &'a mut crate::state::Level,
        id: EntityId,
        gone: ActiveEffects,
    },
    Entities {
        ents: &'a mut Entities,
        id: EntityId,
        gone: ActiveEffects,
    },
}

/// The data of a bare host's entity in the entities.
pub(super) trait Lookup: Sized {
    fn get(ents: &Entities, id: EntityId) -> Option<&Self>;
    fn get_mut(ents: &mut Entities, id: EntityId) -> Option<&mut Self>;
    fn effects(&mut self) -> &mut ActiveEffects;
}

impl Lookup for crate::survival::Survival {
    fn get(ents: &Entities, id: EntityId) -> Option<&Self> {
        // The acting player's own is lent to the level apart from it.
        match ents.player(id) {
            Some(p) => Some(&p.survival),
            None => (ents.acting.as_deref())
                .filter(|a| a.entity == id)
                .map(|a| &a.survival),
        }
    }
    fn get_mut(ents: &mut Entities, id: EntityId) -> Option<&mut Self> {
        if ents.player(id).is_some() {
            return ents.player_mut(id).map(|p| &mut p.survival);
        }
        (ents.acting.as_deref_mut())
            .filter(|a| a.entity == id)
            .map(|a| &mut a.survival)
    }
    fn effects(&mut self) -> &mut ActiveEffects {
        &mut self.effects
    }
}

impl Lookup for crate::state::MobData {
    fn get(ents: &Entities, id: EntityId) -> Option<&Self> {
        ents.mob(id)
    }
    fn get_mut(ents: &mut Entities, id: EntityId) -> Option<&mut Self> {
        ents.mob_mut(id)
    }
    fn effects(&mut self) -> &mut ActiveEffects {
        &mut self.effects
    }
}

impl<'a, T: Lookup> Holder<'a, T> {
    /// The entity `id` of `ents`: its data itself while `gate` is `None` (no plugin listens),
    /// else looked up for every access. `None` when it is gone.
    pub(super) fn of(ents: &'a mut Entities, id: EntityId, gate: Option<&Gate>) -> Option<Self> {
        if gate.is_none() {
            return T::get_mut(ents, id).map(Holder::Data);
        }
        T::get(ents, id)?;
        Some(Holder::Entities {
            ents,
            id,
            gone: ActiveEffects::default(),
        })
    }

    fn get(&self) -> Option<&T> {
        match self {
            Holder::Data(data) | Holder::Lent(data, _) => Some(data),
            Holder::Entities { ents, id, .. } => T::get(ents, *id),
            Holder::Level { level, id, .. } => T::get(&level.entities, *id),
        }
    }

    pub(super) fn get_mut(&mut self) -> Option<&mut T> {
        match self {
            Holder::Data(data) | Holder::Lent(data, _) => Some(data),
            Holder::Entities { ents, id, .. } => T::get_mut(ents, *id),
            Holder::Level { level, id, .. } => T::get_mut(&mut level.entities, *id),
        }
    }

    fn effects(&mut self) -> &mut ActiveEffects {
        match self {
            Holder::Data(data) | Holder::Lent(data, _) => data.effects(),
            Holder::Level { level, id, gone } => {
                T::get_mut(&mut level.entities, *id).map_or(gone, Lookup::effects)
            }
            Holder::Entities { ents, id, gone } => match T::get_mut(ents, *id) {
                Some(data) => data.effects(),
                None => gone,
            },
        }
    }

    /// Fires the effect's event of `gate` with the entities (`None` for the data itself).
    fn fire(&mut self, gate: Option<&Gate>, change: EffectChange<'_>) -> EffectVerdict {
        let world = match self {
            Holder::Level { level, .. } => {
                let Some(gate) = gate else {
                    return EffectVerdict::Go { replace: true };
                };
                return crate::gameplay_actions::effect_change_in(
                    gate.uuid,
                    gate.kind,
                    change,
                    |event| {
                        gate.hooks
                            .event_level(&mut crate::hooks::LentLevel::with_entities(level), event);
                    },
                );
            }
            Holder::Data(_) => crate::hooks::HookWorld::NONE,
            Holder::Lent(_, ents) => crate::hooks::HookWorld::entities(ents),
            Holder::Entities { ents, .. } => crate::hooks::HookWorld::entities(ents),
        };
        gate.map_or(EffectVerdict::Go { replace: true }, |g| {
            g.fire(world, change)
        })
    }
}

/// The plugin hooks of a bare host's entity, while a plugin listens to
/// `ENTITY_POTION_EFFECT`: the handlers read the entities (no level).
pub(super) struct Gate {
    pub(super) hooks: std::sync::Arc<dyn crate::hooks::GameHooks + Send>,
    pub(super) uuid: u128,
    pub(super) kind: &'static str,
    /// The UUID of the entity that applies the effect.
    pub(super) source: u128,
}

impl Gate {
    /// The gate of the entity `id` of `ents` with the `source` that applies the effect;
    /// `None` while no plugin listens.
    pub(super) fn of(
        ents: &crate::state::Entities,
        id: hybrid_world::entity::EntityId,
        source: Option<hybrid_world::entity::EntityId>,
    ) -> Option<Gate> {
        let hooks = ents.hooks_for(crate::hooks::EventKind::EntityPotionEffect)?;
        let e = ents.store.get(id)?;
        Some(Gate {
            hooks,
            uuid: e.uuid(),
            kind: e.kind().name(),
            source: source
                .and_then(|s| ents.store.get(s))
                .map_or(0, |s| s.uuid()),
        })
    }

    fn fire(
        &self,
        world: crate::hooks::HookWorld<'_>,
        mut change: EffectChange<'_>,
    ) -> EffectVerdict {
        change.source = self.source;
        crate::gameplay_actions::effect_change(&*self.hooks, world, self.uuid, self.kind, change)
    }
}

impl BareHost<'_> {
    fn player(&self) -> Option<&crate::survival::Survival> {
        self.player.get()
    }
}

impl EffectHost for BareHost<'_> {
    fn effects(&mut self) -> &mut ActiveEffects {
        self.player.effects()
    }
    fn wants_effect_changes(&self) -> bool {
        self.gate.is_some()
    }
    fn effect_change(
        &mut self,
        change: EffectChange<'_>,
        _source: Option<EntityId>,
    ) -> EffectVerdict {
        self.player.fire(self.gate.as_ref(), change)
    }
    fn health(&self) -> f32 {
        self.player().map_or(0.0, |p| p.health)
    }
    fn max_health(&self) -> f32 {
        self.player()
            .map_or(0.0, crate::survival::Survival::max_health)
    }
    fn heal(&mut self, _amount: f32, _reason: u32) {}
    fn hurt(&mut self, _kind: HurtKind, _amount: f32) -> bool {
        false
    }
    fn absorption(&self) -> f32 {
        self.player().map_or(0.0, |p| p.absorption)
    }
    fn set_absorption(&mut self, amount: f32) {
        if let Some(p) = self.player.get_mut() {
            let max = p.max_absorption();
            p.absorption = amount.clamp(0.0, max);
        }
    }
    fn inverted_heal_and_harm(&self, _data: Option<&hybrid_gamedata::GameData>) -> bool {
        false
    }
    fn tick_count(&self) -> i32 {
        self.player().map_or(0, |p| p.tick_count)
    }
    fn play_sound(&mut self, sound: &str) {
        self.effects().push_sound(sound);
    }
}

/// A mob as the target of effects added outside its tick (see [`BareHost`]); the sync follows
/// with the mob's next tick.
pub(super) struct BareMobHost<'a> {
    pub(super) m: Holder<'a, crate::state::MobData>,
    pub(super) kind: EntityTypeId,
    pub(super) gate: Option<Gate>,
}

impl BareMobHost<'_> {
    fn mob(&self) -> Option<&crate::state::MobData> {
        self.m.get()
    }
}

impl EffectHost for BareMobHost<'_> {
    fn effects(&mut self) -> &mut ActiveEffects {
        self.m.effects()
    }
    fn wants_effect_changes(&self) -> bool {
        self.gate.is_some()
    }
    fn effect_change(
        &mut self,
        change: EffectChange<'_>,
        _source: Option<EntityId>,
    ) -> EffectVerdict {
        self.m.fire(self.gate.as_ref(), change)
    }
    fn health(&self) -> f32 {
        self.mob().map_or(0.0, |m| m.health)
    }
    fn max_health(&self) -> f32 {
        self.mob().map_or(0.0, |m| m.attrs.max_health as f32)
    }
    fn heal(&mut self, _amount: f32, _reason: u32) {}
    fn hurt(&mut self, _kind: HurtKind, _amount: f32) -> bool {
        false
    }
    fn absorption(&self) -> f32 {
        self.mob().map_or(0.0, |m| m.absorption)
    }
    fn set_absorption(&mut self, amount: f32) {
        if let Some(m) = self.m.get_mut() {
            let max = m.effects.attribute(Attribute::MAX_ABSORPTION, 0.0);
            m.absorption = amount.clamp(0.0, max as f32);
        }
    }
    fn inverted_heal_and_harm(&self, data: Option<&hybrid_gamedata::GameData>) -> bool {
        crate::effect::inverted_heal_and_harm(data, self.kind)
    }
    fn tick_count(&self) -> i32 {
        self.mob().map_or(0, |m| m.tick_count)
    }
    fn play_sound(&mut self, sound: &str) {
        // Played with the mob's next tick ([`send_to_passengers`]).
        self.effects().push_sound(sound);
    }
}
