//! The world as the player handlers see it ([`PlayLevel`] over the world's [`Level`]), sounds
//! and crack progress of the tick, and the item entity tick.

use hybrid_data::names;
use std::collections::{HashMap, HashSet};

use hybrid_base::hash::FxHashSet;
use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::entity::ids as entity_ids;
use hybrid_data::registry::qualify;
use hybrid_datapack::LoadedPacks;
use hybrid_game::entities::Entities;
use hybrid_game::gameplay_actions::remove_cause;
use hybrid_game::item::{ItemStack, ToolTable};
use hybrid_game::item_entity;
use hybrid_game::level::Level;
use hybrid_game::loot::LootTables;
use hybrid_game::player::{PlayLevel, SoundSource};
use hybrid_gamedata::GameData;
use hybrid_world::entity::{EntityFlags, EntityId, EntityStore};

/// Builds the gameplay data from the loaded data packs and installs the registry sizes and
/// tags the protocol needs to validate client item stacks.
pub fn game_data(packs: Option<&LoadedPacks>) -> GameData {
    game_data_with(packs, Vec::new())
}

/// [`game_data`] with the recipes plugins added (id and recipe file JSON).
pub(crate) fn game_data_with(
    packs: Option<&LoadedPacks>,
    plugin_recipes: Vec<(String, serde_json::Value)>,
) -> GameData {
    let Some(packs) = packs else {
        return GameData::default();
    };
    // Loot tables and recipes are parsed on threads of their own meanwhile (#325).
    std::thread::scope(|scope| game_data_of(packs, plugin_recipes, scope))
}

/// [`game_data`] of loaded packs; parses on threads of `scope`.
fn game_data_of<'scope, 'env>(
    packs: &'env LoadedPacks,
    plugin_recipes: Vec<(String, serde_json::Value)>,
    scope: &'scope std::thread::Scope<'scope, 'env>,
) -> GameData {
    let loot = scope.spawn(|| LootTables::load(packs.roots()));
    let mut tools = ToolTable::new(&|tag| tag_ids(packs, names::registry::BLOCK, tag));
    let registry_tags = registry_tags(packs);
    let tags = hybrid_game::tags::GameTags::build(&registry_tags);
    let item_tags: HashMap<String, Vec<u16>> = tag_map(packs, names::registry::ITEM);
    let recipe_tags = item_tags.clone();
    let recipes = scope.spawn(move || {
        hybrid_game::recipe::Recipes::load_with(
            packs.roots(),
            &|tag| recipe_tags.get(tag).cloned(),
            &plugin_recipes,
        )
    });
    tools.set_block_tags(std::sync::Arc::clone(&tags.blocks));
    install_registry_info(packs);
    let block_transformers = block_transformers(packs);
    let trial_spawner_configs = trial_spawner_configs(packs);
    let instruments = instruments(packs);
    let painting_variants = painting_variants(packs);
    let recipes = recipes
        .join()
        .unwrap_or_else(|e| std::panic::resume_unwind(e));
    log::info!(
        "Loaded {} crafting, {} cooking, {} stonecutter and {} smithing recipes",
        recipes.crafting.len(),
        recipes.cooking.len(),
        recipes.stonecutting.len(),
        recipes.smithing.len()
    );
    let entries: Vec<(String, serde_json::Value)> = json_entries(packs, names::menu::ENCHANTMENT);
    let mut enchanting = hybrid_game::enchant::Enchanting::load(
        &entries,
        &|tag| item_tags.get(tag).cloned().unwrap_or_default(),
        &|tag| {
            packs
                .tag_ids(names::registry::ENCHANTMENT, tag)
                .unwrap_or_default()
        },
    );
    enchanting.set_trims(
        &registry_names(packs, names::registry::TRIM_MATERIAL),
        &registry_names(packs, names::registry::TRIM_PATTERN),
    );
    let jukebox_songs = jukebox_songs(packs);
    let banner_patterns = banner_patterns(packs);
    enchanting.set_providers(
        &json_entries(packs, names::registry::ENCHANTMENT_PROVIDER),
        &|tag| {
            packs
                .tag_ids(names::registry::ENCHANTMENT, tag)
                .unwrap_or_default()
        },
    );
    let variants =
        hybrid_game::mob::Variants::load(&|registry| json_entries(packs, registry), &|tag| {
            packs
                .tags(names::registry::WORLDGEN_STRUCTURE)
                .and_then(|t| t.get(tag))
                .cloned()
                .unwrap_or_default()
        });
    let environment = environment(packs);
    let mut loot = loot.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
    log::info!("Loaded {} loot tables", loot.len());
    loot.set_block_tags(std::sync::Arc::clone(&tags.blocks));
    let enchants = enchantments_of(packs, &loot);
    let trades = trades(packs, &loot);
    log::info!(
        "Loaded {} villager trades in {} trade sets",
        trades.trades.len(),
        trades.sets.len()
    );
    GameData {
        trades: std::sync::Arc::new(trades),
        tools,
        loot: std::sync::Arc::new(loot),
        tags,
        trial_spawner_configs,
        block_transformers,
        enchants,
        recipes: std::sync::Arc::new(recipes),
        enchanting: std::sync::Arc::new(enchanting),
        banner_patterns,
        registry_tags: std::sync::Arc::new(registry_tags),
        instruments,
        painting_variants,
        compostables: hybrid_game::block::load_providers(packs.roots()),
        jukebox_songs,
        variants: std::sync::Arc::new(variants),
        environment: std::sync::Arc::new(environment),
        sulfur_archetypes: std::sync::Arc::new(hybrid_game::mob::SulfurArchetypes::load(
            &json_entries(packs, names::registry::SULFUR_CUBE_ARCHETYPE),
        )),
    }
}

