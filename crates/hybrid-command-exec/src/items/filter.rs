//! Item predicates of commands and `/clear`.

use super::super::Env;
use super::super::dispatch;
use super::super::source::CommandSource;
use super::super::tracker::Tracker;
use super::{error, on_player, sync_inventory, targets, unsupported};
use hybrid_command::error::CommandError;
use hybrid_command::{Arg as ErrArg, Args, GameValue, ItemPredicateArg, ItemTest, ResourceOrTag};
use hybrid_data::names;
use hybrid_data::registry::{DATA_COMPONENT_TYPE, HolderSetRef, ITEM, qualify};
use hybrid_game::entities::Entities;
use hybrid_game::inventory::SADDLE;
use hybrid_game::item::{self, ItemStack};
use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::codec::Reader;
use hybrid_protocol::components::ids as component_ids;
use hybrid_protocol::text::{Arg, Component};
use hybrid_world::entity::EntityId;

/// An item predicate argument (`ItemPredicateArgument`): the items it accepts (`None`: all)
/// and its component tests, every group needing one matching alternative.
#[derive(Clone, Debug, Default)]
pub struct ItemFilter {
    items: Option<Vec<u16>>,
    tests: Vec<Vec<ItemCheck>>,
}

/// One resolved component test.
#[derive(Clone, Debug)]
enum ItemCheck {
    /// The `count` pseudo component and predicate.
    Count(IntBounds),
    /// `component`: the component is present.
    Has(u16),
    /// `component=value`: the component's wire value equals the value's.
    Equals(u16, Box<[u8]>),
    /// `damage~{durability, damage}`.
    Damage(IntBounds, IntBounds),
    /// `custom_data~{...}`: `compareNbt` against the stack's custom data.
    CustomData(Compound),
    /// `enchantments~[...]`: each entry finds an enchantment (ids, levels).
    Enchantments(Vec<(Option<Vec<u32>>, IntBounds)>),
    /// The other predicate types: Vanilla's full item predicate with the registry tags.
    Full(
        Box<hybrid_game::advancements::predicate::ItemPredicate>,
        std::sync::Arc<crate::systems::RegistryTags>,
    ),
    Not(Box<ItemCheck>),
}

/// The registry tags as the full item predicates read them (no level).
struct TagWorld<'a>(&'a crate::systems::RegistryTags);

impl hybrid_game::advancements::predicate::World for TagWorld<'_> {
    fn dimension(&self) -> &'static str {
        ""
    }

    fn block(&self, _pos: hybrid_base::BlockPos) -> Option<hybrid_data::block::BlockState> {
        None
    }

    fn biome(&self, _pos: hybrid_base::BlockPos) -> Option<String> {
        None
    }

    fn in_tag(&self, registry: &str, tag: &str, id: &str) -> bool {
        self.0
            .get(registry)
            .and_then(|t| t.get(tag))
            .is_some_and(|e| e.iter().any(|e| e == id))
    }
}

/// `MinMaxBounds.Ints`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct IntBounds {
    min: Option<i64>,
    max: Option<i64>,
}

impl IntBounds {
    fn any(self) -> bool {
        self == IntBounds::default()
    }

    fn matches(self, v: i64) -> bool {
        self.min.is_none_or(|m| v >= m) && self.max.is_none_or(|m| v <= m)
    }
}

fn tag_int(tag: &Tag) -> Option<i64> {
    Some(match tag {
        Tag::Byte(v) => i64::from(*v),
        Tag::Short(v) => i64::from(*v),
        Tag::Int(v) => i64::from(*v),
        Tag::Long(v) => *v,
        _ => return None,
    })
}

/// `MinMaxBounds.Ints.CODEC`: a number or `{min, max}`.
fn int_bounds(tag: &Tag) -> Option<IntBounds> {
    if let Some(v) = tag_int(tag) {
        return Some(IntBounds {
            min: Some(v),
            max: Some(v),
        });
    }
    let Tag::Compound(c) = tag else {
        return None;
    };
    let field = |k: &str| c.get(k).map(|t| tag_int(t).ok_or(())).transpose();
    Some(IntBounds {
        min: field("min").ok()?,
        max: field("max").ok()?,
    })
}

fn malformed(kind: &str, name: &str) -> CommandError {
    error(
        if kind == "component" {
            "arguments.item.component.malformed"
        } else {
            "arguments.item.predicate.malformed"
        },
        vec![
            ErrArg::Str(name.to_owned()),
            ErrArg::Str("invalid value".to_owned()),
        ],
    )
}

