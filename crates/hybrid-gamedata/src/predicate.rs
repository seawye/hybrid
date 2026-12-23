//! Entity and damage source predicates (Vanilla `EntityPredicate`, `DamageSourcePredicate`):
//! parsed once from data pack JSON and tested against a small view of the world. Loot
//! conditions and enchantment requirements share them; unknown parts make a predicate fail
//! (they are reported by the parser).
//!
//! Only parts the few [`EntityFacts`] answer are read here. The complete predicate is
//! `crate::advancements::predicate`: loot takes it for conditions with other parts, enchantment
//! requirements for exactly the parts [`EntityPredicate::split`] leaves over.

use crate::advancements::predicate::{DistancePredicate, LocationPredicate};
use crate::enchant::LocationWorld;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::entity::EntityTypeId;
use hybrid_data::names;
use hybrid_data::registry::{HolderSetRef, is_identifier};
use serde_json::{Map, Value};

use hybrid_item::damage::{DamageKind, DamageTypes, tag};

/// A set of entity types: a tag (resolved against the loaded tags) or a list of types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeSet {
    Tag(Box<str>),
    Types(Box<[u16]>),
}

impl TypeSet {
    /// Parses `"#ns:tag"`, `"ns:type"` or a list of types.
    pub fn parse(v: &Value) -> Option<TypeSet> {
        match v {
            Value::String(s) => Some(match HolderSetRef::parse(s) {
                HolderSetRef::Tag(t) => TypeSet::Tag(t.into()),
                HolderSetRef::Id(_) => TypeSet::Types(Box::new([type_id(s)?])),
            }),
            Value::Array(a) => Some(TypeSet::Types(
                a.iter()
                    .map(|x| x.as_str().and_then(type_id))
                    .collect::<Option<Vec<_>>>()?
                    .into(),
            )),
            _ => None,
        }
    }

    /// Whether `kind` is in the set.
    #[inline]
    pub fn contains(&self, kind: EntityTypeId, tags: &dyn EntityTags) -> bool {
        match self {
            TypeSet::Tag(t) => tags.entity_in_tag(kind, t),
            TypeSet::Types(ids) => ids.contains(&kind.0),
        }
    }
}

/// Entity type tags as loaded from the data packs.
pub trait EntityTags {
    /// Whether an entity type is in a tag (`ns:path` without `#`).
    fn entity_in_tag(&self, kind: EntityTypeId, tag: &str) -> bool;
}

fn type_id(name: &str) -> Option<u16> {
    hybrid_data::registry::ENTITY_TYPE.id(name)
}

/// The entity facts predicates test.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EntityFacts {
    pub kind: Option<EntityTypeId>,
    pub on_fire: bool,
    pub baby: bool,
    pub sneaking: bool,
    pub sprinting: bool,
    pub swimming: bool,
    pub on_ground: bool,
    /// The main hand item has an enchantment of `#minecraft:smelts_loot` (Fire Aspect).
    pub smelts_loot: bool,
    /// A sheep's colour (`DyeColor` id) and whether it is sheared.
    pub sheep_color: Option<u8>,
    pub sheared: bool,
    /// A villager's or zombie villager's type (`minecraft:villager_type` id).
    pub villager_variant: Option<u16>,
    /// The climate variant of a chicken, cow or pig: 0 cold, 1 temperate, 2 warm.
    pub farm_variant: Option<u8>,
    /// `is_flying`: gliding or flying with the creative abilities.
    pub flying: bool,
    /// `movement.fall_distance`.
    pub fall_distance: f64,
    /// The position, where the entity is in the level of the context.
    pub pos: Option<Vec3>,
    /// `mainSupportingBlockPos` of an entity on the ground.
    pub supporting: Option<BlockPos>,
    /// A fishing hook and whether it fishes in open water.
    pub fishing_hook: Option<bool>,
    /// The type of the entity this one rides.
    pub vehicle: Option<EntityTypeId>,
    /// The size of a slime, magma cube or sulfur cube.
    pub cube_size: Option<i32>,
    /// A raider: `hasRaid` (in a raid or near an active one) and `isCaptain` (a patrol or wave
    /// leader wearing the ominous banner).
    pub raider: Option<(bool, bool)>,
    /// A mooshroom's colour: 0 red, 1 brown.
    pub mooshroom_variant: Option<u8>,
    /// `is_fall_flying`: gliding with elytra.
    pub fall_flying: bool,
    /// `is_in_water`.
    pub in_water: bool,
    /// A player's game mode (wire id) and food level.
    pub player: Option<(i32, i32)>,
    /// `tickCount` (`periodic_tick`).
    pub tick_count: i32,
    /// `getKnownMovement()` in blocks per tick (`movement`).
    pub movement: Vec3,
}

