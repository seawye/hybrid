//! The named properties and actions of the SDK (`src/props/`), generated from the ABI's
//! constant groups `entities::prop`, `worlds::world_prop`, `blocks::block_prop`,
//! `entities::entity_action` and `blocks::block_action`.
//!
//! A property's type comes from its documentation where it names a [`value_tag`] (a UUID, a
//! vector, a float, an integer); every other property is listed below. A property the ABI adds
//! without either fails the test until it is listed: the views grow with the ABI.
//!
//! [`value_tag`]: hybrid_abi::value_tag

use std::fmt::Write as _;

use hybrid_abi::layout::{Abi, ConstLayout};

use super::finish;

/// The documentation of a constant, its lines without the leading space.
fn doc(out: &mut String, indent: &str, lines: &[&str]) {
    let lines: Vec<&str> = lines
        .iter()
        .map(|l| l.strip_prefix(' ').unwrap_or(l))
        .collect();
    super::doc(out, indent, &lines);
}

/// The Rust type of a property's value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Bool,
    Int,
    Float,
    Uuid,
    Vec,
}

impl Ty {
    fn rust(self) -> &'static str {
        match self {
            Ty::Bool => "bool",
            Ty::Int => "i64",
            Ty::Float => "f64",
            Ty::Uuid => "Option<Uuid>",
            Ty::Vec => "Option<Vec3>",
        }
    }
}

/// Flags of entities and players without a value tag in their documentation.
const BOOLS: &str = "
    NO_GRAVITY SILENT GLOWING INVULNERABLE NO_AI PERSISTENT
    CUSTOM_NAME_VISIBLE INVISIBLE ON_GROUND SNEAKING SPRINTING NPC_AI
    NAVIGATING JUMP NPC_LISTED VISIBLE_BY_DEFAULT READY_TO_SHEAR GLIDING
    SWIMMING TAMED PLAYING_DEAD SHIVERING CHARGING COLLIDABLE AWARE
    INCENDIARY MOB_PICKUP ARMOR_STAND_TICKS ARMOR_STAND_MOVES
    MINECART_SLOW_WHEN_EMPTY SAVED HOOK_OPEN_WATER EYE_DROP NO_PHYSICS JUMPING
    RIPTIDING AGGRESSIVE PANDA_EATING PANDA_ON_BACK PANDA_ROLLING
    PANDA_SNEEZING PANDA_SCARED ENDERMAN_SCREAMING ENDERMAN_STARED_AT
    CAMEL_DASHING DANCING HOOK_APPLY_LURE CAN_EXPLODE POSE_FIXED FREEZE_LOCKED
    DESPAWNS_IN_PEACEFUL BURNS_IN_DAY COMBAT_IN COMBAT_TAKING_DAMAGE
    FOX_INTERESTED FOX_LEAPING FOX_FACEPLANTED FOX_DEFENDING CAT_LYING
    CAT_HEAD_UP WOLF_INTERESTED WOLF_WET POLAR_BEAR_STANDING WITCH_DRINKING
    RAIDER_CELEBRATING CHARGING_CROSSBOW BEE_ROLLING TURTLE_GOING_HOME
    TURTLE_LAYING_EGG GUARDIAN_MOVING HORSE_EATING HORSE_REARING CREAKING_ACTIVE
    TRIDENT_GLINT LIGHTNING_VISUAL_ONLY HOOK_RAIN_INFLUENCED HOOK_SKY_INFLUENCED
    TRADER_DRINKS_MILK TRADER_DRINKS_POTION WITHER_PORTALS CUBE_WANDER
    FALLING_BLOCK_AUTO_EXPIRE CLEAR_POTION_COLOR CLEAR_BASE_POTION PLAYER_FLYING
    PLAYER_MAY_FLY PLAYER_SLEEPING_IGNORED PLAYER_TRANSFERRED PLAYER_AFFECTS_SPAWNING
    PLAYER_SEEN_CREDITS
    VOID_DAMAGE HARDCORE RAINING THUNDERING
    LID_OPEN CHEST_BLOCKED ENDER_CHEST_BLOCKED CLEAR_CUSTOM_NAME CLEAR_PROFILE
    CLEAR_NOTE_BLOCK_SOUND CLEAR_EXIT_PORTAL CLEAR_FLOWER
