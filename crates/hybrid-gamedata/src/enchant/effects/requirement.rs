//! Enchantment effect requirements (`LootItemCondition`s of effect components).

use super::{EnchantContext, FloatRandom, LevelBased, Target};
use crate::predicate::{DamageSourcePredicate, EntityPredicate};
use hybrid_data::names;
use hybrid_data::registry::{HolderSetRef, qualify, qualify_entry};
use hybrid_item::item::ItemStack;
use serde_json::Value;

/// A requirement of an effect (the loot conditions enchantments use).
#[derive(Clone, Debug, PartialEq)]
pub enum Requirement {
    Entity(Target, EntityPredicate),
    DamageSource(Box<DamageSourcePredicate>),
    AllOf(Vec<Requirement>),
    AnyOf(Vec<Requirement>),
    Inverted(Box<Requirement>),
    RandomChance(LevelBased),
    /// `match_tool` with an `items` holder set (`"ns:id"`, `"#ns:tag"` or a list); holds for
    /// the item of an item effect's context only.
    MatchTool(Vec<String>),
    /// `weather_check`.
    WeatherCheck {
        raining: Option<bool>,
        thundering: Option<bool>,
    },
    /// `location_check` with a block tag or id (`block.blocks`) and `can_see_sky`.
    LocationCheck {
        blocks: Option<String>,
        can_see_sky: Option<bool>,
    },
    /// `enchantment_active_check` (location based effects only).
    EnchantmentActive(bool),
    /// `match_block` on the hit block (`hit_block` only): the block holder set entries (any
    /// block without) and the property values (an exact value or integer bounds).
    MatchBlock(Option<Vec<String>>, Vec<(String, PropertyMatch)>),
    /// A predicate of the data packs by id (a `Holder<LootItemCondition>` reference), read
    /// when tested.
    Reference(String),
    /// `table_bonus`: a roll against the chance for the tool's level of the enchantment
    /// (level 0 without a tool, outside item contexts).
    TableBonus(String, Vec<f32>),
    /// Never holds.
    Unsupported,
}

/// A value matcher of `StatePropertiesPredicate`.
#[derive(Clone, Debug, PartialEq)]
pub enum PropertyMatch {
    Exact(String),
    /// `{min, max}` of an integer property (or a string compared as text).
    Range(Option<String>, Option<String>),
}

impl PropertyMatch {
    fn matches(&self, value: &str) -> bool {
        match self {
            PropertyMatch::Exact(v) => v == value,
            PropertyMatch::Range(min, max) => {
                let Ok(v) = value.parse::<i64>() else {
                    return false;
                };
                let bound = |b: &Option<String>| b.as_ref().map(|b| b.parse::<i64>());
                match (bound(min), bound(max)) {
                    (Some(Err(_)), _) | (_, Some(Err(_))) => false,
                    (lo, hi) => {
                        lo.is_none_or(|l| l.is_ok_and(|l| l <= v))
                            && hi.is_none_or(|h| h.is_ok_and(|h| v <= h))
                    }
                }
            }
        }
    }
}

impl Requirement {
    pub(super) fn parse(v: &Value) -> Requirement {
        if let Some(id) = v.as_str() {
            return Requirement::Reference(qualify(id).into_owned());
        }
        let Some(o) = v.as_object() else {
            return Requirement::Unsupported;
        };
        let list = |k: &str| {
            o.get(k)
                .and_then(Value::as_array)
                .map(|a| a.iter().map(Requirement::parse).collect())
        };
        let kind = o
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim_start_matches("minecraft:");
        match kind {
            "entity_properties" => {
                let target = o
                    .get("entity")
                    .and_then(Value::as_str)
                    .and_then(Target::parse);
                match target {
                    Some(t) => Requirement::Entity(
                        t,
                        EntityPredicate::parse(o.get("predicate").unwrap_or(&Value::Null)),
                    ),
                    None => Requirement::Unsupported,
                }
            }
            "damage_source_properties" => Requirement::DamageSource(Box::new(
                DamageSourcePredicate::parse(o.get("predicate").unwrap_or(&Value::Null)),
            )),
            "all_of" => list("terms").map_or(Requirement::Unsupported, Requirement::AllOf),
            "any_of" => list("terms").map_or(Requirement::Unsupported, Requirement::AnyOf),
            "inverted" => Requirement::Inverted(Box::new(
                o.get("term")
                    .map_or(Requirement::Unsupported, Requirement::parse),
            )),
            // `random_chance` with a number or an `enchantment_level` number provider.
            "random_chance" => {
                o.get("chance")
                    .and_then(|c| {
                        let level_based = c.get("type").and_then(Value::as_str).is_some_and(|t| {
                            t.trim_start_matches("minecraft:") == "enchantment_level"
                        });
                        if level_based {
                            c.get("amount").and_then(LevelBased::parse)
                        } else {
                            LevelBased::parse(c)
                        }
                    })
                    .map_or(Requirement::Unsupported, Requirement::RandomChance)
            }
            "weather_check" => Requirement::WeatherCheck {
                raining: o.get("raining").and_then(Value::as_bool),
                thundering: o.get("thundering").and_then(Value::as_bool),
            },
            "location_check" => Self::parse_location_check(o),
            "enchantment_active_check" => o
                .get("active")
                .and_then(Value::as_bool)
                .map_or(Requirement::Unsupported, Requirement::EnchantmentActive),
            "match_block" => Self::parse_match_block(o),
            "table_bonus" => Self::parse_table_bonus(o),
            "match_tool" => Self::parse_match_tool(o),
            _ => Requirement::Unsupported,
        }
    }

