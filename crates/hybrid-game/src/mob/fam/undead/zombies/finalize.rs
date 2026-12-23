//! Spawn finalization, equipment and villager data of the zombie family.

use super::{zs, zs_mut};
use crate::item::EquipmentSlot;
use crate::mob::equipment;
use crate::mob::fam::{ExtraMob, GroupData, Relation, SpawnContext, SpawnReason};
use crate::mob::{Kind, MobData, kinds};
use crate::rules::Difficulty;
use hybrid_base::Vec3;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_data::item::ids as items;
use hybrid_data::names;

/// `Zombie.finalizeSpawn` (after `Mob.finalizeSpawn`) of every zombie, the classic one too.
pub fn finalize_spawn(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    ctx: &mut SpawnContext<'_>,
    random: &mut crate::mob::fam::SpawnRandom,
) {
    if m.kind == Kind::Giant {
        return;
    }
    if m.kind == Kind::ZombieVillager {
        finalize_villager_type(m, ctx);
    }
    zombie_finalize(data, m, ctx, random);
    match m.kind {
        Kind::Husk => husk_finalize(data, m, ctx, random),
        Kind::Drowned => drowned_finalize(data, m, ctx, random),
        _ => {}
    }
}

/// `Zombie.finalizeSpawn`.
pub fn zombie_finalize(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    ctx: &mut SpawnContext<'_>,
    random: &mut crate::mob::fam::SpawnRandom,
) {
    zombie_finalize_with(data, m, ctx, true, random);
}

/// `Zombie.finalizeSpawn`; `roll_baby` false for a given `ZombieGroupData(false, true)`.
fn zombie_finalize_with(
    game_data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    ctx: &mut SpawnContext<'_>,
    roll_baby: bool,
    random: &mut crate::mob::fam::SpawnRandom,
) {
    let special = ctx.special_multiplier;
    let conversion = ctx.reason == SpawnReason::Conversion;
    if !conversion {
        m.can_pick_up_loot = random.next_float() < 0.55 * special;
    }
    // `ZombieGroupData(getSpawnAsBabyOdds(random), true)` once per spawn group: the later
    // members take the first one's baby status; other group data skips the zombie part.
    let baby = if roll_baby {
        match ctx.group {
            GroupData::None => {
                let baby = random.next_float() < 0.05;
                ctx.group = GroupData::Zombie(baby);
                Some(baby)
            }
            GroupData::Zombie(baby) => Some(baby),
            _ => None,
        }
    } else {
        Some(false)
    };
    if let Some(baby) = baby {
        if baby {
            super::super::set_baby(m, true);
            kinds::zombie_chicken_jockey(game_data, ctx, random);
        }
        let doors = random.next_float() < special * 0.1;
        set_can_break_doors(m, doors);
        if !conversion {
            populate_equipment(m, ctx.difficulty, special, random);
            equipment::populate_default_enchantments(game_data, m, special, random);
        }
    }
    kinds::halloween_head(m, random);
    // `handleAttributes` draws from the zombie's own random (`this.random`).
    let mut own = m.random.clone();
    handle_attributes(m, special, ctx.reason, &mut own);
    m.random = own;
}

/// `finalizeSpawn(CONVERSION, new ZombieGroupData(false, true))` of a zombie villager made
/// from a villager: `Mob.finalizeSpawn` and the zombie part without a baby roll, drawing from
/// the level's `random`.
pub fn finalize_converted(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    ctx: &mut SpawnContext<'_>,
    random: &mut LegacyRandom,
) {
    let mut lent = crate::mob::fam::SpawnRandom::Legacy(random.clone());
    let bonus = lent.triangle(0.0, 0.114_850_000_000_000_01);
    m.attrs.follow_range *= 1.0 + bonus;
    m.nav.update_max_visited_nodes(m.attrs.follow_range);
    m.left_handed = lent.next_float() < 0.05;
    if m.kind == Kind::ZombieVillager {
        finalize_villager_type(m, ctx);
    }
    zombie_finalize_with(data, m, ctx, false, &mut lent);
    if let crate::mob::fam::SpawnRandom::Legacy(back) = lent {
        *random = back;
    }
}

/// `setVillagerData` and `setVillagerDataFinalized` of a zombie villager.
pub fn set_villager_data(m: &mut MobData, ty: u16, profession: u16, level: i32, finalized: bool) {
    let z = zs_mut(m);
    z.villager_type = ty;
    z.profession = profession;
    z.villager_level = level;
    z.data_finalized = finalized;
}

