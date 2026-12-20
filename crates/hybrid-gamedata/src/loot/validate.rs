//! Context validation of loot tables, predicates, item modifiers and number providers
//! (`Validatable.validate` with a `ValidationContext`): commands check what they run against
//! the context they provide (`ValidationWrapper.validateAndGet`) and fail with
//! `argument.resource.validation_failed` when a part needs a parameter the context lacks.
//!
//! Conditions never fail: one that needs a missing parameter is constant `false`
//! (`LootItemCondition.ContextUser.constantValue`), and what it guards is not validated
//! (`Validatable.validateIfConditionCanPass`).

use super::{
    Cond, CopySource, EntityTarget, Entry, EntryKind, FloatProvider, FloatRange, Func, FuncKind,
    IntProvider, IntRange, LootTables, NbtSource, Pool, ScoreTarget, Table, TableRef,
};
use hybrid_data::names;
use serde_json::Value;

/// A `ContextKeySet`'s allowed parameters (required and optional), as bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParamSet(u32);

const THIS: u32 = 1;
const LAST_DAMAGE_PLAYER: u32 = 1 << 1;
const DAMAGE_SOURCE: u32 = 1 << 2;
const ATTACKING: u32 = 1 << 3;
const DIRECT_ATTACKING: u32 = 1 << 4;
const ORIGIN: u32 = 1 << 5;
const BLOCK_STATE: u32 = 1 << 6;
const BLOCK_ENTITY: u32 = 1 << 7;
const TOOL: u32 = 1 << 8;
const EXPLOSION_RADIUS: u32 = 1 << 9;
const ADDITIONAL_COST: u32 = 1 << 10;
const TARGET: u32 = 1 << 12;
const INTERACTING: u32 = 1 << 13;
const ENCHANTMENT_LEVEL: u32 = 1 << 15;

impl ParamSet {
    /// `chest` (`/loot … loot`).
    pub const CHEST: ParamSet = ParamSet(ORIGIN | THIS);
    /// `fishing` (`/loot … fish`).
    pub const FISHING: ParamSet = ParamSet(ORIGIN | TOOL | THIS);
    /// `command_predicate` (`execute if predicate`).
    pub const COMMAND_PREDICATE: ParamSet = ParamSet(ORIGIN | THIS);
    /// `command_modifier` (`item modify`).
    pub const COMMAND_MODIFIER: ParamSet = ParamSet(ORIGIN | THIS);
    /// `command_compute_default` (`compute default`, `data modify … compute default`).
    pub const COMPUTE_DEFAULT: ParamSet = ParamSet(ORIGIN | THIS);
    /// `command_compute_position` (`compute block`).
    pub const COMPUTE_POSITION: ParamSet = ParamSet(ORIGIN | THIS | BLOCK_STATE | BLOCK_ENTITY);
    /// `command_compute_entity` (`compute entity`).
    pub const COMPUTE_ENTITY: ParamSet = ParamSet(ORIGIN | THIS | TARGET);

    /// The command key sets by registry name (`minecraft:chest`, …).
    pub fn by_name(name: &str) -> Option<ParamSet> {
        Some(match name {
            names::context_key_set::CHEST => Self::CHEST,
            names::context_key_set::FISHING => Self::FISHING,
            names::context_key_set::COMMAND_PREDICATE => Self::COMMAND_PREDICATE,
            names::context_key_set::COMMAND_MODIFIER => Self::COMMAND_MODIFIER,
            names::context_key_set::COMMAND_COMPUTE_DEFAULT => Self::COMPUTE_DEFAULT,
            names::context_key_set::COMMAND_COMPUTE_POSITION => Self::COMPUTE_POSITION,
            names::context_key_set::COMMAND_COMPUTE_ENTITY => Self::COMPUTE_ENTITY,
            _ => return None,
        })
    }

    fn has(self, params: u32) -> bool {
        self.0 & params == params
    }
}

/// What a command validates: a named element (`id`) or an inline one (`inline`).
#[derive(Clone, Copy, Debug)]
pub enum Validated<'a> {
    Table(Option<&'a str>, Option<&'a Value>),
    Predicate(Option<&'a str>, Option<&'a Value>),
    Modifier(Option<&'a str>, Option<&'a Value>),
    Int(Option<&'a str>, Option<&'a Value>),
    Float(Option<&'a str>, Option<&'a Value>),
}

