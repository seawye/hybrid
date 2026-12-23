//! The entity properties and actions of entities 1.13: more of the state Paper adds to
//! Vanilla's (a fishing hook's distance and weather influence, a trader's drinks, a wither's
//! portals, a bee's rolling override, a cube's wandering, a falling block's expiry, a
//! phantom's spawning player, why an experience orb was added, a piglin's own items) and the
//! states of guardians, skeletons, sulfur cubes, sniffers and witches. The game keeps them
//! where Vanilla or Paper does; see `hybrid_game::plugin_state::more`.

use hybrid_abi::entities::{ActionSpec, entity_action as action, prop};
use hybrid_abi::status;
use hybrid_abi::{Value, value_tag};
use hybrid_base::BlockPos;
use hybrid_data::item::ItemId;
use hybrid_game::entities::Entities;
use hybrid_game::mob::{self, Kind};
use hybrid_game::plugin_state::PiglinItems;
use hybrid_world::entity::EntityId;

use super::entity_gaps::{block, bobber, boolean, flag, float, int, number, uuid, value, whole};
use super::player_props::any_entity;
use super::{PluginWorld, ReadWorld};

type Result<T> = std::result::Result<T, i32>;

/// The lowest `attackTime` of a guardian's attack goal (the value its start sets).
const LASER_START: i32 = -10;

fn ours(p: u32) -> bool {
    (prop::HOOK_MAX_DISTANCE..=prop::SNIFFER_CAN_DIG).contains(&p)
}

fn is_cube(k: Kind) -> bool {
    matches!(k, Kind::Slime | Kind::MagmaCube | Kind::SulfurCube)
}

/// The mob kinds a mob property belongs to; `None` for the properties of other entities.
fn kind_has(p: u32, k: Kind) -> Option<bool> {
    Some(match p {
        prop::GUARDIAN_LASER_TICKS => mob::is_guardian(k),
        prop::PHANTOM_SPAWNER => k == Kind::Phantom,
        prop::SKELETON_POWDER_SNOW_TICKS => k == Kind::Skeleton,
        prop::SULFUR_CUBE_FUSE => k == Kind::SulfurCube,
        prop::TRADER_DRINKS_MILK | prop::TRADER_DRINKS_POTION => k == Kind::WanderingTrader,
        prop::WITHER_PORTALS => k == Kind::Wither,
        prop::BEE_ROLLING_OVERRIDE => k == Kind::Bee,
        prop::CUBE_WANDER => is_cube(k),
        prop::SNIFFER_CAN_DIG => k == Kind::Sniffer,
        _ => return None,
    })
}

