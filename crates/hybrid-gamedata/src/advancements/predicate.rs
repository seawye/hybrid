//! The predicates of advancement criteria (`advancements.predicates`) and the loot conditions
//! they are wrapped in (`LootItemCondition`). Parts the server cannot evaluate yet (named
//! predicates, some entity and item sub-predicates, ...) parse into
//! [`Unsupported`](Condition) parts that never match, so such criteria are never granted by
//! triggers.

use hybrid_data::names;
use std::borrow::Cow;

use hybrid_base::{BlockPos, Vec3};
use hybrid_config::GameMode;
use hybrid_data::block::{BlockId, BlockState};
use hybrid_data::registry::{self, HolderSetRef, is_identifier, qualify};
use serde_json::{Map, Value};

use crate::stats::StatsCounter;
use hybrid_item::item::ItemStack;

mod entity;
mod location;
mod sub;
pub use entity::*;
pub use location::*;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use sub::*;

/// A parse result; the error names what is wrong.
pub type Res<T> = Result<T, String>;

#[inline]
pub fn object(v: &Value) -> Res<&Map<String, Value>> {
    v.as_object().ok_or_else(|| format!("not an object: {v}"))
}

#[inline]
pub fn string(v: &Value) -> Res<&str> {
    v.as_str().ok_or_else(|| format!("not a string: {v}"))
}

/// What the predicates read of the world.
pub trait World {
    /// The dimension key.
    fn dimension(&self) -> &str;
    /// The block at `pos`; `None` where the chunk is not loaded.
    fn block(&self, pos: BlockPos) -> Option<BlockState>;
    /// The biome at `pos` (`Level.getBiome`).
    fn biome(&self, pos: BlockPos) -> Option<String>;
    /// Whether `id` of `registry` is in `#tag`.
    fn in_tag(&self, registry: &str, tag: &str, id: &str) -> bool;
    /// `StructureManager.getStructureWithPieceAt(pos, structures).isValid()`: a start of one of
    /// `structures` has a piece at the loaded `pos`.
    fn structure_at(&self, _pos: BlockPos, _structures: &IdSet) -> bool {
        false
    }
    /// `CampfireBlock.isSmokeyPos`.
    fn smokey(&self, _pos: BlockPos) -> bool {
        false
    }
    /// `getMaxLocalRawBrightness(pos)`.
    fn light(&self, _pos: BlockPos) -> i32 {
        0
    }
    /// `canSeeSky(pos)`.
    fn can_see_sky(&self, _pos: BlockPos) -> bool {
        false
    }
    /// `BlockEntity.saveWithFullMetadata` of the block entity at a loaded `pos`.
    fn block_entity_nbt(&self, _pos: BlockPos) -> Option<hybrid_nbt::Compound> {
        None
    }
    /// `BlockEntity.collectComponents` of the block entity at a loaded `pos` (wire values by
    /// component type); `None` without a block entity.
    fn block_components(&self, _pos: BlockPos) -> Option<Vec<(u16, Box<[u8]>)>> {
        None
    }
    /// The name of the scoreboard team of a score holder (`Entity.getTeam`).
    fn team_of(&self, _holder: &str) -> Option<String> {
        None
    }
    /// The progress of the player whose triggers run (`getAdvancements`), for the
    /// `advancements` of its player predicate.
    fn progress(&self) -> Option<&dyn AdvancementProgress> {
        None
    }
    /// The entity the player whose triggers run looks at (`PlayerPredicate.lookingAt`: the
    /// entity hit 100 blocks along its view, if it has a line of sight to it).
    fn looking_at(&self) -> Option<&EntityView<'static>> {
        None
    }
    /// `LootItemCondition.test` of a condition type the predicates here do not evaluate
    /// themselves (`random_chance`, `weather_check`, `time_check`, `value_check`,
    /// `reference`, …) in a loot context at `origin`; false where the world cannot tell.
    fn loot_condition(&self, _condition: &Value, _origin: Option<Vec3>) -> bool {
        false
    }
}

/// The advancement progress of a player as `PlayerPredicate.advancements` reads it.
pub trait AdvancementProgress {
    /// Whether advancement `id` is done; `None` if it does not exist.
    fn done(&self, id: &str) -> Option<bool>;
    /// Whether criterion `criterion` of advancement `id` is done; `None` if either does not
    /// exist.
    fn criterion_done(&self, id: &str, criterion: &str) -> Option<bool>;
}

/// An active effect as `MobEffectsPredicate` sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectView {
    pub effect: hybrid_item::effect::MobEffect,
    pub amplifier: i32,
    pub duration: i32,
    pub ambient: bool,
    pub visible: bool,
}

/// The player part of an entity view (`PlayerPredicate`).
#[derive(Clone, Copy, Debug)]
pub struct PlayerFacts<'a> {
    pub game_mode: GameMode,
    pub level: i32,
    /// The statistics; `None` in snapshots of other players (stat conditions fail).
    pub stats: Option<&'a StatsCounter>,
    /// `getFoodData()`: the food level and the saturation.
    pub food: (i32, f32),
    /// The known recipes (`getRecipeBook`); `None` in snapshots of other players (recipe
    /// conditions fail).
    pub recipes: Option<&'a crate::recipe::book::PlayerRecipeBook>,
    /// `getLastClientInput()`.
    pub input: hybrid_protocol::packets::play::serverbound::Input,
    /// The player whose triggers run: [`World::progress`] and [`World::looking_at`] are its
    /// own (other players fail `advancements` and `looking_at` conditions).
    pub own: bool,
}