impl LootTables {
    /// `ValidationWrapper.validateAndGet(set)`: whether `what` validates without errors in
    /// the context `set`. Unknown ids and inline values that do not parse pass (they fail
    /// where they are used).
    pub fn validates(&self, what: Validated<'_>, set: ParamSet) -> bool {
        let mut v = Validator {
            tables: self,
            set,
            stack: Vec::new(),
            ok: true,
        };
        let mut parser = self.parser();
        match what {
            Validated::Table(Some(id), _) => {
                if let Some(&i) = self.by_name.get(id) {
                    v.named(Named::Table(i));
                }
            }
            Validated::Table(None, Some(json)) => {
                if let Ok(t) = parser.table(json) {
                    v.table(&t);
                }
            }
            Validated::Predicate(Some(id), _) => {
                if let Some(&i) = self.predicate_ids.get(id) {
                    v.named(Named::Predicate(i));
                }
            }
            Validated::Predicate(None, Some(Value::Array(list))) => {
                for c in list {
                    if let Ok(c) = parser.cond(c) {
                        v.cond(&c);
                    }
                }
            }
            Validated::Predicate(None, Some(json)) => {
                if let Ok(c) = parser.cond(json) {
                    v.cond(&c);
                }
            }
            Validated::Modifier(Some(id), _) => {
                if let Some(&i) = self.modifier_ids.get(id) {
                    v.named(Named::Modifier(i));
                }
            }
            Validated::Modifier(None, Some(Value::Array(list))) => {
                for f in list {
                    if let Ok(f) = parser.func(f) {
                        v.func(&f);
                    }
                }
            }
            Validated::Modifier(None, Some(json)) => {
                if let Ok(f) = parser.func(json) {
                    v.func(&f);
                }
            }
            Validated::Int(Some(id), _) => {
                if let Some(&i) = self.int_ids.get(id) {
                    v.named(Named::Int(i));
                }
            }
            Validated::Int(None, Some(json)) => {
                if let Ok(p) = parser.int_provider(json) {
                    v.int(&p);
                }
            }
            Validated::Float(Some(id), _) => {
                if let Some(&i) = self.float_ids.get(id) {
                    v.named(Named::Float(i));
                }
            }
            Validated::Float(None, Some(json)) => {
                if let Ok(p) = parser.float_provider(json) {
                    v.float(&p);
                }
            }
            _ => {}
        }
        v.ok
    }
}

/// A named element, for the recursion check (`RecursiveElementReferenceProblem`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Named {
    Table(u32),
    Predicate(u32),
    Modifier(u32),
    Int(u32),
    Float(u32),
}

struct Validator<'t> {
    tables: &'t LootTables,
    set: ParamSet,
    /// The named elements being validated (`ValidationContext.visitedObjects`).
    stack: Vec<Named>,
    ok: bool,
}

fn target_param(t: EntityTarget) -> u32 {
    match t {
        EntityTarget::This => THIS,
        EntityTarget::Attacker => ATTACKING,
        EntityTarget::DirectAttacker => DIRECT_ATTACKING,
        EntityTarget::AttackingPlayer => LAST_DAMAGE_PLAYER,
        EntityTarget::TargetEntity => TARGET,
        EntityTarget::InteractingEntity => INTERACTING,
    }
}

fn at<T>(list: &[T], i: u32) -> Option<&T> {
    list.get(usize::try_from(i).ok()?)
}

/// `TriBool.and`.
fn and(a: Option<bool>, b: Option<bool>) -> Option<bool> {
    match (a, b) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    }
}

/// `TriBool.or`.
fn or(a: Option<bool>, b: Option<bool>) -> Option<bool> {
    match (a, b) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    }
}

