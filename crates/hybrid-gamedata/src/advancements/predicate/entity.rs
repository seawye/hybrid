//! Entity predicates and their player-specific part.

use super::{
    Bounds, DistancePredicate, EntityPart, EntityView, IdSet, ItemPredicate, LocationPredicate,
    MobEffectsPredicate, PlayerFacts, Res, SubPredicate, World, lenient_nbt, normalized_component,
    object, on_pos, string,
};
use crate::stats::{Stat, StatType};
use hybrid_base::Vec3;
use hybrid_config::GameMode;
use hybrid_data::names;
use hybrid_data::registry::qualify;
use hybrid_item::item::ItemStack;
use serde_json::{Map, Value};

/// A slot of `SlotRange`s an entity has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum SlotRef {
    /// Index into [`EntityView::equipment`] and the slot id.
    Equipment(usize, i32),
    /// Slot 0-35: a player's inventory, else the entity's own ([`EntityView::slots`]).
    Inventory(usize, i32),
    /// Any other slot id, in [`EntityView::slots`].
    Other(i32),
}

impl SlotRef {
    /// The slot of a `SlotRanges` id.
    fn of(id: i32) -> SlotRef {
        match id {
            0..=35 => SlotRef::Inventory(usize::try_from(id).unwrap_or(0), id),
            98 => SlotRef::Equipment(5, id),
            99 => SlotRef::Equipment(6, id),
            100 => SlotRef::Equipment(3, id),
            101 => SlotRef::Equipment(2, id),
            102 => SlotRef::Equipment(1, id),
            103 => SlotRef::Equipment(0, id),
            105 => SlotRef::Equipment(4, id),
            other => SlotRef::Other(other),
        }
    }

    /// The stack in the slot; `None` when the entity has no such slot.
    fn of_view<'e>(self, e: &'e EntityView<'_>) -> Option<&'e ItemStack> {
        let other = |id: i32| e.slots.iter().find(|(s, _)| *s == id).map(|(_, s)| s);
        match self {
            SlotRef::Equipment(i, _) if e.living => e.equipment.get(i).map(|s| &**s),
            SlotRef::Inventory(i, id) => match &e.inventory {
                Some(inventory) => inventory.get(i),
                None => other(id),
            },
            SlotRef::Equipment(_, id) | SlotRef::Other(id) => other(id),
        }
    }
}

/// `SlotRanges`: the slots of a slot range name.
fn slot_range(name: &str) -> Option<Vec<SlotRef>> {
    let ids = hybrid_command::slot_range(name)?;
    Some(ids.into_iter().map(SlotRef::of).collect())
}

/// `EntityPredicate`: all parts must match.
#[derive(Clone, Debug, PartialEq)]
pub struct EntityPredicate(Vec<EntityPart>);

/// `PlayerPredicate.AdvancementPredicate`.
#[derive(Clone, Debug, PartialEq)]
enum AdvancementCheck {
    /// `AdvancementDonePredicate`.
    Done(bool),
    /// `AdvancementCriterionsPredicate`.
    Criteria(Vec<(String, bool)>),
}

/// The keys of `InputPredicate` in [`PlayerPart::input`] order.
const INPUT_KEYS: [&str; 7] = [
    "forward", "backward", "left", "right", "jump", "sneak", "sprint",
];

/// `PlayerPredicate` (`type_specific/player`).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PlayerPart {
    game_modes: Option<Vec<GameMode>>,
    level: Bounds,
    /// `FoodPredicate`: the food level and the saturation.
    food: Option<(Bounds, Bounds)>,
    stats: Vec<(Stat, Bounds)>,
    /// Recipe ids and whether the player must know them.
    recipes: Vec<(String, bool)>,
    advancements: Vec<(String, AdvancementCheck)>,
    looking_at: Option<EntityPredicate>,
    /// `InputPredicate` in [`INPUT_KEYS`] order.
    input: [Option<bool>; 7],
}

