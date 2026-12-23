//! Parsing of loot tables, pools, entries and conditions from their JSON.

use super::{
    BlockPredicate, BlockSet, Bounds, COMPONENT_PREDICATE_TYPES, Cond, DamageSourceCheck,
    EnchantmentPredicate, EntityTarget, Entry, EntryKind, FloatProvider, Func, FuncKind,
    ItemPredicate, ItemSet, Pool, Table, TableRef, ValueMatcher, block_entity_parts,
    full_item_predicate, holder_entries,
};
use hybrid_base::hash::FxHashMap;
use hybrid_data::block::BlockId;
use hybrid_data::item::ItemId;
use hybrid_data::names;
use hybrid_data::registry::{HolderSetRef, qualify};
use serde_json::{Map, Value};
use std::collections::HashMap;

pub(super) type Res<T> = Result<T, String>;

pub(super) fn object(v: &Value) -> Res<&Map<String, Value>> {
    v.as_object()
        .ok_or_else(|| format!("expected an object, got {v}"))
}

pub(super) fn string(v: &Value) -> Res<&str> {
    v.as_str()
        .ok_or_else(|| format!("expected a string, got {v}"))
}

/// `Codec.INT`: any JSON number, truncated.
pub(super) fn int(v: &Value) -> Res<i32> {
    if let Some(i) = v.as_i64() {
        return i32::try_from(i).map_err(|_| format!("{i} is out of the int range"));
    }
    v.as_f64()
        .map(|f| f as i32)
        .ok_or_else(|| format!("expected a number, got {v}"))
}

/// `Codec.FLOAT`.
pub(super) fn float(v: &Value) -> Res<f32> {
    v.as_f64()
        .map(|f| f as f32)
        .ok_or_else(|| format!("expected a number, got {v}"))
}

pub(super) fn field<'v>(o: &'v Map<String, Value>, key: &str) -> Res<&'v Value> {
    o.get(key).ok_or_else(|| format!("missing field `{key}`"))
}

/// The `type` of a dispatched object, qualified.
pub(super) fn type_of(o: &Map<String, Value>) -> Res<String> {
    Ok(qualify(string(field(o, "type")?)?).into_owned())
}

/// A compact list (`ExtraCodecs.compactListCodec`): one element or a list.
pub(super) fn compact_list(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(items) => items.iter().collect(),
        other => vec![other],
    }
}

/// A holder set of a static registry: `#tag`, one id or a list of ids.
enum IdSet {
    Ids(Vec<String>),
    Tag(String),
}

fn id_set(v: &Value) -> Res<IdSet> {
    if let Some(HolderSetRef::Tag(tag)) = v.as_str().map(HolderSetRef::parse) {
        return Ok(IdSet::Tag(tag.into_owned()));
    }
    compact_list(v)
        .into_iter()
        .map(|e| string(e).map(|s| qualify(s).into_owned()))
        .collect::<Res<Vec<_>>>()
        .map(IdSet::Ids)
}

pub(super) fn item_id(name: &str) -> Res<u16> {
    ItemId::by_name(name)
        .map(|i| i.0)
        .ok_or_else(|| format!("unknown item {name}"))
}

pub(super) fn block_id(name: &str) -> Res<BlockId> {
    BlockId::by_name(name).ok_or_else(|| format!("unknown block {name}"))
}

fn item_set(v: &Value) -> Res<ItemSet> {
    Ok(match id_set(v)? {
        IdSet::Tag(tag) => ItemSet::Tag(tag.into()),
        IdSet::Ids(ids) => ItemSet::Items(
            ids.iter()
                .map(|n| item_id(n))
                .collect::<Res<Vec<_>>>()?
                .into(),
        ),
    })
}

/// `MinMaxBounds.Ints`: a number or `{min, max}`.
/// `CompoundTag.merge`: compounds merge, other values replace.
pub(super) fn merge_compound(into: &mut hybrid_nbt::Compound, from: &hybrid_nbt::Compound) {
    for (k, v) in from.iter() {
        match (into.get_mut(k), v) {
            (Some(hybrid_nbt::Tag::Compound(a)), hybrid_nbt::Tag::Compound(b)) => {
                merge_compound(a, b);
            }
            _ => into.insert(k, v.clone()),
        }
    }
}