/// `EntityPredicate`: the parts the game evaluates; other parts are unsupported and make it
/// fail.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityPredicate {
    pub types: Option<TypeSet>,
    /// `flags`: `is_on_fire`, `is_baby`, `is_sneaking`, `is_sprinting`, `is_swimming`,
    /// `is_on_ground` (`None` = any).
    pub on_fire: Option<bool>,
    pub baby: Option<bool>,
    pub sneaking: Option<bool>,
    pub sprinting: Option<bool>,
    pub swimming: Option<bool>,
    pub on_ground: Option<bool>,
    /// `equipment.mainhand` with an enchantment of `#minecraft:smelts_loot`.
    pub smelts_loot: bool,
    /// `components` `minecraft:sheep/color`.
    pub sheep_color: Option<u8>,
    /// `type_specific/sheep` `sheared`.
    pub sheared: Option<bool>,
    /// `components` `minecraft:chicken/variant`, `minecraft:cow/variant` or
    /// `minecraft:pig/variant`: 0 cold, 1 temperate, 2 warm.
    pub farm_variant: Option<u8>,
    /// `predicates` `minecraft:villager/variant`: the villager types (`villager_type` ids).
    pub villager_variants: Option<Vec<u16>>,
    /// `flags.is_flying`.
    pub flying: Option<bool>,
    /// `movement`: the bounds of x, y, z, speed, horizontal speed, vertical speed (per
    /// second) and fall distance.
    pub movement: Option<Box<MovementBounds>>,
    /// `periodic_tick`.
    pub periodic_tick: Option<i32>,
    /// `location`: at the entity's position.
    pub location: Option<Box<LocationPredicate>>,
    /// `stepping_on`: at the block an entity on the ground stands on.
    pub stepping_on: Option<Box<LocationPredicate>>,
    /// `movement_affected_by`: at the block below that affects the movement (Soul Speed).
    pub movement_affected_by: Option<Box<LocationPredicate>>,
    /// `distance`: from the origin of the context.
    pub distance: Option<Box<DistancePredicate>>,
    /// `type_specific/fishing_hook`: a hook, with `in_open_water` if given.
    pub fishing_hook: Option<Option<bool>>,
    /// `vehicle`: the types of the ridden entity (other parts are not evaluated).
    pub vehicle: Option<TypeSet>,
    /// `type_specific/cube_mob` `size`: the inclusive bounds.
    pub cube_size: Option<(Option<i32>, Option<i32>)>,
    /// `type_specific/raider`: `has_raid` and `is_captain` (both default false).
    pub raider: Option<(bool, bool)>,
    /// `components` `minecraft:mooshroom/variant`: 0 red, 1 brown.
    pub mooshroom_variant: Option<u8>,
    /// `flags.is_fall_flying`.
    pub fall_flying: Option<bool>,
    /// `flags.is_in_water`.
    pub in_water: Option<bool>,
    /// `vehicle: {}`: rides anything.
    pub in_vehicle: bool,
    /// `type_specific/player`: a player, in one of the game modes (wire ids) if given, with
    /// at least / at most this food level if given.
    pub player: Option<PlayerPredicate>,
    /// Has parts that are not evaluated.
    pub unsupported: bool,
}