impl PlayerPart {
    /// `PlayerPredicate.matches(player, level, position)`.
    fn matches(
        &self,
        data: Option<&crate::GameData>,
        p: &PlayerFacts<'_>,
        pos: Vec3,
        world: &dyn World,
    ) -> bool {
        let level_ok = self.level.matches(f64::from(p.level));
        let food_ok = self.food.is_none_or(|(level, saturation)| {
            level.matches(f64::from(p.food.0)) && saturation.matches(f64::from(p.food.1))
        });
        let mode_ok = self
            .game_modes
            .as_ref()
            .is_none_or(|m| m.contains(&p.game_mode));
        let stats_ok = self.stats.is_empty()
            || p.stats.is_some_and(|counter| {
                self.stats
                    .iter()
                    .all(|(stat, range)| range.matches(f64::from(counter.get(*stat))))
            });
        let recipes_ok = self.recipes.is_empty()
            || p.recipes.is_some_and(|book| {
                self.recipes
                    .iter()
                    .all(|(id, known)| book.contains(id) == *known)
            });
        level_ok
            && food_ok
            && mode_ok
            && stats_ok
            && recipes_ok
            && (self.advancements.is_empty() || p.own && self.advancements_match(world))
            && self.looking_at.as_ref().is_none_or(|l| {
                p.own
                    && world
                        .looking_at()
                        .is_some_and(|target| l.matches(data, target, world, Some(pos)))
            })
            && self.input_matches(p.input)
    }

    /// The `advancements` of `PlayerPredicate.matches`: each advancement exists and its
    /// progress passes.
    fn advancements_match(&self, world: &dyn World) -> bool {
        let Some(progress) = world.progress() else {
            return false;
        };
        self.advancements.iter().all(|(id, check)| match check {
            AdvancementCheck::Done(done) => progress.done(id) == Some(*done),
            AdvancementCheck::Criteria(criteria) => {
                progress.done(id).is_some()
                    && criteria
                        .iter()
                        .all(|(name, done)| progress.criterion_done(id, name) == Some(*done))
            }
        })
    }

    /// `InputPredicate.matches(input)`.
    fn input_matches(&self, input: hybrid_protocol::packets::play::serverbound::Input) -> bool {
        let pressed = [
            input.forward,
            input.backward,
            input.left,
            input.right,
            input.jump,
            input.shift,
            input.sprint,
        ];
        self.input
            .iter()
            .zip(pressed)
            .all(|(want, have)| want.is_none_or(|w| w == have))
    }
}

const EQUIPMENT: [&str; 7] = [
    "head", "chest", "legs", "feet", "body", "mainhand", "offhand",
];

fn game_mode(name: &str) -> Option<GameMode> {
    Some(match name {
        "survival" => GameMode::Survival,
        "creative" => GameMode::Creative,
        "adventure" => GameMode::Adventure,
        "spectator" => GameMode::Spectator,
        _ => return None,
    })
}

