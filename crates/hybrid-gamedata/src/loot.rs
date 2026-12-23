//! Loot tables (Vanilla `LootTable`, 26.3 format) of block drops, entity drops and containers.
//!
//! [`LootTables::load`] parses every `data/<ns>/loot_table/{blocks,chests,archaeology,pots}/**.json`
//! of the given packs once into a compact typed tree, together with the named predicates
//! (`data/<ns>/predicate/`) and item modifiers (`data/<ns>/item_modifier/`) they may refer to.
//! [`LootTables::block_drops`] evaluates the table of a broken block state, [`LootTables::roll`]
//! any table against a [`LootContext`] and [`LootTables::fill`] fills a container like
//! `LootTable.fill`, with Vanilla's rolls and formulas:
//!
//! - pools: `condition`, `modifier`, `rolls + floor(bonus_rolls * luck)`; one roll expands the
//!   entries (composite entries `alternatives`, `sequence`, `group`), keeps those with a
//!   positive weight (`weight + quality * luck`) and picks one by weight;
//! - entries: `item`, `tag`, `empty`, `loot_table` (other loaded tables or inline ones),
//!   `dynamic` (block entity contents: none yet);
//! - conditions: `survives_explosion`, `match_tool`, `match_block`, `table_bonus`,
//!   `random_chance`, `random_chance_with_enchanted_bonus`, `inverted`, `any_of`, `all_of`,
//!   `entity_properties` and `location_check` (best effort, see below), named predicates;
//! - modifiers: `set_count`, `apply_bonus`, `explosion_decay`, `limit_count`, `copy_state`,
//!   `sequence`, `discard`, `copy_components`, `copy_name` and `copy_custom_data` (from the
//!   block entity, the tool, context entities or a storage), `enchant_randomly`,
//!   `enchant_with_levels`, `set_enchantments`, `set_damage`, `set_name`, `set_potion`,
//!   `set_stew_effect`, `set_instrument`, `set_ominous_bottle_amplifier`, `set_components`,
//!   `filtered`, `exploration_map` and the other modifiers data packs use, named item modifiers;
//! - tags of predicates, item modifiers and loot tables (`#ns:tag`) where Vanilla takes a holder
//!   set;
//! - results larger than the item's max stack size are split as `LootTable.createStackSplitter`.
//!
//! The light predicates of this module answer Vanilla's own tables from the context's closures
//! and facts. Conditions they do not cover (data packs) use Vanilla's full predicates through
//! [`LootContext::world`]; game loot gets it from the level ([`LevelLootWorld`], built only when
//! such a condition is tested). Without it:
//! - `entity_properties` on `this` with an empty predicate holds if the context has a breaker,
//!   an explosion source, a `this` entity or entity loot parameters (`this_present`);
//! - `location_check` with only `block`/`fluid` predicates holds (the world is assumed
//!   consistent, e.g. the other half of a double plant exists); `biomes` asks the context for
//!   the biome at the origin.
//!
//! Unsupported conditions evaluate to false, unsupported modifiers do nothing; each kind is
//! logged once at load.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::hash::FxHashMap;
use std::collections::HashMap;
use std::fmt;

use hybrid_base::Vec3;
use hybrid_base::random::RandomSource;
use hybrid_data::block::{BlockId, BlockState};
use hybrid_protocol::item::ItemStack;
use serde_json::Value;

mod eval;
mod eval_func;
mod eval_num;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use eval_num::*;
mod parse;
mod parse_func;
mod scores_only;
pub use scores_only::ScoreChecks;
mod tables;
mod validate;

/// The NBT path of the `copy_custom_data` function and the `storage` number provider.
pub use hybrid_command::nbt_path::NbtPath;
pub use parse::*;
pub use parse_func::*;
pub use tables::*;
pub use validate::{ParamSet, Validated};

/// Most nested tables, predicate and modifier references one evaluation follows (Vanilla
/// detects reference cycles; this bounds them).
const MAX_DEPTH: u32 = 32;
/// Longest block state property key or value read back from a `block_state` component.
const MAX_STATE_STRING: usize = 32767;

/// The random numbers loot evaluation draws (object safe; every Vanilla [`RandomSource`] is one).
pub trait LootRandom {
    /// `nextInt(bound)`; `bound` is always positive.
    fn next_int(&mut self, bound: i32) -> i32;
    /// `nextFloat()`: uniform in `[0, 1)`.
    fn next_float(&mut self) -> f32;
    /// `nextBoolean()` (the default equals it for `LegacyRandomSource`).
    fn next_boolean(&mut self) -> bool {
        self.next_int(2) == 1
    }
}

impl<R: RandomSource> LootRandom for R {
    #[inline]
    fn next_int(&mut self, bound: i32) -> i32 {
        self.next_int_bounded(bound)
    }

    #[inline]
    fn next_float(&mut self) -> f32 {
        RandomSource::next_float(self)
    }

    #[inline]
    fn next_boolean(&mut self) -> bool {
        RandomSource::next_boolean(self)
    }
}

/// `Mth.nextInt(random, min, max)`.
fn next_int_between(rng: &mut dyn LootRandom, min: i32, max: i32) -> i32 {
    if min >= max {
        return min;
    }
    match max.checked_sub(min).and_then(|d| d.checked_add(1)) {
        Some(bound) => rng.next_int(bound).wrapping_add(min),
        None => min,
    }
}