/// The `flags` of an entity predicate.
fn parse_flags(p: &mut EntityPredicate, v: &Value) {
    let flag = |name: &str| v.get(name).and_then(Value::as_bool);
    p.on_fire = flag("is_on_fire");
    p.baby = flag("is_baby");
    p.sneaking = flag("is_sneaking");
    p.sprinting = flag("is_sprinting");
    p.swimming = flag("is_swimming");
    p.on_ground = flag("is_on_ground");
    p.flying = flag("is_flying");
    p.fall_flying = flag("is_fall_flying");
    p.in_water = flag("is_in_water");
    let known = [
        "is_on_fire",
        "is_baby",
        "is_sneaking",
        "is_sprinting",
        "is_swimming",
        "is_on_ground",
        "is_flying",
        "is_fall_flying",
        "is_in_water",
    ];
    p.unsupported |= v
        .as_object()
        .is_some_and(|f| f.keys().any(|k| !known.contains(&k.as_str())));
}

/// The `components` of an entity predicate: the variants of sheep, mooshrooms and farm animals.
fn parse_components(p: &mut EntityPredicate, v: &Value) {
    const FARM: [&str; 3] = [
        names::data_component_type::CHICKEN_VARIANT,
        names::data_component_type::COW_VARIANT,
        names::data_component_type::PIG_VARIANT,
    ];
    const MOOSHROOM: &str = names::data_component_type::MOOSHROOM_VARIANT;
    let known = v.as_object().is_some_and(|c| {
        c.keys().all(|k| {
            k == names::data_component_type::SHEEP_COLOR
                || k == MOOSHROOM
                || FARM.contains(&k.as_str())
        })
    });
    let mooshroom = v.get(MOOSHROOM);
    p.mooshroom_variant = mooshroom.and_then(Value::as_str).and_then(|name| {
        match name.strip_prefix("minecraft:").unwrap_or(name) {
            "red" => Some(0),
            "brown" => Some(1),
            _ => None,
        }
    });
    p.unsupported |= mooshroom.is_some() && p.mooshroom_variant.is_none();
    p.sheep_color = v
        .get(names::data_component_type::SHEEP_COLOR)
        .and_then(Value::as_str)
        .and_then(dye_id);
    let farm = FARM.iter().find_map(|k| v.get(*k));
    p.farm_variant = farm.and_then(Value::as_str).and_then(|name| {
        match name.strip_prefix("minecraft:").unwrap_or(name) {
            "cold" => Some(0),
            "temperate" => Some(1),
            "warm" => Some(2),
            _ => None,
        }
    });
    p.unsupported |= !known
        || (v.get(names::data_component_type::SHEEP_COLOR).is_some() && p.sheep_color.is_none())
        || (farm.is_some() && p.farm_variant.is_none());
}

