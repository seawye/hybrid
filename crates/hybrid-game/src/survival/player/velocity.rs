//! Bukkit's `PlayerVelocityEvent`, moved out of the parent module to keep it within the file
//! size limit.

use hybrid_world::entity::{EntityFlags, EntityMut};

use crate::gameplay_actions::{action, player_velocity, wants};

use super::Env;

/// `ServerEntity.sendChanges` of a hurt player (`hurtMarked`): the velocity its client is about
/// to get, which a plugin may change; cancelled, the client keeps its own. `reported`: the
/// velocity the event shows instead of the current one (a player's attack: from before the hit).
/// A player the hit killed gets it after its death's drops and statistics
/// ([`Effect::DyingVelocity`](crate::output::Effect::DyingVelocity)), as on Paper.
pub(super) fn hurt_marked(
    entity: &mut EntityMut<'_>,
    player: &mut crate::state::PlayerData,
    env: &mut Env<'_>,
    reported: Option<hybrid_base::Vec3>,
) {
    if !entity.as_ref().flags().contains(EntityFlags::HURT_MARKED) {
        return;
    }
    let uuid = entity.as_ref().uuid();
    let velocity = reported.unwrap_or_else(|| entity.as_ref().velocity());
    if player.survival.is_dead_or_dying() {
        let player = entity.as_ref().id();
        env.out
            .push(crate::output::Effect::DyingVelocity { player, velocity });
        return;
    }
    if !wants(env.hooks, action::PLAYER_VELOCITY) {
        return;
    }
    let answer = super::event_world(env, entity, player, |hooks, world| {
        player_velocity(hooks, world, uuid, velocity)
    });
    match answer {
        None => entity.set_flags(EntityFlags::HURT_MARKED, false),
        Some(v) if v != velocity => entity.set_velocity(v),
        Some(_) => {}
    }
}

/// [`hurt_marked`] of a player that died of the hit, after its death: the event's answer goes
/// to the motion the tracker sends.
pub fn dying_velocity(
    entities: &mut crate::state::Entities,
    player: hybrid_world::entity::EntityId,
    velocity: hybrid_base::Vec3,
) {
    let kind = crate::gameplay_actions::kind_of(action::PLAYER_VELOCITY);
    let (Some(hooks), Some(uuid)) = (
        entities.hooks_for(kind),
        entities.store.get(player).map(|e| e.uuid()),
    ) else {
        return;
    };
    // The dead player is back in the entities: plugins read it and its world.
    let world = crate::hooks::HookWorld::entities(entities);
    let answer = player_velocity(&*hooks, world, uuid, velocity);
    if let Some(mut e) = entities.store.get_mut(player) {
        match answer {
            None => e.set_flags(EntityFlags::HURT_MARKED, false),
            Some(v) if v != velocity => e.set_velocity(v),
            Some(_) => {}
        }
    }
}