/// The parameters of a loot roll (Vanilla `LootContextParams` and the context around them);
/// every parameter is optional, as in Vanilla's parameter sets.
pub struct LootContext<'a> {
    /// `origin`.
    pub origin: Option<Vec3>,
    /// `this_entity` (the player opening a container, the brushing player, …).
    pub this_entity: Option<hybrid_world::entity::EntityId>,
    /// `block_state`.
    pub block_state: Option<BlockState>,
    /// `tool` (may be an empty stack).
    pub tool: Option<&'a ItemStack>,
    /// `explosion_radius`.
    pub explosion_radius: Option<f32>,
    /// The components of the block entity (`block_entity`, `collectComponents`), by component
    /// type id, as wire values.
    pub block_entity: Option<&'a dyn Fn(u16) -> Option<Box<[u8]>>>,
    /// `LootParams.getLuck`.
    pub luck: f32,
    /// Enchantment level on the tool by enchantment id, e.g. `"minecraft:fortune"` → 3 (0 if
    /// none).
    pub enchantment_level: &'a dyn Fn(&str) -> i32,
    /// Whether an item is in an item tag (tag id without '#').
    pub item_in_tag: &'a dyn Fn(u16, &str) -> bool,
    /// The enchantment registry (`enchant_randomly`, `enchant_with_levels`); without it these
    /// modifiers do nothing.
    pub enchanting: Option<&'a crate::enchant::Enchanting>,
    /// Resolves a holder set entry of a registry (`"ns:id"` or `"#ns:tag"`) to registry ids in
    /// Vanilla's order.
    pub holder_set: &'a dyn Fn(&str, &str) -> Vec<u32>,
    /// Whether the biome at the origin is the given biome (`"ns:id"` or `"#ns:tag"`), for
    /// `location_check`; `None` without level access (the check fails).
    pub biome: Option<&'a dyn Fn(&str) -> bool>,
    /// Whether `this_entity` is set without an entity id: the breaker or the explosion source
    /// of block loot (`Block.dropResources(..., breaker, tool)`).
    pub this_present: bool,
    /// The loaded block at an offset from the origin's block (`location_check` with a `block`
    /// predicate); `None` without level access (the check holds).
    pub neighbour: Option<&'a dyn Fn(i32, i32, i32) -> Option<BlockState>>,
    /// The entity parameters of entity loot (`LootContextParamSets.ENTITY`).
    pub entity: Option<&'a EntityLootContext<'a>>,
    /// `exploration_map` with level access: the filled map for the request at the origin, if
    /// a structure was found.
    pub exploration_map: Option<&'a ExploreFn<'a>>,
    /// The level's weather as (raining, thundering) for `weather_check`; `None` without level
    /// access (the check fails).
    pub weather: Option<(bool, bool)>,
    /// The score of an entity in an objective for `entity_scores` (`None`: no score); without
    /// it the check fails.
    pub score: Option<&'a ScoreFn<'a>>,
    /// The score of a holder name in an objective (`score` providers with a `fixed` name;
    /// `None`: no score).
    pub named_score: Option<&'a NamedScoreFn<'a>>,
    /// The tag at a path of a command storage when the path selects exactly one numeric tag
    /// (`StoredNumberAccess.getNumericTag`); without it storage providers take their fallback.
    pub storage: Option<&'a StorageFn<'a>>,
    /// `target_entity` (`compute entity`).
    pub target_entity: Option<hybrid_world::entity::EntityId>,
    /// `enchantment_level`.
    pub enchantment_param: Option<i32>,
    /// The level's value of a float environment attribute
    /// ([`crate::environment::FLOAT_ATTRIBUTES`]) at a position, or its dimension value
    /// without one; without level access attributes have their defaults.
    pub environment: Option<&'a EnvironmentFn<'a>>,
    /// The level for the conditions the light predicates here do not cover (data packs);
    /// without it those conditions fail.
    pub world: Option<&'a dyn LootWorld>,
    /// `attacking_entity`.
    pub attacker: Option<hybrid_world::entity::EntityId>,
    /// `direct_attacking_entity`.
    pub direct_attacker: Option<hybrid_world::entity::EntityId>,
    /// `last_damage_player`.
    pub attacking_player: Option<hybrid_world::entity::EntityId>,
    /// `interacting_entity`.
    pub interacting_entity: Option<hybrid_world::entity::EntityId>,
    /// The full data of the block entity (`saveWithFullMetadata`): `match_block` with `nbt`,
    /// `copy_custom_data` from `block_entity`.
    pub block_entity_nbt: Option<&'a dyn Fn() -> Option<hybrid_nbt::Compound>>,
}

/// What data pack conditions and functions read of the level beyond the closures of a
/// [`LootContext`]: Vanilla's full `EntityPredicate`, `LocationPredicate` and `ItemPredicate`
/// ([`crate::advancements::predicate`], used where the light predicates of this module do not
/// cover a condition), the world clocks and player profiles.
pub trait LootWorld {
    /// `EntityPredicate.matches(level, origin, entity)`.
    fn entity_matches(
        &self,
        entity: hybrid_world::entity::EntityId,
        predicate: &crate::advancements::predicate::EntityPredicate,
        origin: Option<Vec3>,
    ) -> bool;
    /// `LocationPredicate.matches(level, x, y, z)`.
    fn location_matches(
        &self,
        predicate: &crate::advancements::predicate::LocationPredicate,
        at: Vec3,
    ) -> bool;
    /// `ItemPredicate.test(stack)`.
    fn item_matches(
        &self,
        predicate: &crate::advancements::predicate::ItemPredicate,
        stack: &ItemStack,
    ) -> bool;
    /// `clockManager().getInstance(clock).totalTicks()`; `None` for an unknown clock.
    fn clock_ticks(&self, clock: &str) -> Option<i64>;
    /// The `minecraft:profile` component (persistent form) of a player entity
    /// (`ResolvableProfile.createResolved(getGameProfile())`); `None` for other entities.
    fn profile(&self, entity: hybrid_world::entity::EntityId) -> Option<hybrid_nbt::Tag>;
    /// `Entity.get(type)`: the wire value of a component of the entity.
    fn entity_component(
        &self,
        _entity: hybrid_world::entity::EntityId,
        _component: u16,
    ) -> Option<Box<[u8]>> {
        None
    }
    /// `NbtPredicate.getEntityTagToCompare`: the entity's data (a player's with its
    /// `SelectedItem`).
    fn entity_nbt(&self, _entity: hybrid_world::entity::EntityId) -> Option<hybrid_nbt::Compound> {
        None
    }
    /// The command storage `id`.
    fn storage(&self, _id: &str) -> Option<hybrid_nbt::Compound> {
        None
    }
    /// `NbtPath.get`: the tags `path` selects in `root` (none if it selects nothing).
    fn nbt_get(
        &self,
        _path: &hybrid_command::nbt_path::NbtPath,
        _root: &hybrid_nbt::Tag,
    ) -> Vec<hybrid_nbt::Tag> {
        Vec::new()
    }
    /// `CopyCustomDataFunction.MergeStrategy.merge` of `sources` into `target` at `path`
    /// (a failing path changes nothing).
    fn nbt_merge(
        &self,
        _path: &hybrid_command::nbt_path::NbtPath,
        _op: NbtMerge,
        _sources: &[hybrid_nbt::Tag],
        _target: &mut hybrid_nbt::Tag,
    ) {
    }
    /// The score of an entity in an objective (`entity_scores`, `score` providers).
    fn score(&self, _entity: hybrid_world::entity::EntityId, _objective: &str) -> Option<i32> {
        None
    }
    /// `BlockPredicate.matchesState` and `matchesBlockEntity` of a block state with the data
    /// and the components of its block entity (`match_block`).
    fn block_matches(
        &self,
        _predicate: &crate::advancements::predicate::BlockPredicate,
        _state: BlockState,
        _nbt: Option<&hybrid_nbt::Compound>,
        _components: Option<&ComponentList>,
    ) -> bool {
        false
    }
    /// The value of a discrete environment attribute
    /// ([`crate::environment::DISCRETE_ATTRIBUTES`]) at a position, or its dimension value.
    fn environment(
        &self,
        _attribute: u16,
        _at: Option<Vec3>,
    ) -> Option<crate::environment::Discrete> {
        None
    }
}

