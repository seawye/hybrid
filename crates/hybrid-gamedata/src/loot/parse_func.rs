//! Parsing of item modifiers and number providers, with their JSON helpers.

use super::{
    Aggregate, AttributeEntry, Binary, ComponentEdit, CopyOp, CopySource, EntityTarget,
    ExplorationMap, FloatProvider, FloatRange, Formula, Func, FuncKind, IntProvider, IntRange,
    ListOperation, NbtMerge, NbtSource, Parser, Res, ScoreTarget, StoredNumber, Unary,
    WeightedEntries, block_id, compact_list, field, float, int, item_id, object, string, type_of,
};
use serde_json::{Map, Value};
use hybrid_data::block::{BlockId, PROPERTIES};
use hybrid_data::registry::{HolderSetRef, qualify, qualify_entry};
use hybrid_protocol::components::ids;
use hybrid_protocol::item::ItemStack;

impl Parser<'_> {
    pub(super) fn func_typed(&mut self, o: &Map<String, Value>) -> Res<Func> {
        let ty = type_of(o)?;
        let condition = self.opt_cond(o)?;
        let kind = match ty.as_str() {
            "minecraft:set_count" => FuncKind::SetCount {
                count: self.int_provider(field(o, "count")?)?,
                add: o.get("add").and_then(Value::as_bool).unwrap_or(false),
            },
            "minecraft:apply_bonus" => {
                let formula = qualify(string(field(o, "formula")?)?);
                let parameters = o.get("parameters").map(object).transpose()?;
                let param = |key: &str| -> Res<&Value> {
                    parameters
                        .and_then(|p| p.get(key))
                        .ok_or_else(|| format!("missing parameter `{key}`"))
                };
                let formula = match formula.as_ref() {
                    "minecraft:ore_drops" => Formula::OreDrops,
                    "minecraft:uniform_bonus_count" => Formula::UniformBonusCount {
                        multiplier: int(param("bonusMultiplier")?)?,
                    },
                    "minecraft:binomial_with_bonus_count" => Formula::BinomialWithBonusCount {
                        extra: int(param("extra")?)?,
                        probability: float(param("probability")?)?,
                    },
                    other => return Err(format!("no formula type with id {other}")),
                };
                FuncKind::ApplyBonus {
                    enchantment: qualify(string(field(o, "enchantment")?)?).into(),
                    formula,
                }
            }
            "minecraft:explosion_decay" => FuncKind::ExplosionDecay,
            "minecraft:limit_count" => {
                let limit = object(field(o, "limit")?)?;
                FuncKind::LimitCount {
                    min: limit.get("min").map(|m| self.int_provider(m)).transpose()?,
                    max: limit.get("max").map(|m| self.int_provider(m)).transpose()?,
                }
            }
            "minecraft:copy_state" => {
                let block = block_id(string(field(o, "block")?)?)?;
                let names = field(o, "properties")?
                    .as_array()
                    .ok_or("`properties` is not a list")?
                    .iter()
                    .map(string)
                    .collect::<Res<Vec<_>>>()?;
                // As Vanilla, names the block does not have are dropped.
                let properties = names
                    .into_iter()
                    .filter(|n| property_values(block, n).is_some())
                    .map(Box::from)
                    .collect();
                FuncKind::CopyState { properties }
            }
            "minecraft:sequence" => FuncKind::Sequence(self.func_list(field(o, "functions")?)?),
            "minecraft:discard" => FuncKind::Discard,
            "minecraft:enchanted_count_increase" => FuncKind::EnchantedCountIncrease {
                enchantment: qualify(string(field(o, "enchantment")?)?).into(),
                count: self.float_provider(field(o, "count")?)?,
                limit: o.get("limit").map(int).transpose()?.unwrap_or(0),
            },
            "minecraft:furnace_smelt" => FuncKind::FurnaceSmelt,
            "minecraft:copy_components" => {
                let types = |k: &str| -> Res<Option<Box<[u16]>>> {
                    o.get(k)
                        .map(|v| {
                            list(v)?
                                .iter()
                                .map(|n| {
                                    let name = qualify(string(n)?);
                                    hybrid_data::registry::DATA_COMPONENT_TYPE
                                        .id(&name)
                                        .ok_or_else(|| format!("unknown component {name}"))
                                })
                                .collect()
                        })
                        .transpose()
                };
                FuncKind::CopyComponents {
                    source: copy_source(string(field(o, "source")?)?, true)?,
                    include: types("include")?,
                    exclude: types("exclude")?.unwrap_or_default(),
                }
            }
            "minecraft:copy_name" => {
                FuncKind::CopyName(copy_source(string(field(o, "source")?)?, false)?)
            }
            _ => self.func_kind_enchant(o, &ty)?,
        };
        Ok(Func { condition, kind })
    }

    /// The copy custom data, enchanting, potion, name, damage, stew, instrument and amplifier
    /// modifiers of [`Self::func_typed`].
    fn func_kind_enchant(&mut self, o: &Map<String, Value>, ty: &str) -> Res<FuncKind> {
        Ok(match ty {
            "minecraft:copy_custom_data" => copy_custom_data_kind(o)?,
            "minecraft:enchant_randomly" => FuncKind::EnchantRandomly {
                options: o.get("options").map(holder_entries).transpose()?,
                only_compatible: o
                    .get("only_compatible")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                additional_cost: o
                    .get("include_additional_cost_component")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            },
            "minecraft:enchant_with_levels" => FuncKind::EnchantWithLevels {
                levels: self.int_provider(field(o, "levels")?)?,
                options: o.get("options").map(holder_entries).transpose()?,
                additional_cost: o
                    .get("include_additional_cost_component")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            },
            "minecraft:set_random_dyes" => {
                FuncKind::SetRandomDyes(self.int_provider(field(o, "number_of_dyes")?)?)
            }
            "minecraft:set_random_potion" => {
                FuncKind::SetRandomPotion(o.get("options").map(holder_entries).transpose()?)
            }
            "minecraft:set_enchantments" => {
                let mut enchantments = Vec::new();
                if let Some(map) = o.get("enchantments") {
                    for (id, level) in object(map)? {
                        enchantments.push((qualify(id).into(), self.int_provider(level)?));
                    }
                }
                FuncKind::SetEnchantments {
                    enchantments: enchantments.into(),
                    add: o.get("add").and_then(Value::as_bool).unwrap_or(false),
                }
            }
            "minecraft:set_damage" => FuncKind::SetDamage {
                damage: self.float_provider(field(o, "damage")?)?,
                add: o.get("add").and_then(Value::as_bool).unwrap_or(false),
            },
            "minecraft:set_name" => {
                let target = match o.get("target").and_then(Value::as_str) {
                    None | Some("custom_name") => ids::CUSTOM_NAME,
                    Some("item_name") => ids::ITEM_NAME,
                    Some(other) => return Err(format!("unknown set_name target {other}")),
                };
                let name = o.get("name").map(|n| {
                    let mut out = Vec::new();
                    hybrid_protocol::codec::Encode::encode(
                        &hybrid_protocol::text::Component::from_json(n),
                        &mut out,
                    );
                    out.into_boxed_slice()
                });
                let entity = o
                    .get("entity")
                    .map(|e| entity_target(string(e)?))
                    .transpose()?;
                FuncKind::SetName {
                    target,
                    name,
                    entity,
                }
            }
            "minecraft:set_potion" => {
                let name = qualify(string(field(o, "id")?)?);
                let id = hybrid_data::registry::POTION
                    .id(&name)
                    .ok_or_else(|| format!("unknown potion {name}"))?;
                FuncKind::SetPotion(u32::from(id))
            }
            "minecraft:set_stew_effect" => {
                let mut effects = Vec::new();
                for e in o
                    .get("effects")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or_default()
                {
                    let e = object(e)?;
                    let name = qualify(string(field(e, "type")?)?);
                    let id = hybrid_data::registry::MOB_EFFECT
                        .id(&name)
                        .ok_or_else(|| format!("unknown mob effect {name}"))?;
                    // `MobEffect.isInstantaneous`: `InstantenousMobEffect` subclasses.
                    let instantaneous = matches!(
                        name.as_ref(),
                        "minecraft:instant_health"
                            | "minecraft:instant_damage"
                            | "minecraft:saturation"
                    );
                    effects.push((
                        u32::from(id),
                        self.int_provider(field(e, "duration")?)?,
                        instantaneous,
                    ));
                }
                FuncKind::SetStewEffect(effects.into())
            }
            "minecraft:set_instrument" => {
                FuncKind::SetInstrument(holder_entries(field(o, "options")?)?)
            }
            "minecraft:set_ominous_bottle_amplifier" => {
                FuncKind::SetOminousBottleAmplifier(self.int_provider(field(o, "amplifier")?)?)
            }
            _ => self.func_kind_contents(o, ty)?,
        })
    }

    /// The filtered, exploration map, component, lore, item, attribute, contents, loot table
    /// and player head modifiers of [`Self::func_typed`].
    fn func_kind_contents(&mut self, o: &Map<String, Value>, ty: &str) -> Res<FuncKind> {
        Ok(match ty {
            "minecraft:filtered" => {
                let mark = self.unsupported.len();
                let filter_json = field(o, "item_filter")?;
                let filter = self.item_predicate(filter_json)?.map(Box::new);
                let full = if filter.is_none() {
                    full_item_predicate(filter_json)
                } else {
                    None
                };
                if full.is_some() {
                    self.unsupported.truncate(mark);
                }
                let on_pass = o.get("on_pass").map(|f| self.func(f)).transpose()?;
                let on_fail = o.get("on_fail").map(|f| self.func(f)).transpose()?;
                FuncKind::Filtered {
                    filter,
                    full,
                    on_pass: on_pass.map(Box::new),
                    on_fail: on_fail.map(Box::new),
                }
            }
            "minecraft:exploration_map" => exploration_map_kind(o)?,
            "minecraft:set_components" => {
                let mut components = Vec::new();
                for (key, value) in object(field(o, "components")?)? {
                    let (name, removed) = match key.strip_prefix('!') {
                        Some(name) => (name, true),
                        None => (key.as_str(), false),
                    };
                    let id = hybrid_protocol::components_nbt::type_by_name(name)
                        .ok_or_else(|| format!("unknown component {name}"))?;
                    let value = (!removed)
                        .then(|| hybrid_item::item_nbt::component_json_to_nbt(id, value));
                    components.push((id, value));
                }
                FuncKind::SetComponents(components.into())
            }
            "minecraft:set_custom_data" => {
                let tag = match field(o, "tag")? {
                    Value::String(snbt) => {
                        hybrid_nbt::snbt::parse_compound(snbt).map_err(|e| e.to_string())?
                    }
                    other => match hybrid_nbt::json::convert(other) {
                        hybrid_nbt::Tag::Compound(c) => c,
                        _ => return Err("`tag` is not a compound".into()),
                    },
                };
                FuncKind::SetCustomData(Box::new(tag))
            }
            "minecraft:set_lore" => {
                let lore = field(o, "lore")?
                    .as_array()
                    .ok_or("`lore` is not a list")?
                    .iter()
                    .map(hybrid_item::item_nbt::json_to_nbt)
                    .collect();
                let entity = o
                    .get("entity")
                    .map(|e| entity_target(string(e)?))
                    .transpose()?;
                FuncKind::SetLore {
                    lore,
                    mode: ListOperation::parse(o)?,
                    entity,
                }
            }
            "minecraft:set_item" => FuncKind::SetItem(item_id(string(field(o, "item")?)?)?),
            "minecraft:set_attributes" => {
                let modifiers = list(field(o, "modifiers")?)?
                    .iter()
                    .map(|m| {
                        let m = object(m)?;
                        let slots: Box<[Box<str>]> = compact_list(field(m, "slot")?)
                            .into_iter()
                            .map(|s| string(s).map(Box::from))
                            .collect::<Res<_>>()?;
                        if slots.is_empty() {
                            return Err("`slot` is empty".into());
                        }
                        Ok(AttributeEntry {
                            id: qualify(string(field(m, "id")?)?).into(),
                            attribute: qualify(string(field(m, "attribute")?)?).into(),
                            operation: string(field(m, "operation")?)?.into(),
                            amount: self.float_provider(field(m, "amount")?)?,
                            slots,
                        })
                    })
                    .collect::<Res<Box<[_]>>>()?;
                FuncKind::SetAttributes {
                    modifiers,
                    replace: o.get("replace").and_then(Value::as_bool).unwrap_or(true),
                }
            }
            "minecraft:set_contents" => FuncKind::SetContents {
                component: container_component(field(o, "component")?)?,
                entries: list(field(o, "entries")?)?
                    .iter()
                    .enumerate()
                    .map(|(i, e)| self.entry(e).map_err(|e| format!("entries[{i}]: {e}")))
                    .collect::<Res<Box<[_]>>>()?,
            },
            "minecraft:modify_contents" => FuncKind::ModifyContents {
                component: container_component(field(o, "component")?)?,
                modifier: Box::new(self.func(field(o, "modifier")?)?),
            },
            "minecraft:set_loot_table" => {
                let id = string(field(o, "loot_table_id")?)?;
                if id.starts_with('#') {
                    return Err("Only tag names supported".into());
                }
                let mut c = hybrid_nbt::Compound::new();
                c.insert("loot_table", qualify(id).into_owned());
                let seed = o.get("seed").and_then(Value::as_i64).unwrap_or(0);
                if seed != 0 {
                    c.insert("seed", hybrid_nbt::Tag::Long(seed));
                }
                FuncKind::SetLootTable(Box::new(hybrid_nbt::Tag::Compound(c)))
            }
            "minecraft:fill_player_head" => {
                FuncKind::FillPlayerHead(entity_target(string(field(o, "entity")?)?)?)
            }
            _ => self.func_kind_components(o, ty)?,
        })
    }

    /// The component editing modifiers of [`Self::func_typed`] (book, fireworks, banner,
    /// tooltip and custom model data), and the unknown ones.
    fn func_kind_components(&mut self, o: &Map<String, Value>, ty: &str) -> Res<FuncKind> {
        Ok(match ty {
            "minecraft:set_book_cover" => {
                let mut fields = hybrid_nbt::Compound::new();
                for key in ["title", "author", "generation"] {
                    if let Some(v) = o.get(key) {
                        fields.insert(key, hybrid_item::item_nbt::json_to_nbt(v));
                    }
                }
                component_edit(
                    "minecraft:written_book_content",
                    ComponentEdit::Fields(fields),
                )?
            }
            "minecraft:set_written_book_pages" | "minecraft:set_writable_book_pages" => {
                let written = ty == "minecraft:set_written_book_pages";
                let mut fields = hybrid_nbt::Compound::new();
                if written {
                    // `withReplacedPages`: the pages are no longer resolved.
                    fields.insert("resolved", hybrid_nbt::Tag::Byte(0));
                }
                component_edit(
                    if written {
                        "minecraft:written_book_content"
                    } else {
                        "minecraft:writable_book_content"
                    },
                    ComponentEdit::List {
                        key: "pages",
                        values: nbt_list(field(o, "pages")?)?,
                        op: ListOperation::parse(o)?,
                        max: if written { usize::MAX } else { 100 },
                        fields,
                    },
                )?
            }
            "minecraft:set_fireworks" => {
                let mut fields = hybrid_nbt::Compound::new();
                if let Some(d) = o.get("flight_duration") {
                    // `ExtraCodecs.UNSIGNED_BYTE`, kept as a byte.
                    let d = u8::try_from(int(d)?).map_err(|_| "`flight_duration` is not 0..255")?;
                    fields.insert(
                        "flight_duration",
                        hybrid_nbt::Tag::Byte(i8::from_ne_bytes([d])),
                    );
                }
                match o.get("explosions") {
                    Some(e) => {
                        let e = object(e)?;
                        component_edit(
                            "minecraft:fireworks",
                            ComponentEdit::List {
                                key: "explosions",
                                values: nbt_list(field(e, "values")?)?,
                                op: ListOperation::parse(e)?,
                                max: 256,
                                fields,
                            },
                        )?
                    }
                    None => component_edit("minecraft:fireworks", ComponentEdit::Fields(fields))?,
                }
            }
            "minecraft:set_firework_explosion" => {
                let mut fields = hybrid_nbt::Compound::new();
                if let Some(v) = o.get("shape") {
                    fields.insert("shape", string(v)?);
                }
                for (key, nbt) in [("colors", "colors"), ("fade_colors", "fade_colors")] {
                    if let Some(v) = o.get(key) {
                        let colors = list(v)?.iter().map(int).collect::<Res<Vec<i32>>>()?;
                        fields.insert(nbt, hybrid_nbt::Tag::IntArray(colors));
                    }
                }
                for (key, nbt) in [("trail", "has_trail"), ("twinkle", "has_twinkle")] {
                    if let Some(v) = o.get(key) {
                        let b = v
                            .as_bool()
                            .ok_or_else(|| format!("`{key}` is not a boolean"))?;
                        fields.insert(nbt, hybrid_nbt::Tag::Byte(i8::from(b)));
                    }
                }
                component_edit(
                    "minecraft:firework_explosion",
                    ComponentEdit::Fields(fields),
                )?
            }
            "minecraft:set_banner_pattern" => component_edit(
                "minecraft:banner_patterns",
                ComponentEdit::Layers {
                    patterns: nbt_list(field(o, "patterns")?)?,
                    append: field(o, "append")?
                        .as_bool()
                        .ok_or("`append` is not a boolean")?,
                },
            )?,
            "minecraft:toggle_tooltips" => {
                let toggles = object(field(o, "toggles")?)?
                    .iter()
                    .map(|(k, v)| {
                        let name = qualify(k);
                        hybrid_protocol::components_nbt::type_by_name(&name)
                            .ok_or_else(|| format!("unknown component {name}"))?;
                        let shown = v.as_bool().ok_or("toggle is not a boolean")?;
                        Ok((Box::from(name.as_ref()), shown))
                    })
                    .collect::<Res<Box<[_]>>>()?;
                component_edit(
                    "minecraft:tooltip_display",
                    ComponentEdit::Tooltips(toggles),
                )?
            }
            "minecraft:set_custom_model_data" => self.custom_model_data_kind(o)?,
            other => {
                self.unsupported(format!("modifier {other} (does nothing)"));
                FuncKind::Noop
            }
        })
    }

    /// `minecraft:set_custom_model_data` of [`Self::func_typed`].
    fn custom_model_data_kind(&mut self, o: &Map<String, Value>) -> Res<FuncKind> {
        let section = |k: &str| o.get(k).map(object).transpose();
        let floats = match section("floats")? {
            Some(s) => Some((
                list(field(s, "values")?)?
                    .iter()
                    .map(|v| self.float_provider(v))
                    .collect::<Res<Box<[_]>>>()?,
                ListOperation::parse(s)?,
            )),
            None => None,
        };
        let plain = |s: Option<&Map<String, Value>>, bools: bool| -> Res<_> {
            s.map(|s| -> Res<_> {
                let values = list(field(s, "values")?)?
                    .iter()
                    .map(|v| {
                        if bools {
                            v.as_bool()
                                .map(|b| hybrid_nbt::Tag::Byte(i8::from(b)))
                                .ok_or_else(|| "flag is not a boolean".to_owned())
                        } else {
                            string(v).map(|s| hybrid_nbt::Tag::String(s.to_owned()))
                        }
                    })
                    .collect::<Res<Box<[_]>>>()?;
                Ok((values, ListOperation::parse(s)?))
            })
            .transpose()
        };
        let flags = plain(section("flags")?, true)?;
        let strings = plain(section("strings")?, false)?;
        let colors = match section("colors")? {
            Some(s) => Some((
                list(field(s, "values")?)?
                    .iter()
                    .map(|v| match v {
                        // `RGB_COLOR_CODEC`'s vector form: `ARGB.colorFromFloat(1, r, g, b)`.
                        Value::Array(c) => {
                            let ch = |i: usize| -> Res<i32> {
                                let f = c.get(i).map(float).transpose()?.unwrap_or(0.0);
                                Ok((f * 255.0).floor() as i32)
                            };
                            let argb = (255 << 24)
                                | ((ch(0)? & 255) << 16)
                                | ((ch(1)? & 255) << 8)
                                | (ch(2)? & 255);
                            Ok(IntProvider::Const(argb))
                        }
                        other => self.int_provider(other),
                    })
                    .collect::<Res<Box<[_]>>>()?,
                ListOperation::parse(s)?,
            )),
            None => None,
        };
        component_edit(
            "minecraft:custom_model_data",
            ComponentEdit::ModelData {
                floats,
                flags,
                strings,
                colors,
            },
        )
    }

    /// A `ContextIntProviders.CODEC` holder: a number (`constant`), a typed object or the id of
    /// a named provider.
    pub(super) fn int_provider(&mut self, v: &Value) -> Res<IntProvider> {
        if v.is_number() {
            return Ok(IntProvider::Const(int(v)?));
        }
        if let Value::String(name) = v {
            let name = qualify(name);
            return self
                .ints
                .get(&*name)
                .map(|&i| IntProvider::Ref(i))
                .ok_or_else(|| format!("unknown context_int_provider {name}"));
        }
        let o = object(v)?;
        let one = |p: &mut Self, key: &str| p.int_provider(field(o, key)?).map(Box::new);
        let two = |p: &mut Self, a: &str, b: &str| -> Res<Box<(IntProvider, IntProvider)>> {
            Ok(Box::new((
                p.int_provider(field(o, a)?)?,
                p.int_provider(field(o, b)?)?,
            )))
        };
        let fallback = |p: &mut Self| match o.get("fallback") {
            Some(f) => p.int_provider(f),
            None => Ok(IntProvider::Const(0)),
        };
        Ok(match type_of(o)?.as_str() {
            "minecraft:constant" => IntProvider::Const(int(field(o, "value")?)?),
            "minecraft:uniform" => IntProvider::Uniform(two(self, "min", "max")?),
            "minecraft:binomial" => IntProvider::Binomial(Box::new((
                self.int_provider(field(o, "n")?)?,
                self.float_provider(field(o, "p")?)?,
            ))),
            ty @ ("minecraft:add" | "minecraft:mul" | "minecraft:avg" | "minecraft:max"
            | "minecraft:min") => {
                let op = match ty {
                    "minecraft:add" => Aggregate::Sum,
                    "minecraft:mul" => Aggregate::Product,
                    "minecraft:avg" => Aggregate::Average,
                    "minecraft:max" => Aggregate::Max,
                    _ => Aggregate::Min,
                };
                IntProvider::Aggregate(op, self.int_inputs(field(o, "inputs")?)?)
            }
            "minecraft:abs" => IntProvider::Unary(Unary::Abs, one(self, "input")?),
            "minecraft:negate" => IntProvider::Unary(Unary::Negate, one(self, "input")?),
            "minecraft:sub" => IntProvider::Binary(Binary::Sub, two(self, "left", "right")?),
            "minecraft:div" => IntProvider::Binary(Binary::Div, two(self, "left", "right")?),
            "minecraft:mod" => IntProvider::Binary(Binary::Mod, two(self, "left", "right")?),
            "minecraft:floor_div" => {
                IntProvider::Binary(Binary::FloorDiv, two(self, "left", "right")?)
            }
            "minecraft:floor_mod" => {
                IntProvider::Binary(Binary::FloorMod, two(self, "left", "right")?)
            }
            "minecraft:pow" => IntProvider::Binary(Binary::Pow, two(self, "base", "exponent")?),
            "minecraft:from_float" => {
                IntProvider::FromFloat(Box::new(self.float_provider(field(o, "input")?)?))
            }
            "minecraft:score" => IntProvider::Score(Box::new((
                score_target(field(o, "target")?)?,
                string(field(o, "score")?)?.into(),
                fallback(self)?,
            ))),
            "minecraft:storage" => {
                IntProvider::Storage(Box::new((stored_number(o)?, fallback(self)?)))
            }
            "minecraft:conditional" => IntProvider::Conditional(Box::new((
                self.cond(field(o, "condition")?)?,
                self.int_provider(field(o, "on_true")?)?,
                match o.get("on_false") {
                    Some(f) => self.int_provider(f)?,
                    None => IntProvider::Const(0),
                },
            ))),
            "minecraft:number_dispatcher" => {
                let cases = list(field(o, "cases")?)?
                    .iter()
                    .map(|c| {
                        let c = object(c)?;
                        Ok((
                            self.cond(field(c, "condition")?)?,
                            self.int_provider(field(c, "value")?)?,
                        ))
                    })
                    .collect::<Res<Box<[_]>>>()?;
                let default = match o.get("default") {
                    Some(d) => self.int_provider(d)?,
                    None => IntProvider::Const(0),
                };
                IntProvider::Dispatcher(Box::new((cases, default)))
            }
            "minecraft:weighted_list" => {
                let (entries, total) =
                    weighted(field(o, "distribution")?, |v| self.int_provider(v))?;
                IntProvider::Weighted(entries, total)
            }
            // No environment attribute converts to an int (`AttributeType.toInt`).
            "minecraft:environment_attribute" => {
                let attribute = string(field(o, "attribute")?)?;
                return Err(format!("{attribute} cannot be converted to an int"));
            }
            other => return Err(format!("unsupported int provider {other}")),
        })
    }

    /// The `inputs` of an aggregate: a holder set (a list, one entry or a tag).
    fn int_inputs(&mut self, v: &Value) -> Res<Box<[IntProvider]>> {
        if v.as_str().is_some_and(|s| s.starts_with('#')) {
            return Err(format!("unsupported provider tag {v}"));
        }
        let inputs = compact_list(v)
            .into_iter()
            .map(|v| self.int_provider(v))
            .collect::<Res<Box<[_]>>>()?;
        if inputs.is_empty() {
            return Err("`inputs` is empty".to_owned());
        }
        Ok(inputs)
    }

    fn float_inputs(&mut self, v: &Value) -> Res<Box<[FloatProvider]>> {
        if v.as_str().is_some_and(|s| s.starts_with('#')) {
            return Err(format!("unsupported provider tag {v}"));
        }
        let inputs = compact_list(v)
            .into_iter()
            .map(|v| self.float_provider(v))
            .collect::<Res<Box<[_]>>>()?;
        if inputs.is_empty() {
            return Err("`inputs` is empty".to_owned());
        }
        Ok(inputs)
    }

    /// A `ContextFloatProviders.CODEC` holder.
    pub(super) fn float_provider(&mut self, v: &Value) -> Res<FloatProvider> {
        if v.is_number() {
            return Ok(FloatProvider::Const(float(v)?));
        }
        if let Value::String(name) = v {
            let name = qualify(name);
            return self
                .floats
                .get(&*name)
                .map(|&i| FloatProvider::Ref(i))
                .ok_or_else(|| format!("unknown context_float_provider {name}"));
        }
        let o = object(v)?;
        let one = |p: &mut Self, key: &str| p.float_provider(field(o, key)?).map(Box::new);
        let two = |p: &mut Self, a: &str, b: &str| -> Res<Box<(FloatProvider, FloatProvider)>> {
            Ok(Box::new((
                p.float_provider(field(o, a)?)?,
                p.float_provider(field(o, b)?)?,
            )))
        };
        let mut unary =
            |op| -> Res<FloatProvider> { Ok(FloatProvider::Unary(op, one(self, "input")?)) };
        Ok(match type_of(o)?.as_str() {
            "minecraft:constant" => FloatProvider::Const(float(field(o, "value")?)?),
            "minecraft:uniform" => FloatProvider::Uniform(two(self, "min", "max")?),
            ty @ ("minecraft:add" | "minecraft:mul" | "minecraft:avg" | "minecraft:max"
            | "minecraft:min" | "minecraft:length") => {
                let op = match ty {
                    "minecraft:add" => Aggregate::Sum,
                    "minecraft:mul" => Aggregate::Product,
                    "minecraft:avg" => Aggregate::Average,
                    "minecraft:max" => Aggregate::Max,
                    "minecraft:min" => Aggregate::Min,
                    _ => Aggregate::Length,
                };
                FloatProvider::Aggregate(op, self.float_inputs(field(o, "inputs")?)?)
            }
            "minecraft:abs" => unary(Unary::Abs)?,
            "minecraft:negate" => unary(Unary::Negate)?,
            "minecraft:ceil" => unary(Unary::Ceil)?,
            "minecraft:floor" => unary(Unary::Floor)?,
            "minecraft:round" => unary(Unary::Round)?,
            "minecraft:truncate" => unary(Unary::Truncate)?,
            "minecraft:sin" => unary(Unary::Sin)?,
            "minecraft:cos" => unary(Unary::Cos)?,
            "minecraft:sqrt" => unary(Unary::Sqrt)?,
            "minecraft:sub" => FloatProvider::Binary(Binary::Sub, two(self, "left", "right")?),
            "minecraft:div" => FloatProvider::Binary(Binary::Div, two(self, "left", "right")?),
            "minecraft:mod" => FloatProvider::Binary(Binary::Mod, two(self, "left", "right")?),
            "minecraft:pow" => FloatProvider::Binary(Binary::Pow, two(self, "base", "exponent")?),
            "minecraft:from_int" => {
                FloatProvider::FromInt(Box::new(self.int_provider(field(o, "input")?)?))
            }
            "minecraft:storage" => FloatProvider::Storage(Box::new((
                stored_number(o)?,
                match o.get("fallback") {
                    Some(f) => self.float_provider(f)?,
                    None => FloatProvider::Const(0.0),
                },
            ))),
            "minecraft:conditional" => FloatProvider::Conditional(Box::new((
                self.cond(field(o, "condition")?)?,
                self.float_provider(field(o, "on_true")?)?,
                match o.get("on_false") {
                    Some(f) => self.float_provider(f)?,
                    None => FloatProvider::Const(0.0),
                },
            ))),
            "minecraft:number_dispatcher" => {
                let cases = list(field(o, "cases")?)?
                    .iter()
                    .map(|c| {
                        let c = object(c)?;
                        Ok((
                            self.cond(field(c, "condition")?)?,
                            self.float_provider(field(c, "value")?)?,
                        ))
                    })
                    .collect::<Res<Box<[_]>>>()?;
                let default = match o.get("default") {
                    Some(d) => self.float_provider(d)?,
                    None => FloatProvider::Const(0.0),
                };
                FloatProvider::Dispatcher(Box::new((cases, default)))
            }
            "minecraft:weighted_list" => {
                let (entries, total) =
                    weighted(field(o, "distribution")?, |v| self.float_provider(v))?;
                FloatProvider::Weighted(entries, total)
            }
            "minecraft:enchantment_level" => FloatProvider::EnchantmentLevel(Box::new(
                crate::enchant::LevelBased::parse(field(o, "amount")?)
                    .ok_or_else(|| format!("invalid level based value {}", o["amount"]))?,
            )),
            "minecraft:environment_attribute" => {
                let attribute = string(field(o, "attribute")?)?;
                FloatProvider::Environment(
                    crate::environment::float_attribute(attribute)
                        .ok_or_else(|| format!("{attribute} cannot be converted to a float"))?,
                )
            }
            other => return Err(format!("unsupported float provider {other}")),
        })
    }

    /// `IntRangePredicate.CODEC`: a provider (one value) or `{min, max}` of providers.
    pub(super) fn int_range(&mut self, v: &Value) -> Res<IntRange> {
        match v.as_object() {
            Some(o) if !o.contains_key("type") => Ok(IntRange::Line(
                o.get("min").map(|m| self.int_provider(m)).transpose()?,
                o.get("max").map(|m| self.int_provider(m)).transpose()?,
            )),
            _ => Ok(IntRange::Point(self.int_provider(v)?)),
        }
    }

    /// `FloatRangePredicate.CODEC`.
    pub(super) fn float_range(&mut self, v: &Value) -> Res<FloatRange> {
        match v.as_object() {
            Some(o) if !o.contains_key("type") => Ok(FloatRange::Line(
                o.get("min").map(|m| self.float_provider(m)).transpose()?,
                o.get("max").map(|m| self.float_provider(m)).transpose()?,
            )),
            _ => Ok(FloatRange::Point(self.float_provider(v)?)),
        }
    }
}