";

/// Counts, ticks, ids and states without a value tag in their documentation.
const INTS: &str = "
    FIRE_TICKS FREEZE_TICKS AIR AGE TICKS_LIVED PORTAL_COOLDOWN NETWORK_ID
    POSE ITEM_USE_HAND ITEM_USE_REMAINING ITEM_USE_START ITEM_USE_END
    NO_DAMAGE_TICKS MAX_NO_DAMAGE_TICKS SPELL ANGER_END MAX_AIR
    MAX_DOMESTICATION HOOK_STATE HOOK_LURE_TIME HOOK_BITE_TIME EYE_LIFE
    BOAT_STATUS NO_ACTION_TICKS HEAD_ROT_SPEED MAX_HEAD_PITCH DANCE_TICKS
    HOOK_MIN_WAIT HOOK_MAX_WAIT HOOK_MIN_LURE_TIME HOOK_MAX_LURE_TIME
    ARROWS_IN_BODY ARROW_REMOVE_TIME STINGERS_IN_BODY STINGER_REMOVE_TIME
    BOOST_TICKS CURRENT_BOOST_TICKS DESPAWN_IN_PEACEFUL FRICTION_STATE
    COMBAT_DURATION COMBAT_LAST_DAMAGE_TIME PANDA_UNHAPPY_TICKS PANDA_SNEEZE_TICKS
    PANDA_EAT_TICKS WITCH_POTION_TICKS RAIDER_TICKS_OUTSIDE_RAID
    BEE_TIME_SINCE_STING SNIFFER_STATE CREEPER_SWELL COPPER_GOLEM_STATE
    FISH_SCHOOL_SIZE FISH_MAX_SCHOOL_SIZE TRIDENT_LOYALTY LIGHTNING_FLASHES
    LIGHTNING_LIFE DRAGON_DEATH_TICKS GUARDIAN_LASER_TICKS
    SKELETON_POWDER_SNOW_TICKS SULFUR_CUBE_FUSE BEE_ROLLING_OVERRIDE XP_ORB_REASON
    PLAYER_FOOD PLAYER_XP_LEVEL PLAYER_XP_TOTAL PLAYER_GAME_MODE
    PLAYER_SELECTED_SLOT PLAYER_TIME PLAYER_WEATHER PLAYER_SATURATED_REGEN_RATE
    PLAYER_UNSATURATED_REGEN_RATE PLAYER_STARVATION_RATE PLAYER_EXP_COOLDOWN
    PLAYER_IDLE_MILLIS PLAYER_DEATH_SCORE PLAYER_FLYING_FALL_DAMAGE
    PLAYER_VIEW_DISTANCE PLAYER_SIMULATION_DISTANCE PLAYER_ENCHANTMENT_SEED
    PLAYER_WARDEN_LEVEL PLAYER_WARDEN_COOLDOWN PLAYER_WARDEN_SINCE_WARNING
    BLOCK_ENTITIES TICKING_BLOCK_ENTITIES
    CAMPFIRE_STOPPED BREWING_RECIPE_TIME SCULK_LISTENER_RANGE
";

/// Numbers without a value tag in their documentation.
const FLOATS: &str = "
    HEALTH MAX_HEALTH ABSORPTION FALL_DISTANCE WIDTH HEIGHT YAW PITCH
    HEAD_YAW BODY_YAW LAST_DAMAGE MINECART_MAX_SPEED MINECART_DERAILED_X
    MINECART_DERAILED_Y MINECART_DERAILED_Z MINECART_FLYING_X MINECART_FLYING_Y
    MINECART_FLYING_Z AIR_DRAG MOVE_SIDEWAYS MOVE_UPWARDS MOVE_FORWARDS
    HOOK_MAX_DISTANCE HURT_DIRECTION PLAYER_SATURATION PLAYER_EXHAUSTION
    PLAYER_XP_PROGRESS PLAYER_FLY_SPEED PLAYER_WALK_SPEED
