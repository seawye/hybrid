//! Players freezing in powder snow (`LivingEntity.canFreeze` and `aiStep`'s freezing).

use hybrid_config::GameMode;
use hybrid_data::names;
use hybrid_world::entity::EntityMut;

use super::{DamageSource, Env, hurt};
use crate::state::PlayerData;

/// `SPEED_MODIFIER_POWDER_SNOW_ID`.
const POWDER_SNOW_SPEED: &str = names::block::POWDER_SNOW;

/// `LivingEntity.canFreeze` of a player: not a spectator, not on fire, no leather armor.
pub(super) fn player_can_freeze(
    data: Option<&hybrid_gamedata::GameData>,
    player: &PlayerData,
) -> bool {
    use crate::item::EquipmentSlot;
    use hybrid_data::item::ids;
    if player.game_mode == GameMode::Spectator || player.survival.fire_ticks > 0 {
        return false;
    }
    let leather = [
        ids::LEATHER_BOOTS,
        ids::LEATHER_LEGGINGS,
        ids::LEATHER_CHESTPLATE,
        ids::LEATHER_HELMET,
        ids::LEATHER_HORSE_ARMOR,
    ];
    ![
        EquipmentSlot::Feet,
        EquipmentSlot::Legs,
        EquipmentSlot::Chest,
        EquipmentSlot::Head,
        EquipmentSlot::Body,
    ]
    .into_iter()
    .any(|slot| {
        let id = crate::item::item_id(player.inventory.equipment(slot));
        crate::tags::item_known(
            data,
            id.0,
            hybrid_data::tags::item::FREEZE_IMMUNE_WEARABLES,
        )
        .unwrap_or_else(|| leather.contains(&id))
    })
}

/// `LivingEntity.aiStep`'s freezing: thawing outside powder snow, the powder snow speed
/// penalty and the freeze damage every two seconds once fully frozen.
pub(super) fn tick_freezing(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
) {
    use crate::status::attribute::Attribute;
    let freezes = player_can_freeze(env.data, player);
    let s = &mut player.survival;
    let effect = s.effects.has(hybrid_item::effect::MobEffect::FREEZING);
    if (!freezes || !s.in_powder_snow && !effect) && !freeze_locked(entity) {
        s.ticks_frozen = (s.ticks_frozen - 2).max(0);
    }
    // `updateFrozenEffectMovementSpeedPenalty`: the speed penalty. It stays dirty until the
    // next sync (the next tick's `tickEffects`), as Vanilla's reaches the client with the next
    // tracker pass (`ServerEntity.sendDirtyEntityData`), which runs before the players'
    // connection tick.
    let frozen = s.ticks_frozen;
    if frozen <= 0 {
        s.effects
            .modifiers
            .remove(Attribute::MOVEMENT_SPEED, POWDER_SNOW_SPEED);
    } else {
        let max = crate::contact_blocks::TICKS_TO_FREEZE;
        #[allow(
            clippy::cast_precision_loss,
            reason = "tick counts up to 140 are exact in f32"
        )]
        let percent = frozen.min(max) as f32 / max as f32;
        s.effects.modifiers.set(
            Attribute::MOVEMENT_SPEED,
            POWDER_SNOW_SPEED,
            f64::from(-0.05_f32 * percent),
            crate::status::Operation::AddValue,
        );
    }
    let s = &mut player.survival;
    if s.tick_count % 40 == 0 && s.ticks_frozen >= crate::contact_blocks::TICKS_TO_FREEZE && freezes
    {
        let source = DamageSource::of(env.types.freeze);
        hurt(entity, player, env, source, if effect { 1.5 } else { 1.0 });
    }
}

/// `Entity.freezeForTicks` of a player (`FreezingMobEffect`).
pub(crate) fn freeze_for_ticks(
    data: Option<&hybrid_gamedata::GameData>,
    entity: &EntityMut<'_>,
    player: &mut PlayerData,
    ticks: i32,
) {
    if player_can_freeze(data, player) && !freeze_locked(entity) {
        let s = &mut player.survival;
        s.ticks_frozen = s
            .ticks_frozen
            .saturating_add(ticks)
            .min(crate::contact_blocks::TICKS_TO_FREEZE);
    }
}

/// Paper's `freezeLocked`: a plugin keeps the game from changing the ticks the entity froze.
pub(super) fn freeze_locked(entity: &EntityMut<'_>) -> bool {
    entity
        .as_ref()
        .flags()
        .contains(hybrid_world::entity::EntityFlags::FREEZE_LOCKED)
}