/// The collected components of a block entity: component type ids with their wire values.
pub type ComponentList = [(u16, Box<[u8]>)];

/// The value of a float environment attribute (see [`LootContext`]).
pub type EnvironmentFn<'a> = dyn Fn(u16, Option<Vec3>) -> f32 + 'a;

/// The score of a holder name in an objective (see [`LootContext`]).
pub type NamedScoreFn<'a> = dyn Fn(&str, &str) -> Option<i32> + 'a;

/// The numeric tag at a path of a command storage (see [`LootContext`]).
pub type StorageFn<'a> =
    dyn Fn(&str, &hybrid_command::nbt_path::NbtPath) -> Option<hybrid_nbt::Tag> + 'a;

/// The score of an entity in an objective (see [`LootContext`]).
pub type ScoreFn<'a> = dyn Fn(hybrid_world::entity::EntityId, &str) -> Option<i32> + 'a;

/// Makes the map of an `exploration_map` request at an origin (see [`LootContext`]).
pub type ExploreFn<'a> = dyn Fn(&ExplorationMap, Vec3) -> Option<ItemStack> + 'a;

/// The arguments of `exploration_map` (`ExplorationMapFunction`).
#[derive(Clone, Debug, PartialEq)]
pub struct ExplorationMap {
    /// `destination`: the structure holder set (ids and `#tag`s).
    pub destination: Vec<String>,
    /// `decoration`: a map decoration type id.
    pub decoration: String,
    /// `zoom`.
    pub zoom: i8,
    /// `search_radius`.
    pub search_radius: i32,
    /// `skip_existing_chunks`.
    pub skip_existing_chunks: bool,
}

impl fmt::Debug for LootContext<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LootContext")
            .field("origin", &self.origin)
            .field("this_entity", &self.this_entity)
            .field("block_state", &self.block_state)
            .field("tool", &self.tool)
            .field("explosion_radius", &self.explosion_radius)
            .field("luck", &self.luck)
            .finish_non_exhaustive()
    }
}

fn no_enchantment(_: &str) -> i32 {
    0
}

fn no_tag(_: u16, _: &str) -> bool {
    false
}

fn no_holders(_: &str, _: &str) -> Vec<u32> {
    Vec::new()
}

impl LootContext<'_> {
    /// A context without any parameter.
    pub fn empty() -> LootContext<'static> {
        LootContext {
            origin: None,
            this_entity: None,
            block_state: None,
            tool: None,
            explosion_radius: None,
            block_entity: None,
            luck: 0.0,
            enchantment_level: &no_enchantment,
            item_in_tag: &no_tag,
            enchanting: None,
            holder_set: &no_holders,
            biome: None,
            this_present: false,
            neighbour: None,
            entity: None,
            exploration_map: None,
            weather: None,
            score: None,
            named_score: None,
            storage: None,
            target_entity: None,
            enchantment_param: None,
            environment: None,
            world: None,
            attacker: None,
            direct_attacker: None,
            attacking_player: None,
            interacting_entity: None,
            block_entity_nbt: None,
        }
    }

    /// The entity of a target (`LootContext.getOptionalParameter(target.param())`).
    fn entity_of(&self, target: EntityTarget) -> Option<hybrid_world::entity::EntityId> {
        match target {
            EntityTarget::This => self.this_entity,
            EntityTarget::Attacker => self.attacker,
            EntityTarget::DirectAttacker => self.direct_attacker,
            EntityTarget::AttackingPlayer => self.attacking_player,
            EntityTarget::TargetEntity => self.target_entity,
            EntityTarget::InteractingEntity => self.interacting_entity,
        }
    }
}

/// What a block loot table is evaluated against.
pub struct BlockLootContext<'a> {
    pub state: BlockState,
    /// The tool (main hand stack; may be empty).
    pub tool: &'a ItemStack,
    /// Enchantment level on the tool by enchantment id, e.g. `"minecraft:fortune"` → 3 (0 if
    /// none).
    pub enchantment_level: &'a dyn Fn(&str) -> i32,
    /// Whether an item is in an item tag (tag id without '#').
    pub item_in_tag: &'a dyn Fn(u16, &str) -> bool,
    /// Explosion radius if destroyed by an explosion (None for players).
    pub explosion_radius: Option<f32>,
    /// The components of the broken block's block entity (`collectComponents`), by component
    /// type id, as wire values; `None` without a block entity.
    pub block_entity: Option<&'a dyn Fn(u16) -> Option<Box<[u8]>>>,
    /// Whether `THIS_ENTITY` is set for block loot: the breaker or the explosion source
    /// (`Block.dropResources(..., breaker, tool)`); a block destroyed by a shape update has none.
    pub this_present: bool,
    /// The entity parameters of entity loot (`LootContextParamSets.ENTITY`); `None` for
    /// block loot.
    pub entity: Option<&'a EntityLootContext<'a>>,
    /// `THIS_ENTITY`: the breaker, the explosion source or the dying entity, if known.
    pub this_entity: Option<hybrid_world::entity::EntityId>,
    /// `ORIGIN`: the block's centre or the entity's position.
    pub origin: Option<Vec3>,
    /// The full data of the block entity (see [`LootContext::block_entity_nbt`]).
    pub block_entity_nbt: Option<&'a dyn Fn() -> Option<hybrid_nbt::Compound>>,
    /// The level for data pack conditions ([`LevelLootWorld`]).
    pub world: Option<&'a dyn LootWorld>,
}