";

/// Entities without a value tag in their documentation (as the property before them).
const UUIDS: &str = "WITHER_TARGET_LEFT WITHER_TARGET_RIGHT";

/// Properties that are only set (they read a constant).
const WRITE_ONLY: &str = "
    JUMP ITEM_USE_START ITEM_USE_END EYE_SIGNAL_TO DANCE_TICKS
    CLEAR_POTION_COLOR CLEAR_BASE_POTION CLEAR_CUSTOM_NAME CLEAR_PROFILE
    CLEAR_NOTE_BLOCK_SOUND CLEAR_EXIT_PORTAL CLEAR_FLOWER
    PLAYER_SPECTATOR_TARGET
";

/// Properties whose getter and setter take different types: name, getter's, setter's.
const MIXED: &[(&str, Ty, Ty)] = &[("PLAYER_TIME_FIXED", Ty::Bool, Ty::Int)];

/// Properties without a method: reserved, or of several types at once; `get` and `set`
/// reach them.
const SKIPPED: &str = "SNIFFER_CAN_DIG FORGET_MEMORY CREEPER_IGNITER";

/// The type of a property: its documentation's value tag, else the lists above.
#[allow(
    clippy::panic,
    reason = "a test: a property without a type must fail it"
)]
fn ty(name: &str, docs: &str) -> Ty {
    let tagged = if docs.contains("value_tag::UUID") {
        Some(Ty::Uuid)
    } else if docs.contains("value_tag::VEC3") {
        Some(Ty::Vec)
    } else if docs.contains("value_tag::FLOAT") {
        Some(Ty::Float)
    } else if docs.contains("value_tag::INT") {
        Some(Ty::Int)
    } else {
        None
    };
    let listed = [
        (BOOLS, Ty::Bool),
        (INTS, Ty::Int),
        (FLOATS, Ty::Float),
        (UUIDS, Ty::Uuid),
    ]
    .into_iter()
    .filter(|(list, _)| listed(list, name))
    .map(|(_, ty)| ty)
    .collect::<Vec<_>>();
    match (tagged, listed.as_slice()) {
        (Some(ty), []) => ty,
        (None, [ty]) => *ty,
        (None, []) => panic!(
            "the property {name} has no value tag in its documentation: list it in tests/generated/props.rs"
        ),
        _ => panic!("the property {name} is typed twice in tests/generated/props.rs"),
    }
}

/// Whether a list above names a property.
fn listed(list: &str, name: &str) -> bool {
    list.split_whitespace().any(|n| n == name)
}

/// Whether the documentation says the property is only read.
fn read_only(docs: &str) -> bool {
    let lower = docs
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    lower
        .match_indices("read only")
        .any(|(at, _)| !lower[at..].starts_with("read only for"))
}

/// One constant group as the macro's entries.
fn prop_entries(
    out: &mut String,
    group: &str,
    consts: &[ConstLayout],
    keep: impl Fn(&str) -> Option<String>,
) {
    for c in consts {
        let Some(name) = c.name.strip_prefix(group) else {
            continue;
        };
        let Some(method) = keep(name) else {
            continue;
        };
        if listed(SKIPPED, name) {
            continue;
        }
        let docs = c.docs.join(" ");
        let (get, set) = if let Some((_, get, set)) = MIXED.iter().find(|(n, _, _)| *n == name) {
            (Some(*get), Some(*set))
        } else {
            let ty = ty(name, &docs);
            let get = (!listed(WRITE_ONLY, name)).then_some(ty);
            let set = (!read_only(&docs)).then_some(ty);
            (get, set)
        };
        let code = format!("{group}{name}");
        if let Some(ty) = get {
            doc(out, "    ", c.docs);
            let _ = writeln!(out, "    get {method}: {} = {code};", ty.rust());
        }
        if let Some(ty) = set {
            if get.is_some() {
                let _ = writeln!(out, "    /// Sets [`{method}`](Self::{method}).");
            } else {
                doc(out, "    ", c.docs);
            }
            let _ = writeln!(out, "    set set_{method}: {} = {code};", ty.rust());
        }
    }
}