/// A persistent component type by name.
fn component_type(name: &str) -> Result<u16, CommandError> {
    hybrid_protocol::components_nbt::type_by_name(name)
        .filter(|&t| !hybrid_protocol::components_nbt::is_transient(t))
        .ok_or_else(|| {
            error(
                "arguments.item.component.unknown",
                vec![ErrArg::Str(name.to_owned())],
            )
        })
}

/// The enchantment ids of a holder set (an id, `#tag` or a list).
fn enchantment_set(tag: &Tag, env: &Env<'_>) -> Option<Vec<u32>> {
    let data = env.level.game_data()?;
    let id = |name: &str| data.enchantment_id(&qualify(name));
    match tag {
        Tag::String(s) => match HolderSetRef::parse(s) {
            HolderSetRef::Tag(t) => Some(
                env.global
                    .systems
                    .game
                    .tags()
                    .get(names::registry::ENCHANTMENT)
                    .and_then(|tags| tags.get(&*t))
                    .map(|members| members.iter().filter_map(|m| id(m)).collect())
                    .unwrap_or_default(),
            ),
            HolderSetRef::Id(name) => Some(vec![id(&name)?]),
        },
        Tag::List(l) => {
            l.0.iter()
                .map(|t| match t {
                    Tag::String(s) => id(s),
                    _ => None,
                })
                .collect()
        }
        _ => None,
    }
}

fn check(test: &ItemTest, env: &Env<'_>) -> Result<ItemCheck, CommandError> {
    Ok(match test {
        ItemTest::Not(t) => ItemCheck::Not(Box::new(check(t, env)?)),
        ItemTest::Has(name) if qualify(name) == names::worldgen::placement_modifier_type::COUNT => {
            ItemCheck::Count(IntBounds::default())
        }
        ItemTest::Has(name) => ItemCheck::Has(component_type(&qualify(name))?),
        ItemTest::Equals(name, value) => {
            let name = qualify(name);
            if name == names::worldgen::placement_modifier_type::COUNT {
                ItemCheck::Count(int_bounds(value).ok_or_else(|| malformed("component", &name))?)
            } else {
                let t = component_type(&name)?;
                let wire = hybrid_item::item_nbt::component_from_nbt(t, value)
                    .ok_or_else(|| malformed("component", &name))?;
                ItemCheck::Equals(t, wire)
            }
        }
        ItemTest::Matches(name, value) => {
            let name = qualify(name).into_owned();
            let bad = || malformed("predicate", &name);
            match name.as_str() {
                names::worldgen::placement_modifier_type::COUNT => {
                    ItemCheck::Count(int_bounds(value).ok_or_else(bad)?)
                }
                names::data_component_type::DAMAGE => {
                    let Tag::Compound(c) = value else {
                        return Err(bad());
                    };
                    let field = |k: &str| c.get(k).map_or(Some(IntBounds::default()), int_bounds);
                    ItemCheck::Damage(
                        field("durability").ok_or_else(bad)?,
                        field("damage").ok_or_else(bad)?,
                    )
                }
                names::data_component_type::CUSTOM_DATA => ItemCheck::CustomData(match value {
                    Tag::Compound(c) => c.clone(),
                    Tag::String(s) => hybrid_nbt::snbt::parse_compound(s).map_err(|_| bad())?,
                    _ => return Err(bad()),
                }),
                names::data_component_type::ENCHANTMENTS => {
                    let Tag::List(list) = value else {
                        return Err(bad());
                    };
                    let mut entries = Vec::new();
                    for e in &list.0 {
                        let Tag::Compound(c) = e else {
                            return Err(bad());
                        };
                        let set = match c.get("enchantments") {
                            Some(t) => Some(enchantment_set(t, env).ok_or_else(bad)?),
                            None => None,
                        };
                        let levels = c
                            .get("levels")
                            .map_or(Some(IntBounds::default()), int_bounds)
                            .ok_or_else(bad)?;
                        entries.push((set, levels));
                    }
                    ItemCheck::Enchantments(entries)
                }
                // The other predicate types are not supported yet.
                names::data_component_type::STORED_ENCHANTMENTS
                | names::data_component_type::POTION_CONTENTS
                | names::data_component_type::CONTAINER
                | names::data_component_type::BUNDLE_CONTENTS
                | names::data_component_type::FIREWORK_EXPLOSION
                | names::data_component_type::FIREWORKS
                | names::data_component_type::WRITABLE_BOOK_CONTENT
                | names::data_component_type::WRITTEN_BOOK_CONTENT
                | names::data_component_type::ATTRIBUTE_MODIFIERS
                | names::data_component_type::TRIM
                | names::data_component_type::JUKEBOX_PLAYABLE
                | names::data_component_type::VILLAGER_VARIANT => {
                    let json = serde_json::json!({
                        "predicates": { name.as_str(): crate::nbt_json::nbt_to_json(value) }
                    });
                    let p = hybrid_game::advancements::predicate::ItemPredicate::parse(&json)
                        .map_err(|_| bad())?;
                    if !p.is_supported() {
                        return Err(unsupported(&format!("item predicate {name}")));
                    }
                    ItemCheck::Full(Box::new(p), env.global.systems.game.tags())
                }
                // A component without a predicate type: its existence (`Unit`, `{}`).
                _ => {
                    let t =
                        hybrid_protocol::components_nbt::type_by_name(&name).ok_or_else(|| {
                            error(
                                "arguments.item.predicate.unknown",
                                vec![ErrArg::Str(name.clone())],
                            )
                        })?;
                    if !matches!(value, Tag::Compound(c) if c.is_empty()) {
                        return Err(bad());
                    }
                    ItemCheck::Has(t)
                }
            }
        }
    })
}