impl<'a> BlockLootContext<'a> {
    /// The general loot context with these parameters.
    pub fn as_loot(&self) -> LootContext<'a> {
        LootContext {
            block_state: Some(self.state),
            tool: Some(self.tool),
            explosion_radius: self.explosion_radius,
            block_entity: self.block_entity,
            enchantment_level: self.enchantment_level,
            item_in_tag: self.item_in_tag,
            this_present: self.this_present,
            entity: self.entity,
            this_entity: self.this_entity,
            origin: self.origin,
            attacker: self.entity.and_then(|e| e.ids.attacker),
            direct_attacker: self.entity.and_then(|e| e.ids.direct_attacker),
            attacking_player: self.entity.and_then(|e| e.ids.attacking_player),
            block_entity_nbt: self.block_entity_nbt,
            world: self.world,
            ..LootContext::empty()
        }
    }
}

/// The entity parameters of a loot context (`THIS_ENTITY`, `ATTACKING_ENTITY`,
/// `DIRECT_ATTACKING_ENTITY`, `LAST_DAMAGE_PLAYER`, `DAMAGE_SOURCE`).
pub struct EntityLootContext<'a> {
    pub this: crate::predicate::EntityFacts,
    pub attacker: Option<crate::predicate::EntityFacts>,
    pub direct_attacker: Option<crate::predicate::EntityFacts>,
    pub last_damage_player: Option<crate::predicate::EntityFacts>,
    pub source: Option<crate::predicate::SourceFacts>,
    pub types: &'a hybrid_item::damage::DamageTypes,
    pub tags: &'a dyn crate::predicate::EntityTags,
    /// Enchantment level on the attacker's weapon by enchantment id (Looting).
    pub attacker_enchantment_level: &'a dyn Fn(&str) -> i32,
    /// The entities of the attacker parameters, if known (the full predicates of data pack
    /// conditions read them).
    pub ids: LootEntities,
}

/// The entities of `ATTACKING_ENTITY`, `DIRECT_ATTACKING_ENTITY` and `LAST_DAMAGE_PLAYER`.
#[derive(Clone, Copy, Debug, Default)]
pub struct LootEntities {
    pub attacker: Option<hybrid_world::entity::EntityId>,
    pub direct_attacker: Option<hybrid_world::entity::EntityId>,
    pub attacking_player: Option<hybrid_world::entity::EntityId>,
}

impl fmt::Debug for EntityLootContext<'_> {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EntityLootContext")
            .field("this", &self.this)
            .field("attacker", &self.attacker)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for BlockLootContext<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BlockLootContext")
            .field("state", &self.state)
            .field("tool", &self.tool)
            .field("explosion_radius", &self.explosion_radius)
            .finish_non_exhaustive()
    }
}

/// The parsed block loot tables of a set of packs.
#[derive(Debug, Default)]
pub struct LootTables {
    tables: Vec<Table>,
    /// Table index by table id (e.g. `minecraft:blocks/stone`).
    by_name: HashMap<Box<str>, u32>,
    /// Table index by block id; `u32::MAX` for blocks without a table.
    by_block: Box<[u32]>,
    /// Named predicates (`data/<ns>/predicate/`), referenced by index.
    predicates: Vec<Cond>,
    /// Named item modifiers (`data/<ns>/item_modifier/`), referenced by index.
    modifiers: Vec<Func>,
    /// Whether each named predicate reads only scores ([`LootTables::reads_only_scores`]).
    scores_only: Box<[bool]>,
    /// Predicate and item modifier indices by id.
    predicate_ids: FxHashMap<String, u32>,
    modifier_ids: FxHashMap<String, u32>,
    /// Named number providers (`data/<ns>/context_int_provider/`,
    /// `context_float_provider/`), referenced by index, and their indices by id.
    int_providers: Vec<IntProvider>,
    float_providers: Vec<FloatProvider>,
    int_ids: FxHashMap<String, u32>,
    float_ids: FxHashMap<String, u32>,
    /// The JSON of the named predicates (advancement predicates refer to them by id).
    predicate_json: HashMap<String, Value>,
    /// Files that failed to parse, with the reason.
    broken: Vec<crate::registry_errors::ElementError>,
    /// Unsupported features met while parsing, with the first file using each.
    unsupported: Vec<String>,
    /// The block tags of the same packs (sorted block ids by tag id), for block predicates
    /// with a tag; `None`: the installed game data's.
    block_tags: Option<std::sync::Arc<crate::tags::TagIndex>>,
    /// The tags of predicates, item modifiers and loot tables.
    tags: LootTags,
    /// The slot sources (`data/<ns>/slot_source/`) as JSON, parsed where they are used
    /// (`/item`), and their tags.
    slot_sources: HashMap<String, Value>,
    slot_source_tags: HashMap<String, Vec<String>>,
}

#[derive(Debug)]
struct Table {
    pools: Vec<Pool>,
    modifier: Option<Box<Func>>,
    /// `random_sequence`: the named random the rolls draw from.
    sequence: Option<Box<str>>,
}

#[derive(Debug)]
struct Pool {
    entries: Vec<Entry>,
    // Boxed: most pools and entries have neither, and an inline one would triple their size.
    condition: Option<Box<Cond>>,
    modifier: Option<Box<Func>>,
    rolls: IntProvider,
    bonus_rolls: FloatProvider,
}

#[derive(Debug)]
struct Entry {
    kind: EntryKind,
    condition: Option<Box<Cond>>,
    modifier: Option<Box<Func>>,
    weight: i32,
    quality: i32,
}

#[derive(Debug)]
enum EntryKind {
    Item(u16),
    /// A `tag` entry: all items of the set as one entry, or (`expand`) one entry per item.
    Items {
        items: ItemSet,
        expand: bool,
    },
    Empty,
    /// Block entity contents (`dynamic`, `LootContext.addDynamicDrops`): `minecraft:sherds`
    /// are the sides of a decorated pot; other names drop nothing.
    Dynamic(Box<str>),
    /// A `loot_table` entry.
    Tables {
        tables: Vec<TableRef>,
        expand: bool,
    },
    Alternatives(Vec<Entry>),
    Sequence(Vec<Entry>),
    Group(Vec<Entry>),
}

#[derive(Debug)]
enum TableRef {
    Named(Box<str>),
    Inline(Box<Table>),
}

#[derive(Debug)]
enum ItemSet {
    Items(Box<[u16]>),
    Tag(Box<str>),
}