/// `minecraft:copy_custom_data` of [`Parser::func_typed`].
fn copy_custom_data_kind(o: &Map<String, Value>) -> Res<FuncKind> {
    let source = match field(o, "source")? {
        Value::String(name) => nbt_context(name)?,
        other => {
            let s = object(other)?;
            match type_of(s)?.as_str() {
                "minecraft:context" => nbt_context(string(field(s, "target")?)?)?,
                "minecraft:storage" => {
                    NbtSource::Storage(qualify(string(field(s, "source")?)?).into())
                }
                other => return Err(format!("unknown nbt provider {other}")),
            }
        }
    };
    let path = |v: &Value| -> Res<hybrid_command::nbt_path::NbtPath> {
        let text = string(v)?;
        let mut reader = hybrid_command::reader::StringReader::new(text);
        hybrid_command::nbt_path::parse(
            &mut reader,
            &hybrid_command::limits::Limits::default(),
        )
        .map_err(|e| format!("invalid path {text}: {e:?}"))
    };
    let ops = list(field(o, "ops")?)?
        .iter()
        .map(|op| {
            let op = object(op)?;
            Ok(CopyOp {
                source: path(field(op, "source")?)?,
                target: path(field(op, "target")?)?,
                op: match string(field(op, "op")?)? {
                    "replace" => NbtMerge::Replace,
                    "append" => NbtMerge::Append,
                    "merge" => NbtMerge::Merge,
                    other => return Err(format!("unknown merge strategy {other}")),
                },
            })
        })
        .collect::<Res<Box<[_]>>>()?;
    Ok(FuncKind::CopyCustomData { source, ops })
}

