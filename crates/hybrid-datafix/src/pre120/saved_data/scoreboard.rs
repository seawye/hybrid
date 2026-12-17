//! The scoreboard (`SAVED_DATA_SCOREBOARD`): objective criteria of 1.12 to 1.13 statistics
//! (1451.6) and their renames, display names to text components and render types (1514).
//!
//! From 1451.6 on, Vanilla reads an objective's `CriteriaName` (`minecraft.mined:minecraft.stone`)
//! unpacked into a type and an id (`V1451_6.UNPACK_OBJECTIVE_ID`), the id typed by the criterion
//! type (a block, item or entity name), and packs it again when it writes the objective. Every
//! criterion with a `:` comes out in that packed form.

use hybrid_nbt::{Compound, Tag};

use super::super::{block, entity, item, tables, text};
use crate::{Ctx, compound_mut, get_str, list_mut};

/// The scoreboard file's root.
pub(super) fn scoreboard(root: &mut Compound, cx: Ctx) {
    let Some(data) = compound_mut(root, "data") else {
        return;
    };
    for objective in list_mut(data, "Objectives").into_iter().flatten() {
        if let Tag::Compound(objective) = objective {
            objective_fix(objective, cx);
        }
    }
    if cx.runs(1514_0) {
        for team in list_mut(data, "Teams").into_iter().flatten() {
            if let Tag::Compound(team) = team {
                display_name(team);
            }
        }
    }
}

/// One objective (`OBJECTIVE`).
fn objective_fix(objective: &mut Compound, cx: Ctx) {
    if cx.runs(1451_6)
        && let Some(Tag::String(name)) = objective.get_mut("CriteriaName")
    {
        *name = legacy_criterion(name);
    }
    if cx.runs(1514_0) {
        display_name(objective);
        // `ObjectiveRenderTypeFix` reads the criterion as it was before the renames.
        if objective.get("RenderType").and_then(Tag::as_str).is_none() {
            let health = get_str(objective, "CriteriaName") == Some("health");
            objective.insert("RenderType", if health { "hearts" } else { "integer" });
        }
    }
    if let Some(Tag::String(name)) = objective.get_mut("CriteriaName") {
        *name = renamed_criterion(name, cx);
    }
}

/// `ScoreboardDisplayNameFix` (1514): the display name becomes a text component.
fn display_name(c: &mut Compound) {
    if let Some(Tag::String(name)) = c.get_mut("DisplayName") {
        *name = text::plain_json(name);
    }
}

/// `StatsCounterFix`'s objective fix (1451.6): a criterion of a 1.12 statistic as the packed
/// criterion of its 1.13 statistic, `dummy` for statistics 1.13 does not have.
fn legacy_criterion(name: &str) -> String {
    if SPECIAL_CRITERIA.contains(&name) {
        return name.to_owned();
    }
    match unpack_legacy_key(name) {
        Some((kind, key)) => format!("{}:{}", pack_with_dot(kind), pack_with_dot(&key)),
        None => "dummy".to_owned(),
    }
}

/// `StatsCounterFix.unpackLegacyKey`: the 1.13 statistic type and key of a 1.12 statistic.
fn unpack_legacy_key(key: &str) -> Option<(&'static str, String)> {
    if key
        .strip_suffix(".minecraft.spawn_egg")
        .is_some_and(|prefix| SKIP_PREFIXES.contains(&prefix))
    {
        return None;
    }
    if let Some(&(_, custom)) = CUSTOM.iter().find(|(old, _)| *old == key) {
        return Some(("minecraft:custom", custom.to_owned()));
    }
    // `StringUtils.ordinalIndexOf(key, ".", 2)`.
    let split = key.match_indices('.').nth(1)?.0;
    let (prefix, rest) = (&key[..split], &key[split + 1..]);
    let rest = rest.replace('.', ":");
    if prefix == "stat.mineBlock" {
        let block = tables::upgrade_block_name(&rest).map_or(rest.clone(), str::to_owned);
        return Some(("minecraft:mined", block));
    }
    if let Some(&(_, kind)) = ITEM_KEYS.iter().find(|(old, _)| *old == prefix) {
        let item = tables::flattened_item(&rest, 0).map_or(rest.clone(), str::to_owned);
        return Some((kind, item));
    }
    if let Some(&(_, kind)) = ENTITY_KEYS.iter().find(|(old, _)| *old == prefix) {
        let entity = ENTITIES
            .iter()
            .find(|(old, _)| *old == rest)
            .map_or(rest.clone(), |(_, new)| (*new).to_owned());
        return Some((kind, entity));
    }
    None
}