/// `damage_source_properties`: the light predicate on the facts of entity loot and, for an
/// entity with parts it does not cover, Vanilla's full one through [`LootContext::world`].
#[derive(Clone, Debug)]
struct DamageSourceCheck {
    light: crate::predicate::DamageSourcePredicate,
    direct: Option<crate::advancements::predicate::EntityPredicate>,
    cause: Option<crate::advancements::predicate::EntityPredicate>,
}

#[derive(Debug)]
enum Cond {
    /// A named predicate (index into [`LootTables::predicates`]).
    Ref(u32),
    Const(bool),
    Inverted(Box<Cond>),
    AnyOf(Box<[Cond]>),
    AllOf(Box<[Cond]>),
    SurvivesExplosion,
    RandomChance(FloatProvider),
    TableBonus {
        enchantment: Box<str>,
        chances: Box<[f32]>,
    },
    MatchTool(Option<Box<ItemPredicate>>),
    MatchBlock(Box<BlockPredicate>),
    /// `location_check` with `biomes`: holder set entries (`id` or `#tag`), and the full
    /// predicate with its offset for contexts without the biome closure (game loot).
    Biome(
        Box<[Box<str>]>,
        Option<Box<([i32; 3], crate::advancements::predicate::LocationPredicate)>>,
    ),
    /// `location_check` with a `block` predicate, at a block offset from the origin.
    LocationBlock([i32; 3], Box<BlockPredicate>),
    /// `entity_properties` with a non-empty predicate: the light predicate on the facts of
    /// entity loot, else Vanilla's full one through [`LootContext::world`].
    Entity(
        EntityTarget,
        Box<crate::predicate::EntityPredicate>,
        Option<Box<crate::advancements::predicate::EntityPredicate>>,
    ),
    /// `entity_properties` on `this` with an empty predicate.
    ThisPresent,
    KilledByPlayer,
    DamageSource(Box<DamageSourceCheck>),
    /// `weather_check`.
    Weather {
        raining: Option<bool>,
        thundering: Option<bool>,
    },
    /// `int_value_check`: the value drawn, then tested.
    IntValue(IntProvider, IntRange),
    /// `float_value_check`.
    FloatValue(FloatProvider, FloatRange),
    /// `entity_scores` of `this` (the other targets have no entity here).
    Scores(EntityTarget, Box<[(Box<str>, IntRange)]>),
    /// `random_chance_with_enchanted_bonus`.
    EnchantedChance {
        enchantment: Box<str>,
        unenchanted: f32,
        enchanted: crate::enchant::LevelBased,
    },
    /// `entity_properties` with parts the light predicate does not cover: Vanilla's full
    /// predicate through [`LootContext::world`].
    EntityFull(
        EntityTarget,
        Box<crate::advancements::predicate::EntityPredicate>,
    ),
    /// `location_check` with parts the light predicate does not cover, at a block offset.
    LocationFull(
        [i32; 3],
        Box<crate::advancements::predicate::LocationPredicate>,
    ),
    /// `match_tool` with parts the light predicate does not cover.
    ToolFull(Box<crate::advancements::predicate::ItemPredicate>),
    /// `time_check`: the clock's total ticks, modulo `period`, in `value`.
    Time {
        clock: Box<str>,
        period: Option<i64>,
        value: IntRange,
    },
    /// `environment_attribute_check` of a float attribute: its index and value.
    EnvironmentFloat(u16, f32),
    /// `environment_attribute_check` of a discrete attribute
    /// ([`crate::environment::DISCRETE_ATTRIBUTES`]): its index and value.
    EnvironmentDiscrete(u16, crate::environment::Discrete),
    /// `match_block` with block entity data (`nbt`, `components`, `predicates`).
    MatchBlockFull(Box<crate::advancements::predicate::BlockPredicate>),
}

/// `LootContext.EntityTarget`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntityTarget {
    This,
    Attacker,
    DirectAttacker,
    AttackingPlayer,
    TargetEntity,
    InteractingEntity,
}

#[derive(Debug)]
struct ItemPredicate {
    items: Option<ItemSet>,
    count: Bounds,
    enchantments: Box<[EnchantmentPredicate]>,
    /// The `minecraft:stored_enchantments` predicates (enchanted books).
    stored_enchantments: Box<[EnchantmentPredicate]>,
    /// Component types that must be present (`AnyValue` predicates).
    present: Box<[u16]>,
}

#[derive(Debug)]
struct EnchantmentPredicate {
    /// Any of these enchantments (any enchantment at all if `None`), with a level in
    /// `levels`.
    enchantments: Option<Box<[Box<str>]>>,
    levels: Bounds,
}

/// `MinMaxBounds.Ints`.
#[derive(Debug, Clone, Copy, Default)]
struct Bounds {
    min: Option<i32>,
    max: Option<i32>,
}

impl Bounds {
    fn matches(self, value: i32) -> bool {
        self.min.is_none_or(|m| m <= value) && self.max.is_none_or(|m| value <= m)
    }

    fn is_any(self) -> bool {
        self.min.is_none() && self.max.is_none()
    }
}

#[derive(Debug)]
struct BlockPredicate {
    blocks: Option<BlockSet>,
    state: Box<[(Box<str>, ValueMatcher)]>,
}

/// The `blocks` holder set of a block predicate.
#[derive(Debug)]
enum BlockSet {
    Ids(Box<[BlockId]>),
    /// A block tag (without `#`), resolved against the loaded data packs.
    Tag(Box<str>),
}

impl BlockSet {
    fn contains(
        &self,
        data: Option<&crate::GameData>,
        block: BlockId,
        tags: Option<&crate::tags::TagIndex>,
    ) -> bool {
        match self {
            BlockSet::Ids(ids) => ids.contains(&block),
            BlockSet::Tag(tag) => match tags {
                Some(tags) => tags.block_named(block.0, tag),
                None => data.is_some_and(|d| d.block_in_tag(block.0, tag)),
            },
        }
    }
}

#[derive(Debug)]
enum ValueMatcher {
    Exact(Box<str>),
    Range(Option<Box<str>>, Option<Box<str>>),
}

#[derive(Debug)]
struct Func {
    condition: Option<Cond>,
    kind: FuncKind,
}

