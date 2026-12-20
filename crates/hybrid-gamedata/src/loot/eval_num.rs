//! Number providers, scores and ranges, with Java numeric helpers.

use super::{
    Aggregate, Arith, BY_ZERO, Binary, BlockPredicate, Bounds, Entry, Eval, FloatProvider,
    FloatRange, IntProvider, IntRange, LootTables, LootTags, MAX_STATE_STRING, OVERFLOW, Parser,
    ScoreTarget, StoredNumber, Unary, ValueMatcher, property_key, property_values,
};
use hybrid_base::hash::FxHashMap;
use hybrid_data::block::BlockState;
use hybrid_data::item::ids as items;
use hybrid_data::names;
use hybrid_protocol::codec::{Reader, write_len, write_str};
use hybrid_protocol::components::ids;
use hybrid_protocol::item::ItemStack;

impl<'t> Eval<'t, '_> {
    /// `ContextIntProvider.getInt`: 0 on an arithmetic failure.
    pub(super) fn int(&mut self, game_data: Option<&crate::GameData>, p: &'t IntProvider) -> i32 {
        self.int_unsafe(game_data, p).unwrap_or(0)
    }

    /// `ContextFloatProvider.getFloat`: 0 on an arithmetic failure or a value that is not
    /// finite.
    pub(super) fn float(
        &mut self,
        game_data: Option<&crate::GameData>,
        p: &'t FloatProvider,
    ) -> f32 {
        self.float_or_throw(game_data, p).unwrap_or(0.0)
    }

    /// `getFloatOrThrow`.
    fn float_or_throw(
        &mut self,
        game_data: Option<&crate::GameData>,
        p: &'t FloatProvider,
    ) -> Result<f32, Arith> {
        let v = self.float_unsafe(game_data, p)?;
        if v.is_finite() {
            Ok(v)
        } else {
            Err(Arith::new(format!("Invalid value: {}", java_float(v))))
        }
    }

    /// `ContextIntProvider.getIntUnsafe`.
    pub(super) fn int_unsafe(
        &mut self,
        game_data: Option<&crate::GameData>,
        p: &'t IntProvider,
    ) -> Result<i32, Arith> {
        Ok(match p {
            IntProvider::Const(v) => *v,
            IntProvider::Uniform(range) => {
                let min = self.int_unsafe(game_data, &range.0)?;
                let max = self.int_unsafe(game_data, &range.1)?;
                super::next_int_between(&mut *self.rng, min, max)
            }
            IntProvider::Binomial(np) => {
                let n = self.int_unsafe(game_data, &np.0)?;
                let p = self.float_or_throw(game_data, &np.1)?;
                let mut result = 0;
                for _ in 0..n {
                    if self.rng.next_float() < p {
                        result += 1;
                    }
                }
                result
            }
            IntProvider::Aggregate(op, inputs) => self.int_aggregate(game_data, *op, inputs)?,
            IntProvider::Unary(op, input) => {
                let v = self.int_unsafe(game_data, input)?;
                match op {
                    Unary::Abs => v.checked_abs().ok_or_else(|| {
                        Arith::new("Overflow to represent absolute value of Integer.MIN_VALUE")
                    })?,
                    _ => v.checked_neg().ok_or_else(|| Arith::new(OVERFLOW))?,
                }
            }
            IntProvider::Binary(op, operands) => {
                let left = self.int_unsafe(game_data, &operands.0)?;
                let right = self.int_unsafe(game_data, &operands.1)?;
                int_binary(*op, left, right)?
            }
            // `floatToIntSafe`: finite, then `(int)(long)value`.
            IntProvider::FromFloat(input) => {
                let v = self.float_unsafe(game_data, input)?;
                if !v.is_finite() {
                    return Err(Arith::not_int(java_float(v)));
                }
                let long = v as i64;
                i32::try_from(long).map_err(|_| Arith::not_int(java_float(v)))?
            }
            IntProvider::Score(score) => {
                let (target, objective, fallback) = &**score;
                match self.score_of(target, objective) {
                    Some(v) => v,
                    None => self.int_unsafe(game_data, fallback)?,
                }
            }
            IntProvider::Storage(storage) => match self.stored(&storage.0) {
                // `Number.intValue()`.
                Some(tag) => match tag {
                    hybrid_nbt::Tag::Byte(v) => i32::from(v),
                    hybrid_nbt::Tag::Short(v) => i32::from(v),
                    hybrid_nbt::Tag::Int(v) => v,
                    hybrid_nbt::Tag::Long(v) => v as i32,
                    hybrid_nbt::Tag::Float(v) => v as i32,
                    hybrid_nbt::Tag::Double(v) => v as i32,
                    _ => self.int_unsafe(game_data, &storage.1)?,
                },
                None => self.int_unsafe(game_data, &storage.1)?,
            },
            IntProvider::Conditional(c) => {
                let (cond, on_true, on_false) = &**c;
                if self.test(game_data, cond) {
                    self.int_unsafe(game_data, on_true)?
                } else {
                    self.int_unsafe(game_data, on_false)?
                }
            }
            IntProvider::Dispatcher(d) => {
                let (cases, default) = &**d;
                for (cond, value) in cases {
                    if self.test(game_data, cond) {
                        return self.int_unsafe(game_data, value);
                    }
                }
                self.int_unsafe(game_data, default)?
            }
            IntProvider::Weighted(entries, total) => match self.pick_weighted(entries, *total) {
                Some(value) => self.int_unsafe(game_data, value)?,
                None => return Err(Arith::new("No values in distribution")),
            },
            IntProvider::Ref(i) => {
                let tables = self.tables;
                let Some(p) = usize::try_from(*i)
                    .ok()
                    .and_then(|i| tables.int_providers.get(i))
                else {
                    return Err(Arith::new("unknown provider"));
                };
                if !self.enter() {
                    return Err(Arith::new("providers nested too deep"));
                }
                let v = self.int_unsafe(game_data, p);
                self.depth -= 1;
                v?
            }
            IntProvider::Unsupported => return Err(Arith::new("unsupported provider")),
        })
    }

    /// An aggregate int provider ([`IntProvider::Aggregate`]).
    fn int_aggregate(
        &mut self,
        game_data: Option<&crate::GameData>,
        op: Aggregate,
        inputs: &'t [IntProvider],
    ) -> Result<i32, Arith> {
        let long_to_int = |v: i64| i32::try_from(v).map_err(|_| Arith::not_int(v));
        Ok(match op {
            Aggregate::Sum | Aggregate::Product | Aggregate::Average => {
                let mut value: i64 = i64::from(op == Aggregate::Product);
                let mut count: i64 = 0;
                for input in inputs {
                    let v = i64::from(self.int_unsafe(game_data, input)?);
                    value = if op == Aggregate::Product {
                        value.wrapping_mul(v)
                    } else {
                        value.wrapping_add(v)
                    };
                    count += 1;
                }
                if op == Aggregate::Average {
                    value /= count.max(1);
                }
                long_to_int(value)?
            }
            Aggregate::Max => {
                let mut value = i32::MIN;
                for input in inputs {
                    value = value.max(self.int_unsafe(game_data, input)?);
                }
                value
            }
            Aggregate::Min | Aggregate::Length => {
                let mut value = i32::MAX;
                for input in inputs {
                    value = value.min(self.int_unsafe(game_data, input)?);
                }
                value
            }
        })
    }

    /// `ContextFloatProvider.getFloatUnsafe`.
    pub(super) fn float_unsafe(
        &mut self,
        data: Option<&crate::GameData>,
        p: &'t FloatProvider,
    ) -> Result<f32, Arith> {
        Ok(match p {
            FloatProvider::Const(v) => *v,
            FloatProvider::Uniform(range) => {
                let min = self.float_unsafe(data, &range.0)?;
                let max = self.float_unsafe(data, &range.1)?;
                // `Mth.nextFloat`.
                if min >= max {
                    min
                } else {
                    self.rng.next_float() * (max - min) + min
                }
            }
            FloatProvider::Aggregate(op, inputs) => {
                let mut value = match op {
                    Aggregate::Product => 1.0f32,
                    Aggregate::Max => -f32::MAX,
                    Aggregate::Min => f32::MAX,
                    _ => 0.0,
                };
                let mut count = 0i32;
                for input in inputs {
                    let v = self.float_unsafe(data, input)?;
                    value = match op {
                        Aggregate::Sum | Aggregate::Average => value + v,
                        Aggregate::Product => value * v,
                        // `Math.max`/`Math.min` of floats: NaN wins.
                        Aggregate::Max => java_max(value, v),
                        Aggregate::Min => java_min(value, v),
                        Aggregate::Length => value + v * v,
                    };
                    count += 1;
                }
                match op {
                    Aggregate::Average => value / count as f32,
                    Aggregate::Length => value.sqrt(),
                    _ => value,
                }
            }
            FloatProvider::Unary(op, input) => {
                let v = self.float_unsafe(data, input)?;
                match op {
                    Unary::Abs => v.abs(),
                    Unary::Negate => -v,
                    // `Mth.ceil`: to an int.
                    Unary::Ceil => (f64::from(v).ceil() as i32) as f32,
                    Unary::Floor => f64::from(v).floor() as f32,
                    // `Math.round(float)`: to an int, halves up.
                    Unary::Round => (f64::from(v) + 0.5).floor() as i32 as f32,
                    Unary::Truncate => {
                        if v > 0.0 {
                            f64::from(v).floor() as f32
                        } else {
                            f64::from(v).ceil() as f32
                        }
                    }
                    Unary::Sin => hybrid_base::math::sin(f64::from(v)),
                    Unary::Cos => hybrid_base::math::cos(f64::from(v)),
                    Unary::Sqrt => f64::from(v).sqrt() as f32,
                }
            }
            FloatProvider::Binary(op, operands) => {
                if op == &Binary::Mod {
                    let right = self.float_unsafe(data, &operands.1)?;
                    if right == 0.0 {
                        f32::NAN
                    } else {
                        self.float_unsafe(data, &operands.0)? % right
                    }
                } else {
                    let left = self.float_unsafe(data, &operands.0)?;
                    let right = self.float_unsafe(data, &operands.1)?;
                    match op {
                        Binary::Sub => left - right,
                        Binary::Pow => {
                            if left == 0.0 && right == 0.0 {
                                f32::NAN
                            } else {
                                hybrid_base::jmath::pow(f64::from(left), f64::from(right)) as f32
                            }
                        }
                        _ => left / right,
                    }
                }
            }
            FloatProvider::FromInt(input) => self.int_unsafe(data, input)? as f32,
            FloatProvider::Storage(storage) => match self.stored(&storage.0) {
                // `Number.floatValue()`.
                Some(tag) => match tag {
                    hybrid_nbt::Tag::Byte(v) => f32::from(v),
                    hybrid_nbt::Tag::Short(v) => f32::from(v),
                    hybrid_nbt::Tag::Int(v) => v as f32,
                    hybrid_nbt::Tag::Long(v) => v as f32,
                    hybrid_nbt::Tag::Float(v) => v,
                    hybrid_nbt::Tag::Double(v) => v as f32,
                    _ => self.float_unsafe(data, &storage.1)?,
                },
                None => self.float_unsafe(data, &storage.1)?,
            },
            FloatProvider::Conditional(c) => {
                let (cond, on_true, on_false) = &**c;
                if self.test(data, cond) {
                    self.float_unsafe(data, on_true)?
                } else {
                    self.float_unsafe(data, on_false)?
                }
            }
            FloatProvider::Dispatcher(d) => {
                let (cases, default) = &**d;
                for (cond, value) in cases {
                    if self.test(data, cond) {
                        return self.float_unsafe(data, value);
                    }
                }
                self.float_unsafe(data, default)?
            }
            FloatProvider::Weighted(entries, total) => match self.pick_weighted(entries, *total) {
                Some(value) => self.float_unsafe(data, value)?,
                None => return Err(Arith::new("No values in distribution")),
            },
            FloatProvider::Ref(i) => {
                let tables = self.tables;
                let Some(p) = usize::try_from(*i)
                    .ok()
                    .and_then(|i| tables.float_providers.get(i))
                else {
                    return Err(Arith::new("unknown provider"));
                };
                if !self.enter() {
                    return Err(Arith::new("providers nested too deep"));
                }
                let v = self.float_unsafe(data, p);
                self.depth -= 1;
                v?
            }
            FloatProvider::Unsupported => return Err(Arith::new("unsupported provider")),
            FloatProvider::EnchantmentLevel(amount) => {
                amount.calculate(self.ctx.enchantment_param.unwrap_or(0))
            }
            // `EnvironmentAttributeReader.getValue(context, attribute)`.
            FloatProvider::Environment(a) => {
                let def = &crate::environment::FLOAT_ATTRIBUTES[usize::from(*a)];
                match (def.positional, self.ctx.origin, self.ctx.environment) {
                    (true, None, _) | (_, _, None) => def.default,
                    (true, origin, Some(f)) => f(*a, origin),
                    (false, _, Some(f)) => f(*a, None),
                }
            }
        })
    }

    /// `WeightedList.getRandomOrThrow`: `nextInt(total)`, then the entry that weight falls
    /// into (`None` for a total of 0).
    fn pick_weighted<T>(&mut self, entries: &'t [(T, i32)], total: i32) -> Option<&'t T> {
        if total <= 0 {
            return None;
        }
        let mut selection = self.rng.next_int(total);
        for (value, weight) in entries {
            if selection < *weight {
                return Some(value);
            }
            selection -= weight;
        }
        None
    }

    /// The score of a `score` provider's holder, if it has one.
    fn score_of(&self, target: &ScoreTarget, objective: &str) -> Option<i32> {
        match target {
            ScoreTarget::Fixed(name) => (self.ctx.named_score?)(name, objective),
            ScoreTarget::Entity(target) => {
                self.entity_score(self.ctx.entity_of(*target)?, objective)
            }
        }
    }

    /// The score of a context entity: the context's scores, else the level's.
    pub(super) fn entity_score(
        &self,
        id: hybrid_world::entity::EntityId,
        objective: &str,
    ) -> Option<i32> {
        match self.ctx.score {
            Some(score) => score(id, objective),
            None => self.ctx.world?.score(id, objective),
        }
    }

    /// The numeric tag of a storage provider.
    fn stored(&self, at: &StoredNumber) -> Option<hybrid_nbt::Tag> {
        (self.ctx.storage?)(&at.storage, &at.path)
    }

    /// `IntRangePredicate.test(context, input)`: the input first, then `min` and `max`.
    pub(super) fn int_range_holds(
        &mut self,
        data: Option<&crate::GameData>,
        range: &'t IntRange,
        input: i32,
    ) -> bool {
        match range {
            IntRange::Point(p) => self.int(data, p) == input,
            IntRange::Line(min, max) => {
                min.as_ref().is_none_or(|m| input >= self.int(data, m))
                    && max.as_ref().is_none_or(|m| input <= self.int(data, m))
            }
        }
    }

    pub(super) fn float_range_holds(
        &mut self,
        data: Option<&crate::GameData>,
        range: &'t FloatRange,
        input: f32,
    ) -> bool {
        match range {
            FloatRange::Point(p) => self.float(data, p) == input,
            FloatRange::Line(min, max) => {
                min.as_ref().is_none_or(|m| input >= self.float(data, m))
                    && max.as_ref().is_none_or(|m| input <= self.float(data, m))
            }
        }
    }
}

