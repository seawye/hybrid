//! The entities a world's effects add after the tick: item entities, experience orbs and
//! mobs (`addFreshEntity`), with the plugins' spawn events.

use hybrid_base::Vec3;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_game::entities::Entities;
use hybrid_game::level::Level;
use hybrid_game::survival::Effect;
use hybrid_world::entity::EntityId;

use crate::global::Global;

/// The item entities of [`Effect::DropItem`]s (`addFreshEntity`) and the experience orbs of
/// [`Effect::Experience`]s. `random` is the level random.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub(super) fn spawn_drops(
    seeds: &hybrid_game::seeds::Seeds,
    effects: &[Effect],
    entities: &mut Entities,
    level: Option<&Level>,
    network_ids: &hybrid_world::entity::NetworkIds,
    random: &mut LegacyRandom,
    global: &Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
) {
    for effect in effects {
        if let Effect::PearlsVanish(uuid) = *effect
            && level
                .map_or_else(|| global.world.level.values(), |level| &level.values)
                .rules
                .bool(hybrid_game::survival::Rule::ENDER_PEARLS_VANISH_ON_DEATH)
        {
            for index in global.world.dimensions.worlds().map(|w| w.0) {
                frame.run_in_world(crate::world::WorldId(index), move |world| {
                    world.discard_pearls_of(uuid);
                });
            }
        }
        if let Effect::RocketElsewhere(rocket) = effect
            && let Some(world) = global
                .roster
                .players
                .world_of(crate::player_list::Uuid(rocket.player))
        {
            let rocket = **rocket;
            frame.run_in_world(world, move |w| w.rocket_from_elsewhere(rocket));
        }
        award_experience(seeds, effect, entities, level, network_ids, random);
        if let Effect::SpawnMob {
            kind,
            pos,
            y_rot,
            velocity,
        } = effect
            && let Some(kind) = hybrid_game::mob::Kind::of(*kind)
        {
            let (uuid, seed) = hybrid_game::experience_orb::with_entity_random(seeds, |r| {
                (hybrid_game::seeds::random_uuid(r), r.next_long())
            });
            let rot = hybrid_world::entity::Rotation {
                y_rot: *y_rot,
                x_rot: 0.0,
                y_head_rot: *y_rot,
            };
            let data = hybrid_game::mob::MobData::new(kind, seed);
            let id = hybrid_game::mob::spawn(entities, network_ids, uuid, *pos, rot, data);
            if let Some(mut e) = entities.store.get_mut(id) {
                e.set_velocity(*velocity);
            }
            entities.spawned(level, id, hybrid_abi::events::spawn_reason::TRIGGERED, 0);
        }
        if let Effect::RespawnShoulder { tag, pos, owner } = effect {
            // `EntityType.create(tag, LOAD)`, `setOwner`, `setPos`, `addWithUUID`.
            let seed =
                hybrid_game::experience_orb::with_entity_random(seeds, RandomSource::next_long);
            if let Some(mut loaded) = hybrid_game::mob::load_mob(tag, seed) {
                loaded.data.owner = Some(*owner);
                let id = hybrid_game::mob::spawn(
                    entities,
                    network_ids,
                    loaded.uuid,
                    *pos,
                    loaded.rot,
                    loaded.data,
                );
                if let Some(mut e) = entities.store.get_mut(id) {
                    e.set_velocity(loaded.velocity);
                }
            }
        }
        if let Effect::DropItem {
            dropper,
            uuid,
            random: item_random,
            pos,
            velocity,
            y_rot,
            pickup_delay,
            stack,
        } = effect
        {
            let id = entities.spawn_item(
                network_ids.next(),
                *uuid,
                *pos,
                *velocity,
                *y_rot,
                hybrid_game::item_entity::ItemData::new(
                    stack.clone(),
                    *pickup_delay,
                    None,
                    *item_random,
                ),
            );
            if let Some(dropper) = *dropper
                && !drop_event(entities, level, (id, *uuid), dropper, stack)
            {
                continue;
            }
            entities.spawned(level, id, hybrid_abi::events::spawn_reason::DEFAULT, 0);
        }
        if let Effect::DyingPose(id) = *effect {
            hybrid_game::gameplay_actions::pose_changed(
                entities,
                id,
                hybrid_world::entity::Pose::Dying,
            );
        }
        if let Effect::DeathStats(id) = *effect {
            hybrid_game::gameplay_events::fire_player_stats(level, entities, id);
        }
    }
    // The dead player's `broadcastChanges` (`ServerPlayer.tick`): the slots its drops emptied
    // (`PlayerInventorySlotChangeEvent`).
    for effect in effects {
        if let Effect::DeathStats(id) = *effect {
            hybrid_game::player::sync_inventory(entities, id);
        }
    }
    // Then where Paper's tracker sends the motion (`ServerEntity.sendChanges` after the entity
    // ticks), before the equipment check of `doTick`: a death from a packet or a plugin's call
    // shows the slots first on Paper.
    for effect in effects {
        if let Effect::DyingVelocity { player, velocity } = *effect {
            hybrid_game::survival::dying_velocity(entities, player, velocity);
        }
    }
}