#[derive(Debug)]
enum FuncKind {
    /// A named item modifier (index into [`LootTables::modifiers`]).
    Ref(u32),
    Sequence(Box<[Func]>),
    SetCount {
        count: IntProvider,
        add: bool,
    },
    ApplyBonus {
        enchantment: Box<str>,
        formula: Formula,
    },
    ExplosionDecay,
    LimitCount {
        min: Option<IntProvider>,
        max: Option<IntProvider>,
    },
    CopyState {
        properties: Box<[Box<str>]>,
    },
    Discard,
    /// `enchanted_count_increase`: Looting adds `count × level` items.
    EnchantedCountIncrease {
        enchantment: Box<str>,
        count: FloatProvider,
        limit: i32,
    },
    /// `furnace_smelt`: the smelted item (the cooked meats).
    FurnaceSmelt,
    /// `copy_components`: the source, the component types to copy (all without `include`)
    /// and those not to copy.
    CopyComponents {
        source: CopySource,
        include: Option<Box<[u16]>>,
        exclude: Box<[u16]>,
    },
    /// `copy_name`.
    CopyName(CopySource),
    /// `copy_custom_data`: the tag source and the copy operations.
    CopyCustomData {
        source: NbtSource,
        ops: Box<[CopyOp]>,
    },
    /// `enchant_randomly`: `options` holder set entries (all enchantments if `None`).
    EnchantRandomly {
        options: Option<Box<[Box<str>]>>,
        only_compatible: bool,
        /// `include_additional_cost_component` (villager trades).
        additional_cost: bool,
    },
    /// `enchant_with_levels`.
    EnchantWithLevels {
        levels: IntProvider,
        options: Option<Box<[Box<str>]>>,
        /// `include_additional_cost_component` (villager trades).
        additional_cost: bool,
    },
    /// `set_random_dyes`: the number of random dyes mixed into the colour.
    SetRandomDyes(IntProvider),
    /// `set_random_potion`: `options` holder set entries (all potions if `None`).
    SetRandomPotion(Option<Box<[Box<str>]>>),
    /// `set_enchantments`: enchantment ids with their level providers.
    SetEnchantments {
        enchantments: Box<[(Box<str>, IntProvider)]>,
        add: bool,
    },
    /// `set_damage`.
    SetDamage {
        damage: FloatProvider,
        add: bool,
    },
    /// `set_name`: the component type (`custom_name` or `item_name`) and the encoded text.
    SetName {
        target: u16,
        name: Option<Box<[u8]>>,
        /// `entity`: the entity the name's text is resolved for.
        entity: Option<EntityTarget>,
    },
    /// `set_potion`: the `minecraft:potion` id.
    SetPotion(u32),
    /// `set_stew_effect`: `(mob effect id, duration, instantaneous)`.
    SetStewEffect(Box<[(u32, IntProvider, bool)]>),
    /// `set_instrument`: holder set entries of `minecraft:instrument`.
    SetInstrument(Box<[Box<str>]>),
    /// `exploration_map`.
    ExplorationMap(Box<ExplorationMap>),
    /// `set_ominous_bottle_amplifier`.
    SetOminousBottleAmplifier(IntProvider),
    /// `set_components`: component type ids with their persistent value (`None` removes
    /// the component). Encoded when applied, as the dynamic registries are known then.
    SetComponents(Box<[(u16, Option<hybrid_nbt::Tag>)]>),
    /// `set_custom_data`: merged into the stack's custom data.
    SetCustomData(Box<hybrid_nbt::Compound>),
    /// `set_lore`: the lines (component NBT) put into the lore list by `mode`.
    SetLore {
        lore: Box<[hybrid_nbt::Tag]>,
        mode: ListOperation,
        /// `entity`: the entity the lines' text is resolved for.
        entity: Option<EntityTarget>,
    },
    /// `set_item` (`transmuteCopy`): the new item.
    SetItem(u16),
    /// `set_attributes`.
    SetAttributes {
        modifiers: Box<[AttributeEntry]>,
        replace: bool,
    },
    /// `set_contents`: the container component and the entries, all expanded into it.
    SetContents {
        component: u16,
        entries: Box<[Entry]>,
    },
    /// `modify_contents`: the container component and the modifier of each stack in it.
    ModifyContents {
        component: u16,
        modifier: Box<Func>,
    },
    /// `set_loot_table`: the `container_loot` value.
    SetLootTable(Box<hybrid_nbt::Tag>),
    /// `fill_player_head`.
    FillPlayerHead(EntityTarget),
    /// `ItemStack.update(component, default, edit)` on the persistent form of a component:
    /// book covers and pages, fireworks, firework explosions, banner patterns, tooltip
    /// toggles and custom model data.
    Edit {
        component: u16,
        default: Box<hybrid_nbt::Tag>,
        edit: Box<ComponentEdit>,
    },
    /// `filtered`.
    Filtered {
        filter: Option<Box<ItemPredicate>>,
        /// The full predicate where the light one does not cover the filter.
        full: Option<Box<crate::advancements::predicate::ItemPredicate>>,
        on_pass: Option<Box<Func>>,
        on_fail: Option<Box<Func>>,
    },
    Noop,
}

/// The `source` of `copy_components` and `copy_name` (`LootContextArg`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CopySource {
    Entity(EntityTarget),
    BlockEntity,
    /// `tool` (`copy_components` only).
    Tool,
}

/// An `NbtProvider`: the data of a context entity or the block entity, or a command storage.
#[derive(Debug)]
enum NbtSource {
    Entity(EntityTarget),
    BlockEntity,
    Storage(Box<str>),
}

/// `CopyCustomDataFunction.MergeStrategy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NbtMerge {
    Replace,
    Append,
    Merge,
}

/// `CopyCustomDataFunction.CopyOperation`.
#[derive(Debug)]
struct CopyOp {
    source: hybrid_command::nbt_path::NbtPath,
    target: hybrid_command::nbt_path::NbtPath,
    op: NbtMerge,
}

/// A modifier of `set_attributes`.
#[derive(Debug)]
struct AttributeEntry {
    id: Box<str>,
    attribute: Box<str>,
    operation: Box<str>,
    amount: FloatProvider,
    /// `EquipmentSlotGroup` names; one is drawn per application.
    slots: Box<[Box<str>]>,
}