/// The criterion after the renames of its id from 1451.6 on, unpacked and packed again like
/// Vanilla's `OBJECTIVE` hook does.
fn renamed_criterion(name: &str, cx: Ctx) -> String {
    let Some((kind, id)) = name.split_once(':') else {
        // `_special`: packed as the id alone.
        return name.to_owned();
    };
    let kind = namespaced_by_separator(kind, '.');
    let mut id = namespaced_by_separator(id, '.');
    let cx = cx.at_least(1451_6);
    match kind.as_str() {
        "minecraft:mined" => block::block_name(&mut id, cx),
        "minecraft:crafted"
        | "minecraft:used"
        | "minecraft:broken"
        | "minecraft:picked_up"
        | "minecraft:dropped" => id = item_name(id, cx),
        "minecraft:killed" | "minecraft:killed_by" => id = entity_name(id, cx),
        "minecraft:custom" => {
            for (key, old, new) in CUSTOM_RENAMES {
                if cx.runs(*key) && id == *old {
                    (*new).clone_into(&mut id);
                }
            }
        }
        _ => {}
    }
    format!("{}:{}", pack_with_dot(&kind), pack_with_dot(&id))
}

/// An item name (`ITEM_NAME`) after the renames of `cx`'s steps, which the item stack walker
/// runs on a stack's id.
fn item_name(id: String, cx: Ctx) -> String {
    let mut stack = Tag::Compound(
        Compound::with_capacity(2)
            .with("id", id.clone())
            .with("Count", 1i8),
    );
    item::item(&mut stack, cx);
    match &stack {
        Tag::Compound(c) => get_str(c, "id").map_or(id, str::to_owned),
        _ => id,
    }
}

/// An entity name (`ENTITY_NAME`) after the renames of `cx`'s steps, which the entity walker
/// runs on an entity's id.
fn entity_name(id: String, cx: Ctx) -> String {
    let mut entity = Tag::Compound(Compound::with_capacity(1).with("id", id.clone()));
    entity::entity_tree(&mut entity, cx);
    match &entity {
        Tag::Compound(c) => get_str(c, "id").map_or(id, str::to_owned),
        _ => id,
    }
}

/// `NamespacedSchema.replaceNamespaceSeparator(value, separator, newSeparator)`.
fn replace_separator(value: &str, separator: char, new: char) -> String {
    match value.find(separator) {
        Some(0) => format!("minecraft{new}{}", &value[1..]),
        Some(i) => format!("{}{new}{}", &value[..i], &value[i + 1..]),
        None => format!("minecraft{new}{value}"),
    }
}

/// `NamespacedSchema.namespacedStringBySeparator`.
fn namespaced_by_separator(value: &str, separator: char) -> String {
    replace_separator(value, separator, ':')
}

/// `NamespacedSchema.packNamespacedWithDot`.
fn pack_with_dot(location: &str) -> String {
    replace_separator(location, ':', '.')
}

/// The custom statistic renames of `StatsRenameFix`: version key, old and new id.
const CUSTOM_RENAMES: &[(i32, &str, &str)] = &[
    (
        1510_0,
        "minecraft:swim_one_cm",
        "minecraft:walk_on_water_one_cm",
    ),
    (
        1510_0,
        "minecraft:dive_one_cm",
        "minecraft:walk_under_water_one_cm",
    ),
    (2710_0, "minecraft:play_one_minute", "minecraft:play_time"),
];