/// An entity as the entity predicates see it. With `'static` it is a snapshot that events
/// carry (`EntityPredicate.createContext` at the time of the event).
#[derive(Clone, Debug)]
pub struct EntityView<'a> {
    /// The type id, e.g. `minecraft:player`.
    pub kind: &'static str,
    pub pos: Vec3,
    pub on_ground: bool,
    /// `mainSupportingBlockPos` of an entity on the ground.
    pub supporting: Option<BlockPos>,
    pub on_fire: bool,
    pub crouching: bool,
    pub sprinting: bool,
    pub swimming: bool,
    pub flying: bool,
    pub fall_flying: bool,
    pub in_water: bool,
    pub baby: bool,
    /// A `LivingEntity` (players, mobs, armor stands, mannequins).
    pub living: bool,
    /// Head, chest, legs, feet, body, main hand, off hand.
    pub equipment: [Cow<'a, ItemStack>; 7],
    pub uuid: u128,
    /// The profile name of a player.
    pub profile_name: Option<Cow<'a, str>>,
    /// Game mode, level and statistics of a player.
    pub player: Option<PlayerFacts<'a>>,
    /// The active effects of a living entity.
    pub effects: Vec<EffectView>,
    /// The vehicle (with its passengers).
    pub vehicle: Option<Box<EntityView<'a>>>,
    /// The passengers (without their own vehicle or passengers).
    pub passengers: Vec<EntityView<'a>>,
    /// The components of the entity's class in the persistent form, e.g.
    /// `minecraft:cat/variant`.
    pub components: Vec<(&'static str, hybrid_nbt::Tag)>,
    /// `LightningBolt.getBlocksSetOnFire` of a lightning bolt.
    pub lightning_fires: Option<i32>,
    /// `getKnownMovement().scale(20)`: blocks per second.
    pub movement: Vec3,
    /// `fallDistance`.
    pub fall_distance: f64,
    /// `tickCount`.
    pub tick_count: i32,
    /// `isSheared` of a sheep.
    pub sheared: Option<bool>,
    /// `getSize` of a slime, magma cube or sulfur cube.
    pub cube_size: Option<i32>,
    /// `hasRaid` and `isCaptain` of a raider.
    pub raider: Option<(bool, bool)>,
    /// `isOpenWaterFishing` of a fishing hook.
    pub open_water: Option<bool>,
    /// `Mob.getTarget` (without its own vehicle, passengers or target).
    pub target: Option<Box<EntityView<'a>>>,
    /// The player's inventory slots 0-35 (`inventory.*`, `hotbar.*`), where known.
    pub inventory: Option<Cow<'a, [ItemStack]>>,
    /// The slots a predicate asked for ([`EntityPredicate::slot_ids`]) that the entity has, by
    /// slot id.
    pub slots: Vec<(i32, ItemStack)>,
    /// `NbtPredicate.getEntityTagToCompare`.
    pub nbt: Option<Box<hybrid_nbt::Compound>>,
    /// `entityTags()`.
    pub tags: Vec<String>,
    /// `LightningBolt.getHitEntities` of a lightning bolt: the alive entities a flash struck.
    pub struck: Vec<EntityView<'a>>,
}

impl EntityView<'_> {
    /// `Entity.get(type)` in the persistent form, for the components the views know:
    /// `custom_data` (`CustomData.EMPTY` without data), `custom_name` and the variants.
    fn component(&self, name: &str) -> Option<hybrid_nbt::Tag> {
        use hybrid_nbt::{Compound, Tag};
        match name {
            names::data_component_type::CUSTOM_DATA => Some(
                self.nbt
                    .as_ref()
                    .and_then(|n| n.get("data").cloned())
                    .unwrap_or_else(|| Tag::Compound(Compound::new())),
            ),
            names::data_component_type::CUSTOM_NAME => {
                self.nbt.as_ref().and_then(|n| n.get("CustomName").cloned())
            }
            _ => self
                .components
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| v.clone()),
        }
    }

    /// `Entity.getScoreboardName`: a player's name, another entity's UUID.
    fn score_holder(&self) -> Cow<'_, str> {
        match &self.profile_name {
            Some(name) => Cow::Borrowed(name),
            None => Cow::Owned(hybrid_protocol::types::Uuid(self.uuid).to_string()),
        }
    }
}

/// A component value in the form a stack's wire value converts to (`None`: it does not
/// convert); types without a codec keep their value.
fn normalized_component(name: &str, tag: &hybrid_nbt::Tag) -> Option<hybrid_nbt::Tag> {
    use hybrid_item::item_nbt::{component_from_nbt, component_to_nbt};
    match hybrid_protocol::components_nbt::type_by_name(name) {
        Some(t) if !name.contains('/') => {
            component_from_nbt(t, tag).and_then(|w| component_to_nbt(t, &w))
        }
        // The components of entity classes are names: registry ids, or constants written
        // without a namespace.
        _ => Some(match tag {
            hybrid_nbt::Tag::String(s) => hybrid_nbt::Tag::String(qualify(s).into_owned()),
            other => other.clone(),
        }),
    }
}