impl EntityPredicate {
    /// Parses the map of entity sub-predicates.
    pub fn parse(v: &Value) -> Res<EntityPredicate> {
        let mut parts = Vec::new();
        for (key, value) in object(v)? {
            parts.push(match &*qualify(key) {
                names::entity_sub_predicate_type::ENTITY_TYPE => {
                    EntityPart::Type(IdSet::parse(value)?)
                }
                names::entity_sub_predicate_type::LOCATION => {
                    EntityPart::Location(LocationPredicate::parse(value)?)
                }
                names::entity_sub_predicate_type::STEPPING_ON => {
                    EntityPart::SteppingOn(LocationPredicate::parse(value)?)
                }
                names::entity_sub_predicate_type::DISTANCE => {
                    EntityPart::Distance(DistancePredicate::parse(value)?)
                }
                names::entity_sub_predicate_type::FLAGS => EntityPart::Flags(
                    object(value)?
                        .iter()
                        .map(|(k, v)| {
                            v.as_bool()
                                .map(|b| (k.clone(), b))
                                .ok_or_else(|| format!("flag {k} is not a boolean"))
                        })
                        .collect::<Res<_>>()?,
                ),
                names::entity_sub_predicate_type::EQUIPMENT => {
                    let o = object(value)?;
                    let mut slots = Vec::new();
                    for (slot, name) in EQUIPMENT.iter().enumerate() {
                        if let Some(p) = o.get(*name) {
                            slots.push((slot, ItemPredicate::parse(p)?));
                        }
                    }
                    EntityPart::Equipment(slots)
                }
                names::entity_sub_predicate_type::TEAM => {
                    EntityPart::Team(string(value)?.to_owned())
                }
                names::entity_sub_predicate_type::TYPE_SPECIFIC_PLAYER => {
                    Self::player(object(value)?)?
                }
                names::entity_sub_predicate_type::VEHICLE => {
                    EntityPart::Vehicle(Box::new(EntityPredicate::parse(value)?))
                }
                names::entity_sub_predicate_type::PASSENGER => {
                    EntityPart::Passenger(Box::new(EntityPredicate::parse(value)?))
                }
                names::entity_sub_predicate_type::EFFECTS => {
                    EntityPart::Effects(MobEffectsPredicate::parse(value)?)
                }
                names::entity_sub_predicate_type::COMPONENTS => Self::components(value)?,
                names::entity_sub_predicate_type::PREDICATES => {
                    let mut out = Vec::new();
                    for (k, v) in object(value)? {
                        out.push(SubPredicate::parse(&qualify(k), v)?);
                    }
                    EntityPart::Predicates(out)
                }
                names::entity_sub_predicate_type::NBT => EntityPart::Nbt(lenient_nbt(value)?),
                names::entity_sub_predicate_type::ENTITY_TAGS => {
                    let o = object(value)?;
                    let list = |k: &str| -> Res<Option<Vec<String>>> {
                        o.get(k)
                            .map(|l| {
                                l.as_array()
                                    .ok_or_else(|| format!("{k} is not a list"))?
                                    .iter()
                                    .map(|t| string(t).map(str::to_owned))
                                    .collect()
                            })
                            .transpose()
                    };
                    EntityPart::Tags([list("any_of")?, list("all_of")?, list("none_of")?])
                }
                names::entity_sub_predicate_type::MOVEMENT => Self::movement(value)?,
                names::entity_sub_predicate_type::PERIODIC_TICK => EntityPart::PeriodicTick(
                    value
                        .as_i64()
                        .and_then(|n| i32::try_from(n).ok())
                        .filter(|&n| n > 0)
                        .ok_or("periodic_tick must be a positive int")?,
                ),
                names::entity_sub_predicate_type::MOVEMENT_AFFECTED_BY => {
                    EntityPart::MovementAffectedBy(LocationPredicate::parse(value)?)
                }
                names::entity_sub_predicate_type::TARGETED_ENTITY => {
                    EntityPart::TargetedEntity(Box::new(EntityPredicate::parse(value)?))
                }
                names::entity_sub_predicate_type::TYPE_SPECIFIC_SHEEP => {
                    EntityPart::Sheep(object(value)?.get("sheared").and_then(Value::as_bool))
                }
                names::entity_sub_predicate_type::TYPE_SPECIFIC_CUBE_MOB => {
                    EntityPart::CubeMob(Bounds::field(object(value)?, "size")?)
                }
                names::entity_sub_predicate_type::TYPE_SPECIFIC_RAIDER => {
                    let o = object(value)?;
                    let flag = |k: &str| o.get(k).and_then(Value::as_bool).unwrap_or(false);
                    EntityPart::Raider(flag("has_raid"), flag("is_captain"))
                }
                names::entity_sub_predicate_type::TYPE_SPECIFIC_FISHING_HOOK => {
                    EntityPart::FishingHook(
                        object(value)?.get("in_open_water").and_then(Value::as_bool),
                    )
                }
                names::entity_sub_predicate_type::SLOTS => {
                    let mut out = Vec::new();
                    for (range, p) in object(value)? {
                        let slots = slot_range(range)
                            .ok_or_else(|| format!("unknown slot range {range}"))?;
                        out.push((slots, ItemPredicate::parse(p)?));
                    }
                    EntityPart::Slots(out)
                }
                names::entity_sub_predicate_type::TYPE_SPECIFIC_LIGHTNING => {
                    let o = object(value)?;
                    EntityPart::Lightning(
                        Bounds::field(o, "blocks_set_on_fire")?,
                        o.get("entity_struck")
                            .map(|p| EntityPredicate::parse(p).map(Box::new))
                            .transpose()?,
                    )
                }
                _ => EntityPart::Unsupported,
            });
        }
        Ok(EntityPredicate(parts))
    }

