//! A player as the entity predicates of enchantments see it.

use crate::state::PlayerData;
use hybrid_gamedata::predicate::EntityFacts;
use hybrid_world::entity::{EntityFlags, EntityMut};

/// The wire id of a game mode (`GameType.getId`).
pub(crate) fn game_mode_id(mode: hybrid_config::GameMode) -> i32 {
    use hybrid_config::GameMode;
    match mode {
        GameMode::Survival => 0,
        GameMode::Creative => 1,
        GameMode::Adventure => 2,
        GameMode::Spectator => 3,
    }
}

/// The facts predicates test of a player that is taken out of the entities.
pub(crate) fn player_facts(entity: &EntityMut<'_>, player: &PlayerData) -> EntityFacts {
    let e = entity.as_ref();
    let flags = e.flags();
    let on_ground = flags.contains(EntityFlags::ON_GROUND);
    let s = &player.survival;
    EntityFacts {
        kind: Some(e.kind()),
        on_fire: s.fire_ticks > 0,
        sneaking: flags.contains(EntityFlags::CROUCHING),
        sprinting: flags.contains(EntityFlags::SPRINTING),
        swimming: flags.contains(EntityFlags::SWIMMING),
        on_ground,
        flying: s.flying || flags.contains(EntityFlags::FALL_FLYING),
        fall_flying: flags.contains(EntityFlags::FALL_FLYING),
        fall_distance: s.fall_distance,
        in_water: s.fluids.in_water(),
        // The type of the vehicle is not known here: riding at all is.
        vehicle: flags.contains(EntityFlags::PASSENGER).then(|| e.kind()),
        player: Some((game_mode_id(player.game_mode), s.food.food_level)),
        tick_count: s.tick_count,
        movement: player.connection.movement.known_movement,
        pos: Some(e.pos()),
        supporting: s.supporting.pos.filter(|_| on_ground),
        ..Default::default()
    }
}