impl<'a> EntityView<'a> {
    /// A view of `kind` at `pos` with nothing else set.
    pub fn new(kind: &'static str, pos: Vec3) -> EntityView<'a> {
        EntityView {
            kind,
            pos,
            on_ground: false,
            supporting: None,
            on_fire: false,
            crouching: false,
            sprinting: false,
            swimming: false,
            flying: false,
            fall_flying: false,
            in_water: false,
            baby: false,
            living: false,
            equipment: std::array::from_fn(|_| Cow::Owned(ItemStack::EMPTY)),
            uuid: 0,
            profile_name: None,
            player: None,
            effects: Vec::new(),
            vehicle: None,
            passengers: Vec::new(),
            components: Vec::new(),
            lightning_fires: None,
            movement: Vec3::ZERO,
            fall_distance: 0.0,
            tick_count: 0,
            sheared: None,
            cube_size: None,
            raider: None,
            open_water: None,
            target: None,
            inventory: None,
            slots: Vec::new(),
            nbt: None,
            tags: Vec::new(),
            struck: Vec::new(),
        }
    }
}

/// `MinMaxBounds`: a number or `{min, max}`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl Bounds {
    /// Parses `n` or `{"min": a, "max": b}`.
    pub fn parse(v: &Value) -> Res<Bounds> {
        if let Some(n) = v.as_f64() {
            return Ok(Bounds {
                min: Some(n),
                max: Some(n),
            });
        }
        let o = object(v)?;
        let num = |k: &str| {
            o.get(k)
                .map(|n| n.as_f64().ok_or_else(|| format!("{k} is not a number")))
                .transpose()
        };
        Ok(Bounds {
            min: num("min")?,
            max: num("max")?,
        })
    }

    fn field(o: &Map<String, Value>, key: &str) -> Res<Bounds> {
        o.get(key)
            .map(Bounds::parse)
            .transpose()
            .map(Option::unwrap_or_default)
    }

    /// `matches`.
    #[inline]
    pub fn matches(self, v: f64) -> bool {
        self.min.is_none_or(|m| m <= v) && self.max.is_none_or(|m| v <= m)
    }

    /// `matchesSqr`: against the squared bounds.
    #[inline]
    pub fn matches_sqr(self, v: f64) -> bool {
        self.min.is_none_or(|m| m * m <= v) && self.max.is_none_or(|m| v <= m * m)
    }
}

/// A `HolderSet`: ids or a `#tag`.
#[derive(Clone, Debug, PartialEq)]
pub enum IdSet {
    Ids(Vec<String>),
    Tag(String),
}

impl IdSet {
    /// Parses `"id"`, `["a", "b"]` or `"#tag"`.
    pub fn parse(v: &Value) -> Res<IdSet> {
        if let Some(s) = v.as_str() {
            return Ok(match HolderSetRef::parse(s) {
                HolderSetRef::Tag(tag) => IdSet::Tag(tag.into_owned()),
                HolderSetRef::Id(id) => IdSet::Ids(vec![id.into_owned()]),
            });
        }
        let list = v.as_array().ok_or_else(|| format!("not an id list: {v}"))?;
        list.iter()
            .map(|e| string(e).map(|s| qualify(s).into_owned()))
            .collect::<Res<Vec<_>>>()
            .map(IdSet::Ids)
    }

    /// Whether `id` of `registry` is in the set.
    #[inline]
    pub fn contains(&self, registry: &str, id: &str, world: &dyn World) -> bool {
        match self {
            IdSet::Ids(ids) => ids.iter().any(|i| i == id),
            IdSet::Tag(tag) => world.in_tag(registry, tag, id),
        }
    }
}

/// `EnchantmentPredicate` of the `minecraft:enchantments` and `minecraft:stored_enchantments`
/// item sub-predicates.
#[derive(Clone, Debug, PartialEq)]
struct EnchantmentMatcher {
    enchantments: Option<IdSet>,
    levels: Bounds,
}

impl EnchantmentMatcher {
    /// `containedIn(itemEnchantments)`.
    fn contained_in(
        &self,
        game_data: Option<&crate::GameData>,
        present: &[(u32, i32)],
        world: &dyn World,
    ) -> bool {
        match &self.enchantments {
            Some(set) => {
                let data = game_data;
                let name = |id: u32| {
                    data.as_ref()
                        .and_then(|d| d.enchanting.get(id).map(|e| e.name.clone()))
                };
                // `matchesEnchantment`: a level of 0 does not count.
                present.iter().any(|&(id, level)| {
                    level != 0
                        && self.levels.matches(f64::from(level))
                        && name(id)
                            .is_some_and(|n| set.contains(names::menu::ENCHANTMENT, &n, world))
                })
            }
            None if self.levels != Bounds::default() => present
                .iter()
                .any(|&(_, level)| self.levels.matches(f64::from(level))),
            None => !present.is_empty(),
        }
    }
}

/// One item sub-predicate (`DataComponentPredicate`) of `predicates`.
#[derive(Clone, Debug, PartialEq)]
enum SubPredicate {
    /// `damage`: durability and damage bounds.
    Damage { durability: Bounds, damage: Bounds },
    /// `enchantments`, or `stored_enchantments`: every entry finds an enchantment.
    Enchantments {
        stored: bool,
        list: Vec<EnchantmentMatcher>,
    },
    /// `potion_contents`: the potions (`effects` is not evaluated).
    Potions(Option<IdSet>),
    /// `custom_data`: `NbtUtils.compareNbt` against the custom data.
    CustomData(hybrid_nbt::Tag),
    /// `jukebox_playable`: the songs.
    JukeboxPlayable(Option<IdSet>),
    /// `trim`: the materials and the patterns.
    Trim {
        material: Option<IdSet>,
        pattern: Option<IdSet>,
    },
    /// `villager/variant`: the villager types.
    VillagerVariant(IdSet),
    /// `AnyValue`: a component type without a predicate type is present.
    Present(u16),
    /// `potion_contents` with `effects`: the potions and the collection of all effects.
    PotionEffects(Option<IdSet>, CollectionPredicate<MobEffectsPredicate>),
    /// `firework_explosion`.
    FireworkExplosion(ExplosionTest),
    /// `fireworks`: the explosions and the flight duration.
    Fireworks(Option<CollectionPredicate<ExplosionTest>>, Bounds),
    /// `writable_book_content`: the raw page texts.
    WritableBook(Option<CollectionPredicate<String>>),
    /// `written_book_content`: pages (raw text components), author, title, generation,
    /// resolved.
    WrittenBook {
        pages: Option<CollectionPredicate<hybrid_nbt::Tag>>,
        author: Option<String>,
        title: Option<String>,
        generation: Bounds,
        resolved: Option<bool>,
    },
    /// `attribute_modifiers`: the modifier entries.
    AttributeModifiers(Option<CollectionPredicate<ModifierTest>>),
    /// `container` (`nonEmptyItems`) or `bundle_contents` (`items`).
    Items {
        bundle: bool,
        items: Option<CollectionPredicate<ItemPredicate>>,
    },
    /// The predicate types that are not evaluated (containers, bundles, fireworks, books,
    /// attribute modifiers, potion effects): never matches.
    Unsupported,
}