    fn parse_location_check(o: &serde_json::Map<String, Value>) -> Requirement {
        let p = o.get("predicate").and_then(Value::as_object);
        let known = p.is_some_and(|p| {
            p.keys().all(|k| k == "block" || k == "can_see_sky")
                && p.get("block").is_none_or(|b| {
                    b.as_object()
                        .is_some_and(|b| b.keys().all(|k| k == "blocks"))
                })
        }) && o.get("offsetX").is_none()
            && o.get("offsetY").is_none()
            && o.get("offsetZ").is_none();
        if known {
            Requirement::LocationCheck {
                blocks: p
                    .and_then(|p| p.get("block"))
                    .and_then(|b| b.get("blocks"))
                    .and_then(Value::as_str)
                    .map(|b| qualify_entry(b).into_owned()),
                can_see_sky: p
                    .and_then(|p| p.get("can_see_sky"))
                    .and_then(Value::as_bool),
            }
        } else {
            Requirement::Unsupported
        }
    }

    fn parse_match_block(o: &serde_json::Map<String, Value>) -> Requirement {
        let known = o
            .keys()
            .all(|k| matches!(k.as_str(), "type" | "blocks" | "state"));
        let blocks = match o.get("blocks") {
            None => Some(None),
            Some(b) => super::super::world::holder_entries(b).map(Some),
        };
        let properties = match o.get("state") {
            None => Some(Vec::new()),
            Some(Value::Object(p)) => p
                .iter()
                .map(|(k, v)| {
                    let text = |v: &Value| match v {
                        Value::String(s) => Some(s.clone()),
                        Value::Number(n) => Some(n.to_string()),
                        Value::Bool(b) => Some(b.to_string()),
                        _ => None,
                    };
                    let m = match v {
                        Value::Object(r) => PropertyMatch::Range(
                            r.get("min").and_then(text),
                            r.get("max").and_then(text),
                        ),
                        other => PropertyMatch::Exact(text(other)?),
                    };
                    Some((k.clone(), m))
                })
                .collect(),
            Some(_) => None,
        };
        match (known, blocks, properties) {
            (true, Some(b), Some(p)) => Requirement::MatchBlock(b, p),
            _ => Requirement::Unsupported,
        }
    }

    fn parse_table_bonus(o: &serde_json::Map<String, Value>) -> Requirement {
        let chances: Option<Vec<f32>> = o.get("chances").and_then(Value::as_array).map(|a| {
            a.iter()
                .filter_map(Value::as_f64)
                .map(|c| c as f32)
                .collect()
        });
        match (o.get("enchantment").and_then(Value::as_str), chances) {
            (Some(e), Some(c)) if !c.is_empty() => {
                Requirement::TableBonus(qualify(e).into_owned(), c)
            }
            _ => Requirement::Unsupported,
        }
    }

    fn parse_match_tool(o: &serde_json::Map<String, Value>) -> Requirement {
        let predicate = o.get("predicate").and_then(Value::as_object);
        let items = predicate
            .filter(|p| p.len() == 1)
            .and_then(|p| p.get("items"));
        match items {
            Some(Value::String(s)) => Requirement::MatchTool(vec![qualify_entry(s).into_owned()]),
            Some(Value::Array(a)) => Requirement::MatchTool(
                a.iter()
                    .filter_map(Value::as_str)
                    .map(|s| qualify(s).into_owned())
                    .collect(),
            ),
            _ => Requirement::Unsupported,
        }
    }