/// `minecraft:exploration_map` of [`Parser::func_typed`].
fn exploration_map_kind(o: &Map<String, Value>) -> Res<FuncKind> {
    // `RegistryCodecs.holderSet(STRUCTURE)`, required: an id, a `#tag` or a list.
    let one = |s: &str| qualify_entry(s).into_owned();
    let destination: Vec<String> = match o.get("destination") {
        Some(Value::String(s)) => vec![one(s)],
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(one).collect(),
        _ => return Err("exploration_map without destination".into()),
    };
    let decoration = o.get("decoration").and_then(Value::as_str).map_or_else(
        || "minecraft:mansion".to_owned(),
        |s| qualify(s).into_owned(),
    );
    let zoom = o
        .get("zoom")
        .and_then(Value::as_i64)
        .and_then(|z| i8::try_from(z).ok())
        .unwrap_or(2);
    let search_radius = o
        .get("search_radius")
        .and_then(Value::as_i64)
        .and_then(|r| i32::try_from(r).ok())
        .unwrap_or(50);
    let skip_existing_chunks = o
        .get("skip_existing_chunks")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    Ok(FuncKind::ExplorationMap(Box::new(ExplorationMap {
        destination,
        decoration,
        zoom,
        search_radius,
        skip_existing_chunks,
    })))
}