/// The effective wire value of a component: the patch, else the item's default.
pub fn effective_component(stack: &ItemStack, type_id: u16) -> Option<Box<[u8]>> {
    hybrid_item::item_nbt::effective_component(stack, type_id).map(|v| v.into_owned().into())
}

impl ItemCheck {
    fn matches(&self, data: Option<&hybrid_gamedata::GameData>, stack: &ItemStack) -> bool {
        match self {
            ItemCheck::Not(t) => !t.matches(data, stack),
            ItemCheck::Count(b) => b.matches(i64::from(stack.count)),
            ItemCheck::Full(p, tags) => p.test(data, stack, &TagWorld(tags)),
            ItemCheck::Has(t) => effective_component(stack, *t).is_some(),
            ItemCheck::Equals(t, wire) => {
                effective_component(stack, *t).is_some_and(|v| v == *wire)
            }
            ItemCheck::Damage(durability, damage) => {
                let Some(d) = effective_component(stack, component_ids::DAMAGE)
                    .and_then(|v| Reader::new(&v).varint().ok())
                else {
                    return false;
                };
                let max = item::max_damage(stack);
                durability.matches(i64::from(max) - i64::from(d)) && damage.matches(i64::from(d))
            }
            ItemCheck::CustomData(expected) => {
                let actual = DATA_COMPONENT_TYPE
                    .id(names::data_component_type::CUSTOM_DATA)
                    .and_then(|t| Some((t, stack.component(t)?)))
                    .and_then(|(t, v)| hybrid_item::item_nbt::component_to_nbt(t, v));
                let empty = Compound::new();
                let actual = match &actual {
                    Some(Tag::Compound(c)) => c,
                    _ => &empty,
                };
                super::super::nbt_ops::compound_matches(expected, actual)
            }
            ItemCheck::Enchantments(entries) => {
                let present = item::enchantments(stack);
                entries.iter().all(|(set, levels)| match set {
                    // `EnchantmentPredicate.containedIn`.
                    Some(ids) => ids.iter().any(|id| {
                        present
                            .iter()
                            .find(|(e, _)| e == id)
                            .is_some_and(|&(_, level)| {
                                level != 0 && levels.matches(i64::from(level))
                            })
                    }),
                    None if !levels.any() => present
                        .iter()
                        .any(|&(_, level)| levels.matches(i64::from(level))),
                    None => !present.is_empty(),
                })
            }
        }
    }
}

impl ItemFilter {
    /// Whether a non-empty stack matches.
    pub fn matches(&self, data: Option<&hybrid_gamedata::GameData>, stack: &ItemStack) -> bool {
        !stack.is_empty()
            && self.items.as_ref().is_none_or(|a| a.contains(&stack.item))
            && self
                .tests
                .iter()
                .all(|group| group.iter().any(|t| t.matches(data, stack)))
    }
}

/// [`ItemFilter`] of the item predicate argument `item`.
fn accepted_items(args: &Args, env: &Env<'_>) -> Result<ItemFilter, CommandError> {
    accepted_items_of(args, "item", env)
}