/// `StatsCounterFix.SPECIAL_OBJECTIVE_CRITERIA`.
const SPECIAL_CRITERIA: &[&str] = &[
    "dummy",
    "trigger",
    "deathCount",
    "playerKillCount",
    "totalKillCount",
    "health",
    "food",
    "air",
    "armor",
    "xp",
    "level",
    "killedByTeam.aqua",
    "killedByTeam.black",
    "killedByTeam.blue",
    "killedByTeam.dark_aqua",
    "killedByTeam.dark_blue",
    "killedByTeam.dark_gray",
    "killedByTeam.dark_green",
    "killedByTeam.dark_purple",
    "killedByTeam.dark_red",
    "killedByTeam.gold",
    "killedByTeam.gray",
    "killedByTeam.green",
    "killedByTeam.light_purple",
    "killedByTeam.red",
    "killedByTeam.white",
    "killedByTeam.yellow",
    "teamkill.aqua",
    "teamkill.black",
    "teamkill.blue",
    "teamkill.dark_aqua",
    "teamkill.dark_blue",
    "teamkill.dark_gray",
    "teamkill.dark_green",
    "teamkill.dark_purple",
    "teamkill.dark_red",
    "teamkill.gold",
    "teamkill.gray",
    "teamkill.green",
    "teamkill.light_purple",
    "teamkill.red",
    "teamkill.white",
    "teamkill.yellow",
];

/// The prefixes of `StatsCounterFix.SKIP` (each with `.minecraft.spawn_egg`).
const SKIP_PREFIXES: &[&str] = &[
    "stat.craftItem",
    "stat.useItem",
    "stat.breakItem",
    "stat.pickup",
    "stat.drop",
];

/// `StatsCounterFix.CUSTOM_MAP`.
const CUSTOM: &[(&str, &str)] = &[
    ("stat.leaveGame", "minecraft:leave_game"),
    ("stat.playOneMinute", "minecraft:play_one_minute"),
    ("stat.timeSinceDeath", "minecraft:time_since_death"),
    ("stat.sneakTime", "minecraft:sneak_time"),
    ("stat.walkOneCm", "minecraft:walk_one_cm"),
    ("stat.crouchOneCm", "minecraft:crouch_one_cm"),
    ("stat.sprintOneCm", "minecraft:sprint_one_cm"),
    ("stat.swimOneCm", "minecraft:swim_one_cm"),
    ("stat.fallOneCm", "minecraft:fall_one_cm"),
    ("stat.climbOneCm", "minecraft:climb_one_cm"),
    ("stat.flyOneCm", "minecraft:fly_one_cm"),
    ("stat.diveOneCm", "minecraft:dive_one_cm"),
    ("stat.minecartOneCm", "minecraft:minecart_one_cm"),
    ("stat.boatOneCm", "minecraft:boat_one_cm"),
    ("stat.pigOneCm", "minecraft:pig_one_cm"),
    ("stat.horseOneCm", "minecraft:horse_one_cm"),
    ("stat.aviateOneCm", "minecraft:aviate_one_cm"),
    ("stat.jump", "minecraft:jump"),
    ("stat.drop", "minecraft:drop"),
    ("stat.damageDealt", "minecraft:damage_dealt"),
    ("stat.damageTaken", "minecraft:damage_taken"),
    ("stat.deaths", "minecraft:deaths"),
    ("stat.mobKills", "minecraft:mob_kills"),
    ("stat.animalsBred", "minecraft:animals_bred"),
    ("stat.playerKills", "minecraft:player_kills"),
    ("stat.fishCaught", "minecraft:fish_caught"),
    ("stat.talkedToVillager", "minecraft:talked_to_villager"),
    ("stat.tradedWithVillager", "minecraft:traded_with_villager"),
    ("stat.cakeSlicesEaten", "minecraft:eat_cake_slice"),
    ("stat.cauldronFilled", "minecraft:fill_cauldron"),
    ("stat.cauldronUsed", "minecraft:use_cauldron"),
    ("stat.armorCleaned", "minecraft:clean_armor"),
    ("stat.bannerCleaned", "minecraft:clean_banner"),
    (
        "stat.brewingstandInteraction",
        "minecraft:interact_with_brewingstand",
    ),
    ("stat.beaconInteraction", "minecraft:interact_with_beacon"),
    ("stat.dropperInspected", "minecraft:inspect_dropper"),
    ("stat.hopperInspected", "minecraft:inspect_hopper"),
    ("stat.dispenserInspected", "minecraft:inspect_dispenser"),
    ("stat.noteblockPlayed", "minecraft:play_noteblock"),
    ("stat.noteblockTuned", "minecraft:tune_noteblock"),
    ("stat.flowerPotted", "minecraft:pot_flower"),
    (
        "stat.trappedChestTriggered",
        "minecraft:trigger_trapped_chest",
    ),
    ("stat.enderchestOpened", "minecraft:open_enderchest"),
    ("stat.itemEnchanted", "minecraft:enchant_item"),
    ("stat.recordPlayed", "minecraft:play_record"),
    ("stat.furnaceInteraction", "minecraft:interact_with_furnace"),
    (
        "stat.craftingTableInteraction",
        "minecraft:interact_with_crafting_table",
    ),
    ("stat.chestOpened", "minecraft:open_chest"),
    ("stat.sleepInBed", "minecraft:sleep_in_bed"),
    ("stat.shulkerBoxOpened", "minecraft:open_shulker_box"),
];