/// What [`FuncKind::Edit`] does to the persistent form of a component.
#[derive(Debug)]
enum ComponentEdit {
    /// Sets the fields present (`set_book_cover`, `set_firework_explosion`).
    Fields(hybrid_nbt::Compound),
    /// A list operation on the list field `key` (`set_written_book_pages`,
    /// `set_writable_book_pages`, `set_fireworks`), at most `max` long, then `fields` set.
    List {
        key: &'static str,
        values: Box<[hybrid_nbt::Tag]>,
        op: ListOperation,
        max: usize,
        fields: hybrid_nbt::Compound,
    },
    /// `set_banner_pattern`: the layers, appended to the current ones or replacing them.
    Layers {
        patterns: Box<[hybrid_nbt::Tag]>,
        append: bool,
    },
    /// `toggle_tooltips`: component names and whether they are shown.
    Tooltips(Box<[(Box<str>, bool)]>),
    /// `set_custom_model_data`: each list's values (providers drawn when applied) and
    /// operation.
    ModelData {
        floats: Option<(Box<[FloatProvider]>, ListOperation)>,
        flags: Option<(Box<[hybrid_nbt::Tag]>, ListOperation)>,
        strings: Option<(Box<[hybrid_nbt::Tag]>, ListOperation)>,
        colors: Option<(Box<[IntProvider]>, ListOperation)>,
    },
}

#[derive(Debug)]
enum Formula {
    OreDrops,
    UniformBonusCount { multiplier: i32 },
    BinomialWithBonusCount { extra: i32, probability: f32 },
}

/// A `ContextIntProvider` (`minecraft:context_int_provider_type`).
#[derive(Debug)]
enum IntProvider {
    Const(i32),
    Uniform(Box<(IntProvider, IntProvider)>),
    Binomial(Box<(IntProvider, FloatProvider)>),
    /// `add`, `mul`, `avg`, `max`, `min` of the inputs, in order.
    Aggregate(Aggregate, Box<[IntProvider]>),
    /// `abs`, `negate`.
    Unary(Unary, Box<IntProvider>),
    /// `sub`, `div`, `mod`, `floor_div`, `floor_mod`, `pow` (`left`/`base`, `right`/`exponent`).
    Binary(Binary, Box<(IntProvider, IntProvider)>),
    FromFloat(Box<FloatProvider>),
    /// `score`: the score of a holder, else the fallback.
    Score(Box<(ScoreTarget, Box<str>, IntProvider)>),
    /// `storage`: the numeric tag of a command storage path, else the fallback.
    Storage(Box<(StoredNumber, IntProvider)>),
    /// `conditional`: `on_true` if the condition holds, else `on_false`.
    Conditional(Box<(Cond, IntProvider, IntProvider)>),
    /// `number_dispatcher`: the value of the first case whose condition holds, else the default.
    Dispatcher(Box<(Cases<IntProvider>, IntProvider)>),
    /// `weighted_list`: the values with their weights and the total weight.
    Weighted(Box<[(IntProvider, i32)]>, i32),
    /// A named provider (index into [`LootTables::int_providers`]).
    Ref(u32),
    /// A named provider that failed to parse: an arithmetic failure.
    Unsupported,
}

/// A `ContextFloatProvider` (`minecraft:context_float_provider_type`).
#[derive(Debug)]
enum FloatProvider {
    Const(f32),
    Uniform(Box<(FloatProvider, FloatProvider)>),
    /// `add`, `mul`, `avg`, `max`, `min`, `length` of the inputs, in order.
    Aggregate(Aggregate, Box<[FloatProvider]>),
    /// `abs`, `negate`, `ceil`, `floor`, `round`, `truncate`, `sin`, `cos`, `sqrt`.
    Unary(Unary, Box<FloatProvider>),
    /// `sub`, `div`, `mod`, `pow`.
    Binary(Binary, Box<(FloatProvider, FloatProvider)>),
    FromInt(Box<IntProvider>),
    Storage(Box<(StoredNumber, FloatProvider)>),
    Conditional(Box<(Cond, FloatProvider, FloatProvider)>),
    Dispatcher(Box<(Cases<FloatProvider>, FloatProvider)>),
    Weighted(Box<[(FloatProvider, i32)]>, i32),
    /// A named provider (index into [`LootTables::float_providers`]).
    Ref(u32),
    /// `enchantment_level`: the amount at the context's enchantment level (0 without one).
    EnchantmentLevel(Box<crate::enchant::LevelBased>),
    /// `environment_attribute`: an index into [`crate::environment::FLOAT_ATTRIBUTES`].
    Environment(u16),
    /// A named provider that failed to parse: an arithmetic failure.
    Unsupported,
}

/// The cases of a `number_dispatcher`: a condition and its value each.
type Cases<P> = Box<[(Cond, P)]>;

/// The entries of a `weighted_list` with their weights, and the total weight.
type WeightedEntries<T> = (Box<[(T, i32)]>, i32);

/// The operation of an aggregate provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Aggregate {
    Sum,
    Product,
    Average,
    Max,
    Min,
    /// `length` (floats): the square root of the sum of squares.
    Length,
}

/// The operation of a unary provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unary {
    Abs,
    Negate,
    Ceil,
    Floor,
    Round,
    Truncate,
    Sin,
    Cos,
    Sqrt,
}

/// The operation of a binary provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Binary {
    Sub,
    Div,
    Mod,
    FloorDiv,
    FloorMod,
    Pow,
}

/// `ScoreboardNameProvider`: a fixed holder name or an entity of the context.
#[derive(Debug)]
enum ScoreTarget {
    Fixed(Box<str>),
    Entity(EntityTarget),
}

/// `StoredNumberAccess`: a command storage and a path in it.
#[derive(Debug)]
struct StoredNumber {
    storage: Box<str>,
    path: hybrid_command::nbt_path::NbtPath,
}

/// An arithmetic failure of a provider (`ArithmeticException` with its message): `getInt` and
/// `getFloat` give 0, `/compute` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Arith(Box<str>);

impl Arith {
    fn new(message: impl Into<Box<str>>) -> Arith {
        Arith(message.into())
    }

    /// `ContextIntProvider.longToIntSafe`.
    fn not_int(value: impl fmt::Display) -> Arith {
        Arith::new(format!("Value {value} can't be safely converted to int"))
    }
}

const OVERFLOW: &str = "integer overflow";
const BY_ZERO: &str = "/ by zero";

/// `IntRangePredicate`: one value or `{min, max}` of providers.
#[derive(Debug)]
enum IntRange {
    Point(IntProvider),
    Line(Option<IntProvider>, Option<IntProvider>),
}

/// `FloatRangePredicate`.
#[derive(Debug)]
enum FloatRange {
    Point(FloatProvider),
    Line(Option<FloatProvider>, Option<FloatProvider>),
}