impl EntityPredicate {
    /// Parses an entity predicate object. Both `type` and `minecraft:entity_type` (the
    /// component form of 26.3 enchantment requirements) name the types.
    pub fn parse(v: &Value) -> EntityPredicate {
        let mut p = EntityPredicate::default();
        let Some(o) = v.as_object() else {
            p.unsupported = !v.is_null();
            return p;
        };
        for (k, v) in o {
            match k.trim_start_matches("minecraft:") {
                "type" | "entity_type" => {
                    p.types = TypeSet::parse(v);
                    p.unsupported |= p.types.is_none();
                }
                "flags" => parse_flags(&mut p, v),
                "components" => parse_components(&mut p, v),
                "vehicle" if v.as_object().is_some_and(serde_json::Map::is_empty) => {
                    p.in_vehicle = true;
                }
                "type_specific/player" => {
                    p.player = PlayerPredicate::parse(v);
                    p.unsupported |= p.player.is_none();
                }
                "vehicle" => {
                    // Only the type of the vehicle (the jockey drops).
                    p.vehicle = v
                        .as_object()
                        .filter(|o| o.len() == 1)
                        .and_then(|o| o.iter().next())
                        .filter(|(k, _)| {
                            matches!(k.trim_start_matches("minecraft:"), "type" | "entity_type")
                        })
                        .and_then(|(_, t)| TypeSet::parse(t));
                    p.unsupported |= p.vehicle.is_none();
                }
                "type_specific/cube_mob" => {
                    let only = v.as_object().is_some_and(|o| o.len() == 1);
                    p.cube_size = v.get("size").and_then(int_bounds);
                    p.unsupported |= !only || p.cube_size.is_none();
                }
                "type_specific/raider" => {
                    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
                    let known = v.as_object().is_some_and(|o| {
                        o.iter().all(|(k, f)| {
                            matches!(k.as_str(), "has_raid" | "is_captain") && f.is_boolean()
                        })
                    });
                    p.raider = Some((flag("has_raid"), flag("is_captain")));
                    p.unsupported |= !known;
                }
                "movement" => {
                    p.movement = movement_bounds(v).map(Box::new);
                    p.unsupported |= p.movement.is_none();
                }
                "periodic_tick" => {
                    p.periodic_tick = v
                        .as_i64()
                        .and_then(|n| i32::try_from(n).ok())
                        .filter(|&n| n > 0);
                    p.unsupported |= p.periodic_tick.is_none();
                }
                "location" => p.location = p.location_part(v),
                "stepping_on" => p.stepping_on = p.location_part(v),
                "movement_affected_by" => p.movement_affected_by = p.location_part(v),
                "distance" => {
                    p.distance = DistancePredicate::parse(v).ok().map(Box::new);
                    p.unsupported |= p.distance.is_none();
                }
                "type_specific/fishing_hook" => {
                    p.fishing_hook = Some(v.get("in_open_water").and_then(Value::as_bool));
                }
                "type_specific/sheep" => {
                    p.sheared = v.get("sheared").and_then(Value::as_bool);
                }
                "predicates" => {
                    // Only the villager type of the villager trades.
                    let only = v.as_object().is_some_and(|c| {
                        c.keys()
                            .all(|k| k == names::data_component_type::VILLAGER_VARIANT)
                    });
                    let variants = v
                        .get(names::data_component_type::VILLAGER_VARIANT)
                        .and_then(villager_types);
                    p.unsupported |= !only || variants.is_none();
                    p.villager_variants = variants;
                }
                "equipment" => {
                    // Only the smelting check of the mob loot tables.
                    let tag = v
                        .pointer("/mainhand/predicates/minecraft:enchantments/0/enchantments")
                        .and_then(Value::as_str);
                    let only = v.as_object().is_some_and(|e| e.len() == 1);
                    if only && tag == Some("#minecraft:smelts_loot") {
                        p.smelts_loot = true;
                    } else {
                        p.unsupported = true;
                    }
                }
                _ => p.unsupported = true,
            }
        }
        p
    }

    /// The location predicate of a part; one that is not valid makes the whole unsupported.
    fn location_part(&mut self, v: &Value) -> Option<Box<LocationPredicate>> {
        let location = LocationPredicate::parse(v)
            .ok()
            .filter(LocationPredicate::is_supported);
        self.unsupported |= location.is_none();
        location.map(Box::new)
    }

    /// Whether testing it needs the level of the context.
    pub(crate) fn needs_level(&self) -> bool {
        self.location.is_some()
            || self.stepping_on.is_some()
            || self.movement_affected_by.is_some()
            || self.distance.is_some()
    }

    /// Splits the parts of an entity predicate of an enchantment into those the facts of the
    /// context answer (all Vanilla's own enchantments use, and the ones that read the place of
    /// the entity) and those left to the complete predicate.
    pub(crate) fn split(parts: &Map<String, Value>) -> (Map<String, Value>, Map<String, Value>) {
        let of_facts = |k: &str, part: &Value| {
            let single = Value::Object(std::iter::once((k.to_owned(), part.clone())).collect());
            let p = EntityPredicate::parse(&single);
            if p.unsupported {
                return false;
            }
            match k.trim_start_matches("minecraft:") {
                "type"
                | "entity_type"
                | "location"
                | "stepping_on"
                | "movement_affected_by"
                | "distance"
                | "movement"
                | "periodic_tick"
                | "type_specific/player" => true,
                // Entities that are not living pass the last two whatever they ask for.
                "flags" => p.sneaking.is_none() && p.baby.is_none() && p.fall_flying != Some(true),
                // The facts of a ticking player do not know what it rides.
                "vehicle" => p.in_vehicle,
                _ => false,
            }
        };
        let (facts, rest): (Vec<_>, Vec<_>) = parts
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .partition(|(k, v)| of_facts(k, v));
        (facts.into_iter().collect(), rest.into_iter().collect())
    }