/// `StatsCounterFix.ITEM_KEYS`.
const ITEM_KEYS: &[(&str, &str)] = &[
    ("stat.craftItem", "minecraft:crafted"),
    ("stat.useItem", "minecraft:used"),
    ("stat.breakItem", "minecraft:broken"),
    ("stat.pickup", "minecraft:picked_up"),
    ("stat.drop", "minecraft:dropped"),
];

/// `StatsCounterFix.ENTITY_KEYS`.
const ENTITY_KEYS: &[(&str, &str)] = &[
    ("stat.entityKilledBy", "minecraft:killed_by"),
    ("stat.killEntity", "minecraft:killed"),
];

/// `StatsCounterFix.ENTITIES`: the 1.12 statistic names of entities.
const ENTITIES: &[(&str, &str)] = &[
    ("Bat", "minecraft:bat"),
    ("Blaze", "minecraft:blaze"),
    ("CaveSpider", "minecraft:cave_spider"),
    ("Chicken", "minecraft:chicken"),
    ("Cow", "minecraft:cow"),
    ("Creeper", "minecraft:creeper"),
    ("Donkey", "minecraft:donkey"),
    ("ElderGuardian", "minecraft:elder_guardian"),
    ("Enderman", "minecraft:enderman"),
    ("Endermite", "minecraft:endermite"),
    ("EvocationIllager", "minecraft:evocation_illager"),
    ("Ghast", "minecraft:ghast"),
    ("Guardian", "minecraft:guardian"),
    ("Horse", "minecraft:horse"),
    ("Husk", "minecraft:husk"),
    ("Llama", "minecraft:llama"),
    ("LavaSlime", "minecraft:magma_cube"),
    ("MushroomCow", "minecraft:mooshroom"),
    ("Mule", "minecraft:mule"),
    ("Ozelot", "minecraft:ocelot"),
    ("Parrot", "minecraft:parrot"),
    ("Pig", "minecraft:pig"),
    ("PolarBear", "minecraft:polar_bear"),
    ("Rabbit", "minecraft:rabbit"),
    ("Sheep", "minecraft:sheep"),
    ("Shulker", "minecraft:shulker"),
    ("Silverfish", "minecraft:silverfish"),
    ("SkeletonHorse", "minecraft:skeleton_horse"),
    ("Skeleton", "minecraft:skeleton"),
    ("Slime", "minecraft:slime"),
    ("Spider", "minecraft:spider"),
    ("Squid", "minecraft:squid"),
    ("Stray", "minecraft:stray"),
    ("Vex", "minecraft:vex"),
    ("Villager", "minecraft:villager"),
    ("VindicationIllager", "minecraft:vindication_illager"),
    ("Witch", "minecraft:witch"),
    ("WitherSkeleton", "minecraft:wither_skeleton"),
    ("Wolf", "minecraft:wolf"),
    ("ZombieHorse", "minecraft:zombie_horse"),
    ("PigZombie", "minecraft:zombie_pigman"),
    ("ZombieVillager", "minecraft:zombie_villager"),
    ("Zombie", "minecraft:zombie"),
];