impl Validator<'_> {
    /// `LootContextUser.validateContextUsage`.
    fn needs(&mut self, params: u32) {
        if !self.set.has(params) {
            self.ok = false;
        }
    }

    /// `Validatable.validateHolder` of a named element.
    fn named(&mut self, n: Named) {
        if self.stack.contains(&n) {
            self.ok = false;
            return;
        }
        self.stack.push(n);
        let t = self.tables;
        match n {
            Named::Table(i) => {
                if let Some(table) = at(&t.tables, i) {
                    self.table(table);
                }
            }
            Named::Predicate(i) => {
                if let Some(c) = at(&t.predicates, i) {
                    self.cond(c);
                }
            }
            Named::Modifier(i) => {
                if let Some(f) = at(&t.modifiers, i) {
                    self.func(f);
                }
            }
            Named::Int(i) => {
                if let Some(p) = at(&t.int_providers, i) {
                    self.int(p);
                }
            }
            Named::Float(i) => {
                if let Some(p) = at(&t.float_providers, i) {
                    self.float(p);
                }
            }
        }
        self.stack.pop();
    }

    fn table(&mut self, t: &Table) {
        for pool in &t.pools {
            self.pool(pool);
        }
        if let Some(m) = &t.modifier {
            self.func(m);
        }
    }

    fn pool(&mut self, p: &Pool) {
        if !self.can_pass(p.condition.as_deref()) {
            return;
        }
        if let Some(m) = &p.modifier {
            self.func(m);
        }
        for e in &p.entries {
            self.entry(e);
        }
        self.int(&p.rolls);
        self.float(&p.bonus_rolls);
    }

    fn entry(&mut self, e: &Entry) {
        let can_pass = self.can_pass(e.condition.as_deref());
        if let Some(m) = &e.modifier {
            // `UniformContainerBase.validate` (every entry but the composites) validates its
            // modifier again after the conditional `LootPoolEntryContainer` part, so a leaf
            // entry's modifier counts even behind a condition that can never pass.
            let composite = matches!(
                e.kind,
                EntryKind::Alternatives(_) | EntryKind::Sequence(_) | EntryKind::Group(_)
            );
            if can_pass || !composite {
                self.func(m);
            }
        }
        match &e.kind {
            EntryKind::Tables { tables, .. } => {
                for t in tables {
                    match t {
                        TableRef::Named(id) => {
                            if let Some(&i) = self.tables.by_name.get(id) {
                                self.named(Named::Table(i));
                            }
                        }
                        TableRef::Inline(t) => self.table(t),
                    }
                }
            }
            EntryKind::Alternatives(children)
            | EntryKind::Sequence(children)
            | EntryKind::Group(children) => {
                for c in children {
                    self.entry(c);
                }
            }
            EntryKind::Item(_)
            | EntryKind::Items { .. }
            | EntryKind::Empty
            | EntryKind::Dynamic(_) => {}
        }
    }

    /// `Validatable.validateIfConditionCanPass`.
    fn can_pass(&mut self, c: Option<&Cond>) -> bool {
        let Some(c) = c else {
            return true;
        };
        self.cond(c);
        let mut seen = Vec::new();
        self.constant(c, &mut seen) != Some(false)
    }

    /// `LootItemCondition.validate`: only composites and value checks validate anything.
    fn cond(&mut self, c: &Cond) {
        match c {
            Cond::Ref(i) => self.named(Named::Predicate(*i)),
            Cond::Inverted(c) => self.cond(c),
            Cond::AnyOf(terms) | Cond::AllOf(terms) => {
                for t in &**terms {
                    self.cond(t);
                }
            }
            Cond::IntValue(p, range) => {
                self.int(p);
                self.int_range(range);
            }
            Cond::FloatValue(p, range) => {
                self.float(p);
                self.float_range(range);
            }
            Cond::Time { value, .. } => self.int_range(value),
            Cond::Scores(_, scores) => {
                for (_, range) in &**scores {
                    self.int_range(range);
                }
            }
            _ => {}
        }
    }

    /// `LootItemCondition.constantValue`: `Some(false)` for a condition that needs a parameter
    /// the context lacks.
    fn constant(&self, c: &Cond, seen: &mut Vec<u32>) -> Option<bool> {
        let user = |params: u32| (!self.set.has(params)).then_some(false);
        match c {
            Cond::Ref(i) => {
                if seen.contains(i) {
                    return None;
                }
                seen.push(*i);
                let v = at(&self.tables.predicates, *i).and_then(|c| self.constant(c, seen));
                seen.pop();
                v
            }
            Cond::Inverted(c) => self.constant(c, seen).map(|v| !v),
            Cond::AnyOf(terms) => {
                let mut acc = Some(false);
                for t in &**terms {
                    acc = or(acc, self.constant(t, seen));
                }
                acc
            }
            Cond::AllOf(terms) => {
                let mut acc = Some(true);
                for t in &**terms {
                    acc = and(acc, self.constant(t, seen));
                }
                acc
            }
            Cond::SurvivesExplosion => (!self.set.has(EXPLOSION_RADIUS)).then_some(true),
            Cond::MatchTool(_) | Cond::ToolFull(_) => user(TOOL),
            Cond::MatchBlock(_) => user(BLOCK_STATE),
            Cond::MatchBlockFull(_) => user(BLOCK_STATE | BLOCK_ENTITY),
            Cond::Biome(..) | Cond::LocationBlock(..) | Cond::LocationFull(..) => user(ORIGIN),
            Cond::Entity(t, ..) | Cond::EntityFull(t, _) | Cond::Scores(t, _) => {
                user(target_param(*t))
            }
            Cond::ThisPresent => user(THIS),
            Cond::KilledByPlayer => user(LAST_DAMAGE_PLAYER),
            Cond::DamageSource(_) => user(ORIGIN | DAMAGE_SOURCE),
            Cond::EnvironmentFloat(i, _) => {
                let positional = crate::environment::FLOAT_ATTRIBUTES
                    .get(usize::from(*i))
                    .is_some_and(|a| a.positional);
                if positional { user(ORIGIN) } else { None }
            }
            Cond::EnvironmentDiscrete(i, _) => {
                let positional = crate::environment::DISCRETE_ATTRIBUTES
                    .get(usize::from(*i))
                    .is_some_and(|a| a.positional);
                if positional { user(ORIGIN) } else { None }
            }
            Cond::Const(_)
            | Cond::RandomChance(_)
            | Cond::TableBonus { .. }
            | Cond::Weather { .. }
            | Cond::IntValue(..)
            | Cond::FloatValue(..)
            | Cond::EnchantedChance { .. }
            | Cond::Time { .. } => None,
        }
    }

    /// `LootItemConditionalFunction.validate`: the function's own part only when its
    /// condition can pass.
    fn func(&mut self, f: &Func) {
        if !self.can_pass(f.condition.as_ref()) {
            return;
        }
        match &f.kind {
            FuncKind::Ref(i) => self.named(Named::Modifier(*i)),
            FuncKind::Sequence(fs) => {
                for f in &**fs {
                    self.func(f);
                }
            }
            FuncKind::SetCount { count, .. } => self.int(count),
            FuncKind::ApplyBonus { .. } => self.needs(TOOL),
            FuncKind::LimitCount { min, max } => {
                for p in [min, max].into_iter().flatten() {
                    self.int(p);
                }
            }
            FuncKind::CopyState { .. } => self.needs(BLOCK_STATE),
            FuncKind::EnchantedCountIncrease { .. } => self.needs(ATTACKING),
            FuncKind::CopyComponents { source, .. } | FuncKind::CopyName(source) => {
                self.needs(match source {
                    CopySource::Entity(t) => target_param(*t),
                    CopySource::BlockEntity => BLOCK_ENTITY,
                    CopySource::Tool => TOOL,
                });
            }
            FuncKind::CopyCustomData { source, .. } => match source {
                NbtSource::Entity(t) => self.needs(target_param(*t)),
                NbtSource::BlockEntity => self.needs(BLOCK_ENTITY),
                NbtSource::Storage(_) => {}
            },
            FuncKind::EnchantRandomly {
                additional_cost, ..
            } => {
                if *additional_cost {
                    self.needs(ADDITIONAL_COST);
                }
            }
            FuncKind::EnchantWithLevels {
                levels,
                additional_cost,
                ..
            } => {
                self.int(levels);
                if *additional_cost {
                    self.needs(ADDITIONAL_COST);
                }
            }
            FuncKind::SetRandomDyes(p) | FuncKind::SetOminousBottleAmplifier(p) => self.int(p),
            FuncKind::SetEnchantments { enchantments, .. } => {
                for (_, p) in &**enchantments {
                    self.int(p);
                }
            }
            FuncKind::SetDamage { damage, .. } => self.float(damage),
            FuncKind::SetName { entity, .. } | FuncKind::SetLore { entity, .. } => {
                if let Some(t) = entity {
                    self.needs(target_param(*t));
                }
            }
            FuncKind::SetStewEffect(effects) => {
                for (_, p, _) in &**effects {
                    self.int(p);
                }
            }
            FuncKind::ExplorationMap(_) => self.needs(ORIGIN),
            FuncKind::SetAttributes { modifiers, .. } => {
                for m in &**modifiers {
                    self.float(&m.amount);
                }
            }
            FuncKind::SetContents { entries, .. } => {
                for e in &**entries {
                    self.entry(e);
                }
            }
            FuncKind::ModifyContents { modifier, .. } => self.func(modifier),
            FuncKind::FillPlayerHead(t) => self.needs(target_param(*t)),
            FuncKind::Filtered {
                on_pass, on_fail, ..
            } => {
                for f in [on_pass, on_fail].into_iter().flatten() {
                    self.func(f);
                }
            }
            FuncKind::Edit { edit, .. } => {
                if let super::ComponentEdit::ModelData { floats, colors, .. } = edit.as_ref() {
                    if let Some((ps, _)) = floats {
                        for p in &**ps {
                            self.float(p);
                        }
                    }
                    if let Some((ps, _)) = colors {
                        for p in &**ps {
                            self.int(p);
                        }
                    }
                }
            }
            FuncKind::ExplosionDecay
            | FuncKind::Discard
            | FuncKind::FurnaceSmelt
            | FuncKind::SetRandomPotion(_)
            | FuncKind::SetPotion(_)
            | FuncKind::SetInstrument(_)
            | FuncKind::SetComponents(_)
            | FuncKind::SetCustomData(_)
            | FuncKind::SetItem(_)
            | FuncKind::SetLootTable(_)
            | FuncKind::Noop => {}
        }
    }

    fn int_range(&mut self, r: &IntRange) {
        match r {
            IntRange::Point(p) => self.int(p),
            IntRange::Line(min, max) => {
                for p in [min, max].into_iter().flatten() {
                    self.int(p);
                }
            }
        }
    }

    fn float_range(&mut self, r: &FloatRange) {
        match r {
            FloatRange::Point(p) => self.float(p),
            FloatRange::Line(min, max) => {
                for p in [min, max].into_iter().flatten() {
                    self.float(p);
                }
            }
        }
    }

    /// `ConditionalProvider.validate`: the branches the condition can take.
    fn branches(&mut self, c: &Cond) -> (bool, bool) {
        self.cond(c);
        let mut seen = Vec::new();
        let v = self.constant(c, &mut seen);
        (v != Some(false), v != Some(true))
    }

    fn int(&mut self, p: &IntProvider) {
        match p {
            IntProvider::Const(_) | IntProvider::Unsupported => {}
            IntProvider::Uniform(b) | IntProvider::Binary(_, b) => {
                self.int(&b.0);
                self.int(&b.1);
            }
            IntProvider::Binomial(b) => {
                self.int(&b.0);
                self.float(&b.1);
            }
            IntProvider::Aggregate(_, inputs) => {
                for p in &**inputs {
                    self.int(p);
                }
            }
            IntProvider::Unary(_, p) => self.int(p),
            IntProvider::FromFloat(p) => self.float(p),
            IntProvider::Score(b) => {
                if let ScoreTarget::Entity(t) = &b.0 {
                    self.needs(target_param(*t));
                }
                self.int(&b.2);
            }
            IntProvider::Storage(b) => self.int(&b.1),
            IntProvider::Conditional(b) => {
                let (t, f) = self.branches(&b.0);
                if t {
                    self.int(&b.1);
                }
                if f {
                    self.int(&b.2);
                }
            }
            IntProvider::Dispatcher(b) => {
                for (c, p) in &*b.0 {
                    if self.can_pass(Some(c)) {
                        self.int(p);
                    }
                }
                self.int(&b.1);
            }
            IntProvider::Weighted(entries, _) => {
                for (p, _) in &**entries {
                    self.int(p);
                }
            }
            IntProvider::Ref(i) => self.named(Named::Int(*i)),
        }
    }

    fn float(&mut self, p: &FloatProvider) {
        match p {
            FloatProvider::Const(_) | FloatProvider::Unsupported => {}
            FloatProvider::Uniform(b) | FloatProvider::Binary(_, b) => {
                self.float(&b.0);
                self.float(&b.1);
            }
            FloatProvider::Aggregate(_, inputs) => {
                for p in &**inputs {
                    self.float(p);
                }
            }
            FloatProvider::Unary(_, p) => self.float(p),
            FloatProvider::FromInt(p) => self.int(p),
            FloatProvider::Storage(b) => self.float(&b.1),
            FloatProvider::Conditional(b) => {
                let (t, f) = self.branches(&b.0);
                if t {
                    self.float(&b.1);
                }
                if f {
                    self.float(&b.2);
                }
            }
            FloatProvider::Dispatcher(b) => {
                for (c, p) in &*b.0 {
                    if self.can_pass(Some(c)) {
                        self.float(p);
                    }
                }
                self.float(&b.1);
            }
            FloatProvider::Weighted(entries, _) => {
                for (p, _) in &**entries {
                    self.float(p);
                }
            }
            FloatProvider::Ref(i) => self.named(Named::Float(*i)),
            FloatProvider::EnchantmentLevel(_) => self.needs(ENCHANTMENT_LEVEL),
            FloatProvider::Environment(i) => {
                if crate::environment::FLOAT_ATTRIBUTES
                    .get(usize::from(*i))
                    .is_some_and(|a| a.positional)
                {
                    self.needs(ORIGIN);
                }
            }
        }
    }
}