    /// The parts that read the level (`origin`: that of the context); without one they do not
    /// hold.
    fn test_level(&self, e: &EntityFacts, origin: Option<(Vec3, &dyn LocationWorld)>) -> bool {
        let (Some((origin, world)), Some(pos)) = (origin, e.pos) else {
            return false;
        };
        let at_block = |p: &LocationPredicate, offset: f32| {
            let b = world.on_pos(pos, e.supporting, offset);
            let center = |v: i32| f64::from(v) + 0.5;
            world.location_matches(p, Vec3::new(center(b.x), center(b.y), center(b.z)))
        };
        self.distance
            .as_ref()
            .is_none_or(|d| d.matches(origin, pos))
            && self
                .location
                .as_ref()
                .is_none_or(|p| world.location_matches(p, pos))
            && self
                .stepping_on
                .as_ref()
                .is_none_or(|p| e.on_ground && at_block(p, 1.0e-5))
            && self
                .movement_affected_by
                .as_ref()
                .is_none_or(|p| at_block(p, 0.500_001))
    }

    /// Whether `entity` matches; a missing entity never does. `origin` is the origin of the
    /// context and its level, for the parts that read it.
    pub fn test(
        &self,
        entity: Option<&EntityFacts>,
        tags: &dyn EntityTags,
        origin: Option<(Vec3, &dyn LocationWorld)>,
    ) -> bool {
        let Some(e) = entity else {
            return false;
        };
        if self.unsupported {
            return false;
        }
        if let Some(t) = &self.types
            && !e.kind.is_some_and(|k| t.contains(k, tags))
        {
            return false;
        }
        if self.smelts_loot && !e.smelts_loot {
            return false;
        }
        if self.sheep_color.is_some() && self.sheep_color != e.sheep_color {
            return false;
        }
        if self.farm_variant.is_some() && self.farm_variant != e.farm_variant {
            return false;
        }
        if let Some(types) = &self.villager_variants
            && !e.villager_variant.is_some_and(|v| types.contains(&v))
        {
            return false;
        }
        if self
            .sheared
            .is_some_and(|s| e.sheep_color.is_none() || s != e.sheared)
        {
            return false;
        }
        let flag = |want: Option<bool>, have: bool| want.is_none_or(|w| w == have);
        flag(self.on_fire, e.on_fire)
            && flag(self.baby, e.baby)
            && flag(self.sneaking, e.sneaking)
            && flag(self.sprinting, e.sprinting)
            && flag(self.swimming, e.swimming)
            && flag(self.on_ground, e.on_ground)
            && flag(self.flying, e.flying)
            && flag(self.fall_flying, e.fall_flying)
            && flag(self.in_water, e.in_water)
            && (!self.in_vehicle || e.vehicle.is_some())
            && self
                .player
                .as_ref()
                .is_none_or(|p| e.player.is_some_and(|(mode, food)| p.test(mode, food)))
            && self
                .vehicle
                .as_ref()
                .is_none_or(|t| e.vehicle.is_some_and(|k| t.contains(k, tags)))
            && self.cube_size.is_none_or(|(min, max)| {
                e.cube_size
                    .is_some_and(|s| min.is_none_or(|m| m <= s) && max.is_none_or(|m| s <= m))
            })
            && self.raider.is_none_or(|r| e.raider == Some(r))
            && self
                .mooshroom_variant
                .is_none_or(|v| e.mooshroom_variant == Some(v))
            && self
                .movement
                .as_ref()
                .is_none_or(|b| movement_matches(b, e))
            && self
                .periodic_tick
                .is_none_or(|n| e.tick_count.checked_rem(n) == Some(0))
            && self.fishing_hook.is_none_or(|want| {
                e.fishing_hook
                    .is_some_and(|open| want.is_none_or(|w| w == open))
            })
            && (!self.needs_level() || self.test_level(e, origin))
    }
}

/// `PlayerPredicate`: the parts the game evaluates (`gamemode`, `food.level`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerPredicate {
    /// The game modes (wire ids); `None` = any.
    pub game_modes: Option<Vec<i32>>,
    /// `food.level`: the inclusive bounds.
    pub food_level: Option<(Option<i32>, Option<i32>)>,
}

