//! Bukkit's `PlayerVelocityEvent`, moved out of the parent module to keep it within the file
//! size limit.

use hybrid_world::entity::{EntityFlags, EntityId, EntityMut};

use crate::gameplay_actions::{action, kind_of, player_velocity, wants};

use super::Env;

/// A player's attack (`Player.attack`) on a hurt player (`hurtMarked`): Paper fires its
/// `PlayerVelocityEvent` right away with `reported`, the velocity from before the hit; the
/// velocity its client is about to get, which a plugin may change; cancelled, the client keeps
/// its own. Every other hit waits for the tracker ([`velocity_events`]).
/// A player the hit killed gets it after its death's drops and statistics
/// ([`Effect::DyingVelocity`](crate::output::Effect::DyingVelocity)), as on Paper.
pub(super) fn hurt_marked(
    entity: &mut EntityMut<'_>,
    player: &mut crate::state::PlayerData,
    env: &mut Env<'_>,
    reported: Option<hybrid_base::Vec3>,
) {
    let Some(velocity) = reported else {
        return;
    };
    if !entity.as_ref().flags().contains(EntityFlags::HURT_MARKED)
        || !wants(env.hooks, action::PLAYER_VELOCITY)
    {
        return;
    }
    player.survival.velocity_fired = true;
    let uuid = entity.as_ref().uuid();
    if player.survival.is_dead_or_dying() {
        let player = entity.as_ref().id();
        env.out
            .push(crate::output::Effect::DyingVelocity { player, velocity });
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
    player: EntityId,
    velocity: hybrid_base::Vec3,
) {
    let kind = kind_of(action::PLAYER_VELOCITY);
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

/// `ServerEntity.sendChanges` of the hurt players (`hurtMarked`), before the tracker sends their
/// motion: Paper's `PlayerVelocityEvent` with the velocity they have now. A hit, knockback or
/// plugin's `setVelocity` after the tracker (the players' own ticks, the console) waits for the
/// next tick's, as on Paper. Without listeners one branch.
pub fn velocity_events(level: &mut crate::state::Level) {
    let Some(hooks) = level.hooks_for(kind_of(action::PLAYER_VELOCITY)) else {
        return;
    };
    let (store, kinds) = level.entities.split_kinds();
    let mut due: Vec<(EntityId, u128, hybrid_base::Vec3)> = Vec::new();
    for (id, data) in kinds.players.iter_mut() {
        if std::mem::take(&mut data.survival.velocity_fired) {
            continue;
        }
        if let Some(e) = store.get(id)
            && e.flags().contains(EntityFlags::HURT_MARKED)
        {
            due.push((id, e.uuid(), e.velocity()));
        }
    }
    for (id, uuid, velocity) in due {
        let answer = player_velocity(&*hooks, crate::hooks::HookWorld::of(level), uuid, velocity);
        if let Some(mut e) = level.entities.store.get_mut(id) {
            match answer {
                None => e.set_flags(EntityFlags::HURT_MARKED, false),
                Some(v) if v != velocity => e.set_velocity(v),
                Some(_) => {}
            }
        }
    }
}