/// `ExperienceOrb.award` of an [`Effect::Experience`]: the merge group comes from the level
/// `random`, the new orbs' yaw and motion from the orbs' own random.
pub(super) fn award_experience(
    seeds: &hybrid_game::seeds::Seeds,
    effect: &Effect,
    entities: &mut Entities,
    level: Option<&Level>,
    network_ids: &hybrid_world::entity::NetworkIds,
    random: &mut LegacyRandom,
) {
    if let Effect::Experience { pos, amount, cause } = *effect {
        entities.with_orb_cause(cause, |entities| {
            hybrid_game::experience_orb::award_in(
                seeds,
                entities,
                level,
                network_ids,
                random,
                pos,
                Vec3::default(),
                amount,
            );
        });
    }
}

/// Bukkit's `EntityDropItemEvent` of the item entity `item` (made, not yet in the world) that
/// `dropper` drops, a player's `PlayerDropItemEvent`: whether it may join the world, else it is
/// gone again. Without a listener one check.
fn drop_event(
    entities: &mut Entities,
    level: Option<&Level>,
    (id, uuid): (EntityId, u128),
    dropper: (u128, hybrid_data::entity::EntityTypeId),
    stack: &hybrid_game::item::ItemStack,
) -> bool {
    use hybrid_game::hooks::EventKind;
    if dropper.1 == hybrid_data::entity::ids::PLAYER {
        return player_drop_event(entities, level, (id, uuid), dropper.0, stack);
    }
    let Some(hooks) = entities.hooks_for(EventKind::EntityDropItem) else {
        return true;
    };
    let world = hybrid_game::hooks::HookWorld {
        level,
        entities: Some(entities),
        player: None,
        attributes: None,
        held: None,
    };
    let item = hybrid_game::item::item_id(stack);
    let falls = hybrid_game::hook_events::entity_drop_item(&*hooks, world, dropper, uuid, item);
    if !falls {
        entities.despawn_unspawned(id);
    }
    falls
}

/// [`drop_event`] of the player `player`: a cancelled drop goes back into its inventory.
fn player_drop_event(
    entities: &mut Entities,
    level: Option<&Level>,
    (id, uuid): (EntityId, u128),
    player: u128,
    stack: &hybrid_game::item::ItemStack,
) -> bool {
    use hybrid_game::player::{Dropped, after_drop_event, drop_event, take_back_drop};
    let Some(hooks) = entities.hooks_for(hybrid_game::hooks::EventKind::PlayerDropItem) else {
        return true;
    };
    let mut ev = drop_event(player, uuid, stack);
    hooks.event_entities(level, entities, &mut ev);
    match after_drop_event(entities, id, uuid, ev.cancelled) {
        Dropped::Falls(_) => true,
        Dropped::Back(stack) => {
            if let Some(id) = crate::commands::find_uuid(entities, player)
                && let Some(p) = entities.player_mut(id)
            {
                take_back_drop(&mut p.inventory, stack, false);
            }
            false
        }
        Dropped::Gone => false,
    }
}