/// The entity of a property, `INVALID_ARGUMENT` for an entity without it.
fn entity_of(ents: &Entities, entity: u128, p: u32) -> Result<EntityId> {
    let id = any_entity(ents, entity)?;
    let fits = match p {
        prop::HOOK_MAX_DISTANCE | prop::HOOK_RAIN_INFLUENCED | prop::HOOK_SKY_INFLUENCED => {
            bobber(ents, id).is_ok()
        }
        prop::FALLING_BLOCK_AUTO_EXPIRE => ents.falling_block(id).is_some(),
        prop::XP_ORB_REASON | prop::XP_ORB_SOURCE | prop::XP_ORB_TRIGGER => {
            ents.experience_orb(id).is_some()
        }
        _ => ents
            .mob(id)
            .and_then(|m| kind_has(p, m.kind))
            .unwrap_or(false),
    };
    if fits {
        Ok(id)
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

/// One of this module's properties, `None` for the others.
pub(super) fn get(w: &impl ReadWorld, entity: u128, p: u32) -> Option<Result<Value>> {
    ours(p).then(|| read(w.entities()?, entity, p))
}

fn read(ents: &Entities, entity: u128, p: u32) -> Result<Value> {
    if p == prop::SNIFFER_CAN_DIG {
        // `canDig` finds a path, which a read cannot: `SNIFFER_DIG_POSITION` with `arg` 1.
        return Err(status::UNSUPPORTED);
    }
    let id = entity_of(ents, entity, p)?;
    let more = ents.paper(id).map(|s| s.more.clone()).unwrap_or_default();
    let hook = ents.hook_mods(id);
    let orb = ents.orb_cause(id).unwrap_or_default();
    let mob = || ents.mob(id).ok_or(status::NOT_FOUND);
    Ok(match p {
        prop::HOOK_MAX_DISTANCE => float(f64::from(hook.max_distance)),
        prop::HOOK_RAIN_INFLUENCED => flag(hook.rain),
        prop::HOOK_SKY_INFLUENCED => flag(hook.sky),
        prop::GUARDIAN_LASER_TICKS => int(i64::from(mob::laser_ticks(mob()?).unwrap_or(0))),
        prop::PHANTOM_SPAWNER => uuid(ents.phantom_spawner(id).unwrap_or(0)),
        prop::SKELETON_POWDER_SNOW_TICKS => {
            int(i64::from(mob::powder_snow_ticks(mob()?).unwrap_or(-1)))
        }
        prop::SULFUR_CUBE_FUSE => int(i64::from(mob::sulfur_fuse(mob()?).unwrap_or(-1))),
        prop::TRADER_DRINKS_MILK => flag(more.trader_milk),
        prop::TRADER_DRINKS_POTION => flag(more.trader_potion),
        prop::WITHER_PORTALS => flag(more.wither_portals),
        prop::BEE_ROLLING_OVERRIDE => int(more.bee_rolling.map_or(-1, i64::from)),
        prop::CUBE_WANDER => flag(more.cube_wander),
        prop::FALLING_BLOCK_AUTO_EXPIRE => flag(more.falling_expire),
        prop::XP_ORB_REASON => int(i64::from(orb.reason)),
        prop::XP_ORB_SOURCE => uuid(orb.source),
        _ => uuid(orb.trigger),
    })
}

/// Sets one of this module's properties, `None` for the others: all of them are the entity
/// store's.
pub(super) fn set(ents: &mut Entities, entity: u128, p: u32, v: &Value) -> Option<Result<()>> {
    ours(p).then(|| write(ents, entity, p, v))
}

fn write(ents: &mut Entities, entity: u128, p: u32, v: &Value) -> Result<()> {
    if matches!(
        p,
        prop::PHANTOM_SPAWNER
            | prop::SKELETON_POWDER_SNOW_TICKS
            | prop::XP_ORB_REASON
            | prop::XP_ORB_SOURCE
            | prop::XP_ORB_TRIGGER
            | prop::SNIFFER_CAN_DIG
    ) {
        return Err(status::INVALID_ARGUMENT);
    }
    let id = entity_of(ents, entity, p)?;
    match p {
        prop::HOOK_MAX_DISTANCE => {
            let d = number(v)?;
            if !(0.0..=f64::from(f32::MAX)).contains(&d) {
                return Err(status::INVALID_ARGUMENT);
            }
            #[allow(clippy::cast_possible_truncation, reason = "Paper keeps a float")]
            let d = d as f32;
            ents.change_paper(id, |s| s.hook.max_distance = d);
        }
        prop::HOOK_RAIN_INFLUENCED => {
            let on = boolean(v)?;
            ents.change_paper(id, |s| s.hook.rain = on);
        }
        prop::HOOK_SKY_INFLUENCED => {
            let on = boolean(v)?;
            ents.change_paper(id, |s| s.hook.sky = on);
        }
        prop::GUARDIAN_LASER_TICKS => {
            let ticks = whole(v)?;
            let m = ents.mob_mut(id).ok_or(status::NOT_FOUND)?;
            if ticks < LASER_START || !mob::set_laser_ticks(m, ticks) {
                return Err(status::INVALID_ARGUMENT);
            }
        }
        prop::SULFUR_CUBE_FUSE => {
            let ticks = whole(v)?;
            let m = ents.mob_mut(id).ok_or(status::NOT_FOUND)?;
            if !mob::set_sulfur_fuse(m, ticks) {
                return Err(status::INVALID_ARGUMENT);
            }
            dirty(ents, id);
        }
        prop::TRADER_DRINKS_MILK | prop::TRADER_DRINKS_POTION => {
            let on = boolean(v)?;
            ents.set_trader_drinks(id, p == prop::TRADER_DRINKS_MILK, on);
        }
        prop::WITHER_PORTALS => {
            let on = boolean(v)?;
            ents.set_wither_portals(id, on);
        }
        prop::BEE_ROLLING_OVERRIDE => {
            let rolling = match whole(v)? {
                -1 => None,
                0 => Some(false),
                1 => Some(true),
                _ => return Err(status::INVALID_ARGUMENT),
            };
            ents.set_bee_rolling(id, rolling);
        }
        prop::CUBE_WANDER => {
            let on = boolean(v)?;
            ents.set_cube_wander(id, on);
        }
        _ => {
            let on = boolean(v)?;
            ents.set_falling_expire(id, on);
        }
    }
    Ok(())
}

fn dirty(ents: &mut Entities, id: EntityId) {
    if let Some(mut e) = ents.store.get_mut(id) {
        e.mark_data_dirty();
    }
}

/// The piglin list `arg` names.
fn piglin_list(arg: i64) -> Result<PiglinItems> {
    match arg {
        0 => Ok(PiglinItems::Barter),
        1 => Ok(PiglinItems::Interest),
        _ => Err(status::INVALID_ARGUMENT),
    }
}

/// The piglin `entity` of the world, `INVALID_ARGUMENT` for another entity.
fn piglin(ents: &Entities, entity: u128) -> Result<EntityId> {
    let id = any_entity(ents, entity)?;
    if ents.mob(id).is_some_and(|m| m.kind == Kind::Piglin) {
        Ok(id)
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

/// The item stack in the SNBT of `data`, empty for empty `data`.
fn stack_of(spec: &ActionSpec) -> Result<hybrid_game::item::ItemStack> {
    let text = super::combat_props::data(spec)?;
    if text.trim().is_empty() {
        return Ok(hybrid_game::item::ItemStack::default());
    }
    let c = hybrid_nbt::snbt::parse_compound(text).map_err(|_| status::INVALID_ARGUMENT)?;
    Ok(hybrid_item::item_nbt::stack_from_nbt(&c))
}

/// Runs one of this module's actions, `None` for the others.
pub(super) fn act(
    w: &mut PluginWorld<'_>,
    entity: u128,
    spec: &ActionSpec,
) -> Option<Result<Value>> {
    let kind = match spec.action {
        action::PIGLIN_SET_ITEMS => return Some(set_piglin_items(w, entity, spec)),
        action::SNIFFER_EXPLORE | action::SNIFFER_DIG_POSITION => Kind::Sniffer,
        action::SULFUR_CUBE_IGNITE | action::SULFUR_CUBE_SWALLOW => Kind::SulfurCube,
        action::WITCH_DRINK => Kind::Witch,
        _ => return None,
    };
    let what = spec.action;
    let (arg, pos) = (spec.arg, spec.pos);
    let stack = match what {
        action::SULFUR_CUBE_SWALLOW | action::WITCH_DRINK => match stack_of(spec) {
            Ok(s) => s,
            Err(e) => return Some(Err(e)),
        },
        _ => hybrid_game::item::ItemStack::default(),
    };
    Some(super::goals::with_mob(w, entity, |t| {
        if t.mob_ref().kind != kind {
            return Err(status::INVALID_ARGUMENT);
        }
        Ok(match what {
            action::SNIFFER_EXPLORE => {
                let add = match arg {
                    0 => false,
                    1 => true,
                    _ => return Err(status::INVALID_ARGUMENT),
                };
                flag(mob::sniffer_explore(
                    t,
                    BlockPos::new(pos.x, pos.y, pos.z),
                    add,
                ))
            }
            action::SNIFFER_DIG_POSITION => match arg {
                0 => mob::calculate_dig_position(t).map_or_else(|| value(value_tag::NONE), block),
                1 => flag(mob::can_dig_here(t)),
                _ => return Err(status::INVALID_ARGUMENT),
            },
            action::SULFUR_CUBE_IGNITE => {
                let imminent = match arg {
                    0 => false,
                    1 => true,
                    _ => return Err(status::INVALID_ARGUMENT),
                };
                flag(mob::cubes_ignite(t, imminent))
            }
            action::SULFUR_CUBE_SWALLOW => {
                if stack.is_empty() {
                    return Err(status::INVALID_ARGUMENT);
                }
                flag(mob::cubes_swallow(t, &stack))
            }
            _ => flag(mob::witch_drink(t, stack)),
        })
    }))
}

/// `PIGLIN_SET_ITEMS`: the item keys of `data`, unknown ones skipped.
fn set_piglin_items(w: &mut PluginWorld<'_>, entity: u128, spec: &ActionSpec) -> Result<Value> {
    let list = piglin_list(spec.arg)?;
    let text = super::combat_props::data(spec)?;
    let mut items: Vec<u16> = Vec::new();
    for key in text.split_whitespace() {
        if let Some(i) = ItemId::by_name(key)
            && !items.contains(&i.0)
        {
            items.push(i.0);
        }
    }
    let ents = w.0.entities_mut();
    let id = piglin(ents, entity)?;
    Ok(flag(ents.set_piglin_items(id, list, items)))
}

/// Runs one of this module's text actions, `None` for the others.
pub(super) fn act_text(
    w: &mut PluginWorld<'_>,
    entity: u128,
    spec: &ActionSpec,
) -> Option<Result<String>> {
    match spec.action {
        action::PIGLIN_ITEMS => Some(piglin_list(spec.arg).and_then(|list| {
            let ents = w.0.entities();
            let id = piglin(ents, entity)?;
            let keys: Vec<&str> = ents
                .piglin_items(id, list)
                .into_iter()
                .map(|i| ItemId(i).name())
                .collect();
            Ok(keys.join(" "))
        })),
        action::SNIFFER_EXPLORED => Some(super::goals::with_mob(w, entity, |t| {
            if t.mob_ref().kind != Kind::Sniffer {
                return Err(status::INVALID_ARGUMENT);
            }
            let lines: Vec<String> = mob::explored_positions(t)
                .iter()
                .map(|g| format!("{} {} {} {}", g.dimension, g.pos.x, g.pos.y, g.pos.z))
                .collect();
            Ok(lines.join("\n"))
        })),
        _ => None,
    }
}