fn props_file(
    of: &str,
    import: &str,
    ty: &str,
    group: &str,
    consts: &[ConstLayout],
    keep: impl Fn(&str) -> Option<String>,
) -> String {
    let mut out = format!(
        "//! Generated from the ABI's definition of {of} by `tests/generated.rs`: do not edit.\n\n\
         #![allow(clippy::doc_markdown, reason = \"the documentation is the definition's\")]\n\n\
         #[allow(unused_imports, reason = \"only some properties take them\")]\n\
         use hybrid_abi::{{Uuid, Vec3}};\n\
         use hybrid_abi::{import};\n\n\
         use {ty};\n\n\
         crate::props::prop_methods! {{\n    impl {name};\n",
        name = ty.rsplit("::").next().unwrap_or(ty),
    );
    prop_entries(&mut out, group, consts, keep);
    out.push_str("}\n");
    finish(out)
}

fn actions_file(of: &str, ty: &str, import: &str, consts: &[ConstLayout]) -> String {
    let group = import.rsplit("::").next().unwrap_or(import);
    let mut out = format!(
        "//! Generated from the ABI's definition of the {of} by `tests/generated.rs`: do not edit.\n\n\
         #![allow(clippy::doc_markdown, reason = \"the documentation is the definition's\")]\n\n\
         use hybrid_abi::{import};\n\n\
         crate::props::action_constructors! {{\n    impl {ty};\n",
    );
    for c in consts {
        let Some(name) = c
            .name
            .strip_prefix(group)
            .and_then(|n| n.strip_prefix("::"))
        else {
            continue;
        };
        doc(&mut out, "    ", c.docs);
        let _ = writeln!(out, "    {} = {group}::{name};", name.to_ascii_lowercase());
    }
    out.push_str("}\n");
    finish(out)
}

/// The generated files below `src/props/`.
pub fn render() -> Vec<(String, String)> {
    let entities: &Abi = &hybrid_abi::entities::LAYOUT;
    let worlds: &Abi = &hybrid_abi::worlds::LAYOUT;
    let blocks: &Abi = &hybrid_abi::blocks::LAYOUT;
    vec![
        (
            "entity.rs".to_owned(),
            props_file(
                "the entity properties",
                "entities::prop",
                "crate::entity::EntityMut",
                "prop::",
                entities.consts,
                |name| (!name.starts_with("PLAYER_")).then(|| name.to_ascii_lowercase()),
            ),
        ),
        (
            "player.rs".to_owned(),
            props_file(
                "the player properties",
                "entities::prop",
                "crate::player::PlayerMut",
                "prop::",
                entities.consts,
                |name| name.strip_prefix("PLAYER_").map(str::to_ascii_lowercase),
            ),
        ),
        (
            "world.rs".to_owned(),
            props_file(
                "the world properties",
                "worlds::world_prop",
                "crate::world::WorldMut",
                "world_prop::",
                worlds.consts,
                |name| Some(name.to_ascii_lowercase()),
            ),
        ),
        (
            "block.rs".to_owned(),
            props_file(
                "the block properties",
                "blocks::block_prop",
                "crate::data_holder::BlockEntityMut",
                "block_prop::",
                blocks.consts,
                |name| Some(name.to_ascii_lowercase()),
            ),
        ),
        (
            "actions.rs".to_owned(),
            actions_file(
                "entity actions",
                "Action",
                "entities::entity_action",
                entities.consts,
            ),
        ),
        (
            "block_actions.rs".to_owned(),
            actions_file(
                "block actions",
                "BlockAction",
                "blocks::block_action",
                blocks.consts,
            ),
        ),
    ]
}