/// A list value.
fn list(v: &Value) -> Res<&Vec<Value>> {
    v.as_array()
        .ok_or_else(|| format!("expected a list, got {v}"))
}

/// The persistent form of the stack's component `id` (its own or its item's).
pub(super) fn component_nbt(stack: &ItemStack, id: u16) -> Option<hybrid_nbt::Tag> {
    hybrid_item::item_nbt::effective_component(stack, id)
        .and_then(|w| hybrid_item::item_nbt::component_to_nbt(id, &w))
}

/// Sets the component `id` from its persistent form; a value its codec rejects is dropped.
pub(super) fn set_component_nbt(stack: &mut ItemStack, id: u16, value: &hybrid_nbt::Tag) {
    match hybrid_item::item_nbt::component_from_nbt(id, value) {
        Some(wire) => stack.set_component(id, wire),
        None => log::debug!("loot: invalid value of component {id}: {value:?}"),
    }
}

/// The stacks of a container component (`ContainerComponent.itemCopies`, with the empty
/// slots of a container); `None` without the component.
pub fn container_contents(stack: &ItemStack, component: u16) -> Option<Vec<ItemStack>> {
    if component == ids::BUNDLE_CONTENTS {
        return hybrid_item::bundle::items(stack);
    }
    if component == ids::CHARGED_PROJECTILES {
        hybrid_item::item_nbt::effective_component(stack, component)?;
        return Some(hybrid_item::components::charged(stack));
    }
    let hybrid_nbt::Tag::List(slots) = component_nbt(stack, component)? else {
        return Some(Vec::new());
    };
    let mut items = Vec::new();
    for slot in &slots.0 {
        let Some(c) = slot.as_compound() else {
            continue;
        };
        let (Some(i), Some(item)) = (
            c.get("slot")
                .and_then(hybrid_nbt::Tag::as_i64)
                .and_then(|i| usize::try_from(i).ok())
                .filter(|&i| i < 256),
            c.get("item").and_then(hybrid_nbt::Tag::as_compound),
        ) else {
            continue;
        };
        if items.len() <= i {
            items.resize(i + 1, ItemStack::EMPTY);
        }
        if let Some(s) = items.get_mut(i) {
            *s = hybrid_item::item_nbt::stack_from_nbt(item);
        }
    }
    Some(items)
}