impl PlayerPredicate {
    /// Parses a `type_specific/player` object; `None` when it has parts that are not
    /// evaluated.
    fn parse(v: &Value) -> Option<PlayerPredicate> {
        let o = v.as_object()?;
        let mut p = PlayerPredicate::default();
        for (k, v) in o {
            match k.as_str() {
                "gamemode" => {
                    let names: Vec<&str> = match v {
                        Value::String(s) => vec![s.as_str()],
                        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
                        _ => return None,
                    };
                    let modes = names
                        .into_iter()
                        .map(|n| {
                            ["survival", "creative", "adventure", "spectator"]
                                .iter()
                                .position(|m| *m == n)
                                .and_then(|i| i32::try_from(i).ok())
                        })
                        .collect::<Option<Vec<i32>>>()?;
                    p.game_modes = Some(modes);
                }
                "food" => {
                    let food = v.as_object()?;
                    if food.keys().any(|k| k != "level") {
                        return None;
                    }
                    p.food_level = Some(int_bounds(food.get("level")?)?);
                }
                _ => return None,
            }
        }
        Some(p)
    }

    fn test(&self, mode: i32, food: i32) -> bool {
        self.game_modes.as_ref().is_none_or(|m| m.contains(&mode))
            && self.food_level.is_none_or(|(min, max)| {
                min.is_none_or(|m| m <= food) && max.is_none_or(|m| food <= m)
            })
    }
}

/// `MinMaxBounds.Ints`: an exact number or `{min, max}`.
/// The bounds of a `MovementPredicate`: `x`, `y`, `z`, `speed`, `horizontal_speed`,
/// `vertical_speed` and `fall_distance` (`MinMaxBounds.Doubles`).
pub type MovementBounds = [(Option<f64>, Option<f64>); 7];

/// Parses a `MovementPredicate`.
fn movement_bounds(v: &Value) -> Option<MovementBounds> {
    const KEYS: [&str; 7] = [
        "x",
        "y",
        "z",
        "speed",
        "horizontal_speed",
        "vertical_speed",
        "fall_distance",
    ];
    let o = v.as_object()?;
    if !o.keys().all(|k| KEYS.contains(&k.as_str())) {
        return None;
    }
    let mut out = [(None, None); 7];
    for (slot, key) in out.iter_mut().zip(KEYS) {
        *slot = match o.get(key) {
            None => (None, None),
            Some(Value::Object(b)) => {
                if !b.keys().all(|k| k == "min" || k == "max") {
                    return None;
                }
                let bound = |k: &str| match b.get(k) {
                    None => Some(None),
                    Some(n) => n.as_f64().map(Some),
                };
                (bound("min")?, bound("max")?)
            }
            Some(n) => {
                let n = n.as_f64()?;
                (Some(n), Some(n))
            }
        };
    }
    Some(out)
}

/// `MovementPredicate.matches` with `getKnownMovement().scale(20)`; the speeds compare their
/// squares (`matchesSqr`).
fn movement_matches(b: &MovementBounds, e: &EntityFacts) -> bool {
    let plain = |(min, max): (Option<f64>, Option<f64>), v: f64| {
        min.is_none_or(|m| m <= v) && max.is_none_or(|m| v <= m)
    };
    let sqr = |(min, max): (Option<f64>, Option<f64>), v: f64| {
        min.is_none_or(|m| m * m <= v) && max.is_none_or(|m| v <= m * m)
    };
    let (x, y, z) = (
        e.movement.x * 20.0,
        e.movement.y * 20.0,
        e.movement.z * 20.0,
    );
    plain(b[0], x)
        && plain(b[1], y)
        && plain(b[2], z)
        && sqr(b[3], x * x + y * y + z * z)
        && sqr(b[4], x * x + z * z)
        && plain(b[5], y.abs())
        && plain(b[6], e.fall_distance)
}