/// `Float.toString` for the values arithmetic failures name.
fn java_float(v: f32) -> String {
    if v.is_nan() {
        "NaN".to_owned()
    } else if v.is_infinite() {
        if v > 0.0 { "Infinity" } else { "-Infinity" }.to_owned()
    } else {
        format!("{v:?}")
    }
}

/// `Math.max(float, float)`: NaN if either is NaN.
fn java_max(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else {
        a.max(b)
    }
}

/// `Math.min(float, float)`.
fn java_min(a: f32, b: f32) -> f32 {
    if a.is_nan() || b.is_nan() {
        f32::NAN
    } else {
        a.min(b)
    }
}

/// `UniformContainerBase.EntryBase.getWeight`.
pub(super) fn entry_weight(entry: &Entry, luck: f32) -> i32 {
    ((entry.weight as f32 + entry.quality as f32 * luck).floor() as i32).max(0)
}

/// `EnchantmentPredicate.containedIn` without `enchantments`: some enchantment of the list has
/// a level in `levels`.
pub(super) fn any_enchantment(list: &[(u32, i32)], levels: Bounds) -> bool {
    list.iter().any(|(_, level)| levels.matches(*level))
}

/// `EnchantmentHelper.getComponentType`: enchanted books store their enchantments.
pub(super) fn enchantment_component(stack: &ItemStack) -> u16 {
    if stack.item == items::ENCHANTED_BOOK.0 {
        ids::STORED_ENCHANTMENTS
    } else {
        ids::ENCHANTMENTS
    }
}