/// `ContainerComponentManipulator.setContents`: `copyWithContents` of the component.
pub fn set_container_contents(stack: &mut ItemStack, component: u16, contents: Vec<ItemStack>) {
    if component == ids::BUNDLE_CONTENTS {
        // `BundleContents.Mutable.tryInsert` of each stack.
        let mut bundle = hybrid_item::bundle::Contents::empty();
        for mut s in contents {
            bundle.try_insert(&mut s);
        }
        bundle.store(stack);
        return;
    }
    if component == ids::CHARGED_PROJECTILES {
        let loaded: Vec<ItemStack> = contents.into_iter().filter(|s| !s.is_empty()).collect();
        hybrid_item::components::set_charged(stack, &loaded);
        return;
    }
    // `ItemContainerContents.fromItems`: the first 256 slots.
    let slots: Vec<hybrid_nbt::Tag> = contents
        .iter()
        .take(256)
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, s)| {
            hybrid_nbt::Tag::Compound(
                hybrid_nbt::Compound::new()
                    .with("slot", i32::try_from(i).unwrap_or(0))
                    .with("item", hybrid_item::item_nbt::stack_to_nbt(s)),
            )
        })
        .collect();
    set_component_nbt(
        stack,
        component,
        &hybrid_nbt::Tag::List(hybrid_nbt::List(slots)),
    );
}