fn int_bounds(v: &Value) -> Option<(Option<i32>, Option<i32>)> {
    let int = |v: &Value| v.as_i64().and_then(|n| i32::try_from(n).ok());
    match v {
        Value::Object(o) if o.keys().all(|k| k == "min" || k == "max") => {
            let bound = |k: &str| match o.get(k) {
                None => Some(None),
                Some(v) => int(v).map(Some),
            };
            Some((bound("min")?, bound("max")?))
        }
        other => int(other).map(|n| (Some(n), Some(n))),
    }
}

/// A `villager_type` holder set of ids (a single id or a list; tags are not supported).
fn villager_types(v: &Value) -> Option<Vec<u16>> {
    let one = |s: &str| hybrid_data::registry::VILLAGER_TYPE.id(s);
    match v {
        Value::String(s) if !s.starts_with('#') => Some(vec![one(s)?]),
        Value::Array(list) => list.iter().map(|e| e.as_str().and_then(one)).collect(),
        _ => None,
    }
}

/// The damage source facts predicates test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceFacts {
    pub kind: DamageKind,
    /// `isDirect`: the direct entity is the causing entity.
    pub is_direct: bool,
    pub direct: Option<EntityFacts>,
    pub cause: Option<EntityFacts>,
}

/// `DamageSourcePredicate`: `tags`, `is_direct`, `direct_entity`, `source_entity`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DamageSourcePredicate {
    /// Tag bits with their expected value.
    pub tags: Vec<(u64, bool)>,
    pub is_direct: Option<bool>,
    pub direct_entity: Option<EntityPredicate>,
    pub source_entity: Option<EntityPredicate>,
    pub unsupported: bool,
}

impl DamageSourcePredicate {
    /// Parses a damage source predicate object.
    pub fn parse(v: &Value) -> DamageSourcePredicate {
        let mut p = DamageSourcePredicate::default();
        let Some(o) = v.as_object() else {
            p.unsupported = true;
            return p;
        };
        for (k, v) in o {
            match k.as_str() {
                "tags" => {
                    for t in v.as_array().into_iter().flatten() {
                        let id = t
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .trim_start_matches('#');
                        let expected = t.get("expected").and_then(Value::as_bool).unwrap_or(true);
                        match tag::NAMES.iter().find(|(n, _)| is_identifier(n, id)) {
                            Some(&(_, bit)) => p.tags.push((bit, expected)),
                            None => p.unsupported = true,
                        }
                    }
                }
                "is_direct" => p.is_direct = v.as_bool(),
                "direct_entity" => p.direct_entity = Some(EntityPredicate::parse(v)),
                "source_entity" => p.source_entity = Some(EntityPredicate::parse(v)),
                _ => p.unsupported = true,
            }
        }
        p
    }

    pub(crate) fn entities(&self) -> impl Iterator<Item = &EntityPredicate> {
        self.direct_entity.iter().chain(&self.source_entity)
    }

    /// Whether every part is evaluated, also of the entity predicates.
    pub(crate) fn is_supported(&self) -> bool {
        !self.unsupported && self.entities().all(|p| !p.unsupported)
    }

    /// Whether testing it needs the level of the context.
    pub(crate) fn needs_level(&self) -> bool {
        self.entities().any(EntityPredicate::needs_level)
    }

    /// Whether `source` matches; `origin` as in [`EntityPredicate::test`].
    pub fn test(
        &self,
        source: &SourceFacts,
        types: &DamageTypes,
        tags: &dyn EntityTags,
        origin: Option<(Vec3, &dyn LocationWorld)>,
    ) -> bool {
        if self.unsupported {
            return false;
        }
        self.tags
            .iter()
            .all(|&(bit, expected)| types.is(source.kind, bit) == expected)
            && self.is_direct.is_none_or(|d| d == source.is_direct)
            && self
                .direct_entity
                .as_ref()
                .is_none_or(|p| p.test(source.direct.as_ref(), tags, origin))
            && self
                .source_entity
                .as_ref()
                .is_none_or(|p| p.test(source.cause.as_ref(), tags, origin))
    }
}