/// `ItemEnchantments.Mutable.set`: level 0 removes the enchantment.
pub(super) fn set_enchantment(list: &mut Vec<(u32, i32)>, id: u32, level: i32) {
    match list.iter().position(|(e, _)| *e == id) {
        Some(i) if level <= 0 => {
            list.remove(i);
        }
        Some(i) => {
            if let Some(entry) = list.get_mut(i) {
                entry.1 = level;
            }
        }
        None if level > 0 => list.push((id, level)),
        None => {}
    }
}

/// `ItemStack.enchant(enchantment, level)`: `ItemEnchantments.Mutable.upgrade`.
pub fn upgrade_enchantment(stack: &mut ItemStack, id: u32, level: i32) {
    let component = enchantment_component(stack);
    let mut list = crate::enchant::read(stack.component(component));
    let current = list.iter().find(|(e, _)| *e == id).map_or(0, |e| e.1);
    if level > current {
        set_enchantment(&mut list, id, level.min(255));
    }
    stack.set_component(component, crate::enchant::write(&list));
}

/// A `suspicious_stew_effects` value: `(mob effect id, duration)`.
pub(super) fn read_stew_effects(data: Option<&[u8]>) -> Vec<(u32, i32)> {
    let Some(data) = data else {
        return Vec::new();
    };
    let mut r = Reader::new(data);
    let Ok(n) = r.len_prefix("stew effects", 1024, 2) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let (Ok(effect), Ok(duration)) = (r.varint(), r.varint()) else {
            break;
        };
        if let Ok(effect) = u32::try_from(effect) {
            out.push((effect, duration));
        }
    }
    out
}