/// The `source` of `copy_components` (`tool` allowed) and `copy_name`.
fn copy_source(name: &str, tool: bool) -> Res<CopySource> {
    match name {
        "block_entity" => Ok(CopySource::BlockEntity),
        "tool" if tool => Ok(CopySource::Tool),
        other => entity_target(other).map(CopySource::Entity),
    }
}

/// `ContextNbtProvider`'s target: a context entity or `block_entity`.
fn nbt_context(name: &str) -> Res<NbtSource> {
    match name {
        "block_entity" => Ok(NbtSource::BlockEntity),
        other => entity_target(other).map(NbtSource::Entity),
    }
}

/// Whether a block predicate tests the block entity (`willMatchBlockEntity`).
pub(super) fn block_entity_parts(o: &Map<String, Value>) -> bool {
    o.contains_key("nbt")
        || ["components", "predicates"].iter().any(|k| {
            o.get(*k)
                .and_then(Value::as_object)
                .is_some_and(|m| !m.is_empty())
        })
}

/// All component types in registry order.
pub(super) fn all_component_types() -> impl Iterator<Item = u16> {
    0..u16::try_from(hybrid_data::registry::DATA_COMPONENT_TYPE.len()).unwrap_or(u16::MAX)
}

/// `LootContext.EntityTarget` by name.
fn entity_target(name: &str) -> Res<EntityTarget> {
    Ok(match name {
        "this" => EntityTarget::This,
        "attacker" => EntityTarget::Attacker,
        "direct_attacker" => EntityTarget::DirectAttacker,
        "attacking_player" => EntityTarget::AttackingPlayer,
        "target_entity" => EntityTarget::TargetEntity,
        "interacting_entity" => EntityTarget::InteractingEntity,
        other => return Err(format!("unknown entity target {other}")),
    })
}