/// `setGossips`, `setTradeOffers` and `setVillagerXp` of a zombie villager.
pub fn set_villager_trades(
    m: &mut MobData,
    gossips: crate::mob::fam::village::gossip::Gossips,
    offers: hybrid_gamedata::trading::MerchantOffers,
    xp: i32,
) {
    let z = zs_mut(m);
    z.gossips = Some(gossips);
    *z.offers = Some(offers);
    z.villager_xp = xp;
}

/// `setCanBreakDoors`: ground navigation only.
pub(super) fn set_can_break_doors(m: &mut MobData, on: bool) {
    crate::mob::movement::set_can_break_doors(m, on);
}

/// `populateDefaultEquipmentSlots` of each zombie kind.
fn populate_equipment(
    m: &mut MobData,
    difficulty: Difficulty,
    special: f32,
    random: &mut crate::mob::fam::SpawnRandom,
) {
    match m.kind {
        Kind::Frostbite => super::frostbite::populate_equipment(m, random),
        Kind::Drowned => {
            if random.next_float() > 0.9 {
                let item = if random.next_int_bounded(16) < 10 {
                    names::item::TRIDENT
                } else {
                    names::item::FISHING_ROD
                };
                m.equipment
                    .set(EquipmentSlot::MainHand, equipment::stack(item));
            }
        }
        Kind::ZombifiedPiglin => {
            let item = if random.next_int_bounded(20) == 0 {
                names::item::GOLDEN_SPEAR
            } else {
                names::item::GOLDEN_SWORD
            };
            m.equipment
                .set(EquipmentSlot::MainHand, equipment::stack(item));
        }
        _ => {
            equipment::populate_default_armor(m, difficulty, special, random);
            let chance = if difficulty == Difficulty::Hard {
                0.05
            } else {
                0.01
            };
            if random.next_float() < chance {
                let weapon = match random.next_int_bounded(6) {
                    0 => names::item::IRON_SWORD,
                    1 => names::item::IRON_SPEAR,
                    _ => names::item::IRON_SHOVEL,
                };
                m.equipment
                    .set(EquipmentSlot::MainHand, equipment::stack(weapon));
            }
        }
    }
}

/// `Zombie.handleAttributes`: reinforcements, knockback resistance, follow range and the
/// leader bonus, drawn from the zombie's own random `random`.
pub fn handle_attributes(
    m: &mut MobData,
    special: f32,
    reason: SpawnReason,
    random: &mut LegacyRandom,
) {
    // `randomizeReinforcementsChance`.
    let base = if m.kind == Kind::ZombifiedPiglin {
        0.0
    } else {
        random.next_double() * f64::from(0.1_f32)
    };
    let knockback = random.next_double() * f64::from(0.05_f32);
    m.attrs.knockback_resistance += knockback;
    let z = zs_mut(m);
    z.reinforcement_base = base;
    z.knockback_bonus = knockback;
    z.refresh_reinforcement();
    let follow = random.next_double() * 1.5 * f64::from(special);
    if follow > 1.0 {
        m.attrs.follow_range *= 1.0 + follow;
        m.nav.update_max_visited_nodes(m.attrs.follow_range);
        zs_mut(m).follow_bonus = follow;
    }
    if random.next_float() < special * 0.05 {
        let bonus = random.next_double() * 0.25 + 0.5;
        let health = random.next_double() * 3.0 + 1.0;
        let z = zs_mut(m);
        z.leader_reinforcement = bonus;
        z.leader_health = health;
        z.refresh_reinforcement();
        m.attrs.max_health *= 1.0 + health;
        if !matches!(
            reason,
            SpawnReason::Conversion | SpawnReason::Load | SpawnReason::DimensionTravel
        ) {
            m.health = m.max_health();
        }
        set_can_break_doors(m, true);
    }
}

/// `ZombieVillager.finalizeVillagerType`: the villager type of the biome.
fn finalize_villager_type(m: &mut MobData, ctx: &SpawnContext<'_>) {
    if zs(m).is_some_and(|z| z.data_finalized) {
        return;
    }
    let name = ctx
        .biome
        .map_or(names::worldgen::biome::PLAINS, |b| &*b.name);
    let ty = villager_type_of_biome(name);
    let id = hybrid_data::registry::VILLAGER_TYPE.id(ty).unwrap_or(0);
    let z = zs_mut(m);
    z.villager_type = id;
    z.data_finalized = true;
}