/// The id of a dye colour name (`DyeColor`).
pub fn dye_id(name: &str) -> Option<u8> {
    const NAMES: [&str; 16] = [
        "white",
        "orange",
        "magenta",
        "light_blue",
        "yellow",
        "lime",
        "pink",
        "gray",
        "light_gray",
        "cyan",
        "purple",
        "blue",
        "brown",
        "green",
        "red",
        "black",
    ];
    NAMES
        .iter()
        .position(|n| *n == name)
        .and_then(|i| u8::try_from(i).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoTags;
    impl EntityTags for NoTags {
        fn entity_in_tag(&self, _: EntityTypeId, _: &str) -> bool {
            false
        }
    }

    #[test]
    fn sheep_loot_predicates() {
        let p = EntityPredicate::parse(&serde_json::json!({
            "minecraft:components": {"minecraft:sheep/color": "lime"},
            "minecraft:type_specific/sheep": {"sheared": false}
        }));
        assert!(!p.unsupported);
        let mut sheep = EntityFacts {
            sheep_color: Some(5),
            ..EntityFacts::default()
        };
        assert!(p.test(Some(&sheep), &NoTags, None));
        sheep.sheared = true;
        assert!(!p.test(Some(&sheep), &NoTags, None));
        sheep.sheared = false;
        sheep.sheep_color = Some(0);
        assert!(!p.test(Some(&sheep), &NoTags, None));
    }

    #[test]
    fn vanilla_mob_loot_predicates() {
        let parse = |v: serde_json::Value| {
            let p = EntityPredicate::parse(&v);
            assert!(!p.unsupported, "{v}");
            p
        };
        let jockey = parse(serde_json::json!({"minecraft:flags": {"is_baby": true},
            "minecraft:vehicle": {"minecraft:entity_type": "minecraft:chicken"}}));
        let mut e = EntityFacts {
            baby: true,
            ..EntityFacts::default()
        };
        assert!(!jockey.test(Some(&e), &NoTags, None));
        e.vehicle = Some(hybrid_data::entity::ids::CHICKEN);
        assert!(jockey.test(Some(&e), &NoTags, None));

        let big = parse(serde_json::json!(
            {"minecraft:type_specific/cube_mob": {"size": {"min": 2}}}));
        let tiny = parse(serde_json::json!({"minecraft:type_specific/cube_mob": {"size": 1}}));
        let mut e = EntityFacts::default();
        assert!(!big.test(Some(&e), &NoTags, None) && !tiny.test(Some(&e), &NoTags, None));
        e.cube_size = Some(1);
        assert!(!big.test(Some(&e), &NoTags, None) && tiny.test(Some(&e), &NoTags, None));
        e.cube_size = Some(4);
        assert!(big.test(Some(&e), &NoTags, None) && !tiny.test(Some(&e), &NoTags, None));

        let captain = parse(serde_json::json!(
            {"minecraft:type_specific/raider": {"is_captain": true}}));
        let mut e = EntityFacts {
            raider: Some((false, false)),
            ..EntityFacts::default()
        };
        assert!(!captain.test(Some(&e), &NoTags, None));
        e.raider = Some((false, true));
        assert!(captain.test(Some(&e), &NoTags, None));
        // `RaiderPredicate.hasRaid` defaults to false: a wave captain drops nothing.
        e.raider = Some((true, true));
        assert!(!captain.test(Some(&e), &NoTags, None));

        let brown = parse(serde_json::json!(
            {"minecraft:components": {"minecraft:mooshroom/variant": "brown"}}));
        let mut e = EntityFacts {
            mooshroom_variant: Some(0),
            ..EntityFacts::default()
        };
        assert!(!brown.test(Some(&e), &NoTags, None));
        e.mooshroom_variant = Some(1);
        assert!(brown.test(Some(&e), &NoTags, None));
    }

    #[test]
    fn fire_aspect_smelts() {
        let p = EntityPredicate::parse(&serde_json::json!({"minecraft:equipment": {"mainhand": {
            "predicates": {"minecraft:enchantments": [{"enchantments": "#minecraft:smelts_loot"}]}}}}));
        assert!(!p.unsupported);
        let mut killer = EntityFacts::default();
        assert!(!p.test(Some(&killer), &NoTags, None));
        killer.smelts_loot = true;
        assert!(p.test(Some(&killer), &NoTags, None));
    }
}