/// `ContainerComponentManipulators.CODEC`: `container`, `bundle_contents` or
/// `charged_projectiles`.
pub fn container_component(v: &Value) -> Res<u16> {
    match qualify(string(v)?).as_ref() {
        "minecraft:container" => Ok(ids::CONTAINER),
        "minecraft:bundle_contents" => Ok(ids::BUNDLE_CONTENTS),
        "minecraft:charged_projectiles" => Ok(ids::CHARGED_PROJECTILES),
        _ => Err("No items in component".into()),
    }
}

/// A JSON list as tags.
fn nbt_list(v: &Value) -> Res<Box<[hybrid_nbt::Tag]>> {
    Ok(list(v)?
        .iter()
        .map(hybrid_item::item_nbt::json_to_nbt)
        .collect())
}

/// [`FuncKind::Edit`] of the component `name` with its default value (`ItemStack.update`'s
/// fallback when neither the stack nor its item has the component).
fn component_edit(name: &str, edit: ComponentEdit) -> Res<FuncKind> {
    use hybrid_nbt::{Compound, List, Tag};
    let component = hybrid_protocol::components_nbt::type_by_name(name)
        .ok_or_else(|| format!("unknown component {name}"))?;
    let default = match name {
        // `WrittenBookContent.EMPTY`.
        "minecraft:written_book_content" => Tag::Compound(
            Compound::new()
                .with("title", Compound::new().with("raw", ""))
                .with("author", "")
                .with("generation", Tag::Int(0))
                .with("pages", Tag::List(List(Vec::new())))
                .with("resolved", Tag::Byte(1)),
        ),
        // `SetFireworksFunction.DEFAULT_VALUE`.
        "minecraft:fireworks" => Tag::Compound(
            Compound::new()
                .with("flight_duration", Tag::Byte(0))
                .with("explosions", Tag::List(List(Vec::new()))),
        ),
        // `SetFireworkExplosionFunction.DEFAULT_VALUE`.
        "minecraft:firework_explosion" => Tag::Compound(
            Compound::new()
                .with("shape", "small_ball")
                .with("colors", Tag::IntArray(Vec::new()))
                .with("fade_colors", Tag::IntArray(Vec::new()))
                .with("has_trail", Tag::Byte(0))
                .with("has_twinkle", Tag::Byte(0)),
        ),
        "minecraft:banner_patterns" => Tag::List(List(Vec::new())),
        _ => Tag::Compound(Compound::new()),
    };
    Ok(FuncKind::Edit {
        component,
        default: Box::new(default),
        edit: Box::new(edit),
    })
}