/// `ItemPredicate`.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemPredicate {
    /// Item ids, or a tag.
    items: Option<Result<Vec<u16>, String>>,
    count: Bounds,
    /// `DataComponentExactPredicate`: the component types and their values in the persistent
    /// form the stack's values convert to (`None`: a value that does not convert never
    /// matches).
    exact: Vec<(u16, Option<hybrid_nbt::Tag>)>,
    /// The sub-predicates (`predicates`).
    predicates: Vec<SubPredicate>,
}

impl ItemPredicate {
    /// Parses an item predicate.
    pub fn parse(v: &Value) -> Res<ItemPredicate> {
        use hybrid_item::item_nbt::{component_from_nbt, component_json_to_nbt, component_to_nbt};
        let o = object(v)?;
        let items = match o.get("items").map(IdSet::parse).transpose()? {
            None => None,
            Some(IdSet::Tag(tag)) => Some(Err(tag)),
            Some(IdSet::Ids(ids)) => Some(Ok(ids
                .iter()
                .map(|n| {
                    registry::ITEM
                        .id(n)
                        .ok_or_else(|| format!("unknown item {n}"))
                })
                .collect::<Res<Vec<_>>>()?)),
        };
        let mut exact = Vec::new();
        for (k, v) in o
            .get("components")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            let name = qualify(k);
            let t = hybrid_protocol::components_nbt::type_by_name(&name)
                .ok_or_else(|| format!("unknown component {name}"))?;
            // Both sides in the form the stack's wire value converts to.
            let value = component_from_nbt(t, &component_json_to_nbt(t, v))
                .and_then(|w| component_to_nbt(t, &w));
            exact.push((t, value));
        }
        let mut predicates = Vec::new();
        for (k, v) in o
            .get("predicates")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            predicates.push(SubPredicate::parse(&qualify(k), v)?);
        }
        Ok(ItemPredicate {
            items,
            count: Bounds::field(o, "count")?,
            exact,
            predicates,
        })
    }

    /// Whether every part is evaluated.
    pub fn is_supported(&self) -> bool {
        self.exact.iter().all(|(_, v)| v.is_some())
            && self.predicates.iter().all(|p| match p {
                SubPredicate::Unsupported => false,
                SubPredicate::Items { items: Some(c), .. } => {
                    c.all().all(ItemPredicate::is_supported)
                }
                _ => true,
            })
    }

    /// `test`.
    pub fn test(
        &self,
        data: Option<&crate::GameData>,
        stack: &ItemStack,
        world: &dyn World,
    ) -> bool {
        let item = if stack.is_empty() { 0 } else { stack.item };
        let items_ok = match &self.items {
            None => true,
            Some(Ok(ids)) => ids.contains(&item),
            Some(Err(tag)) => registry::ITEM
                .name(item)
                .is_some_and(|n| world.in_tag(names::registry::ITEM, tag, n)),
        };
        let count = if stack.is_empty() { 0 } else { stack.count };
        items_ok
            && self.count.matches(f64::from(count))
            && self.exact.iter().all(|(t, expected)| {
                expected.as_ref().is_some_and(|expected| {
                    hybrid_item::item_nbt::effective_component(stack, *t)
                        .and_then(|v| hybrid_item::item_nbt::component_to_nbt(*t, &v))
                        .is_some_and(|actual| actual == *expected)
                })
            })
            && self
                .predicates
                .iter()
                .all(|p| p.matches(data, stack, world))
    }
}

/// `CollectionPredicate`: `contains` (every test matched by some element), `count` (the
/// number of matching elements per test) and `size`.
#[derive(Clone, Debug, PartialEq)]
pub struct CollectionPredicate<P> {
    contains: Vec<P>,
    counts: Vec<(P, Bounds)>,
    size: Bounds,
}

impl<P> CollectionPredicate<P> {
    fn parse(v: &Value, element: impl Fn(&Value) -> Res<P>) -> Res<CollectionPredicate<P>> {
        let o = object(v)?;
        let list = |k: &str| -> Res<&[Value]> {
            match o.get(k) {
                None => Ok(&[]),
                Some(Value::Array(a)) => Ok(a),
                Some(other) => Err(format!("{k} is not a list: {other}")),
            }
        };
        let contains = list("contains")?.iter().map(&element).collect::<Res<_>>()?;
        let counts = list("count")?
            .iter()
            .map(|e| {
                let e = object(e)?;
                Ok((
                    element(e.get("test").ok_or("count entry without test")?)?,
                    Bounds::parse(e.get("count").ok_or("count entry without count")?)?,
                ))
            })
            .collect::<Res<_>>()?;
        Ok(CollectionPredicate {
            contains,
            counts,
            size: Bounds::field(o, "size")?,
        })
    }

