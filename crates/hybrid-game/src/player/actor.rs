//! The player as the packet handlers see it ([`Actor`]), built from its entity and data.

use hybrid_config::GameMode;
use hybrid_world::entity::{EntityFlags, EntityRef};

use crate::player::play::Actor;
use crate::survival::player::Survival;

/// The player as the packet handlers see it: eye height of its pose, eyes in water, mining
/// speed effects. The scenario harness builds its packet-level players' actor with it too.
pub fn player_actor(
    data: Option<&hybrid_gamedata::GameData>,
    entity: &EntityRef<'_>,
    game_mode: GameMode,
    survival: &Survival,
    inventory: &crate::inventory::PlayerInventory,
    permission_level: u8,
) -> Actor {
    let effects = &survival.effects;
    let pose = entity.pose();
    // `getEyeHeight()`: the pose's eye height scaled by `minecraft:scale`.
    let eye_height = crate::player::eye_height(
        pose,
        crate::effect::attribute_map::scale_of(&effects.modifiers),
    );
    let flags = entity.flags();
    Actor {
        entity: Some(entity.id()),
        first_tick: survival.first_tick(),
        network_id: entity.network_id().0,
        uuid: entity.uuid(),
        pos: entity.pos(),
        eye_height,
        y_rot: entity.rot().y_rot,
        x_rot: entity.rot().x_rot,
        on_ground: flags.contains(EntityFlags::ON_GROUND),
        sneaking: flags.contains(EntityFlags::CROUCHING),
        game_mode,
        abilities: survival.abilities,
        permission_level,
        // The dig tick precedes the fluid update, even after a movement packet.
        eyes_in_water: survival.fluids.eye_in_water,
        dig_speed: effects
            .has_dig_speed()
            .then(|| effects.dig_speed_amplification()),
        mining_fatigue: effects.amplifier(hybrid_item::effect::MobEffect::MINING_FATIGUE),
        respawn_here: None,
        leads_mobs: false,
        ranges: crate::player::play::interaction_ranges(data, inventory, game_mode),
        own_mining: crate::player::play::own_mining(&effects.modifiers),
        #[allow(
            clippy::cast_possible_truncation,
            clippy::as_conversions,
            reason = "Java's `(float)` of the attribute value"
        )]
        luck: effects.attribute(crate::effect::attribute::Attribute::LUCK, 0.0) as f32,
        dead: survival.is_dead_or_dying(),
    }
}