/// `ListOperation` of `set_lore` (`mode` with `offset` and `size`).
#[derive(Debug, Clone, Copy)]
pub(super) enum ListOperation {
    ReplaceAll,
    ReplaceSection { offset: usize, size: Option<usize> },
    Insert { offset: usize },
    Append,
}

impl ListOperation {
    pub(super) fn parse(o: &Map<String, Value>) -> Res<ListOperation> {
        let count = |k: &str| -> Res<Option<usize>> {
            o.get(k)
                .map(|v| usize::try_from(int(v)?).map_err(|_| format!("negative `{k}`")))
                .transpose()
        };
        Ok(match string(field(o, "mode")?)? {
            "replace_all" => ListOperation::ReplaceAll,
            "replace_section" => ListOperation::ReplaceSection {
                offset: count("offset")?.unwrap_or(0),
                size: count("size")?,
            },
            "insert" => ListOperation::Insert {
                offset: count("offset")?.unwrap_or(0),
            },
            "append" => ListOperation::Append,
            other => return Err(format!("unknown list operation {other}")),
        })
    }

    /// `apply(original, replacement, maxSize)`: `None` keeps the original (an offset past
    /// its end or a result over `max`).
    pub(super) fn apply<T: Clone>(
        self,
        original: &[T],
        replacement: &[T],
        max: usize,
    ) -> Option<Vec<T>> {
        let result: Vec<T> = match self {
            ListOperation::ReplaceAll => replacement.to_vec(),
            ListOperation::ReplaceSection { offset, size } => {
                if offset > original.len() {
                    return None;
                }
                let size = size.unwrap_or(replacement.len());
                let end = offset.saturating_add(size).min(original.len());
                let mut out = original[..offset].to_vec();
                out.extend_from_slice(replacement);
                out.extend_from_slice(&original[end..]);
                out
            }
            ListOperation::Insert { offset } => {
                if offset > original.len() {
                    return None;
                }
                let mut out = original[..offset].to_vec();
                out.extend_from_slice(replacement);
                out.extend_from_slice(&original[offset..]);
                out
            }
            ListOperation::Append => {
                let mut out = original.to_vec();
                out.extend_from_slice(replacement);
                out
            }
        };
        (result.len() <= max).then_some(result)
    }
}

fn bounds(v: &Value) -> Res<Bounds> {
    if v.is_number() {
        let n = int(v)?;
        return Ok(Bounds {
            min: Some(n),
            max: Some(n),
        });
    }
    let o = object(v)?;
    Ok(Bounds {
        min: o.get("min").map(int).transpose()?,
        max: o.get("max").map(int).transpose()?,
    })
}

/// A block state property value: a string (numbers and booleans are taken as their text).
fn state_value(v: &Value) -> Res<Box<str>> {
    match v {
        Value::String(s) => Ok(s.as_str().into()),
        Value::Number(n) => Ok(n.to_string().into()),
        Value::Bool(b) => Ok(b.to_string().into()),
        other => Err(format!("expected a property value, got {other}")),
    }
}

pub(super) struct Parser<'n> {
    pub(super) predicates: &'n FxHashMap<String, u32>,
    pub(super) modifiers: &'n FxHashMap<String, u32>,
    pub(super) ints: &'n FxHashMap<String, u32>,
    pub(super) floats: &'n FxHashMap<String, u32>,
    /// The tags of predicates, item modifiers and loot tables.
    pub(super) tags: &'n LootTags,
    /// Unsupported features met since the last drain.
    pub(super) unsupported: Vec<String>,
}

/// The tags of the reloadable registries loot refers to (`#ns:tag` holder sets): tag id →
/// entry ids in the tag's order.
#[derive(Debug, Default)]
pub struct LootTags {
    pub predicates: HashMap<String, Vec<String>>,
    pub modifiers: HashMap<String, Vec<String>>,
    pub tables: HashMap<String, Vec<String>>,
}

