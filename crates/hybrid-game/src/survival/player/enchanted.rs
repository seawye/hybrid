//! The enchantments of a hurt player's equipment: their damage protection and immunity
//! (`EnchantmentHelper`), moved out of the parent module to keep it within the file size limit.

use hybrid_gamedata::predicate::EntityFacts;
use hybrid_world::entity::{EntityId, EntityMut};

use super::Env;
use super::lend::{is_lent, lend_world};
use crate::actions::{Game, MobActions};
use crate::hooks::DamageWorld;
use crate::loot::EnchantWorld;
use crate::state::PlayerData;
use crate::state::damage::{Attackers, DamageSource, tag};
use hybrid_gamedata::enchant::ContextEntities;

/// What the hurt of a player reads of the entities behind its damage source.
#[derive(Clone, Copy, Default)]
pub struct HitFacts<'a> {
    /// The armour effectiveness of the source's weapon (Breach, see
    /// [`crate::mob::attack::armor_effectiveness`]).
    pub armor: Option<&'a dyn Fn(f32) -> f32>,
    /// `None` when no enchantment of the player asks for them.
    pub attackers: Option<&'a Attackers>,
}

impl std::fmt::Debug for HitFacts<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HitFacts")
            .field("attackers", &self.attackers)
            .finish_non_exhaustive()
    }
}

/// `EnchantmentHelper.getDamageProtection` of a player's equipment.
pub(super) fn protection(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: &DamageSource,
    attackers: Option<&Attackers>,
) -> f32 {
    let data = env.data;
    with_damage_context(
        entity,
        player,
        env,
        source,
        attackers,
        |enchants, equipment, cx, random| enchants.damage_protection(data, equipment, cx, random),
    )
    .unwrap_or(0.0)
}

/// [`protection`] for the plugins' damage event, before the damage: 0 for damage that
/// bypasses effects or enchantments; chance conditions count as met and the level random is
/// left alone.
pub(super) fn protection_preview(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: &DamageSource,
    attackers: Option<&Attackers>,
) -> f32 {
    let data = env.data;
    let types = env.types;
    if types.is(source.kind, tag::BYPASSES_EFFECTS)
        || types.is(source.kind, tag::BYPASSES_ENCHANTMENTS)
    {
        return 0.0;
    }
    with_damage_context(
        entity,
        player,
        env,
        source,
        attackers,
        |enchants, equipment, cx, _| {
            enchants.damage_protection(
                data,
                equipment,
                cx,
                &mut hybrid_gamedata::enchant::MetChances,
            )
        },
    )
    .unwrap_or(0.0)
}

/// `EnchantmentHelper.isImmuneToDamage` of a player's equipment (Frost Walker on magma).
pub(super) fn immune_to_damage(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: &DamageSource,
    attackers: Option<&Attackers>,
) -> bool {
    let data = env.data;
    with_damage_context(
        entity,
        player,
        env,
        source,
        attackers,
        |enchants, equipment, cx, random| enchants.immune_to_damage(data, equipment, cx, random),
    )
    .unwrap_or(false)
}

/// The non-empty equipment of a player.
fn worn(player: &PlayerData) -> Vec<(crate::item::EquipmentSlot, &crate::item::ItemStack)> {
    crate::entity_data::EQUIPMENT_SLOTS
        .iter()
        .map(|&s| (s, player.inventory.equipment(s)))
        .filter(|(_, s)| !s.is_empty())
        .collect()
}

/// Runs `f` with the enchantment context of `source` hurting the player and its non-empty
/// equipment; `None` without equipment. When a worn enchantment asks the entities themselves,
/// the player goes back into its world for it ([`lend_world`]).
fn with_damage_context<R>(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: &DamageSource,
    attackers: Option<&Attackers>,
    f: impl Fn(
        &hybrid_gamedata::enchant::Enchantments,
        &[(crate::item::EquipmentSlot, &crate::item::ItemStack)],
        &hybrid_gamedata::enchant::EnchantContext<'_>,
        &mut dyn hybrid_gamedata::enchant::FloatRandom,
    ) -> R,
) -> Option<R> {
    let data = env.data?;
    let equipment = worn(player);
    if equipment.is_empty() {
        return None;
    }
    let reads_world = data.enchants.player_reads_world
        && equipment
            .iter()
            .any(|(_, s)| data.enchants.of(s).any(|(e, _)| e.defence_reads_world));
    if reads_world && is_lent(env) {
        let own = entity.as_ref().id();
        let types = env.types;
        let mut random = env.random.clone();
        let r = lend_world(env, entity, player, |world| {
            let Some(DamageWorld::Split(level, ents)) = world else {
                return None;
            };
            let world = EnchantWorld::new(level, ents);
            let equipment = worn(ents.player(own)?);
            let cx = Game::damage_context(&world, Some(data), types, data, own, source);
            Some(f(&data.enchants, &equipment, &cx, &mut random))
        });
        *env.random = random;
        return r;
    }
    let this = crate::state::player::facts::player_facts(entity, player);
    // The player hurts itself (`damage_entity` of its own item).
    let own = entity.as_ref().id();
    let of = |id: Option<EntityId>, facts: Option<EntityFacts>| {
        if id == Some(own) { Some(this) } else { facts }
    };
    let cause = of(source.cause, attackers.and_then(|a| a.cause));
    let direct = of(source.direct, attackers.and_then(|a| a.direct));
    let cx = hybrid_gamedata::enchant::EnchantContext {
        types: env.types,
        tags: data,
        this: Some(this),
        attacker: cause,
        direct_attacker: direct,
        attacking_player: cause.filter(|c| c.player.is_some()),
        source: Some(hybrid_gamedata::predicate::SourceFacts {
            kind: source.kind,
            is_direct: source.is_direct(),
            direct,
            cause,
        }),
        raining: env.level.is_some_and(crate::state::Level::is_raining),
        thundering: env.level.is_some_and(crate::state::Level::is_thundering),
        location: env.level.map(|l| {
            let level: &dyn hybrid_gamedata::enchant::LocationWorld = l;
            (entity.as_ref().pos(), level)
        }),
        entities: ContextEntities::default(),
        enchantment_active: None,
        block_state: None,
    };
    Some(f(&data.enchants, &equipment, &cx, env.random))
}