    pub fn test(
        &self,
        game_data: Option<&crate::GameData>,
        cx: &EnchantContext<'_>,
        level: i32,
        random: &mut dyn FloatRandom,
    ) -> bool {
        match self {
            Requirement::Entity(target, p) => {
                let e = match target {
                    Target::This => cx.this.as_ref(),
                    Target::Attacker => cx.attacker.as_ref(),
                    Target::DirectAttacker => cx.direct_attacker.as_ref(),
                    Target::AttackingPlayer => cx.attacking_player.as_ref(),
                };
                p.test(game_data, e, cx.tags)
            }
            Requirement::DamageSource(p) => cx
                .source
                .as_ref()
                .is_some_and(|s| p.test(game_data, s, cx.types, cx.tags)),
            Requirement::AllOf(l) => l.iter().all(|r| r.test(game_data, cx, level, random)),
            Requirement::AnyOf(l) => l.iter().any(|r| r.test(game_data, cx, level, random)),
            Requirement::Inverted(r) => !r.test(game_data, cx, level, random),
            Requirement::RandomChance(c) => random.next_float() < c.calculate(level),
            Requirement::WeatherCheck {
                raining,
                thundering,
            } => {
                raining.is_none_or(|r| r == cx.raining)
                    && thundering.is_none_or(|t| t == cx.thundering)
            }
            Requirement::LocationCheck {
                blocks,
                can_see_sky,
            } => cx.location.is_some_and(|(block, sky)| {
                can_see_sky.is_none_or(|s| s == sky)
                    && blocks
                        .as_deref()
                        .is_none_or(|b| match HolderSetRef::parse(b) {
                            HolderSetRef::Tag(tag) => {
                                game_data.is_some_and(|d| d.block_in_tag(block.block().0, &tag))
                            }
                            HolderSetRef::Id(id) => block.block().name() == id,
                        })
            }),
            Requirement::EnchantmentActive(active) => cx.enchantment_active == Some(*active),
            Requirement::MatchBlock(blocks, properties) => cx.block_state.is_some_and(|s| {
                blocks.as_ref().is_none_or(|entries| {
                    game_data.is_some_and(|d| {
                        entries.iter().any(|e| {
                            d.holder_set(names::registry::BLOCK, e)
                                .contains(&u32::from(s.block().0))
                        })
                    })
                }) && properties
                    .iter()
                    .all(|(k, m)| s.value_by_name(k).is_some_and(|v| m.matches(v)))
            }),
            Requirement::Reference(id) => Self::referenced(game_data, id)
                .is_some_and(|r| r.test(game_data, cx, level, random)),
            // `table_bonus` and `match_tool` need the tool: item contexts only.
            Requirement::TableBonus(..) | Requirement::MatchTool(_) | Requirement::Unsupported => {
                false
            }
        }
    }

    /// `BonusLevelTableCondition.test`: `nextFloat() < chances[min(level, last)]`.
    fn table_bonus(chances: &[f32], level: i32, random: &mut dyn FloatRandom) -> bool {
        let i = usize::try_from(level).unwrap_or(0);
        let chance = chances
            .get(i)
            .or_else(|| chances.last())
            .copied()
            .unwrap_or(0.0);
        random.next_float() < chance
    }

    /// The requirement of a data pack predicate (a list is `all_of`); `None` for an unknown
    /// one or one nested too deep (a cycle).
    fn referenced(game_data: Option<&crate::GameData>, id: &str) -> Option<Requirement> {
        thread_local! {
            static DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
        }
        if DEPTH.get() >= 64 {
            return None;
        }
        let data = game_data?;
        let json = data.loot.predicate_json(id)?;
        DEPTH.set(DEPTH.get().saturating_add(1));
        let r = match json {
            Value::Array(list) => Requirement::AllOf(list.iter().map(Requirement::parse).collect()),
            v => Requirement::parse(v),
        };
        DEPTH.set(DEPTH.get().saturating_sub(1));
        Some(r)
    }

    /// The test in an item context (`Enchantment.itemContext`: only the tool is known).
    pub(super) fn test_item(
        &self,
        data: Option<&crate::GameData>,
        tool: Option<&ItemStack>,
        level: i32,
        random: &mut dyn FloatRandom,
    ) -> bool {
        match self {
            Requirement::MatchTool(items) => tool.is_some_and(|t| {
                !t.is_empty()
                    && items.iter().any(|entry| match HolderSetRef::parse(entry) {
                        HolderSetRef::Tag(tag) => data.is_some_and(|d| d.item_in_tag(t.item, &tag)),
                        HolderSetRef::Id(id) => hybrid_item::item::item_id(t).name() == id,
                    })
            }),
            Requirement::AllOf(l) => l.iter().all(|r| r.test_item(data, tool, level, random)),
            Requirement::AnyOf(l) => l.iter().any(|r| r.test_item(data, tool, level, random)),
            Requirement::Inverted(r) => !r.test_item(data, tool, level, random),
            Requirement::RandomChance(c) => random.next_float() < c.calculate(level),
            Requirement::Reference(id) => {
                Self::referenced(data, id).is_some_and(|r| r.test_item(data, tool, level, random))
            }
            Requirement::TableBonus(enchantment, chances) => {
                let tool_level = match (tool, data) {
                    (Some(t), Some(d)) => d.enchantment_level(t, enchantment),
                    _ => 0,
                };
                Self::table_bonus(chances, tool_level, random)
            }
            Requirement::Entity(..)
            | Requirement::DamageSource(_)
            | Requirement::WeatherCheck { .. }
            | Requirement::LocationCheck { .. }
            | Requirement::EnchantmentActive(_)
            | Requirement::MatchBlock(..)
            | Requirement::Unsupported => false,
        }
    }
}