impl Parser<'_> {
    pub(super) fn unsupported(&mut self, feature: String) {
        self.unsupported.push(feature);
    }

    pub(super) fn table(&mut self, v: &Value) -> Res<Table> {
        let o = object(v)?;
        let pools = match o.get("pools") {
            Some(p) => p
                .as_array()
                .ok_or("`pools` is not a list")?
                .iter()
                .enumerate()
                .map(|(i, p)| self.pool(p).map_err(|e| format!("pools[{i}]: {e}")))
                .collect::<Res<Vec<_>>>()?,
            None => Vec::new(),
        };
        let modifier = o
            .get("modifier")
            .map(|m| self.func(m).map(Box::new))
            .transpose()
            .map_err(|e| format!("modifier: {e}"))?;
        let sequence = o
            .get("random_sequence")
            .map(|s| string(s).map(Box::from))
            .transpose()?;
        Ok(Table {
            pools,
            modifier,
            sequence,
        })
    }

    fn pool(&mut self, v: &Value) -> Res<Pool> {
        let o = object(v)?;
        let entries = field(o, "entries")?
            .as_array()
            .ok_or("`entries` is not a list")?
            .iter()
            .enumerate()
            .map(|(i, e)| self.entry(e).map_err(|e| format!("entries[{i}]: {e}")))
            .collect::<Res<Vec<_>>>()?;
        Ok(Pool {
            entries,
            condition: self.opt_cond(o)?.map(Box::new),
            modifier: self.opt_func(o)?.map(Box::new),
            rolls: self.int_provider(field(o, "rolls")?)?,
            bonus_rolls: o
                .get("bonus_rolls")
                .map(|b| self.float_provider(b))
                .transpose()?
                .unwrap_or(FloatProvider::Const(0.0)),
        })
    }

    pub(super) fn opt_cond(&mut self, o: &Map<String, Value>) -> Res<Option<Cond>> {
        o.get("condition")
            .map(|c| self.cond(c))
            .transpose()
            .map_err(|e| format!("condition: {e}"))
    }

    fn opt_func(&mut self, o: &Map<String, Value>) -> Res<Option<Func>> {
        o.get("modifier")
            .map(|m| self.func(m))
            .transpose()
            .map_err(|e| format!("modifier: {e}"))
    }

    pub(super) fn entry(&mut self, v: &Value) -> Res<Entry> {
        let o = object(v)?;
        let ty = type_of(o)?;
        let children = |p: &mut Self| -> Res<Vec<Entry>> {
            match o.get("children") {
                Some(c) => c
                    .as_array()
                    .ok_or("`children` is not a list")?
                    .iter()
                    .enumerate()
                    .map(|(i, e)| p.entry(e).map_err(|e| format!("children[{i}]: {e}")))
                    .collect(),
                None => Ok(Vec::new()),
            }
        };
        let expand = o.get("expand").and_then(Value::as_bool).unwrap_or(false);
        let kind = match ty.as_str() {
            names::entity_type::ITEM => EntryKind::Item(item_id(string(field(o, "name")?)?)?),
            names::loot_pool_entry_type::TAG => EntryKind::Items {
                items: item_set(field(o, "items")?)?,
                expand,
            },
            names::loot_pool_entry_type::EMPTY => EntryKind::Empty,
            names::loot_pool_entry_type::DYNAMIC => {
                EntryKind::Dynamic(qualify(string(field(o, "name")?)?).into())
            }
            names::loot_pool_entry_type::LOOT_TABLE => EntryKind::Tables {
                tables: self.table_refs(field(o, "value")?)?,
                expand,
            },
            names::loot_pool_entry_type::ALTERNATIVES => EntryKind::Alternatives(children(self)?),
            names::loot_pool_entry_type::SEQUENCE => EntryKind::Sequence(children(self)?),
            names::loot_pool_entry_type::GROUP => EntryKind::Group(children(self)?),
            other => {
                self.unsupported(format!("entry type {other} (drops nothing)"));
                EntryKind::Empty
            }
        };
        Ok(Entry {
            kind,
            condition: self.opt_cond(o)?.map(Box::new),
            modifier: self.opt_func(o)?.map(Box::new),
            weight: o.get("weight").map(int).transpose()?.unwrap_or(1),
            quality: o.get("quality").map(int).transpose()?.unwrap_or(0),
        })
    }

    /// `LootTable.LIST_CODEC`: `#tag`, or one or more table ids or inline tables.
    fn table_refs(&mut self, v: &Value) -> Res<Vec<TableRef>> {
        if let Some(HolderSetRef::Tag(tag)) = v.as_str().map(HolderSetRef::parse) {
            let tags = self.tags;
            return Ok(self
                .tag_entries(&tags.tables, "loot table", &tag)
                .iter()
                .map(|id| TableRef::Named(id.as_str().into()))
                .collect());
        }
        compact_list(v)
            .into_iter()
            .map(|e| match e {
                Value::String(name) => Ok(TableRef::Named(qualify(name).into())),
                other => Ok(TableRef::Inline(Box::new(self.table(other)?))),
            })
            .collect()
    }

    /// A condition holder: a named predicate or an inline one.
    pub(super) fn cond(&mut self, v: &Value) -> Res<Cond> {
        match v {
            Value::String(name) => {
                let name = qualify(name);
                self.predicates
                    .get(&*name)
                    .map(|&i| Cond::Ref(i))
                    .ok_or_else(|| format!("unknown predicate {name}"))
            }
            other => self.cond_typed(object(other)?),
        }
    }

    /// A holder set of conditions (`terms`).
    fn cond_set(&mut self, v: &Value) -> Res<Box<[Cond]>> {
        if let Some(HolderSetRef::Tag(tag)) = v.as_str().map(HolderSetRef::parse) {
            let tags = self.tags;
            let predicates = self.predicates;
            return Ok(self
                .tag_entries(&tags.predicates, "predicate", &tag)
                .iter()
                .filter_map(|id| predicates.get(id).map(|&i| Cond::Ref(i)))
                .collect());
        }
        compact_list(v).into_iter().map(|c| self.cond(c)).collect()
    }

    /// The entries of the tag `#tag` of a reloadable registry; an unknown tag is empty.
    fn tag_entries<'t>(
        &mut self,
        tags: &'t HashMap<String, Vec<String>>,
        what: &str,
        tag: &str,
    ) -> &'t [String] {
        if let Some(entries) = tags.get(tag) {
            entries
        } else {
            self.unsupported(format!("unknown {what} tag #{tag} (empty)"));
            &[]
        }
    }

    pub(super) fn cond_typed(&mut self, o: &Map<String, Value>) -> Res<Cond> {
        let ty = type_of(o)?;
        Ok(match ty.as_str() {
            names::loot_condition_type::INVERTED => {
                Cond::Inverted(Box::new(self.cond(field(o, "term")?)?))
            }
            names::loot_condition_type::ANY_OF => Cond::AnyOf(self.cond_set(field(o, "terms")?)?),
            names::loot_condition_type::ALL_OF => Cond::AllOf(self.cond_set(field(o, "terms")?)?),
            names::loot_condition_type::SURVIVES_EXPLOSION => Cond::SurvivesExplosion,
            names::loot_condition_type::RANDOM_CHANCE => {
                Cond::RandomChance(self.float_provider(field(o, "chance")?)?)
            }
            names::loot_condition_type::RANDOM_CHANCE_WITH_ENCHANTED_BONUS => {
                Cond::EnchantedChance {
                    enchantment: qualify(string(field(o, "enchantment")?)?).into(),
                    unenchanted: float(field(o, "unenchanted_chance")?)?,
                    enchanted: crate::enchant::LevelBased::parse(field(o, "enchanted_chance")?)
                        .ok_or("unsupported `enchanted_chance`")?,
                }
            }
            names::loot_condition_type::TABLE_BONUS => {
                let chances = field(o, "chances")?
                    .as_array()
                    .ok_or("`chances` is not a list")?
                    .iter()
                    .map(float)
                    .collect::<Res<Box<[f32]>>>()?;
                if chances.is_empty() {
                    return Err("`chances` is empty".into());
                }
                Cond::TableBonus {
                    enchantment: qualify(string(field(o, "enchantment")?)?).into(),
                    chances,
                }
            }
            names::loot_condition_type::MATCH_TOOL => match o.get("predicate") {
                None => Cond::MatchTool(None),
                Some(p) => {
                    let mark = self.unsupported.len();
                    match self.item_predicate(p)? {
                        Some(p) => Cond::MatchTool(Some(Box::new(p))),
                        None => match full_item_predicate(p) {
                            Some(full) => {
                                self.unsupported.truncate(mark);
                                Cond::ToolFull(full)
                            }
                            None => Cond::Const(false),
                        },
                    }
                }
            },
            names::loot_condition_type::MATCH_BLOCK if block_entity_parts(o) => {
                match crate::advancements::predicate::BlockPredicate::parse(o) {
                    Ok(full) => Cond::MatchBlockFull(Box::new(full)),
                    Err(e) => {
                        self.unsupported(format!("match_block ({e}; false)"));
                        Cond::Const(false)
                    }
                }
            }
            names::loot_condition_type::MATCH_BLOCK => match self.block_predicate(o)? {
                Some(p) => Cond::MatchBlock(Box::new(p)),
                None => Cond::Const(false),
            },
            names::loot_condition_type::ENTITY_PROPERTIES => self.cond_entity_properties(o)?,
            names::loot_condition_type::LOCATION_CHECK => self.cond_location_check(o)?,
            names::loot_condition_type::KILLED_BY_PLAYER => Cond::KilledByPlayer,
            names::loot_condition_type::TIME_CHECK => Cond::Time {
                clock: qualify(string(field(o, "clock")?)?).into(),
                period: o
                    .get("period")
                    .map(|v| v.as_i64().ok_or("`period` is not a number"))
                    .transpose()?,
                value: self.int_range(field(o, "value")?)?,
            },
            // `ENCHANTMENT_ACTIVE` is only in enchantment effect contexts (`enchant::effects`).
            names::loot_condition_type::ENCHANTMENT_ACTIVE_CHECK => Cond::Const(false),
            names::loot_condition_type::ENVIRONMENT_ATTRIBUTE_CHECK => {
                let attribute = string(field(o, "attribute")?)?;
                let discrete = crate::environment::discrete_attribute(attribute);
                match crate::environment::float_attribute(attribute) {
                    Some(index) => Cond::EnvironmentFloat(index, float(field(o, "value")?)?),
                    None if let Some(index) = discrete => Cond::EnvironmentDiscrete(
                        index,
                        crate::environment::Discrete::parse(index, field(o, "value")?)
                            .ok_or_else(|| format!("invalid value of {attribute}"))?,
                    ),
                    None => {
                        self.unsupported(format!(
                            "environment_attribute_check of {attribute} (false)"
                        ));
                        Cond::Const(false)
                    }
                }
            }
            names::loot_condition_type::WEATHER_CHECK => Cond::Weather {
                raining: o.get("raining").and_then(Value::as_bool),
                thundering: o.get("thundering").and_then(Value::as_bool),
            },
            names::loot_condition_type::INT_VALUE_CHECK => Cond::IntValue(
                self.int_provider(field(o, "value")?)?,
                self.int_range(field(o, "test")?)?,
            ),
            names::loot_condition_type::FLOAT_VALUE_CHECK => Cond::FloatValue(
                self.float_provider(field(o, "value")?)?,
                self.float_range(field(o, "test")?)?,
            ),
            names::loot_condition_type::ENTITY_SCORES => {
                let target = match string(field(o, "entity")?)? {
                    "this" => EntityTarget::This,
                    "attacker" => EntityTarget::Attacker,
                    "direct_attacker" => EntityTarget::DirectAttacker,
                    "attacking_player" => EntityTarget::AttackingPlayer,
                    "target_entity" => EntityTarget::TargetEntity,
                    "interacting_entity" => EntityTarget::InteractingEntity,
                    other => return Err(format!("unknown entity target {other}")),
                };
                let scores = object(field(o, "scores")?)?
                    .iter()
                    .map(|(k, v)| Ok((Box::from(k.as_str()), self.int_range(v)?)))
                    .collect::<Res<Box<[_]>>>()?;
                Cond::Scores(target, scores)
            }
            names::loot_condition_type::DAMAGE_SOURCE_PROPERTIES => {
                self.cond_damage_source(o.get("predicate").unwrap_or(&Value::Null))
            }
            other => {
                self.unsupported(format!("condition {other} (false)"));
                Cond::Const(false)
            }
        })
    }

    /// `minecraft:damage_source_properties` of [`Self::cond_typed`].
    fn cond_damage_source(&mut self, v: &Value) -> Cond {
        let mut light = crate::predicate::DamageSourcePredicate::parse(v);
        let direct = full_source_entity(&mut light.direct_entity, v.get("direct_entity"));
        let cause = full_source_entity(&mut light.source_entity, v.get("source_entity"));
        // Loot tests the light one without the level.
        if !light.is_supported() || light.needs_level() {
            self.unsupported("damage_source_properties predicate part (false)".into());
        }
        Cond::DamageSource(Box::new(DamageSourceCheck {
            light,
            direct,
            cause,
        }))
    }

    /// `minecraft:entity_properties` of [`Self::cond_typed`].
    fn cond_entity_properties(&mut self, o: &Map<String, Value>) -> Res<Cond> {
        let target = match string(field(o, "entity")?)? {
            "this" => EntityTarget::This,
            "attacker" => EntityTarget::Attacker,
            "direct_attacker" => EntityTarget::DirectAttacker,
            "attacking_player" => EntityTarget::AttackingPlayer,
            "target_entity" => EntityTarget::TargetEntity,
            "interacting_entity" => EntityTarget::InteractingEntity,
            other => return Err(format!("unknown entity target {other}")),
        };
        Ok(match o.get("predicate") {
            None => Cond::ThisPresent,
            Some(p) if target == EntityTarget::This && object(p)?.is_empty() => Cond::ThisPresent,
            Some(p) => {
                let predicate = crate::predicate::EntityPredicate::parse(p);
                let light = matches!(
                    target,
                    EntityTarget::This
                        | EntityTarget::Attacker
                        | EntityTarget::DirectAttacker
                        | EntityTarget::AttackingPlayer
                );
                let full = crate::advancements::predicate::EntityPredicate::parse(p).ok();
                if (predicate.unsupported || predicate.needs_level() || !light)
                    && let Some(full) = full
                {
                    return Ok(Cond::EntityFull(target, Box::new(full)));
                }
                if predicate.unsupported {
                    let keys: Vec<&str> = object(p)?.keys().map(String::as_str).collect();
                    self.unsupported(format!(
                        "entity_properties predicate with {} (false)",
                        keys.join(", ")
                    ));
                }
                Cond::Entity(target, Box::new(predicate), full.map(Box::new))
            }
        })
    }

    /// `minecraft:location_check` of [`Self::cond_typed`].
    fn cond_location_check(&mut self, o: &Map<String, Value>) -> Res<Cond> {
        Ok(match o.get("predicate") {
            None => Cond::Const(true),
            Some(p) => {
                let p = object(p)?;
                let other: Vec<&str> = p
                    .keys()
                    .map(String::as_str)
                    .filter(|k| !matches!(*k, "block" | "fluid" | "biomes"))
                    .collect();
                let block_entity = p
                    .get("block")
                    .and_then(Value::as_object)
                    .is_some_and(block_entity_parts);
                if other.is_empty() && !block_entity {
                    let offset = |k: &str| {
                        o.get(k)
                            .and_then(Value::as_i64)
                            .and_then(|v| i32::try_from(v).ok())
                            .unwrap_or(0)
                    };
                    let offset = [offset("offsetX"), offset("offsetY"), offset("offsetZ")];
                    let mut terms = Vec::new();
                    if let Some(b) = p.get("biomes") {
                        let mut only = Map::new();
                        only.insert("biomes".to_owned(), b.clone());
                        let full = crate::advancements::predicate::LocationPredicate::parse(
                            &Value::Object(only),
                        )
                        .ok()
                        .map(|full| Box::new((offset, full)));
                        terms.push(Cond::Biome(holder_entries(b)?, full));
                    }
                    // A block predicate this parser does not know holds (the
                    // neighbourhood is assumed to be as Vanilla left it).
                    if let Some(b) = p.get("block")
                        && let Some(block) = self.block_predicate(object(b)?)?
                    {
                        terms.push(Cond::LocationBlock(offset, Box::new(block)));
                    }
                    match terms.len() {
                        0 => Cond::Const(true),
                        1 => terms.pop().unwrap_or(Cond::Const(true)),
                        _ => Cond::AllOf(terms.into()),
                    }
                } else {
                    let offset = |k: &str| {
                        o.get(k)
                            .and_then(Value::as_i64)
                            .and_then(|v| i32::try_from(v).ok())
                            .unwrap_or(0)
                    };
                    match crate::advancements::predicate::LocationPredicate::parse(&Value::Object(
                        p.clone(),
                    )) {
                        Ok(full) => Cond::LocationFull(
                            [offset("offsetX"), offset("offsetY"), offset("offsetZ")],
                            Box::new(full),
                        ),
                        Err(e) => {
                            self.unsupported(format!(
                                "location_check predicate with {} ({e}; false)",
                                other.join(", ")
                            ));
                            Cond::Const(false)
                        }
                    }
                }
            }
        })
    }

    /// `ItemPredicate`; `None` if it uses unsupported parts.
    pub(super) fn item_predicate(&mut self, v: &Value) -> Res<Option<ItemPredicate>> {
        let o = object(v)?;
        let items = o.get("items").map(item_set).transpose()?;
        let count = o.get("count").map(bounds).transpose()?.unwrap_or_default();
        if let Some(c) = o.get("components")
            && !object(c)?.is_empty()
        {
            self.unsupported("match_tool with exact `components` (false)".into());
            return Ok(None);
        }
        let mut enchantments = Vec::new();
        let mut stored_enchantments = Vec::new();
        let mut present = Vec::new();
        if let Some(p) = o.get("predicates") {
            for (key, value) in object(p)? {
                let name = qualify(key);
                let list = if name == names::data_component_type::ENCHANTMENTS {
                    &mut enchantments
                } else if name == names::data_component_type::STORED_ENCHANTMENTS {
                    &mut stored_enchantments
                } else {
                    // A component type that is no predicate type: `AnyValue`.
                    match hybrid_data::registry::DATA_COMPONENT_TYPE.id(&name) {
                        Some(id) if !COMPONENT_PREDICATE_TYPES.contains(&name.as_ref()) => {
                            present.push(id);
                            continue;
                        }
                        _ => {
                            self.unsupported(format!("item predicate {key} (false)"));
                            return Ok(None);
                        }
                    }
                };
                for e in value
                    .as_array()
                    .ok_or("enchantments predicate is not a list")?
                {
                    let e = object(e)?;
                    let levels = e.get("levels").map(bounds).transpose()?.unwrap_or_default();
                    let ids = match e.get("enchantments").map(id_set).transpose()? {
                        Some(IdSet::Ids(ids)) => Some(ids.into_iter().map(Box::from).collect()),
                        Some(IdSet::Tag(tag)) => {
                            self.unsupported(format!(
                                "enchantment tag #{tag} in a predicate (false)"
                            ));
                            return Ok(None);
                        }
                        None => None,
                    };
                    list.push(EnchantmentPredicate {
                        enchantments: ids,
                        levels,
                    });
                }
            }
        }
        Ok(Some(ItemPredicate {
            items,
            count,
            enchantments: enchantments.into(),
            stored_enchantments: stored_enchantments.into(),
            present: present.into(),
        }))
    }

    /// `BlockPredicate` (the fields of `match_block`); `None` if it uses unsupported parts.
    fn block_predicate(&mut self, o: &Map<String, Value>) -> Res<Option<BlockPredicate>> {
        let blocks = match o.get("blocks").map(id_set).transpose()? {
            None => None,
            Some(IdSet::Ids(names)) => Some(BlockSet::Ids(
                names
                    .iter()
                    .map(|n| block_id(n))
                    .collect::<Res<Box<[_]>>>()?,
            )),
            Some(IdSet::Tag(tag)) => Some(BlockSet::Tag(tag.into())),
        };
        let mut state = Vec::new();
        if let Some(s) = o.get("state") {
            for (name, value) in object(s)? {
                let matcher = match value {
                    Value::Object(range) => ValueMatcher::Range(
                        range.get("min").map(state_value).transpose()?,
                        range.get("max").map(state_value).transpose()?,
                    ),
                    other => ValueMatcher::Exact(state_value(other)?),
                };
                state.push((Box::from(name.as_str()), matcher));
            }
        }
        let component_check = ["components", "predicates"].iter().any(|k| {
            o.get(*k)
                .and_then(Value::as_object)
                .is_some_and(|m| !m.is_empty())
        });
        if o.contains_key("nbt") || component_check {
            self.unsupported("match_block with block entity data (false)".into());
            return Ok(None);
        }
        Ok(Some(BlockPredicate {
            blocks,
            state: state.into(),
        }))
    }

    /// A modifier holder: a named item modifier, a typed function or a list of them.
    pub(super) fn func(&mut self, v: &Value) -> Res<Func> {
        match v {
            Value::String(_) => self.func_ref(v),
            Value::Array(_) => Ok(Func {
                condition: None,
                kind: FuncKind::Sequence(self.func_list(v)?),
            }),
            other => self.func_typed(object(other)?),
        }
    }

    fn func_ref(&mut self, v: &Value) -> Res<Func> {
        let name = qualify(string(v)?);
        let index = self
            .modifiers
            .get(&*name)
            .copied()
            .ok_or_else(|| format!("unknown item modifier {name}"))?;
        Ok(Func {
            condition: None,
            kind: FuncKind::Ref(index),
        })
    }

    /// A holder set of typed functions: a list of item modifier names or typed functions.
    pub(super) fn func_list(&mut self, v: &Value) -> Res<Box<[Func]>> {
        if let Some(HolderSetRef::Tag(tag)) = v.as_str().map(HolderSetRef::parse) {
            let tags = self.tags;
            let modifiers = self.modifiers;
            return Ok(self
                .tag_entries(&tags.modifiers, "item modifier", &tag)
                .iter()
                .filter_map(|id| {
                    modifiers.get(id).map(|&i| Func {
                        condition: None,
                        kind: FuncKind::Ref(i),
                    })
                })
                .collect());
        }
        compact_list(v)
            .into_iter()
            .map(|f| match f {
                Value::String(_) => self.func_ref(f),
                other => self.func_typed(object(other)?),
            })
            .collect()
    }
}

/// The full predicate `v` of a damage source's entity where `light` does not cover all its
/// parts; `light` then keeps the type, which decides most tests without the full view.
fn full_source_entity(
    light: &mut Option<crate::predicate::EntityPredicate>,
    v: Option<&Value>,
) -> Option<crate::advancements::predicate::EntityPredicate> {
    let light = light
        .as_mut()
        .filter(|p| p.unsupported || p.needs_level())?;
    let full = crate::advancements::predicate::EntityPredicate::parse(v?)
        .ok()
        .filter(crate::advancements::predicate::EntityPredicate::is_supported)?;
    *light = crate::predicate::EntityPredicate {
        types: light.types.take(),
        ..Default::default()
    };
    Some(full)
}
