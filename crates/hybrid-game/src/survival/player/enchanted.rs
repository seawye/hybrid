//! The enchantments of a hurt player's equipment: their damage protection and immunity
//! (`EnchantmentHelper`), moved out of the parent module to keep it within the file size limit.

use hybrid_world::entity::{EntityFlags, EntityMut};

use super::Env;
use crate::state::PlayerData;
use crate::state::damage::{DamageSource, tag};

/// `EnchantmentHelper.getDamageProtection` of a player's equipment.
pub(super) fn protection(
    entity: &EntityMut<'_>,
    player: &PlayerData,
    env: &mut Env<'_>,
    source: &DamageSource,
) -> f32 {
    let data = env.data;
    with_damage_context(
        entity,
        player,
        env,
        source,
        |enchants, equipment, cx, random| enchants.damage_protection(data, equipment, cx, random),
    )
    .unwrap_or(0.0)
}

/// [`protection`] for the plugins' damage event, before the damage: 0 for damage that
/// bypasses effects or enchantments; chance conditions count as met and the level random is
/// left alone.
pub(super) fn protection_preview(
    entity: &EntityMut<'_>,
    player: &PlayerData,
    env: &mut Env<'_>,
    source: &DamageSource,
) -> f32 {
    let data = env.data;
    let types = env.types;
    if types.is(source.kind, tag::BYPASSES_EFFECTS)
        || types.is(source.kind, tag::BYPASSES_ENCHANTMENTS)
    {
        return 0.0;
    }
    with_damage_context(entity, player, env, source, |enchants, equipment, cx, _| {
        enchants.damage_protection(
            data,
            equipment,
            cx,
            &mut hybrid_gamedata::enchant::MetChances,
        )
    })
    .unwrap_or(0.0)
}

/// `EnchantmentHelper.isImmuneToDamage` of a player's equipment (Frost Walker on magma).
pub(super) fn immune_to_damage(
    entity: &EntityMut<'_>,
    player: &PlayerData,
    env: &mut Env<'_>,
    source: &DamageSource,
) -> bool {
    let data = env.data;
    with_damage_context(
        entity,
        player,
        env,
        source,
        |enchants, equipment, cx, random| enchants.immune_to_damage(data, equipment, cx, random),
    )
    .unwrap_or(false)
}

/// Runs `f` with the enchantment context of `source` hurting the player and its non-empty
/// equipment; `None` without equipment.
fn with_damage_context<R>(
    entity: &EntityMut<'_>,
    player: &PlayerData,
    env: &mut Env<'_>,
    source: &DamageSource,
    f: impl FnOnce(
        &hybrid_gamedata::enchant::Enchantments,
        &[(crate::item::EquipmentSlot, &crate::item::ItemStack)],
        &hybrid_gamedata::enchant::EnchantContext<'_>,
        &mut dyn hybrid_gamedata::enchant::FloatRandom,
    ) -> R,
) -> Option<R> {
    let data = env.data?;
    let equipment: Vec<(crate::item::EquipmentSlot, &crate::item::ItemStack)> =
        crate::entity_data::EQUIPMENT_SLOTS
            .iter()
            .map(|&s| (s, player.inventory.equipment(s)))
            .filter(|(_, s)| !s.is_empty())
            .collect();
    if equipment.is_empty() {
        return None;
    }
    let flags = entity.as_ref().flags();
    let this = hybrid_gamedata::predicate::EntityFacts {
        kind: Some(entity.as_ref().kind()),
        on_fire: player.survival.fire_ticks > 0,
        baby: false,
        sneaking: flags.contains(EntityFlags::CROUCHING),
        sprinting: flags.contains(EntityFlags::SPRINTING),
        swimming: flags.contains(EntityFlags::SWIMMING),
        on_ground: flags.contains(EntityFlags::ON_GROUND),
        smelts_loot: false,
        sheep_color: None,
        sheared: false,
        villager_variant: None,
        ..Default::default()
    };
    let cx = hybrid_gamedata::enchant::EnchantContext {
        types: env.types,
        tags: data,
        this: Some(this),
        attacker: None,
        direct_attacker: None,
        attacking_player: None,
        source: Some(hybrid_gamedata::predicate::SourceFacts {
            kind: source.kind,
            is_direct: source.cause.is_some() && source.cause == source.direct,
            direct: None,
            cause: None,
        }),
        raining: false,
        thundering: false,
        location: None,
        enchantment_active: None,
        block_state: None,
    };
    Some(f(&data.enchants, &equipment, &cx, env.random))
}
