//! The journal cut's watch on a mob's own tick: state that goes with items without being one
//! (an egg timer, a goat's horns) marks the mob's record when its tick changed the world
//! (`docs/architecture/journal-cut.md`).

use hybrid_world::entity::EntityId;

use crate::state::Entities;

/// Whether an effect of an entity's own tick may go with an item-relevant change of that
/// entity that its tracked fields do not show (a chicken's egg timer when it lays, a goat's
/// horns when one drops): the entity's record then goes into the cut. New effects must be
/// classified here.
pub(crate) fn effect_changes_items(effect: &crate::output::Effect) -> bool {
    use crate::output::Effect;
    match effect {
        Effect::Died { .. }
        | Effect::DropItem { .. }
        | Effect::Experience { .. }
        | Effect::SpawnMob { .. }
        | Effect::PearlsVanish(_)
        | Effect::RespawnShoulder { .. }
        | Effect::RocketElsewhere(_) => true,
        Effect::Tracking { .. }
        | Effect::Damage { .. }
        | Effect::TrackingAt { .. }
        | Effect::Nearby { .. }
        | Effect::Broadcast(_)
        | Effect::To { .. }
        | Effect::GameEvent { .. }
        | Effect::DyingPose(_)
        | Effect::DeathStats(_)
        | Effect::DyingVelocity { .. } => false,
    }
}

/// [`effect_changes_items`] of a world action: blocks set or broken, entities spawned or
/// destroyed, containers filled. New actions must be classified here.
pub(crate) fn action_changes_items(action: &crate::state::mob::world_action::WorldAction) -> bool {
    use crate::state::mob::world_action::WorldAction;
    match action {
        WorldAction::Explode(_)
        | WorldAction::SpawnCloud(..)
        | WorldAction::SetBlock(..)
        | WorldAction::DestroyBlock(..)
        | WorldAction::PlaceShaped(..)
        | WorldAction::StatueName(..)
        | WorldAction::ExplodeWith { .. }
        | WorldAction::Level(_)
        | WorldAction::ProjectileHitBlock(..)
        | WorldAction::HopperMinecart(..)
        | WorldAction::DestroyLootVehicle(_)
        | WorldAction::SpawnerMinecart(_)
        | WorldAction::MinecartCommand(_)
        | WorldAction::BoneMeal(_)
        | WorldAction::PopResource(..)
        | WorldAction::PickGlowBerries(..)
        | WorldAction::EnterHive { .. }
        | WorldAction::BreakDecoration(_)
        | WorldAction::ContainerSlots(..)
        | WorldAction::TrampleTurtleEgg { .. }
        | WorldAction::TrampleFarmland(..)
        | WorldAction::DestroyBlockBy(..)
        | WorldAction::Enchant(_)
        | WorldAction::PearlLanding(_) => true,
        WorldAction::LevelEvent(..)
        | WorldAction::ConvertTeam { .. }
        | WorldAction::GlobalLevelEvent(..)
        | WorldAction::SetDoorOpen(..)
        | WorldAction::WindBurst(_)
        | WorldAction::EntityInside(..)
        | WorldAction::StepOn(..)
        | WorldAction::BubbleColumnParticles(_)
        | WorldAction::PlayerDeathEffects(..)
        | WorldAction::OutputSignal(_)
        | WorldAction::BurningInCauldron(_)
        | WorldAction::RingBell(..)
        | WorldAction::Particles(_)
        | WorldAction::CreakingHurt(_)
        | WorldAction::ContainerOpen(..)
        | WorldAction::PiglinAnger(_) => false,
    }
}

/// What an entity's own tick did so far, to see afterwards whether it spawned or removed
/// entities or changed the world ([`TickWatch::finish`]).
pub(crate) struct TickWatch {
    members: u64,
    effects: usize,
    actions: usize,
}

impl TickWatch {
    /// Before the tick of an entity.
    pub(crate) fn start(
        ents: &Entities,
        out: &[crate::output::Effect],
        actions: &[crate::state::mob::world_action::WorldAction],
    ) -> TickWatch {
        TickWatch {
            members: ents.store.members_seq(),
            effects: out.len(),
            actions: actions.len(),
        }
    }

    /// After the tick of `id`: its record goes into the next cut when the tick added or
    /// removed an entity, or left an item-relevant effect or world action.
    pub(crate) fn finish(
        self,
        ents: &mut Entities,
        out: &[crate::output::Effect],
        actions: &[crate::state::mob::world_action::WorldAction],
        id: EntityId,
    ) {
        let changed = ents.store.members_seq() != self.members
            || out.len() < self.effects
            || actions.len() < self.actions
            || out[self.effects..].iter().any(effect_changes_items)
            || actions[self.actions..].iter().any(action_changes_items);
        if changed {
            ents.cut_mark(id);
        }
    }
}