    /// The `minecraft:components` sub-predicate.
    fn components(value: &Value) -> Res<EntityPart> {
        let mut out = Vec::new();
        for (k, v) in object(value)? {
            let name = qualify(k).into_owned();
            let tag = match hybrid_protocol::components_nbt::type_by_name(&name) {
                Some(t) if !name.contains('/') => {
                    hybrid_item::item_nbt::component_json_to_nbt(t, v)
                }
                _ => hybrid_item::item_nbt::json_to_nbt(v),
            };
            let expected = normalized_component(&name, &tag);
            out.push((name, expected));
        }
        Ok(EntityPart::Components(out))
    }

    /// The `minecraft:movement` sub-predicate.
    fn movement(value: &Value) -> Res<EntityPart> {
        let o = object(value)?;
        let mut b = [Bounds::default(); 7];
        for (slot, key) in b.iter_mut().zip([
            "x",
            "y",
            "z",
            "speed",
            "horizontal_speed",
            "vertical_speed",
            "fall_distance",
        ]) {
            *slot = Bounds::field(o, key)?;
        }
        Ok(EntityPart::Movement(b))
    }

    /// Whether every part is evaluated, also of the nested predicates.
    pub(crate) fn is_supported(&self) -> bool {
        self.0.iter().all(|part| match part {
            EntityPart::Unsupported => false,
            EntityPart::Location(l) | EntityPart::SteppingOn(l) => l.is_supported(),
            EntityPart::Equipment(slots) => slots.iter().all(|(_, p)| p.is_supported()),
            EntityPart::Vehicle(p) | EntityPart::Passenger(p) | EntityPart::TargetedEntity(p) => {
                p.is_supported()
            }
            EntityPart::Lightning(_, p) => p.as_deref().is_none_or(EntityPredicate::is_supported),
            EntityPart::Predicates(p) => !p.contains(&SubPredicate::Unsupported),
            EntityPart::Components(c) => c.iter().all(|(_, v)| v.is_some()),
            EntityPart::MovementAffectedBy(l) => l.is_supported(),
            EntityPart::Slots(slots) => slots.iter().all(|(_, p)| p.is_supported()),
            EntityPart::Player(p) => p
                .looking_at
                .as_ref()
                .is_none_or(EntityPredicate::is_supported),
            _ => true,
        })
    }