/// Vanilla's full `ItemPredicate` of `v`, if it parses and the server evaluates all of it.
pub(super) fn full_item_predicate(
    v: &Value,
) -> Option<Box<crate::advancements::predicate::ItemPredicate>> {
    crate::advancements::predicate::ItemPredicate::parse(v)
        .ok()
        .filter(crate::advancements::predicate::ItemPredicate::is_supported)
        .map(Box::new)
}

/// `ScoreboardNameProviders.CODEC`: an entity target name, `{type: fixed, name}` or
/// `{type: context, target}`.
fn score_target(v: &Value) -> Res<ScoreTarget> {
    let target = |name: &str| -> Res<ScoreTarget> {
        Ok(ScoreTarget::Entity(match name {
            "this" => EntityTarget::This,
            "attacker" => EntityTarget::Attacker,
            "direct_attacker" => EntityTarget::DirectAttacker,
            "attacking_player" => EntityTarget::AttackingPlayer,
            "target_entity" => EntityTarget::TargetEntity,
            "interacting_entity" => EntityTarget::InteractingEntity,
            other => return Err(format!("unknown entity target {other}")),
        }))
    };
    if let Value::String(name) = v {
        return target(name);
    }
    let o = object(v)?;
    match type_of(o)?.as_str() {
        "minecraft:fixed" => Ok(ScoreTarget::Fixed(string(field(o, "name")?)?.into())),
        "minecraft:context" => target(string(field(o, "target")?)?),
        other => Err(format!("unknown score provider {other}")),
    }
}

/// `StoredNumberAccess.MAP_CODEC`: `storage` and `path`.
fn stored_number(o: &Map<String, Value>) -> Res<StoredNumber> {
    let storage = qualify(string(field(o, "storage")?)?);
    let text = string(field(o, "path")?)?;
    let mut reader = hybrid_command::reader::StringReader::new(text);
    let path = hybrid_command::nbt_path::parse(
        &mut reader,
        &hybrid_command::limits::Limits::default(),
    )
    .map_err(|e| format!("invalid path {text}: {e:?}"))?;
    Ok(StoredNumber {
        storage: storage.into(),
        path,
    })
}

/// `WeightedList.codec`: `[{data, weight}]` (at least one entry, weights not negative), with
/// the total weight.
fn weighted<T>(v: &Value, mut parse: impl FnMut(&Value) -> Res<T>) -> Res<WeightedEntries<T>> {
    let mut total: i32 = 0;
    let entries = list(v)?
        .iter()
        .map(|e| {
            let e = object(e)?;
            let weight = int(field(e, "weight")?)?;
            if weight < 0 {
                return Err(format!("negative weight {weight}"));
            }
            total = total.checked_add(weight).ok_or("the weights overflow")?;
            Ok((parse(field(e, "data")?)?, weight))
        })
        .collect::<Res<Box<[_]>>>()?;
    if entries.is_empty() {
        return Err("the distribution is empty".to_owned());
    }
    Ok((entries, total))
}

/// The types of `minecraft:data_component_predicate_type` (component predicates with fields;
/// other component type names are `AnyValue` checks).
pub(super) const COMPONENT_PREDICATE_TYPES: [&str; 15] = [
    "minecraft:damage",
    "minecraft:enchantments",
    "minecraft:stored_enchantments",
    "minecraft:potion_contents",
    "minecraft:custom_data",
    "minecraft:container",
    "minecraft:bundle_contents",
    "minecraft:firework_explosion",
    "minecraft:fireworks",
    "minecraft:writable_book_content",
    "minecraft:written_book_content",
    "minecraft:attribute_modifiers",
    "minecraft:trim",
    "minecraft:jukebox_playable",
    "minecraft:villager/variant",
];

/// A holder set (`RegistryCodecs.holderSet`): `"id"`, `"#tag"` or a list of ids, qualified.
pub(super) fn holder_entries(v: &Value) -> Res<Box<[Box<str>]>> {
    if let Some(HolderSetRef::Tag(tag)) = v.as_str().map(HolderSetRef::parse) {
        return Ok(Box::new([format!("#{tag}").into()]));
    }
    compact_list(v)
        .into_iter()
        .map(|e| string(e).map(|s| qualify(s).into()))
        .collect()
}

/// The values of `block`'s property `name`, in Vanilla's order.
pub fn property_values(block: BlockId, name: &str) -> Option<&'static [&'static str]> {
    block
        .info()
        .properties
        .iter()
        .filter_map(|&p| PROPERTIES.get(usize::from(p)))
        .find(|p| p.name == name)
        .map(|p| p.values)
}

/// A property value as the property compares it: integers numerically, booleans false < true,
/// enums by declaration order. `None` if `value` is not a value of the property.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PropertyKey {
    Int(i64),
    Bool(bool),
    Index(usize),
}

pub fn property_key(values: &[&str], value: &str) -> Option<PropertyKey> {
    if (value == "true" || value == "false") && values.contains(&value) {
        return Some(PropertyKey::Bool(value == "true"));
    }
    if let Ok(n) = value.parse::<i64>()
        && values.iter().any(|v| v.parse::<i64>() == Ok(n))
    {
        return Some(PropertyKey::Int(n));
    }
    values
        .iter()
        .position(|v| *v == value)
        .map(PropertyKey::Index)
}

// ---------------------------------------------------------------------------------------------
// Evaluation.