/// The numeric ids of a tag of a registry, those that fit a `u16`.
fn tag_ids(packs: &LoadedPacks, registry: &str, tag: &str) -> Vec<u16> {
    packs
        .tag_ids(registry, tag)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| u16::try_from(i).ok())
        .collect()
}

/// Every tag of `registry` with its [`tag_ids`].
fn tag_map(packs: &LoadedPacks, registry: &str) -> HashMap<String, Vec<u16>> {
    packs
        .tags(registry)
        .map(|tags| {
            tags.keys()
                .map(|t| (t.clone(), tag_ids(packs, registry, t)))
                .collect()
        })
        .unwrap_or_default()
}

/// The parsed enchantments, in registry order; `loot` has the predicates they refer to.
fn enchantments_of(packs: &LoadedPacks, loot: &LootTables) -> hybrid_game::enchant::Enchantments {
    hybrid_game::enchant::Enchantments::new(
        packs
            .registry(names::registry::ENCHANTMENT)
            .map(|r| {
                r.entries()
                    .iter()
                    .map(|e| {
                        let json = serde_json::from_str(e.json.get()).unwrap_or_default();
                        hybrid_game::enchant::Enchantment::parse(&e.id, &json, &|id| {
                            loot.predicate_json(id)
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
    )
}

/// Installs the registry sizes, names and tags the protocol validates client item stacks with.
fn install_registry_info(packs: &LoadedPacks) {
    let mut info = hybrid_protocol::item::RegistryInfo::default();
    for r in packs.registries() {
        info.sizes.insert(r.name.to_owned(), r.entries().len());
        info.names.insert(
            r.name.to_owned(),
            r.entries().iter().map(|e| e.id.clone()).collect(),
        );
    }
    for registry in packs.tagged_registries() {
        let tags: HashSet<String> = packs
            .tags(registry)
            .map(|t| t.keys().cloned().collect())
            .unwrap_or_default();
        info.tags.insert(registry.to_owned(), tags);
    }
    info.selector = Some(selector_parses);
    hybrid_protocol::item::install_registries(info);
}

/// Whether `pattern` is an entity selector, a name or a UUID and nothing else.
fn selector_parses(pattern: &str) -> bool {
    use hybrid_command::{Limits, reader::StringReader, selector::SelectorParser};
    let limits = Limits::default();
    let mut reader = StringReader::new(pattern);
    SelectorParser::new(&mut reader, true, &limits)
        .parse()
        .is_ok()
        && !reader.can_read()
}

/// The block transformers, with block state providers resolved from the registry.
fn block_transformers(packs: &LoadedPacks) -> hybrid_game::block::transformer::BlockTransformers {
    let providers = packs.registry(names::registry::WORLDGEN_BLOCK_STATE_PROVIDER);
    let resolve = |id: &str| -> Option<serde_json::Value> {
        let id = qualify(id);
        let e = providers?.entries().iter().find(|e| e.id == *id)?;
        serde_json::from_str(e.json.get()).ok()
    };
    hybrid_game::block::transformer::BlockTransformers::parse(
        packs
            .registry(names::registry::BLOCK_TRANSFORMER)
            .into_iter()
            .flat_map(hybrid_datapack::DynamicRegistry::entries)
            .filter_map(|e| Some((e.id.as_str(), serde_json::from_str(e.json.get()).ok()?))),
        &resolve,
    )
}

/// The trial spawner configurations by id.
fn trial_spawner_configs(packs: &LoadedPacks) -> hybrid_game::block::TrialConfigs {
    packs
        .registry(names::registry::TRIAL_SPAWNER)
        .map(|r| {
            r.entries()
                .iter()
                .filter_map(|e| {
                    let json = serde_json::from_str::<serde_json::Value>(e.json.get()).ok()?;
                    Some((
                        e.id.clone(),
                        hybrid_game::block::TrialConfig::from_json(&json),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The instruments in registry order.
fn instruments(packs: &LoadedPacks) -> Vec<hybrid_game::player::Instrument> {
    packs
        .registry(names::registry::INSTRUMENT)
        .map(|r| {
            r.entries()
                .iter()
                .map(|e| {
                    serde_json::from_str::<serde_json::Value>(e.json.get())
                        .ok()
                        .and_then(|json| hybrid_game::player::Instrument::from_json(&json))
                        .unwrap_or(hybrid_game::player::Instrument {
                            sound: String::new(),
                            use_duration: 0.0,
                            range: 0.0,
                            durability_damage: 0,
                        })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Width and height of each painting variant in registry order.
fn painting_variants(packs: &LoadedPacks) -> Vec<(i32, i32)> {
    packs
        .registry(names::registry::PAINTING_VARIANT)
        .map(|r| {
            r.entries()
                .iter()
                .map(|e| {
                    let json = serde_json::from_str::<serde_json::Value>(e.json.get()).ok();
                    let get = |k: &str| {
                        json.as_ref()
                            .and_then(|j| j.get(k))
                            .and_then(serde_json::Value::as_i64)
                            .and_then(|v| i32::try_from(v).ok())
                            .unwrap_or(1)
                    };
                    (get("width"), get("height"))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The entry ids of `registry` in registry order.
fn registry_names(packs: &LoadedPacks, registry: &str) -> Vec<String> {
    packs
        .registry(registry)
        .map(|r| r.entries().iter().map(|e| e.id.clone()).collect())
        .unwrap_or_default()
}

/// The jukebox songs in registry order.
fn jukebox_songs(packs: &LoadedPacks) -> Vec<hybrid_game::block::JukeboxSong> {
    packs
        .registry(names::registry::JUKEBOX_SONG)
        .map(|r| {
            r.entries()
                .iter()
                .map(|e| {
                    let json =
                        serde_json::from_str::<serde_json::Value>(e.json.get()).unwrap_or_default();
                    hybrid_game::block::JukeboxSong::from_json(&e.id, &json)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The banner pattern names and tags.
fn banner_patterns(packs: &LoadedPacks) -> hybrid_game::menu::BannerPatterns {
    hybrid_game::menu::BannerPatterns {
        names: registry_names(packs, names::registry::BANNER_PATTERN),
        tags: packs
            .tags(names::registry::BANNER_PATTERN)
            .map(|tags| {
                tags.keys()
                    .map(|t| {
                        let ids = packs
                            .tag_ids(names::registry::BANNER_PATTERN, t)
                            .unwrap_or_default();
                        (t.clone(), ids)
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// The tags of every tagged registry, with their numeric ids.
fn registry_tags(packs: &LoadedPacks) -> HashMap<String, HashMap<String, Vec<u32>>> {
    packs
        .tagged_registries()
        .map(|registry| {
            let tags = packs
                .tags(registry)
                .map(|tags| {
                    tags.keys()
                        .map(|t| (t.clone(), packs.tag_ids(registry, t).unwrap_or_default()))
                        .collect()
                })
                .unwrap_or_default();
            (registry.to_owned(), tags)
        })
        .collect()
}

/// The entries of `registry` in registry order with their JSON (`null` if it does not parse).
fn json_entries(packs: &LoadedPacks, registry: &str) -> Vec<(String, serde_json::Value)> {
    packs
        .registry(registry)
        .map(|r| {
            r.entries()
                .iter()
                .map(|e| {
                    let json = serde_json::from_str(e.json.get()).unwrap_or_default();
                    (e.id.clone(), json)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The environment attributes of the dimension types, biomes and timelines.
fn environment(packs: &LoadedPacks) -> hybrid_gamedata::environment::EnvironmentAttributes {
    let clocks = json_entries(packs, names::registry::WORLD_CLOCK);
    let (dimension_types, biomes, timelines) = (
        json_entries(packs, names::registry::DIMENSION_TYPE),
        json_entries(packs, names::registry::WORLDGEN_BIOME),
        json_entries(packs, names::registry::TIMELINE),
    );
    hybrid_gamedata::environment::EnvironmentAttributes::load(
        dimension_types.iter().map(|(id, v)| (id.as_str(), v)),
        biomes.iter().map(|(id, v)| (id.as_str(), v)),
        timelines.iter().filter_map(|(id, v)| {
            let clock = v.get("clock")?.as_str()?;
            let index = clocks.iter().position(|(c, _)| c == clock)?;
            Some((id.as_str(), v, index))
        }),
        &|tag| {
            packs
                .tags(names::registry::TIMELINE)
                .and_then(|t| t.get(tag))
                .cloned()
                .unwrap_or_default()
        },
    )
}

/// The villager trades and trade sets.
fn trades(packs: &LoadedPacks, loot: &LootTables) -> hybrid_gamedata::trading::data::TradeData {
    hybrid_gamedata::trading::data::TradeData::load(
        &json_entries(packs, names::registry::VILLAGER_TRADE),
        &json_entries(packs, names::registry::TRADE_SET),
        &|tag| {
            packs
                .tag_ids(names::registry::VILLAGER_TRADE, tag)
                .unwrap_or_default()
        },
        &|id| {
            packs
                .registry(names::registry::VILLAGER_TRADE)
                .and_then(|r| r.id_of(id))
                .and_then(|i| u32::try_from(i).ok())
        },
        Some(loot),
    )
}

/// [`PlayLevel`] over a world's [`Level`] while its players are handled.
#[allow(
    missing_debug_implementations,
    reason = "a short-lived bundle of borrows; nothing to debug-print"
)]
pub struct WorldLevel<'a> {
    pub level: &'a mut Level,
    /// Players in spectator mode (they never block building).
    pub spectators: &'a FxHashSet<EntityId>,
    /// The acting player with its current box (its stored position may lag behind).
    pub actor: Option<(EntityId, Aabb)>,
    /// The world's dimension.
    pub dimension: &'a str,
}

impl PlayLevel for WorldLevel<'_> {
    fn spectators(&self) -> Vec<EntityId> {
        self.spectators.iter().copied().collect()
    }

    fn level_mut(&mut self) -> Option<&mut Level> {
        Some(self.level)
    }

    fn hook_world(&self) -> hybrid_game::hooks::HookWorld<'_> {
        hybrid_game::hooks::HookWorld::of(self.level)
    }

    fn level(&self) -> Option<&Level> {
        Some(self.level)
    }

    fn seeds(&self) -> &hybrid_game::seeds::Seeds {
        &self.level.seeds
    }

    fn dimension(&self) -> &str {
        self.dimension
    }

    fn block(&self, pos: BlockPos) -> BlockState {
        self.level.block(pos)
    }

    fn lights_portal(&self, pos: BlockPos, forward: hybrid_base::Direction) -> bool {
        hybrid_game::block::lights_portal(self.level, pos, forward)
    }

    fn end_portal_frame_filled(&mut self, pos: BlockPos) {
        use hybrid_game::block;
        self.level
            .update_neighbour_for_output_signal(pos, hybrid_data::block::ids::END_PORTAL_FRAME);
        self.level.level_event(None, 1503, pos, 0);
        if let Some(corner) = block::find_end_portal(self.level, pos) {
            block::open_end_portal(self.level, corner);
        }
    }

    fn is_loaded(&self, pos: BlockPos) -> bool {
        self.level.is_loaded(pos)
    }

    fn within_border(&self, pos: BlockPos) -> bool {
        self.level.border.is_block_within_bounds(pos)
    }

    fn min_y(&self) -> i32 {
        self.level.min_y()
    }

    fn max_y(&self) -> i32 {
        self.level.max_y()
    }

    fn set_block(&mut self, pos: BlockPos, state: BlockState, update_flags: u32) -> bool {
        self.level.set_block(pos, state, update_flags)
    }

    fn level_event(&mut self, except: Option<i32>, event: i32, pos: BlockPos, data: i32) {
        // The handlers only ever exclude the acting player.
        let source = except.and(self.actor.map(|(id, _)| id));
        self.level.level_event(source, event, pos, data);
    }

    fn destroy_progress(&mut self, breaker: i32, pos: BlockPos, progress: i32) {
        // The breaker is the acting player: it does not get its own crack.
        let except = self.actor.map(|(id, _)| id);
        self.level
            .destroy_block_progress(breaker, except, pos, progress);
    }

    fn play_sound(
        &mut self,
        except: Option<i32>,
        pos: Vec3,
        sound: u16,
        source: SoundSource,
        volume: f32,
        pitch: f32,
    ) {
        if sound == hybrid_data::block::NO_SOUND {
            return;
        }
        // `Level.playSound` seeds from `threadSafeRandom`, never from the level random.
        let seed = hybrid_game::survival::sound_seed(&self.level.seeds);
        // The handlers only ever exclude the acting player.
        let except = except.and(self.actor.map(|(id, _)| id));
        #[allow(clippy::as_conversions, reason = "the enum's wire ordinal")]
        let source = source as u8;
        self.level.play_seeded_sound(
            except, pos.x, pos.y, pos.z, sound, source, volume, pitch, seed,
        );
    }

    fn spawn_item(
        &mut self,
        pos: Vec3,
        stack: ItemStack,
        velocity: Vec3,
        pickup_delay: i16,
        thrower: Option<u128>,
    ) {
        hybrid_game::block::spawn_item(self.level, pos, stack, velocity, pickup_delay, thrower);
    }

    fn placed_by(&mut self, pos: BlockPos, state: BlockState) {
        if hybrid_game::mob::is_wither_skull(state) {
            self.level.output().summon_checks.push(pos);
        }
    }

    fn game_event(
        &mut self,
        event: u16,
        pos: BlockPos,
        source: Option<hybrid_world::entity::EntityId>,
        affected: Option<BlockState>,
    ) {
        let context = hybrid_game::level::GameEventContext {
            source,
            affected,
            owner: None,
        };
        self.level.game_event_block(event, pos, context);
    }

    fn use_end_crystal(
        &mut self,
        on: BlockPos,
        placing: &hybrid_game::gameplay_actions::Placing<'_>,
    ) -> bool {
        // `new EndCrystal(...)`: the UUID comes from the new entity's own random, not the level's.
        let uuid = hybrid_game::seeds::new_entity_uuid(&self.level.seeds);
        hybrid_game::mob::use_end_crystal(self.level, uuid, on, placing)
    }

    fn act_as(&mut self, id: EntityId) {
        self.actor = self.level.entities.store.get(id).map(|e| (id, e.aabb()));
    }

    fn actor_moved(&mut self, pos: Vec3) {
        // `makeBoundingBox` at the new position with the player's dimensions (the pose changes
        // in the tick, not with a packet).
        if let Some((id, own)) = &mut self.actor
            && let Some(entity) = self.level.entities.store.get(*id)
        {
            *own = entity.dims().bounding_box(pos);
        }
    }

    fn is_unobstructed(&self, state: BlockState, pos: BlockPos) -> bool {
        // `ScaffoldingBlock.getCollisionShape` of a placement context is empty.
        if state.block() == hybrid_data::block::ids::SCAFFOLDING {
            return true;
        }
        let (dx, dy, dz) = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
        let store = &self.level.entities.store;
        for b in state.collision_shape() {
            let shape = Aabb::new(
                b[0] + dx,
                b[1] + dy,
                b[2] + dz,
                b[3] + dx,
                b[4] + dy,
                b[5] + dz,
            );
            if let Some((_, own)) = self.actor
                && own.intersects(&shape)
            {
                return false;
            }
            // Every entity that blocks building (`Level.isUnobstructed`), not only players.
            let mut blocked = false;
            store.for_each_in(&shape, false, |id| {
                let is_actor = self.actor.is_some_and(|(a, _)| a == id);
                if !is_actor
                    && !self.spectators.contains(&id)
                    && hybrid_game::block::blocks_building(self.level, id)
                {
                    blocked = true;
                }
            });
            if blocked {
                return false;
            }
        }
        true
    }

    fn random_float(&mut self) -> f32 {
        self.level.random().next_float()
    }

    fn random_double(&mut self) -> f64 {
        self.level.random().next_double()
    }

    fn random_gaussian(&mut self) -> f64 {
        self.level.random().next_gaussian()
    }

    fn random_boolean(&mut self) -> bool {
        self.level.random().next_boolean()
    }

    fn random_int(&mut self, bound: i32) -> i32 {
        self.level.random().next_int_bounded(bound.max(1))
    }

    fn random_sequences(
        &self,
    ) -> Option<std::sync::Arc<std::sync::Mutex<hybrid_game::random_sequences::RandomSequences>>>
    {
        Some(std::sync::Arc::clone(self.level.random_sequences()))
    }
}

/// A random version 4 UUID (`Mth.createInsecureUUID`).
pub(crate) fn is_item(store: &EntityStore, id: EntityId) -> bool {
    store.get(id).is_some_and(|e| e.kind() == entity_ids::ITEM)
}

/// The rules of item entities for [`tick_item`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemSettings {
    /// Ticks an item lies on the ground before it despawns (Vanilla 6000).
    pub lifetime: i16,
    /// Horizontal merge radius (Vanilla 0.5); vertically 0.5 less.
    pub merge_radius: f64,
    /// Ticks between the full ticks of an item lying still (Vanilla 1, every tick).
    pub idle_interval: u8,
}

/// Reused buffers of [`tick_item`].
#[derive(Debug, Default)]
pub struct ItemScratch {
    boxes: Vec<hybrid_base::Aabb>,
    solid: Vec<hybrid_base::Aabb>,
    near: Vec<EntityId>,
    gone: Vec<EntityId>,
    /// The item whose merge and ageing wait for [`finish_item`], with its merge rate.
    tail: Option<(EntityId, u32)>,
}

/// `ItemEntity.tick` of one item entity: movement, fluids, fire and lava, merging with its
/// neighbours, despawning. Draws from the item's own random. `level` is the item's level
/// (its entities are `entities`). Returns what fire, lava and water did to it: unless that
/// [`is_none`](item_entity::Burn::is_none), the caller passes it to
/// [`item_entity::burn_effects`] (game events, sounds, a destroyed item's removal) and then
/// calls [`finish_item`]: Vanilla merges and ages the item only after it landed and touched
/// the blocks (`applyEffectsFromBlocks`), so a merge must not remove it before those effects.
pub fn tick_item(
    entities: &mut Entities,
    level: &Level,
    id: EntityId,
    min_y: i32,
    settings: ItemSettings,
    scratch: &mut ItemScratch,
    fire: &item_entity::FireWorld<'_>,
) -> item_entity::Burn {
    let mut burn = item_entity::Burn::default();
    let lifetime = settings.lifetime;
    let view = level.view();
    let fluids = |aabb: Aabb| {
        let eye = Vec3::new(
            (aabb.min_x + aabb.max_x) / 2.0,
            aabb.min_y + f64::from(0.2125_f32),
            (aabb.min_z + aabb.max_z) / 2.0,
        );
        hybrid_game::mob::fluid_currents(level, fire.facts, aabb, eye)
    };
    scratch.gone.clear();
    scratch.tail = None;
    item_entity::solid_boxes(entities, id, &mut scratch.solid);
    let friction = entities.friction(id);
    let (store, kinds) = entities.split_kinds();
    let items = &mut kinds.items;
    let Some(entity) = store.get(id) else {
        return burn;
    };
    if entity.kind() != entity_ids::ITEM {
        return burn;
    }
    let row = entity.kind_row();
    burn.invulnerable = entity.flags().contains(EntityFlags::INVULNERABLE);
    let input = item_entity::TickInput {
        pos: entity.pos(),
        velocity: entity.velocity(),
        on_ground: entity.flags().contains(EntityFlags::ON_GROUND),
        network_id: entity.network_id().0,
        min_y,
        lifetime,
        fast_lava: level.settings.fast_lava,
        no_gravity: entity.flags().contains(EntityFlags::NO_GRAVITY),
        friction,
    };
    let Some(data) = items.get_mut(row) else {
        return burn;
    };
    if settings.idle_interval > 1 && idle(data, &input) {
        // `performance.items.idle-interval`: between its full ticks a resting item only ages.
        // The full ticks fall on Vanilla's move ticks of a resting item (every 4th by its
        // id) and on its merge ticks.
        let next = data.tick_count.wrapping_add(1);
        let nid = u32::from_ne_bytes(input.network_id.to_ne_bytes());
        if !next
            .wrapping_add(nid)
            .is_multiple_of(u32::from(settings.idle_interval))
            && !next.is_multiple_of(40)
        {
            data.tick_count = next;
            if data.pickup_delay > 0 && data.pickup_delay != item_entity::NEVER_PICK_UP {
                data.pickup_delay -= 1;
            }
            if item_entity::age_tick(data, lifetime) {
                despawn_item(entities, level, id);
            }
            return burn;
        }
    }
    let world = (&view as &dyn hybrid_game::mob::Blocks, &fluids as _, fire);
    let Some(ticked) = tick_data(entities, level, (id, row), input, scratch, world, &mut burn)
    else {
        return burn;
    };
    if ticked.discard {
        entities.despawn_in(Some(level), id, remove_cause::DISCARD);
        return item_entity::Burn::default();
    }
    let (store, kinds) = entities.split_kinds();
    let Some(data) = kinds.items.get_mut(row) else {
        return burn;
    };
    let rate = if ticked.moved_block { 2 } else { 40 };
    let merge = data.tick_count.is_multiple_of(rate) && data.is_mergable(lifetime);
    let on_fire = data.fire_ticks > 0;
    if let Some(mut e) = store.get_mut(id) {
        e.set_pos(ticked.pos);
        e.set_velocity(ticked.velocity);
        e.set_flags(EntityFlags::ON_GROUND, ticked.on_ground);
        if let Some((horizontal, vertical)) = ticked.collision {
            e.set_flags(EntityFlags::HORIZONTAL_COLLISION, horizontal);
            e.set_flags(EntityFlags::VERTICAL_COLLISION, vertical);
        }
        if ticked.needs_sync {
            e.set_flags(EntityFlags::HAS_IMPULSE, true);
        }
        if e.as_ref().flags().contains(EntityFlags::ON_FIRE) != on_fire {
            e.set_flags(EntityFlags::ON_FIRE, on_fire);
            e.mark_data_dirty();
        }
    }
    if burn.destroyed {
        return burn;
    }
    if burn.is_none() {
        merge_and_age(entities, level, id, merge, settings, scratch);
    } else {
        scratch.tail = Some((id, rate));
    }
    burn
}

/// The end of [`tick_item`] for an item whose tick had effects, after
/// [`item_entity::burn_effects`]: the merge with its neighbours, then `age++` and the lifetime.
pub fn finish_item(
    entities: &mut Entities,
    level: &Level,
    settings: ItemSettings,
    scratch: &mut ItemScratch,
) {
    let Some((id, rate)) = scratch.tail.take() else {
        return;
    };
    let Some(data) = entities.item(id) else {
        return;
    };
    let merge = data.tick_count.is_multiple_of(rate) && data.is_mergable(settings.lifetime);
    scratch.gone.clear();
    merge_and_age(entities, level, id, merge, settings, scratch);
}

/// `ItemEntity.tick` after the move: `mergeWithNeighbours` when `merge`, then `age++` and the
/// lifetime.
fn merge_and_age(
    entities: &mut Entities,
    level: &Level,
    id: EntityId,
    merge: bool,
    settings: ItemSettings,
    scratch: &mut ItemScratch,
) {
    let lifetime = settings.lifetime;
    if merge {
        merge_with_neighbours(
            entities,
            id,
            lifetime,
            settings.merge_radius,
            &mut scratch.near,
            &mut scratch.gone,
        );
    }
    for &gone in &scratch.gone {
        entities.despawn_in(Some(level), gone, remove_cause::MERGE);
    }
    // `age++` after the merge, then the lifetime.
    if !scratch.gone.contains(&id)
        && entities
            .item_mut(id)
            .is_some_and(|d| item_entity::age_tick(d, lifetime))
    {
        despawn_item(entities, level, id);
    }
}

/// [`item_entity::tick`] of the item `id` (kind row `row`) in `world` (its blocks, fluids and
/// fire); on a copy of its data where a plugin listens to its `EntityInsideBlockEvent`
/// ([`inside_copy`]), written back after. `None` when it has no data.
fn tick_data(
    entities: &mut Entities,
    level: &Level,
    (id, row): (EntityId, u32),
    input: item_entity::TickInput,
    scratch: &mut ItemScratch,
    (blocks, fluids, fire): ItemWorld<'_>,
    burn: &mut item_entity::Burn,
) -> Option<item_entity::Ticked> {
    let Some(mut own) = inside_copy(entities, level, id) else {
        let data = entities.split_kinds().1.items.get_mut(row)?;
        let solid = &scratch.solid;
        return Some(item_entity::tick(
            data,
            input,
            solid,
            blocks,
            fluids,
            fire,
            &mut scratch.boxes,
            burn,
        ));
    };
    let ticked = {
        let veto = hybrid_game::gameplay_actions::item_inside_veto(level, entities, id);
        let fire = item_entity::FireWorld {
            veto: veto.as_ref().map(|v| v as _),
            ..*fire
        };
        let solid = &scratch.solid;
        item_entity::tick(
            &mut own,
            input,
            solid,
            blocks,
            fluids,
            &fire,
            &mut scratch.boxes,
            burn,
        )
    };
    *entities.item_mut(id)? = own;
    Some(ticked)
}

/// What an item's tick reads of its world: blocks, fluids, fire.
type ItemWorld<'a> = (
    &'a dyn hybrid_game::mob::Blocks,
    &'a dyn Fn(Aabb) -> item_entity::Fluids,
    &'a item_entity::FireWorld<'a>,
);

/// A copy of the item `id`'s data for its tick where a plugin listens to its
/// `EntityInsideBlockEvent`: the tick changes the copy, so the handlers read the whole entities
/// ([`hybrid_game::gameplay_actions::item_inside_veto`]); the caller writes it back.
fn inside_copy(entities: &Entities, level: &Level, id: EntityId) -> Option<item_entity::ItemData> {
    let _veto = hybrid_game::gameplay_actions::item_inside_veto(level, entities, id)?;
    entities.item(id).cloned()
}

/// An item reached its lifetime: Bukkit's `ItemDespawnEvent`, cancelled its age starts again.
fn despawn_item(entities: &mut Entities, level: &Level, id: EntityId) {
    if hybrid_game::gameplay_events::item_despawn(entities, id) {
        entities.despawn_in(Some(level), id, remove_cause::DESPAWN);
    } else if let Some(d) = entities.item_mut(id) {
        d.age = 0;
    }
}

/// Whether an item lies still on the ground: not moving, burning, in water or stuck.
fn idle(data: &item_entity::ItemData, input: &item_entity::TickInput) -> bool {
    let v = input.velocity;
    data.tick_count > 0
        && input.on_ground
        && v.y <= 0.0
        && v.x * v.x + v.z * v.z <= f64::from(1.0e-5_f32)
        && data.fire_ticks <= 0
        && !data.in_water
        && !data.no_physics
        && data.stuck == Vec3::ZERO
        && !data.stack.is_empty()
}

/// `ItemEntity.teleport`: an item that arrived merges with its neighbours at once (when it
/// can be merged).
pub(crate) fn merge_after_teleport(level: &mut Level, id: EntityId, settings: ItemSettings) {
    let entities = &mut level.entities;
    if !entities
        .item(id)
        .is_some_and(|d| d.is_mergable(settings.lifetime))
    {
        return;
    }
    let mut near = Vec::new();
    let mut gone = Vec::new();
    merge_with_neighbours(
        entities,
        id,
        settings.lifetime,
        settings.merge_radius,
        &mut near,
        &mut gone,
    );
    for g in gone {
        level.despawn_for(g, remove_cause::MERGE);
    }
}

/// `ItemEntity.mergeWithNeighbours` within `radius` (Vanilla 0.5) horizontally and `radius`
/// minus 0.5 vertically.
fn merge_with_neighbours(
    entities: &mut Entities,
    id: EntityId,
    lifetime: i16,
    radius: f64,
    near: &mut Vec<EntityId>,
    gone: &mut Vec<EntityId>,
) {
    let Some(aabb) = entities.store.get(id).map(|e| e.aabb()) else {
        return;
    };
    near.clear();
    entities.store.for_each_in(
        &aabb.inflate(radius, radius - 0.5, radius),
        false,
        |other| {
            if other != id {
                near.push(other);
            }
        },
    );
    for &other in near.iter() {
        if gone.contains(&other) {
            continue;
        }
        let (Some(this), Some(that)) = (entities.item(id), entities.item(other)) else {
            continue;
        };
        if !that.is_mergable(lifetime) || !this.is_mergable(lifetime) {
            continue;
        }
        // `tryToMerge`.
        if this.target != that.target || !item_entity::are_mergable(&this.stack, &that.stack) {
            continue;
        }
        let (to, from) = if that.stack.count < this.stack.count {
            (id, other)
        } else {
            (other, id)
        };
        // Bukkit's `ItemMergeEvent`.
        if !hybrid_game::gameplay_events::merge(entities, from, to) {
            continue;
        }
        let Some(mut from_data) = entities.item(from).cloned() else {
            continue;
        };
        let Some(to_data) = entities.item_mut(to) else {
            continue;
        };
        *to_data.stack = item_entity::merge_stacks(&to_data.stack, &mut from_data.stack);
        to_data.pickup_delay = to_data.pickup_delay.max(from_data.pickup_delay);
        to_data.age = to_data.age.min(from_data.age);
        if let Some(mut e) = entities.store.get_mut(to) {
            e.mark_data_dirty();
        }
        if let Some(from_item) = entities.item_mut(from) {
            *from_item.stack = from_data.stack.clone();
        }
        if from_data.stack.is_empty() {
            gone.push(from);
            if from == id {
                break;
            }
        } else if let Some(mut e) = entities.store.get_mut(from) {
            e.mark_data_dirty();
        }
    }
}