/// `BlockPredicate.matchesState`.
pub(super) fn block_matches(
    data: Option<&crate::GameData>,
    p: &BlockPredicate,
    state: BlockState,
    tags: Option<&crate::tags::TagIndex>,
) -> bool {
    let block = state.block();
    if let Some(blocks) = &p.blocks
        && !blocks.contains(data, block, tags)
    {
        return false;
    }
    p.state.iter().all(|(name, matcher)| {
        let (Some(values), Some(actual)) =
            (property_values(block, name), state.value_by_name(name))
        else {
            return false;
        };
        let Some(actual) = property_key(values, actual) else {
            return false;
        };
        match matcher {
            ValueMatcher::Exact(expected) => property_key(values, expected) == Some(actual),
            ValueMatcher::Range(min, max) => {
                let min_ok = min
                    .as_ref()
                    .is_none_or(|m| property_key(values, m).is_some_and(|m| actual >= m));
                let max_ok = max
                    .as_ref()
                    .is_none_or(|m| property_key(values, m).is_some_and(|m| actual <= m));
                min_ok && max_ok
            }
        }
    })
}

/// `CopyBlockState.run`: adds `properties` of `state` to the stack's `minecraft:block_state`.
pub(super) fn copy_state(stack: &mut ItemStack, state: BlockState, properties: &[Box<str>]) {
    let mut pairs = stack
        .component(ids::BLOCK_STATE)
        .and_then(decode_block_state)
        .unwrap_or_default();
    for name in properties {
        if let Some(value) = state.value_by_name(name) {
            match pairs.iter_mut().find(|(k, _)| k == name.as_ref()) {
                Some(pair) => value.clone_into(&mut pair.1),
                None => pairs.push((name.to_string(), value.to_owned())),
            }
        }
    }
    let mut buf = Vec::new();
    write_len(&mut buf, pairs.len());
    for (k, v) in &pairs {
        write_str(&mut buf, k);
        write_str(&mut buf, v);
    }
    stack.set_component(ids::BLOCK_STATE, buf.into_boxed_slice());
}