    /// The parts of the predicate `v` that are not valid or not evaluated, by name; empty when
    /// it is no object.
    pub(crate) fn unsupported_parts(v: &Value) -> Vec<String> {
        let mut out = Vec::new();
        for (k, part) in v.as_object().into_iter().flatten() {
            let single = Value::Object(std::iter::once((k.clone(), part.clone())).collect());
            if EntityPredicate::parse(&single).is_ok_and(|p| p.is_supported()) {
                continue;
            }
            let inner = match &*qualify(k) {
                names::entity_sub_predicate_type::LOCATION
                | names::entity_sub_predicate_type::STEPPING_ON
                | names::entity_sub_predicate_type::MOVEMENT_AFFECTED_BY => {
                    LocationPredicate::unsupported_fields(part)
                }
                names::entity_sub_predicate_type::VEHICLE
                | names::entity_sub_predicate_type::PASSENGER
                | names::entity_sub_predicate_type::TARGETED_ENTITY => {
                    EntityPredicate::unsupported_parts(part)
                }
                _ => Vec::new(),
            };
            if inner.is_empty() {
                out.push(format!("`{k}` ({part})"));
            }
            out.extend(inner.iter().map(|f| format!("{f} of `{k}`")));
        }
        out
    }

    /// The ids of the slots its `slots` read, for [`EntityView::slots`].
    pub fn slot_ids(&self) -> impl Iterator<Item = i32> {
        let slots = self.0.iter().filter_map(|part| match part {
            EntityPart::Slots(slots) => Some(slots),
            _ => None,
        });
        slots.flatten().flat_map(|(refs, _)| refs).map(|r| match r {
            SlotRef::Equipment(_, id) | SlotRef::Inventory(_, id) | SlotRef::Other(id) => *id,
        })
    }