/// One expanded pool entry of a roll.
struct Candidate<'t> {
    leaf: Leaf<'t>,
    /// Modifiers of the entry and its composite parents, outermost first.
    chain: Vec<&'t Func>,
    weight: i32,
}

enum Leaf<'t> {
    Entry(&'t Entry),
    Item(u16),
    Table(&'t TableRef),
}

struct Eval<'t, 'x> {
    tables: &'t LootTables,
    ctx: &'x LootContext<'x>,
    rng: &'x mut dyn LootRandom,
    out: &'x mut Vec<ItemStack>,
    /// Modifiers every created stack passes, applied last to first.
    post: Vec<&'t Func>,
    depth: u32,
    /// `ADDITIONAL_COST_COMPONENT_ALLOWED` (villager trade contexts).
    allow_additional_cost: bool,
    /// Empty results (a `discard` modifier) stay in the output as empty stacks, as
    /// `LootTable.getRandomItems` passes them on (`/loot`).
    keep_empty: bool,
    /// A modifier failed as Vanilla's throws (a bundle weight overflow): the evaluation
    /// stops and its results are dropped.
    failed: bool,
}

/// An item modifier (`LootItemFunction`, a list is a sequence) parsed on its own.
#[derive(Debug)]
pub struct LootFunction(Func);

/// A loot condition (`LootItemCondition`) parsed on its own.
#[derive(Debug)]
pub struct LootCondition(Cond);

/// A number provider of ints (`ContextIntProvider`).
#[derive(Debug)]
pub struct LootInt(IntProvider);

/// A number provider of floats (`ContextFloatProvider`).
#[derive(Debug)]
pub struct LootFloat(FloatProvider);

/// How a standalone loot part is evaluated: the context, its random and whether
/// `ADDITIONAL_COST_COMPONENT_ALLOWED` is set.
pub struct LootEval<'a> {
    pub tables: &'a LootTables,
    pub ctx: &'a LootContext<'a>,
    pub rng: &'a mut dyn LootRandom,
    pub additional_cost_allowed: bool,
}

impl fmt::Debug for LootEval<'_> {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LootEval")
            .field("additional_cost_allowed", &self.additional_cost_allowed)
            .finish_non_exhaustive()
    }
}

impl<'a> LootEval<'a> {
    fn eval<'s>(&'s mut self, out: &'s mut Vec<ItemStack>) -> Eval<'a, 's> {
        Eval {
            tables: self.tables,
            ctx: self.ctx,
            rng: &mut *self.rng,
            out,
            post: Vec::new(),
            depth: 0,
            allow_additional_cost: self.additional_cost_allowed,
            keep_empty: false,
            failed: false,
        }
    }
}

impl LootFunction {
    /// Parses a modifier object, a list of them or (failing) a reference.
    #[inline]
    pub fn parse(v: &Value, what: &str) -> Result<LootFunction, String> {
        Self::parse_in(v, what, None)
    }

    /// [`Self::parse`] resolving references to the named entries of `tables`.
    #[inline]
    pub fn parse_in(
        v: &Value,
        what: &str,
        tables: Option<&LootTables>,
    ) -> Result<LootFunction, String> {
        let mut parser = names_parser(tables);
        let f = parser.func(v);
        note_unsupported(&mut parser, what);
        f.map(LootFunction)
    }

    /// `apply(stack, context)`.
    #[inline]
    pub fn apply(
        &self,
        data: Option<&crate::GameData>,
        eval: &mut LootEval<'_>,
        stack: &mut ItemStack,
    ) {
        let mut out = Vec::new();
        let mut e = eval.eval(&mut out);
        let before = stack.clone();
        e.apply(data, &self.0, stack);
        if e.failed {
            log::warn!("loot: an item modifier failed (bundle weight overflow)");
            *stack = before;
        }
    }
}

impl LootCondition {
    /// Parses a condition object.
    #[inline]
    pub fn parse(v: &Value, what: &str) -> Result<LootCondition, String> {
        Self::parse_in(v, what, None)
    }

    /// [`Self::parse`] resolving references to the named entries of `tables`.
    #[inline]
    pub fn parse_in(
        v: &Value,
        what: &str,
        tables: Option<&LootTables>,
    ) -> Result<LootCondition, String> {
        let mut parser = names_parser(tables);
        let c = parser.cond(v);
        note_unsupported(&mut parser, what);
        c.map(LootCondition)
    }

    /// `test(context)`.
    #[inline]
    pub fn test(&self, data: Option<&crate::GameData>, eval: &mut LootEval<'_>) -> bool {
        let mut out = Vec::new();
        eval.eval(&mut out).test(data, &self.0)
    }
}

impl LootInt {
    /// A constant.
    #[inline]
    pub fn constant(v: i32) -> LootInt {
        LootInt(IntProvider::Const(v))
    }

    /// Parses a number or a provider object.
    #[inline]
    pub fn parse(v: &Value) -> Result<LootInt, String> {
        Self::parse_in(v, None)
    }

    /// [`Self::parse`] resolving `context_int_provider` ids of `tables`.
    #[inline]
    pub fn parse_in(v: &Value, tables: Option<&LootTables>) -> Result<LootInt, String> {
        names_parser(tables).int_provider(v).map(LootInt)
    }

    /// `getInt(context)`.
    #[inline]
    pub fn sample(&self, data: Option<&crate::GameData>, eval: &mut LootEval<'_>) -> i32 {
        let mut out = Vec::new();
        eval.eval(&mut out).int(data, &self.0)
    }
}

impl LootFloat {
    /// A constant.
    #[inline]
    pub fn constant(v: f32) -> LootFloat {
        LootFloat(FloatProvider::Const(v))
    }

    /// Parses a number or a provider object.
    #[inline]
    pub fn parse(v: &Value) -> Result<LootFloat, String> {
        Self::parse_in(v, None)
    }

    /// [`Self::parse`] resolving `context_float_provider` ids of `tables`.
    #[inline]
    pub fn parse_in(v: &Value, tables: Option<&LootTables>) -> Result<LootFloat, String> {
        names_parser(tables).float_provider(v).map(LootFloat)
    }

    /// `getFloat(context)`.
    #[inline]
    pub fn sample(&self, data: Option<&crate::GameData>, eval: &mut LootEval<'_>) -> f32 {
        let mut out = Vec::new();
        eval.eval(&mut out).float(data, &self.0)
    }
}

#[cfg(test)]
mod tests;