/// [`ItemFilter`] of the item predicate argument `name` (all items without one).
pub fn accepted_items_of(
    args: &Args,
    name: &str,
    env: &Env<'_>,
) -> Result<ItemFilter, CommandError> {
    let Some(GameValue::ItemPredicate(predicate)) = args.game(name) else {
        return Ok(ItemFilter::default());
    };
    let ItemPredicateArg { item, tests } = predicate.as_ref();
    let tests = tests
        .iter()
        .map(|group| group.iter().map(|t| check(t, env)).collect())
        .collect::<Result<_, _>>()?;
    let items = match item {
        None => None,
        Some(ResourceOrTag::Resource(id)) => Some(ITEM.id(id).into_iter().collect()),
        Some(ResourceOrTag::Tag(tag)) => Some(
            env.global
                .systems
                .game
                .tags()
                .get(names::registry::ITEM)
                .and_then(|t| t.get(tag))
                .map(|entries| entries.iter().filter_map(|e| ITEM.id(e)).collect())
                .unwrap_or_default(),
        ),
    };
    Ok(ItemFilter { items, tests })
}

/// `Inventory.clearOrCountMatchingItems`: the inventory, the crafting grid and the carried
/// stack; `max` < 0 removes all.
fn clear_player(
    data: Option<&hybrid_gamedata::GameData>,
    entities: &mut Entities,
    id: EntityId,
    accepted: &ItemFilter,
    counting: bool,
    max: i32,
) -> i32 {
    let Some(player) = entities.player_mut(id) else {
        return 0;
    };
    let mut count = 0i32;
    let mut take = |stack: &mut ItemStack| {
        if !accepted.matches(data, stack) {
            return;
        }
        if counting {
            count = count.saturating_add(stack.count);
            return;
        }
        let left = max.saturating_sub(count);
        let removed = if left < 0 {
            stack.count
        } else {
            left.min(stack.count)
        };
        stack.shrink(removed);
        count = count.saturating_add(removed);
    };
    let inventory = &mut player.inventory;
    for index in 0..=SADDLE {
        if let Some(stack) = inventory.get_mut(index) {
            take(stack);
        }
    }
    inventory.craft.iter_mut().for_each(&mut take);
    take(inventory.carried_mut());
    if !counting {
        sync_inventory(entities, id);
    }
    count
}

/// `/clear [<targets> [<item> [<maxCount>]]]`.
pub fn clear(args: &Args, source: &CommandSource, env: &mut Env<'_>) -> Result<i32, CommandError> {
    let players = if args.has("targets") {
        targets(args, "targets", source, env)?
    } else {
        if source.uuid().is_none() {
            return Err(error("permissions.requires.player", vec![]));
        }
        vec![dispatch::self_target(env, source)?]
    };
    let accepted = accepted_items(args, env)?;
    let max = args.int("maxCount").copied().unwrap_or(-1);
    let counting = max == 0;
    let mut tracker = Tracker::<Component>::default();
    for player in &players {
        let count = if let Some((mut level, id)) = env.target_level(player) {
            let level = &mut *level;
            let data = level.game_data_arc().cloned();
            clear_player(
                data.as_deref(),
                &mut level.entities,
                id,
                &accepted,
                counting,
                max,
            )
        } else {
            if !counting {
                let accepted = accepted.clone();
                on_player(env, player, move |level, id| {
                    let data = level.game_data_arc().cloned();
                    clear_player(
                        data.as_deref(),
                        &mut level.entities,
                        id,
                        &accepted,
                        false,
                        max,
                    );
                });
            }
            0
        };
        tracker.track(&player.display(env.global), count);
    }
    if tracker.total() == 0 {
        return Err(match tracker.pick(true) {
            (Some(player), _) => error(
                "clear.failed.single",
                vec![ErrArg::Component(Box::new(player.clone()))],
            ),
            (None, n) => error("clear.failed.multiple", vec![ErrArg::Int(n)]),
        });
    }
    let key = if counting { "test" } else { "success" };
    tracker.feedback(source, env, true, false, None, |one, n, total| match one {
        Some(player) => Component::translatable_args(
            format!("commands.clear.{key}.single"),
            vec![Arg::Int(total), Arg::from(player.clone())],
        ),
        None => Component::translatable_args(
            format!("commands.clear.{key}.multiple"),
            vec![Arg::Int(total), Arg::Int(n)],
        ),
    })
}

// --- item ---------------------------------------------------------------------------------------