    /// `PlayerPredicate`.
    fn player(o: &Map<String, Value>) -> Res<EntityPart> {
        let game_modes = match o.get("gamemode") {
            None => None,
            Some(Value::String(s)) => Some(vec![game_mode(s).ok_or("unknown game mode")?]),
            Some(Value::Array(list)) => Some(
                list.iter()
                    .map(|m| {
                        string(m)
                            .ok()
                            .and_then(game_mode)
                            .ok_or("unknown game mode")
                    })
                    .collect::<Result<_, _>>()?,
            ),
            Some(other) => return Err(format!("bad gamemode {other}")),
        };
        let mut stats = Vec::new();
        for s in o
            .get("stats")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let s = object(s)?;
            let kind = StatType::by_name(&qualify(string(s.get("type").ok_or("stat type")?)?))
                .ok_or("unknown stat type")?;
            let name = string(s.get("stat").ok_or("stat")?)?;
            let value = kind.registry().id(name).ok_or("unknown stat")?;
            stats.push((Stat { kind, value }, Bounds::field(s, "value")?));
        }
        let bool_map = |key: &str| -> Res<Vec<(String, bool)>> {
            o.get(key)
                .map(object)
                .transpose()?
                .into_iter()
                .flatten()
                .map(|(k, v)| {
                    v.as_bool()
                        .map(|b| (k.clone(), b))
                        .ok_or_else(|| format!("{key}: {k} is not a boolean"))
                })
                .collect()
        };
        let recipes = bool_map("recipes")?
            .into_iter()
            .map(|(k, b)| (qualify(&k).into_owned(), b))
            .collect();
        let mut advancements = Vec::new();
        for (id, check) in o
            .get("advancements")
            .map(object)
            .transpose()?
            .into_iter()
            .flatten()
        {
            let check = match check {
                Value::Bool(done) => AdvancementCheck::Done(*done),
                Value::Object(criteria) => AdvancementCheck::Criteria(
                    criteria
                        .iter()
                        .map(|(k, v)| {
                            v.as_bool()
                                .map(|b| (k.clone(), b))
                                .ok_or_else(|| format!("criterion {k} is not a boolean"))
                        })
                        .collect::<Res<_>>()?,
                ),
                other => return Err(format!("bad advancement predicate {other}")),
            };
            advancements.push((qualify(id).into_owned(), check));
        }
        let food = o
            .get("food")
            .map(|f| {
                let f = object(f)?;
                Ok::<_, String>((Bounds::field(f, "level")?, Bounds::field(f, "saturation")?))
            })
            .transpose()?;
        let mut input = [None; 7];
        if let Some(i) = o.get("input") {
            let i = object(i)?;
            for (slot, key) in input.iter_mut().zip(INPUT_KEYS) {
                *slot = i.get(key).and_then(Value::as_bool);
            }
        }
        Ok(EntityPart::Player(Box::new(PlayerPart {
            game_modes,
            level: Bounds::field(o, "level")?,
            food,
            stats,
            recipes,
            advancements,
            looking_at: o
                .get("looking_at")
                .map(EntityPredicate::parse)
                .transpose()?,
            input,
        })))
    }

    /// The UUID of a predicate that is only `nbt` of `{UUID: [I; a, b, c, d]}`: it matches
    /// exactly the entity with this UUID, as an entity's saved data always holds its UUID as
    /// such an array (`NbtUtils.compareNbt` compares int arrays by equality).
    pub fn nbt_uuid_only(&self) -> Option<u128> {
        let [EntityPart::Nbt(hybrid_nbt::Tag::Compound(c))] = self.0.as_slice() else {
            return None;
        };
        if c.len() != 1 {
            return None;
        }
        c.get("UUID")?.as_uuid()
    }

    /// Whether matching reads the entity's saved data (`nbt`, its components or component
    /// predicates), also of a vehicle, passenger, target or struck entity: views made
    /// without it ([`EntityView::nbt`] and the component values unset) match the same.
    pub fn reads_saved_data(&self) -> bool {
        self.0.iter().any(|part| match part {
            EntityPart::Nbt(_) | EntityPart::Components(_) | EntityPart::Predicates(_) => true,
            EntityPart::Vehicle(p) | EntityPart::Passenger(p) | EntityPart::TargetedEntity(p) => {
                p.reads_saved_data()
            }
            EntityPart::Lightning(_, p) => p.as_ref().is_some_and(|p| p.reads_saved_data()),
            _ => false,
        })
    }

    /// `matches(entity, level, position)`; `origin` is the position of the context.
    pub fn matches(
        &self,
        data: Option<&crate::GameData>,
        e: &EntityView<'_>,
        world: &dyn World,
        origin: Option<Vec3>,
    ) -> bool {
        self.0.iter().all(|part| match part {
            EntityPart::Type(types) => {
                types.contains(names::entity_sub_predicate_type::ENTITY_TYPE, e.kind, world)
            }
            EntityPart::Location(l) => l.matches(data, world, e.pos),
            EntityPart::SteppingOn(l) => {
                if !e.on_ground {
                    return false;
                }
                let below = on_pos(world, e.pos, e.supporting, 1.0e-5);
                let center = Vec3::new(
                    f64::from(below.x) + 0.5,
                    f64::from(below.y) + 0.5,
                    f64::from(below.z) + 0.5,
                );
                l.matches(data, world, center)
            }
            EntityPart::Distance(d) => origin.is_some_and(|o| d.matches(o, e.pos)),
            EntityPart::Flags(flags) => flags.iter().all(|(name, want)| {
                let have = match name.as_str() {
                    "is_on_ground" => e.on_ground,
                    "is_on_fire" => e.on_fire,
                    "is_sneaking" => e.crouching,
                    "is_sprinting" => e.sprinting,
                    "is_swimming" => e.swimming,
                    // `LivingEntity.isFallFlying` or `abilities.flying`.
                    "is_flying" => e.living && (e.flying || e.fall_flying),
                    // Not tested on entities that are not living.
                    "is_fall_flying" if !e.living => return true,
                    "is_baby" if !e.living => return true,
                    "is_fall_flying" => e.fall_flying,
                    "is_in_water" => e.in_water,
                    "is_baby" => e.baby,
                    _ => return false,
                };
                have == *want
            }),
            EntityPart::Equipment(slots) => {
                e.living
                    && slots.iter().all(|(slot, p)| {
                        e.equipment
                            .get(*slot)
                            .is_some_and(|stack| p.test(data, stack, world))
                    })
            }
            EntityPart::Team(team) => {
                world.team_of(&e.score_holder()).as_deref() == Some(team.as_str())
            }
            EntityPart::Player(part) => e
                .player
                .is_some_and(|p| part.matches(data, &p, e.pos, world)),
            EntityPart::Vehicle(p) => e
                .vehicle
                .as_ref()
                .is_some_and(|v| p.matches(data, v, world, origin)),
            EntityPart::Passenger(p) => e
                .passengers
                .iter()
                .any(|v| p.matches(data, v, world, origin)),
            EntityPart::Effects(p) => p.matches(&e.effects),
            EntityPart::Components(expected) => expected.iter().all(|(name, value)| {
                value.as_ref().is_some_and(|value| {
                    e.component(name)
                        .and_then(|actual| normalized_component(name, &actual))
                        .is_some_and(|actual| actual == *value)
                })
            }),
            EntityPart::Predicates(predicates) => {
                predicates.iter().all(|p| p.matches_entity(e, world))
            }
            EntityPart::Nbt(expected) => e.nbt.as_ref().is_some_and(|n| match expected {
                hybrid_nbt::Tag::Compound(expected) => {
                    hybrid_item::item_nbt::compare_compounds(expected, n)
                }
                _ => false,
            }),
            EntityPart::Tags([any, all, none]) => {
                let has = |t: &String| e.tags.contains(t);
                any.as_ref().is_none_or(|l| l.iter().any(has))
                    && none.as_ref().is_none_or(|l| !l.iter().any(has))
                    && all.as_ref().is_none_or(|l| l.iter().all(has))
            }
            EntityPart::Lightning(fires, struck) => {
                e.lightning_fires
                    .is_some_and(|n| fires.matches(f64::from(n)))
                    && struck
                        .as_ref()
                        .is_none_or(|p| e.struck.iter().any(|s| p.matches(data, s, world, origin)))
            }
            EntityPart::Movement([x, y, z, speed, horizontal, vertical, fall]) => {
                let m = e.movement;
                x.matches(m.x)
                    && y.matches(m.y)
                    && z.matches(m.z)
                    && speed.matches_sqr(m.x * m.x + m.y * m.y + m.z * m.z)
                    && horizontal.matches_sqr(m.x * m.x + m.z * m.z)
                    && vertical.matches(m.y.abs())
                    && fall.matches(e.fall_distance)
            }
            EntityPart::PeriodicTick(n) => e.tick_count.checked_rem(*n) == Some(0),
            EntityPart::MovementAffectedBy(l) => {
                // `getBlockPosBelowThatAffectsMyMovement`.
                let below = on_pos(world, e.pos, e.supporting, 0.500_001);
                l.matches(
                    data,
                    world,
                    Vec3::new(
                        f64::from(below.x) + 0.5,
                        f64::from(below.y) + 0.5,
                        f64::from(below.z) + 0.5,
                    ),
                )
            }
            EntityPart::TargetedEntity(p) => e
                .target
                .as_ref()
                .is_some_and(|t| p.matches(data, t, world, origin)),
            EntityPart::Sheep(sheared) => e
                .sheared
                .is_some_and(|s| sheared.is_none_or(|want| want == s)),
            EntityPart::CubeMob(size) => e.cube_size.is_some_and(|s| size.matches(f64::from(s))),
            EntityPart::Raider(has_raid, captain) => e
                .raider
                .is_some_and(|(r, c)| r == *has_raid && c == *captain),
            EntityPart::FishingHook(open) => {
                open.is_none_or(|want| e.open_water.is_some_and(|o| o == want))
            }
            EntityPart::Slots(slots) => slots.iter().all(|(refs, p)| {
                refs.iter()
                    .any(|r| r.of_view(e).is_some_and(|s| p.test(data, s, world)))
            }),
            EntityPart::Unsupported => false,
        })
    }
}
