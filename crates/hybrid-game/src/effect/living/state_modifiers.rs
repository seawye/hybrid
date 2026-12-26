//! The attribute modifiers a player's state gives: creative mode's reach and sprinting.

use hybrid_protocol::packets::play::clientbound::UpdateAttributes;

use crate::effect::Operation;
use crate::effect::attribute::Attribute;
use crate::state::PlayerData;

/// The interaction ranges with their creative mode modifiers
/// (`ServerPlayer.updatePlayerAttributes`).
const CREATIVE_RANGES: [(Attribute, &str, f64); 2] = [
    (
        Attribute::BLOCK_INTERACTION_RANGE,
        "minecraft:creative_mode_block_range",
        0.5,
    ),
    (
        Attribute::ENTITY_INTERACTION_RANGE,
        "minecraft:creative_mode_entity_range",
        2.0,
    ),
];

/// The transient modifier a player's state gives `attribute` (id, amount, operation), never
/// saved: the interaction ranges' in creative mode (`ServerPlayer.updatePlayerAttributes`), the
/// movement speed's while sprinting (`LivingEntity.SPEED_MODIFIER_SPRINTING`).
pub(in crate::effect) fn state_modifier(
    survival: &crate::survival::Survival,
    attribute: Attribute,
) -> Option<(&'static str, f64, Operation)> {
    if attribute == Attribute::MOVEMENT_SPEED {
        return survival.sprint_modifier.0.then(|| {
            let total = Operation::AddMultipliedTotal;
            ("minecraft:sprinting", f64::from(0.3_f32), total)
        });
    }
    if survival.creative_ranges != Some(true) {
        return None;
    }
    CREATIVE_RANGES
        .iter()
        .find(|(a, ..)| *a == attribute)
        .map(|&(_, id, amount)| (id, amount, Operation::AddValue))
}

/// `ServerPlayer.updatePlayerAttributes` in the player's tick: its first tick creates the
/// interaction range instances, which carry the creative mode modifiers while it is in
/// creative mode; a new instance or a changed modifier goes to the client. One a plugin or
/// command added under their ids goes, as Vanilla replaces or removes it every tick.
pub fn player_range_update(network_id: i32, player: &mut PlayerData) -> Option<UpdateAttributes> {
    for (attribute, id, _) in CREATIVE_RANGES {
        let own = &mut player.survival.effects.modifiers;
        if own.of(attribute).any(|m| &*m.id == id) {
            own.remove(attribute, id);
            if let Some(saved) = player.survival.attributes.get_mut(attribute) {
                saved.modifiers.retain(|m| &*m.id != id);
            }
        }
    }
    let creative = player.game_mode == hybrid_config::GameMode::Creative;
    if player.survival.creative_ranges == Some(creative) {
        return None;
    }
    player.survival.creative_ranges = Some(creative);
    super::player_attributes(
        network_id,
        player,
        &[
            Attribute::BLOCK_INTERACTION_RANGE,
            Attribute::ENTITY_INTERACTION_RANGE,
        ],
    )
}