/// `VillagerType.byBiome`.
pub fn villager_type_of_biome(biome: &str) -> &'static str {
    match biome.strip_prefix("minecraft:").unwrap_or(biome) {
        "badlands" | "desert" | "eroded_badlands" | "wooded_badlands" => {
            names::worldgen::biome::DESERT
        }
        "bamboo_jungle" | "jungle" | "sparse_jungle" => names::worldgen::biome::JUNGLE,
        "savanna_plateau" | "savanna" | "windswept_savanna" => names::worldgen::biome::SAVANNA,
        "deep_frozen_ocean" | "frozen_ocean" | "frozen_river" | "ice_spikes" | "snowy_beach"
        | "snowy_taiga" | "snowy_plains" | "grove" | "snowy_slopes" | "frozen_peaks"
        | "jagged_peaks" => names::item::SNOW,
        "swamp" | "mangrove_swamp" => names::worldgen::biome::SWAMP,
        "old_growth_spruce_taiga"
        | "old_growth_pine_taiga"
        | "windswept_gravelly_hills"
        | "windswept_hills"
        | "taiga"
        | "windswept_forest" => names::worldgen::biome::TAIGA,
        _ => names::worldgen::biome::PLAINS,
    }
}

/// `Husk.finalizeSpawn`: the loot roll again and the camel husk with its parched rider.
fn husk_finalize(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    ctx: &mut SpawnContext<'_>,
    random: &mut crate::mob::fam::SpawnRandom,
) {
    if ctx.reason != SpawnReason::Conversion {
        m.can_pick_up_loot = random.next_float() < 0.55 * ctx.special_multiplier;
    }
    if ctx.reason != SpawnReason::Natural {
        return;
    }
    let Some(level) = ctx.level else {
        return;
    };
    let p = ctx.pos;
    let at = Vec3::new(f64::from(p.x) + 0.5, f64::from(p.y), f64::from(p.z) + 0.5);
    if !super::super::box_free(level, Kind::CamelHusk, at, true) {
        return;
    }
    if random.next_float() >= 0.1 {
        return;
    }
    m.equipment.set(
        EquipmentSlot::MainHand,
        equipment::stack(names::item::IRON_SPEAR),
    );
    let mut camel = MobData::new(Kind::CamelHusk, crate::seeds::new_entity_seed(&ctx.seeds));
    let mut parched = MobData::new(Kind::Parched, crate::seeds::new_entity_seed(&ctx.seeds));
    for mob in [&mut camel, &mut parched] {
        let mut inner = SpawnContext {
            seeds: ctx.seeds.clone(),
            extra: Vec::new(),
            ride: None,
            ..*ctx
        };
        kinds::finalize_spawn_with(data, mob, &mut inner, random);
    }
    let base = ctx.extra.len();
    ctx.extra.push(ExtraMob {
        mob: camel,
        offset: Vec3::ZERO,
        relation: Relation::CarriesIt,
    });
    ctx.extra.push(ExtraMob {
        mob: parched,
        offset: Vec3::ZERO,
        relation: Relation::RidesExtra(base),
    });
}

/// `Drowned.finalizeSpawn`: the nautilus shell and the zombie nautilus jockey.
fn drowned_finalize(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    ctx: &mut SpawnContext<'_>,
    random: &mut crate::mob::fam::SpawnRandom,
) {
    if m.equipment.get(EquipmentSlot::OffHand).is_empty() && random.next_float() < 0.03 {
        m.equipment.set(
            EquipmentSlot::OffHand,
            equipment::stack(names::item::NAUTILUS_SHELL),
        );
        m.equipment.set_guaranteed_drop(EquipmentSlot::OffHand);
    }
    let natural = matches!(ctx.reason, SpawnReason::Natural | SpawnReason::Structure);
    if natural
        && m.equipment.holds(items::TRIDENT.0)
        && random.next_float() < 0.5
        && !m.baby
        && !ctx.biome_is(hybrid_data::tags::biome::MORE_FREQUENT_DROWNED_SPAWNS)
    {
        let mut nautilus = MobData::new(
            Kind::ZombieNautilus,
            crate::seeds::new_entity_seed(&ctx.seeds),
        );
        if ctx.reason == SpawnReason::Structure {
            nautilus.persistent = true;
        }
        let mut inner = SpawnContext {
            seeds: ctx.seeds.clone(),
            extra: Vec::new(),
            ride: None,
            ..*ctx
        };
        kinds::finalize_spawn_with(data, &mut nautilus, &mut inner, random);
        ctx.extra.push(ExtraMob {
            mob: nautilus,
            offset: Vec3::ZERO,
            relation: Relation::CarriesIt,
        });
    }
}

// --- Spears -----------------------------------------------------------------------------