/// Reads a `minecraft:block_state` component value (VarInt count, then key/value strings).
fn decode_block_state(data: &[u8]) -> Option<Vec<(String, String)>> {
    let mut r = Reader::new(data);
    let count = r.len_prefix("block state properties", 1024, 2).ok()?;
    let mut pairs = Vec::with_capacity(count);
    for _ in 0..count {
        let k = r.string(MAX_STATE_STRING).ok()?;
        let v = r.string(MAX_STATE_STRING).ok()?;
        pairs.push((k.to_owned(), v.to_owned()));
    }
    Some(pairs)
}

/// `DataComponents.ADDITIONAL_TRADE_COST` (a var int) on a stack.
pub(super) fn set_additional_trade_cost(stack: &mut ItemStack, cost: i32) {
    let Some(id) = hybrid_data::registry::DATA_COMPONENT_TYPE
        .id(names::data_component_type::ADDITIONAL_TRADE_COST)
    else {
        return;
    };
    let mut out = Vec::new();
    hybrid_protocol::codec::write_varint(&mut out, cost);
    stack.set_component(id, out.into_boxed_slice());
}

// --- Standalone loot parts (villager trades and other data that embeds them) ------------------

/// A parser for loot parts outside loot tables: named predicates and item modifiers are not
/// available.
fn standalone_parser(names: &FxHashMap<String, u32>) -> Parser<'_> {
    static NO_TAGS: std::sync::OnceLock<LootTags> = std::sync::OnceLock::new();
    Parser {
        predicates: names,
        modifiers: names,
        ints: names,
        floats: names,
        tags: NO_TAGS.get_or_init(LootTags::default),
        unsupported: Vec::new(),
    }
}