    /// `test(values)`.
    fn test<T>(&self, values: &[T], matches: impl Fn(&P, &T) -> bool) -> bool {
        // `CollectionContentsPredicate.Multiple`: a test drops out once an element matches.
        let mut left: Vec<&P> = self.contains.iter().collect();
        let contains_ok = left.is_empty()
            || values.iter().any(|v| {
                left.retain(|p| !matches(p, v));
                left.is_empty()
            });
        let count = |p: &P| values.iter().filter(|v| matches(p, v)).count();
        contains_ok
            && self.counts.iter().all(|(p, bounds)| {
                bounds.matches(f64::from(u32::try_from(count(p)).unwrap_or(u32::MAX)))
            })
            && self
                .size
                .matches(f64::from(u32::try_from(values.len()).unwrap_or(u32::MAX)))
    }

    fn all(&self) -> impl Iterator<Item = &P> {
        self.contains
            .iter()
            .chain(self.counts.iter().map(|(p, _)| p))
    }
}

/// The compounds of a list tag.
fn compounds(tag: Option<&hybrid_nbt::Tag>) -> Vec<hybrid_nbt::Compound> {
    match tag {
        Some(hybrid_nbt::Tag::List(l)) => {
            l.0.iter()
                .filter_map(|t| match t {
                    hybrid_nbt::Tag::Compound(c) => Some(c.clone()),
                    _ => None,
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The raw values of a list of `Filterable`s (a value, or `{raw, filtered}`).
fn pages_of(tag: Option<&hybrid_nbt::Tag>) -> Vec<hybrid_nbt::Tag> {
    match tag {
        Some(hybrid_nbt::Tag::List(l)) => {
            l.0.iter()
                .filter_map(|t| match t {
                    hybrid_nbt::Tag::Compound(c) if c.get("raw").is_some() => c.get("raw").cloned(),
                    other => Some(other.clone()),
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

/// A text component in one comparable form: a plain string becomes `{text: ...}`.
fn text_nbt(tag: &hybrid_nbt::Tag) -> hybrid_nbt::Tag {
    match tag {
        hybrid_nbt::Tag::String(s) => {
            hybrid_nbt::Tag::Compound(hybrid_nbt::Compound::new().with("text", s.as_str()))
        }
        other => other.clone(),
    }
}

/// `FireworkExplosionPredicate.FireworkPredicate` on an explosion in its persistent form.
#[derive(Clone, Debug, PartialEq)]
pub struct ExplosionTest {
    shape: Option<String>,
    twinkle: Option<bool>,
    trail: Option<bool>,
}

impl ExplosionTest {
    fn parse(v: &Value) -> Res<ExplosionTest> {
        let o = object(v)?;
        Ok(ExplosionTest {
            shape: o.get("shape").map(string).transpose()?.map(str::to_owned),
            twinkle: o.get("has_twinkle").and_then(Value::as_bool),
            trail: o.get("has_trail").and_then(Value::as_bool),
        })
    }

    fn test(&self, c: &hybrid_nbt::Compound) -> bool {
        self.shape
            .as_deref()
            .is_none_or(|s| c.get("shape").and_then(hybrid_nbt::Tag::as_str) == Some(s))
            && self
                .twinkle
                .is_none_or(|t| c.get_bool_or("has_twinkle", false) == t)
            && self
                .trail
                .is_none_or(|t| c.get_bool_or("has_trail", false) == t)
    }
}

/// `AttributeModifiersPredicate.EntryPredicate` on a modifier entry in its persistent form.
#[derive(Clone, Debug, PartialEq)]
pub struct ModifierTest {
    attribute: Option<IdSet>,
    id: Option<String>,
    amount: Bounds,
    operation: Option<String>,
    slot: Option<String>,
}

impl ModifierTest {
    fn parse(v: &Value) -> Res<ModifierTest> {
        let o = object(v)?;
        let s = |k: &str| -> Res<Option<String>> {
            Ok(o.get(k).map(string).transpose()?.map(str::to_owned))
        };
        Ok(ModifierTest {
            attribute: o.get("attribute").map(IdSet::parse).transpose()?,
            id: s("id")?.map(|i| qualify(&i).into_owned()),
            amount: Bounds::field(o, "amount")?,
            operation: s("operation")?,
            slot: s("slot")?,
        })
    }

    fn test(&self, e: &hybrid_nbt::Compound, world: &dyn World) -> bool {
        let s = |k: &str| e.get(k).and_then(hybrid_nbt::Tag::as_str);
        self.attribute.as_ref().is_none_or(|set| {
            s("type").is_some_and(|a| {
                set.contains(
                    names::enchantment_location_based_effect_type::ATTRIBUTE,
                    &qualify(a),
                    world,
                )
            })
        }) && self
            .id
            .as_deref()
            .is_none_or(|i| s("id").is_some_and(|id| is_identifier(i, id)))
            && self.amount.matches(match e.get("amount") {
                Some(hybrid_nbt::Tag::Double(d)) => *d,
                _ => 0.0,
            })
            && self
                .operation
                .as_deref()
                .is_none_or(|o| s("operation") == Some(o))
            && self
                .slot
                .as_deref()
                .is_none_or(|slot| s("slot").unwrap_or("any") == slot)
    }
}

/// `MobEffectsPredicate`: every listed effect is active and matches.
#[derive(Clone, Debug, PartialEq)]
pub struct MobEffectsPredicate(
    Vec<(
        hybrid_item::effect::MobEffect,
        [Bounds; 2],
        [Option<bool>; 2],
    )>,
);

impl MobEffectsPredicate {
    /// Parses `{"minecraft:speed": {"amplifier": .., "duration": .., "ambient": .., "visible": ..}}`.
    pub fn parse(v: &Value) -> Res<MobEffectsPredicate> {
        let mut out = Vec::new();
        for (name, p) in object(v)? {
            let effect = hybrid_item::effect::MobEffect::by_name(&qualify(name))
                .ok_or_else(|| format!("unknown effect {name}"))?;
            let p = object(p)?;
            out.push((
                effect,
                [
                    Bounds::field(p, "amplifier")?,
                    Bounds::field(p, "duration")?,
                ],
                [
                    p.get("ambient").and_then(Value::as_bool),
                    p.get("visible").and_then(Value::as_bool),
                ],
            ));
        }
        Ok(MobEffectsPredicate(out))
    }

    /// `test(instance)` (`Predicate<MobEffectInstance>`): the effect is listed and matches.
    fn test(&self, e: &EffectView) -> bool {
        self.0
            .iter()
            .find(|(effect, ..)| *effect == e.effect)
            .is_some_and(|(_, [amp, dur], [ambient, visible])| {
                amp.matches(f64::from(e.amplifier))
                    && dur.matches(f64::from(e.duration))
                    && ambient.is_none_or(|a| a == e.ambient)
                    && visible.is_none_or(|v| v == e.visible)
            })
    }

    /// `matches(activeEffects)`.
    pub fn matches(&self, effects: &[EffectView]) -> bool {
        self.0
            .iter()
            .all(|(effect, [amp, dur], [ambient, visible])| {
                effects
                    .iter()
                    .find(|e| e.effect == *effect)
                    .is_some_and(|e| {
                        amp.matches(f64::from(e.amplifier))
                            && dur.matches(f64::from(e.duration))
                            && ambient.is_none_or(|a| a == e.ambient)
                            && visible.is_none_or(|v| v == e.visible)
                    })
            })
    }
}

/// A damage source as `DamageSourcePredicate` sees it.
#[derive(Clone, Debug)]
pub struct DamageView {
    /// The damage type id.
    pub kind: String,
    /// The built-in damage type tag bits (`survival::damage::tag`).
    pub tags: u64,
    /// `getDirectEntity`.
    pub direct: Option<Box<EntityView<'static>>>,
    /// `getEntity`: the causing entity.
    pub cause: Option<Box<EntityView<'static>>>,
    /// `isDirect`: the direct entity is the causing entity.
    pub is_direct: bool,
    /// `getSourcePosition`.
    pub position: Option<Vec3>,
}

/// `DamageSourcePredicate`.
#[derive(Clone, Debug, PartialEq)]
pub struct DamageSourcePredicate {
    tags: Vec<(String, bool)>,
    direct: Option<EntityPredicate>,
    cause: Option<EntityPredicate>,
    is_direct: Option<bool>,
}

impl DamageSourcePredicate {
    /// Parses a damage source predicate.
    pub fn parse(v: &Value) -> Res<DamageSourcePredicate> {
        let o = object(v)?;
        let mut tags = Vec::new();
        for t in o
            .get("tags")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let t = object(t)?;
            let id = string(t.get("id").ok_or("tag without id")?)?;
            let expected = t
                .get("expected")
                .and_then(Value::as_bool)
                .ok_or("tag without expected")?;
            tags.push((qualify(id.trim_start_matches('#')).into_owned(), expected));
        }
        Ok(DamageSourcePredicate {
            tags,
            direct: o
                .get("direct_entity")
                .map(EntityPredicate::parse)
                .transpose()?,
            cause: o
                .get("source_entity")
                .map(EntityPredicate::parse)
                .transpose()?,
            is_direct: o.get("is_direct").and_then(Value::as_bool),
        })
    }

    /// `matches(level, position, source)`.
    pub fn matches(
        &self,
        data: Option<&crate::GameData>,
        source: &DamageView,
        world: &dyn World,
        origin: Vec3,
    ) -> bool {
        let entity = |p: &Option<EntityPredicate>, e: &Option<Box<EntityView<'static>>>| {
            p.as_ref().is_none_or(|p| {
                e.as_ref()
                    .is_some_and(|e| p.matches(data, e, world, Some(origin)))
            })
        };
        self.tags.iter().all(|(tag, expected)| {
            let has = match hybrid_item::damage::tag::NAMES
                .iter()
                .find(|(n, _)| *n == tag.as_str())
            {
                Some(&(_, bit)) => source.tags & bit != 0,
                None => world.in_tag(names::registry::DAMAGE_TYPE, tag, &source.kind),
            };
            has == *expected
        }) && entity(&self.direct, &source.direct)
            && entity(&self.cause, &source.cause)
            && self.is_direct.is_none_or(|d| d == source.is_direct)
    }
}

/// `DamagePredicate`.
#[derive(Clone, Debug, PartialEq)]
pub struct DamagePredicate {
    dealt: Bounds,
    taken: Bounds,
    source_entity: Option<EntityPredicate>,
    blocked: Option<bool>,
    kind: Option<DamageSourcePredicate>,
}

/// A damage event: the source, the original and the actual damage, and whether it was
/// blocked.
#[derive(Clone, Debug)]
pub struct DamageEvent {
    pub source: DamageView,
    pub dealt: f32,
    pub taken: f32,
    pub blocked: bool,
}

impl DamagePredicate {
    /// Parses a damage predicate.
    pub fn parse(v: &Value) -> Res<DamagePredicate> {
        let o = object(v)?;
        Ok(DamagePredicate {
            dealt: Bounds::field(o, "dealt")?,
            taken: Bounds::field(o, "taken")?,
            source_entity: o
                .get("source_entity")
                .map(EntityPredicate::parse)
                .transpose()?,
            blocked: o.get("blocked").and_then(Value::as_bool),
            kind: o
                .get("type")
                .map(DamageSourcePredicate::parse)
                .transpose()?,
        })
    }

    /// `matches(player, source, originalDamage, actualDamage, blocked)`.
    pub fn matches(
        &self,
        data: Option<&crate::GameData>,
        d: &DamageEvent,
        world: &dyn World,
        origin: Vec3,
    ) -> bool {
        self.dealt.matches(f64::from(d.dealt))
            && self.taken.matches(f64::from(d.taken))
            && self.source_entity.as_ref().is_none_or(|p| {
                d.source
                    .cause
                    .as_ref()
                    .is_some_and(|e| p.matches(data, e, world, Some(origin)))
            })
            && self.blocked.is_none_or(|b| b == d.blocked)
            && self
                .kind
                .as_ref()
                .is_none_or(|k| k.matches(data, &d.source, world, origin))
    }
}

/// One part of an `EntityPredicate`.
#[derive(Clone, Debug, PartialEq)]
enum EntityPart {
    Type(IdSet),
    Location(LocationPredicate),
    SteppingOn(LocationPredicate),
    Distance(DistancePredicate),
    Flags(Vec<(String, bool)>),
    /// Slot index into [`EntityView::equipment`] and the predicate.
    Equipment(Vec<(usize, ItemPredicate)>),
    Team(String),
    Player(Box<PlayerPart>),
    Vehicle(Box<EntityPredicate>),
    Passenger(Box<EntityPredicate>),
    Effects(MobEffectsPredicate),
    /// Exact entity components by name and expected value (normalised; `None`: a value that
    /// does not convert never matches).
    Components(Vec<(String, Option<hybrid_nbt::Tag>)>),
    /// `predicates`: partial component predicates.
    Predicates(Vec<SubPredicate>),
    /// `nbt`.
    Nbt(hybrid_nbt::Tag),
    /// `entity_tags`: any of, all of, none of.
    Tags([Option<Vec<String>>; 3]),
    /// `type_specific/lightning`: blocks set on fire, `entity_struck`.
    Lightning(Bounds, Option<Box<EntityPredicate>>),
    /// `movement`: x, y, z, speed, horizontal speed, vertical speed, fall distance.
    Movement([Bounds; 7]),
    /// `periodic_tick`.
    PeriodicTick(i32),
    /// `movement_affected_by`: the location of the block below that affects movement.
    MovementAffectedBy(LocationPredicate),
    /// `targeted_entity`.
    TargetedEntity(Box<EntityPredicate>),
    /// `type_specific/sheep`.
    Sheep(Option<bool>),
    /// `type_specific/cube_mob`.
    CubeMob(Bounds),
    /// `type_specific/raider`: `has_raid`, `is_captain`.
    Raider(bool, bool),
    /// `type_specific/fishing_hook`.
    FishingHook(Option<bool>),
    /// `slots`: slot ranges with their item predicate.
    Slots(Vec<(Vec<SlotRef>, ItemPredicate)>),
    Unsupported,
}

/// What a loot condition is tested against (`LootContext`).
#[derive(Clone, Copy)]
pub struct Context<'a> {
    pub world: &'a dyn World,
    /// `this`.
    pub this: Option<&'a EntityView<'a>>,
    /// `origin`.
    pub origin: Option<Vec3>,
    /// `block_state`.
    pub block_state: Option<BlockState>,
    /// `tool`.
    pub tool: Option<&'a ItemStack>,
}

impl std::fmt::Debug for Context<'_> {
    #[inline]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Context")
            .field("this", &self.this)
            .field("origin", &self.origin)
            .finish_non_exhaustive()
    }
}

/// A loot condition (`LootItemCondition`).
#[derive(Clone, Debug, PartialEq)]
pub enum Condition {
    /// `entity_properties` of `this`; without a predicate it needs the entity only.
    EntityProperties(Option<EntityPredicate>),
    /// `location_check`: the predicate at the origin moved by the offset.
    LocationCheck(Option<LocationPredicate>, [i32; 3]),
    /// `match_block` on the block state.
    MatchBlock(BlockPredicate),
    /// `match_tool`.
    MatchTool(Option<ItemPredicate>),
    AllOf(Vec<Condition>),
    AnyOf(Vec<Condition>),
    Inverted(Box<Condition>),
    /// A named predicate (`data/<ns>/predicate/<id>`), resolved when tested.
    Named(String),
    /// Another condition type, tested by the world in a loot context
    /// ([`World::loot_condition`]).
    Loot(Value),
    /// Other entity targets: never true.
    Unsupported,
}

impl Condition {
    /// Parses a condition holder: a named predicate or an inline condition.
    pub fn parse(v: &Value) -> Res<Condition> {
        if let Some(id) = v.as_str() {
            return Ok(Condition::Named(qualify(id).into_owned()));
        }
        let o = object(v)?;
        let kind = qualify(string(o.get("type").ok_or("condition without type")?)?);
        let list = |key: &str| -> Res<Vec<Condition>> {
            match o.get(key) {
                Some(Value::Array(items)) => items.iter().map(Condition::parse).collect(),
                _ => Err(format!("{key} is not a list")),
            }
        };
        Ok(match &*kind {
            names::loot_condition_type::ENTITY_PROPERTIES => {
                if o.get("entity").and_then(Value::as_str) != Some("this") {
                    return Ok(Condition::Unsupported);
                }
                Condition::EntityProperties(
                    o.get("predicate").map(EntityPredicate::parse).transpose()?,
                )
            }
            names::loot_condition_type::LOCATION_CHECK => {
                let offset = |k: &str| {
                    o.get(k)
                        .map_or(Some(0), |v| v.as_i64().and_then(|v| i32::try_from(v).ok()))
                        .ok_or_else(|| format!("{k} is not an int"))
                };
                Condition::LocationCheck(
                    o.get("predicate")
                        .map(LocationPredicate::parse)
                        .transpose()?,
                    [offset("offsetX")?, offset("offsetY")?, offset("offsetZ")?],
                )
            }
            names::loot_condition_type::MATCH_BLOCK => {
                Condition::MatchBlock(BlockPredicate::parse(o)?)
            }
            names::loot_condition_type::MATCH_TOOL => {
                Condition::MatchTool(o.get("predicate").map(ItemPredicate::parse).transpose()?)
            }
            names::loot_condition_type::ALL_OF => Condition::AllOf(list("terms")?),
            names::loot_condition_type::ANY_OF => Condition::AnyOf(list("terms")?),
            // The inversion of what is not evaluated is not evaluated either.
            names::loot_condition_type::INVERTED => {
                let term = Condition::parse(o.get("term").ok_or("no term")?)?;
                if term.is_supported() {
                    Condition::Inverted(Box::new(term))
                } else {
                    Condition::Unsupported
                }
            }
            _ => Condition::Loot(v.clone()),
        })
    }

    /// A named predicate: its JSON parsed as a condition (a list is `all_of`) and tested; false
    /// for an unknown one or a cycle.
    fn test_named(game_data: Option<&crate::GameData>, id: &str, ctx: &Context<'_>) -> bool {
        thread_local! {
            static DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
        }
        let Some(data) = game_data else {
            return false;
        };
        let Some(json) = data.loot.predicate_json(id) else {
            return false;
        };
        let condition = match json {
            Value::Array(list) => list
                .iter()
                .map(Condition::parse)
                .collect::<Res<Vec<_>>>()
                .map(Condition::AllOf),
            v => Condition::parse(v),
        };
        let Ok(condition) = condition else {
            return false;
        };
        let depth = DEPTH.get();
        if depth >= 64 {
            return false;
        }
        DEPTH.set(depth.saturating_add(1));
        let r = condition.test(game_data, ctx);
        DEPTH.set(depth);
        r
    }

    /// Whether every part is evaluated (no [`Condition::Unsupported`] or unsupported
    /// predicate part inside).
    fn is_supported(&self) -> bool {
        match self {
            Condition::EntityProperties(p) => p.as_ref().is_none_or(EntityPredicate::is_supported),
            Condition::LocationCheck(p, _) => {
                p.as_ref().is_none_or(LocationPredicate::is_supported)
            }
            Condition::MatchBlock(p) => p.supported,
            Condition::MatchTool(p) => p.as_ref().is_none_or(ItemPredicate::is_supported),
            Condition::AllOf(terms) | Condition::AnyOf(terms) => {
                terms.iter().all(Condition::is_supported)
            }
            Condition::Inverted(term) => term.is_supported(),
            Condition::Named(_) | Condition::Loot(_) => true,
            Condition::Unsupported => false,
        }
    }

    /// `test(context)`: conditions that need a missing parameter are false.
    pub fn test(&self, data: Option<&crate::GameData>, ctx: &Context<'_>) -> bool {
        match self {
            Condition::EntityProperties(p) => ctx.this.is_some_and(|e| {
                p.as_ref()
                    .is_none_or(|p| p.matches(data, e, ctx.world, ctx.origin))
            }),
            Condition::LocationCheck(p, [dx, dy, dz]) => ctx.origin.is_some_and(|o| {
                p.as_ref().is_none_or(|p| {
                    let at = Vec3::new(
                        o.x + f64::from(*dx),
                        o.y + f64::from(*dy),
                        o.z + f64::from(*dz),
                    );
                    p.matches(data, ctx.world, at)
                })
            }),
            Condition::MatchBlock(p) => ctx
                .block_state
                .is_some_and(|s| p.matches_state(s, ctx.world)),
            Condition::MatchTool(p) => ctx
                .tool
                .is_some_and(|t| p.as_ref().is_none_or(|p| p.test(data, t, ctx.world))),
            Condition::AllOf(terms) => terms.iter().all(|t| t.test(data, ctx)),
            Condition::AnyOf(terms) => terms.iter().any(|t| t.test(data, ctx)),
            Condition::Inverted(term) => !term.test(data, ctx),
            Condition::Named(id) => Self::test_named(data, id, ctx),
            Condition::Loot(v) => ctx.world.loot_condition(v, ctx.origin),
            Condition::Unsupported => false,
        }
    }
}

/// `blocks`/`state` of `enter_block`.
#[inline]
pub fn block_matches(
    blocks: Option<&IdSet>,
    state_matcher: Option<&StateMatcher>,
    state: BlockState,
    world: &dyn World,
) -> bool {
    let block: BlockId = state.block();
    blocks.is_none_or(|b| b.contains(names::registry::BLOCK, block.name(), world))
        && state_matcher.is_none_or(|s| s.matches(state))
}

/// The world as a lock's item predicate sees it: tags of the loaded data packs only.
#[derive(Debug)]
pub struct LockWorld<'a>(pub Option<&'a crate::GameData>);

impl World for LockWorld<'_> {
    #[inline]
    fn dimension(&self) -> &'static str {
        ""
    }
    #[inline]
    fn block(&self, _: BlockPos) -> Option<hybrid_data::block::BlockState> {
        None
    }
    #[inline]
    fn biome(&self, _: BlockPos) -> Option<String> {
        None
    }
    fn in_tag(&self, registry: &str, tag: &str, id: &str) -> bool {
        let Some(data) = self.0 else {
            return false;
        };
        if registry == names::registry::ITEM {
            return hybrid_data::registry::ITEM
                .id(id)
                .is_some_and(|item| data.item_in_tag(item, tag));
        }
        let entry = data.holder_set(registry, id);
        data.registry_tags
            .get(registry)
            .and_then(|t| t.get(tag))
            .is_some_and(|ids| entry.iter().any(|e| ids.contains(e)))
    }
}

#[cfg(test)]
mod tests;