/// The parser of `tables` (its named entries), or one without names.
pub(super) fn names_parser(tables: Option<&LootTables>) -> Parser<'_> {
    match tables {
        Some(t) => t.parser(),
        None => standalone_parser(no_names()),
    }
}

/// The empty name map of [`standalone_parser`].
fn no_names() -> &'static FxHashMap<String, u32> {
    static EMPTY: std::sync::OnceLock<FxHashMap<String, u32>> = std::sync::OnceLock::new();
    EMPTY.get_or_init(Default::default)
}

/// Logs the unsupported parts a standalone parse met.
pub(super) fn note_unsupported(parser: &mut Parser<'_>, what: &str) {
    for feature in parser.unsupported.drain(..) {
        log::warn!("{what}: unsupported {feature}");
    }
}

/// The operation of a binary int provider ([`IntProvider::Binary`]).
fn int_binary(op: Binary, left: i32, right: i32) -> Result<i32, Arith> {
    Ok(match op {
        Binary::Sub => left
            .checked_sub(right)
            .ok_or_else(|| Arith::new(OVERFLOW))?,
        // Java's `/` and `%`: a zero divisor throws, `MIN_VALUE / -1` wraps.
        Binary::Div => {
            if right == 0 {
                return Err(Arith::new(BY_ZERO));
            }
            left.wrapping_div(right)
        }
        Binary::Mod => {
            if right == 0 {
                return Err(Arith::new(BY_ZERO));
            }
            left.wrapping_rem(right)
        }
        // `Math.floorDivExact`, `Math.floorMod`.
        Binary::FloorDiv => {
            if right == 0 {
                return Err(Arith::new(BY_ZERO));
            }
            if left == i32::MIN && right == -1 {
                return Err(Arith::new(OVERFLOW));
            }
            left.div_euclid(right) - i32::from(right < 0 && left.rem_euclid(right) != 0)
        }
        Binary::FloorMod => {
            if right == 0 {
                return Err(Arith::new(BY_ZERO));
            }
            let m = left.wrapping_rem(right);
            if m != 0 && ((m < 0) != (right < 0)) {
                m + right
            } else {
                m
            }
        }
        // `Math.powExact`.
        Binary::Pow => {
            if left == 0 && right == 0 {
                return Err(Arith::new("Result of 0 to the power of 0 is undefined"));
            }
            let exponent = u32::try_from(right).map_err(|_| Arith::new("negative exponent"))?;
            left.checked_pow(exponent)
                .ok_or_else(|| Arith::new(OVERFLOW))?
        }
    })
}
