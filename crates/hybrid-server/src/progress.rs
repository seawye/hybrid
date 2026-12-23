//! Statistics and advancements of the players of a world, once per tick after their own tick:
//! the triggers of `ServerPlayer.tick` (`tick`, `location`, `enter_block`, the inventory
//! listener's `inventory_changed`, crafted results), the scores of the stat criteria
//! (`Scoreboard.forAllObjectives`), then per player the rewards of its completed advancements
//! and `flushDirty`.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::BlockPos;
use hybrid_config::GameMode;
use hybrid_data::block::BlockState;
use hybrid_data::names;
use std::cell::{OnceCell, RefCell};

use hybrid_game::advancements::{
    self, Event, Snapshot, TriggerContext, TriggerKind,
    predicate::{EffectView, EntityView, IdSet, PlayerFacts, World},
};
use hybrid_game::inventory::PlayerInventory;
use hybrid_game::item::ItemStack;
use hybrid_game::level::Level;
use hybrid_game::mob::StructureIndex;
use hybrid_game::player::{PlayerData, display_name, with_recipe_events};
use hybrid_game::stats::{Stat, StatType, StatsCounter};
use hybrid_game::survival::{Rule, Survival};
use hybrid_protocol::text::Component;
use hybrid_world::entity::{EntityFlags, EntityId, EntityRef, Pose};

use crate::commands::Env;
use crate::global::Global;
use crate::systems::RegistryTags;
use crate::world::WorldId;

mod scores;
pub(crate) use scores::apply_scores;
use scores::{apply_tick_scores, fire_scores, take_scores};

/// The world as the advancement predicates of one player read it.
struct LevelWorld<'a> {
    level: &'a Level,
    /// The level's entities (they may be taken out of it meanwhile).
    entities: &'a hybrid_game::entities::Entities,
    dimension: &'a str,
    tags: &'a RegistryTags,
    biomes: &'a [String],
    /// The structure data of the chunks the predicates looked at.
    structures: &'a RefCell<StructureIndex>,
    /// The player whose triggers run (the entity data pack predicates test).
    player: Option<EntityId>,
    /// The players in spectator mode (the players are out of the entities meanwhile).
    spectators: &'a [EntityId],
    /// What the player looks at, found on first use.
    looking_at: OnceCell<Option<Snapshot>>,
    global: &'a Global,
    /// The random of the loot conditions (`random_chance`): the level random is not at hand
    /// here; one seeded by the game time and the player stands in.
    random: RefCell<hybrid_base::random::LegacyRandom>,
}

impl World for LevelWorld<'_> {
    fn dimension(&self) -> &str {
        self.dimension
    }

    fn block(&self, pos: BlockPos) -> Option<BlockState> {
        self.level.chunks.block(pos).map(BlockState)
    }

    fn biome(&self, pos: BlockPos) -> Option<String> {
        self.biomes.get(usize::from(self.level.biome(pos))).cloned()
    }

    fn in_tag(&self, registry: &str, tag: &str, id: &str) -> bool {
        self.tags
            .get(registry)
            .and_then(|t| t.get(tag))
            .is_some_and(|e| e.iter().any(|e| e == id))
    }

    fn structure_at(&self, pos: BlockPos, structures: &IdSet) -> bool {
        let mut found = false;
        self.structures.borrow_mut().structures_at_of(
            self.level,
            pos,
            None,
            |name| structures.contains(names::registry::WORLDGEN_STRUCTURE, name, self),
            |_, in_piece, _| found |= in_piece,
        );
        found
    }

    fn smokey(&self, pos: BlockPos) -> bool {
        hybrid_game::block::is_smokey_pos(self.level, pos)
    }

    fn block_entity_nbt(&self, pos: BlockPos) -> Option<hybrid_nbt::Compound> {
        self.level
            .chunks
            .block(pos)
            .and_then(|_| self.level.block_entity_nbt(pos))
    }

    fn light(&self, pos: BlockPos) -> i32 {
        self.level.max_local_raw_brightness(pos)
    }

    fn block_components(&self, pos: BlockPos) -> Option<Vec<(u16, Box<[u8]>)>> {
        hybrid_game::enchant::block_components(self.level, pos)
    }

    fn can_see_sky(&self, pos: BlockPos) -> bool {
        hybrid_game::mob::can_see_sky(self.level, pos)
    }

    fn loot_condition(
        &self,
        condition: &serde_json::Value,
        origin: Option<hybrid_base::Vec3>,
    ) -> bool {
        let at = origin
            .or_else(|| {
                self.player
                    .and_then(|p| self.entities.store.get(p))
                    .map(|e| e.pos())
            })
            .unwrap_or(hybrid_base::Vec3::ZERO);
        let weather = {
            let w = self.level.values.weather();
            (w.raining, w.thundering)
        };
        crate::commands::loot_cmd::test_predicate(
            self.level.game_data(),
            self.entities,
            Some(self.level),
            &self.global.parts(),
            self.global,
            None,
            at,
            weather,
            (None, Some(condition)),
            &mut *self.random.borrow_mut(),
        )
        .unwrap_or(false)
    }

    fn looking_at(&self) -> Option<&EntityView<'static>> {
        self.looking_at
            .get_or_init(|| {
                let spectator = |id: EntityId| {
                    let here = self.entities.player(id).map(|p| p.game_mode);
                    here == Some(GameMode::Spectator) || self.spectators.contains(&id)
                };
                self.player
                    .and_then(|p| advancements::looked_at(self.level, self.entities, p, &spectator))
                    .and_then(|id| {
                        advancements::snapshot(self.level.game_data(), self.entities, id)
                    })
            })
            .as_deref()
    }

    fn team_of(&self, holder: &str) -> Option<String> {
        let game = &self.global.systems.game;
        game.scoreboard().team_of(holder).map(|t| t.name.clone())
    }
}

/// A player of `entities` as the entity predicates see it.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
fn player_view<'a>(
    data: Option<&hybrid_gamedata::GameData>,
    entities: &hybrid_game::entities::Entities,
    id: EntityId,
    e: &EntityRef<'_>,
    inv: &'a PlayerInventory,
    survival: &Survival,
    stats: &'a StatsCounter,
    recipes: &'a hybrid_game::recipe::book::PlayerRecipeBook,
    input: hybrid_protocol::packets::play::serverbound::Input,
    game_mode: GameMode,
    name: &'a str,
) -> EntityView<'a> {
    use std::borrow::Cow;
    let flags = e.flags();
    let [feet, legs, chest, head] = &inv.armor;
    let mut v = EntityView::new(names::entity_type::PLAYER, e.pos());
    v.on_ground = flags.contains(EntityFlags::ON_GROUND);
    v.supporting = survival.supporting.pos.filter(|_| v.on_ground);
    v.on_fire = flags.contains(EntityFlags::ON_FIRE);
    v.crouching = e.pose() == Pose::Crouching;
    v.sprinting = flags.contains(EntityFlags::SPRINTING);
    v.swimming = flags.contains(EntityFlags::SWIMMING);
    v.living = true;
    v.flying = survival.flying;
    v.fall_flying = flags.contains(EntityFlags::FALL_FLYING);
    v.in_water = survival.fluids.in_water();
    v.fall_distance = survival.fall_distance;
    v.tick_count = survival.tick_count;
    v.movement = hybrid_game::spear::known_movement(entities, id) * 20.0;
    v.inventory = Some(Cow::Borrowed(&inv.items[..]));
    v.equipment = [
        Cow::Borrowed(head),
        Cow::Borrowed(chest),
        Cow::Borrowed(legs),
        Cow::Borrowed(feet),
        Cow::Owned(ItemStack::EMPTY),
        Cow::Borrowed(inv.selected_item()),
        Cow::Borrowed(&inv.offhand),
    ];
    v.uuid = e.uuid();
    v.profile_name = Some(Cow::Borrowed(name));
    v.player = Some(PlayerFacts {
        game_mode,
        level: survival.xp.level,
        stats: Some(stats),
        food: (survival.food.food_level, survival.food.saturation),
        recipes: Some(recipes),
        input,
        own: true,
    });
    v.effects = survival
        .effects
        .iter()
        .map(|e| EffectView {
            effect: e.effect,
            amplifier: i32::from(e.amplifier),
            duration: e.duration,
            ambient: e.ambient,
            visible: e.visible,
        })
        .collect();
    if let Some(vehicle) = entities.vehicle_of(id) {
        v.vehicle = hybrid_game::advancements::snapshot(data, entities, vehicle);
    }
    v.passengers = advancements::snapshots(data, entities, entities.passengers_of(id));
    v
}

/// The structure lookups' caches of the parallel advancement checks, kept from tick to tick
/// (each part of a tick takes one): the location triggers do not parse the structure data of
/// the same chunks again every time. A cached chunk is checked against the chunk's current
/// data on every lookup.
#[derive(Default)]
pub(crate) struct StructureCaches(std::sync::Mutex<Vec<StructureIndex>>);

impl StructureCaches {
    fn take(&self) -> StructureIndex {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop()
            .unwrap_or_default()
    }

    fn put(&self, index: StructureIndex) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(index);
    }
}

/// The per-tick work of the players' statistics and advancements.
pub(crate) fn tick(
    level: &mut Level,
    global: &Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
    world: WorldId,
    dimension: &str,
    compute: &crate::compute::Compute,
    caches: &StructureCaches,
) {
    let level_data = level.game_data_arc().cloned();
    let tags = global.systems.game.tags();
    let no_biomes = Vec::new();
    let biomes = global
        .world
        .registries
        .get(names::registry::WORLDGEN_BIOME)
        .unwrap_or(&no_biomes);
    // Statistics, triggers and recipes block code awarded during the tick.
    for (id, award) in level.take_player_awards() {
        let names = award.recipes();
        let recipes: Vec<&str> = names.iter().map(String::as_str).collect();
        let data = level_data.as_deref();
        with_recipe_events(level, id, data, &recipes, |player, found| {
            award.apply(data, player, found);
        });
    }
    // `ServerPlayer.tick`'s distance triggers, and the damage and deaths of the tick whose
    // triggers need the entities.
    let ids: Vec<EntityId> = level.entities.all_players().map(|(id, _)| id).collect();
    for id in ids {
        hybrid_game::advancements::tracking_tick(&mut level.entities, id);
        hybrid_game::advancements::resolve_combat(
            level_data.as_deref(),
            &mut level.entities,
            &global.world.level.damage_types,
            id,
        );
        // Deaths credited to players in other worlds: their `awardKillScore` runs there.
        let kills = hybrid_game::advancements::take_remote_kills(
            level_data.as_deref(),
            &mut level.entities,
            &global.world.level.damage_types,
            id,
        );
        crate::world::remote_kill::send(kills, global, frame, world);
    }
    let awards = std::mem::take(&mut level.entities.remote_awards);
    crate::world::remote_kill::send_awards(awards, global, frame, world);
    let spectators: Vec<EntityId> = level
        .entities
        .all_players()
        .filter(|(_, p)| p.game_mode == GameMode::Spectator)
        .map(|(id, _)| id)
        .collect();
    // With plugins listening, the checks that fire Bukkit events run here, one player after
    // the other; the parallel checks find nothing left to do of them.
    let kinds = [
        hybrid_game::hooks::EventKind::InventorySlotChange,
        hybrid_game::hooks::EventKind::RecipeDiscover,
    ];
    if kinds.iter().any(|&k| level.hooks_for(k).is_some()) {
        let ids: Vec<EntityId> = level.entities.all_players().map(|(id, _)| id).collect();
        let data = level.game_data_arc().cloned();
        for id in ids {
            if level.entities.store.get(id).is_some() {
                inventory_checks_in(level, id, data.as_deref());
            }
        }
    }
    let mut players = level.entities.lend_players();
    {
        // Each player's checks read the level and change only that player, in parallel parts
        // (their reads keep `unknown` chunk tickets from any thread, #427).
        let shared = &*level;
        let ctx = Checks {
            level: shared,
            global,
            dimension,
            tags: &tags,
            biomes,
            spectators: &spectators,
        };
        let mut rows: Vec<(EntityId, &mut PlayerData)> = players.iter_mut().collect();
        let check = |_: usize, part: &mut [(EntityId, &mut PlayerData)]| {
            // The structure lookups' cache, one per part.
            let structures = RefCell::new(caches.take());
            for (id, player) in part.iter_mut() {
                check_player(&ctx, &structures, *id, player);
            }
            caches.put(structures.into_inner());
        };
        compute.parts(&mut rows, PLAYERS_PER_PART, check);
    }
    let mut scores = Vec::new();
    let mut order = Vec::new();
    let hooks = crate::plugins::hooks(global, dimension);
    let mut fire = Vec::new();
    for (id, player) in players.iter_mut() {
        let Some(entity) = level.entities.store.get(id) else {
            continue;
        };
        order.push(id);
        take_scores(&hooks, id, entity.uuid(), player, &mut scores, &mut fire);
    }
    level.entities.restore_players(players);
    fire_scores(level, &hooks, &mut scores, fire);
    apply_scores(global, scores);
    let mut env = Env {
        frame: &**frame,
        level,
        global: &global.parts(),
        world,
        others: hybrid_command_exec::OtherLevels::none(),
    };
    // `PlayerAdvancements.award`: the rewards and the announcement of what completed
    // ([`flush`] sends the progress at the end of `ServerPlayer.tick`).
    for id in order {
        let completed = env
            .level
            .entities
            .player(id)
            .is_some_and(|p| p.advancements.has_completed());
        if completed {
            grant_rewards(global, &mut env, id);
        }
    }
    settle(global, &mut env, dimension);
}

/// `advancements.flushDirty` at the end of `ServerPlayer.tick`: the progress and its toasts.
pub(crate) fn flush(level: &mut Level) {
    let Level { entities, .. } = level;
    let ids: Vec<EntityId> = entities
        .all_players()
        .map(|(id, _)| id)
        .filter(|&id| entities.store.get(id).is_some())
        .collect();
    for id in ids {
        if let Some(player) = entities.player_mut(id)
            && let Some(packet) = player.advancements.flush(true)
        {
            player.connection.sink.send(&packet);
        }
    }
}

/// The container listener of `containerMenu.broadcastChanges` for the players in `ids`, as
/// `ServerPlayer.take` runs it at once: every changed inventory slot fires Paper's
/// `PlayerInventorySlotChangeEvent` and `inventory_changed`, and what they complete is
/// rewarded (unlocked recipes go out) before the caller sends the slot packets.
pub(crate) fn inventory_listeners(
    global: &Global,
    env: &mut Env<'_>,
    dimension: &str,
    ids: &[EntityId],
) {
    for &id in ids {
        if env.level.entities.store.get(id).is_some() {
            hybrid_game::player::check_inventory_in(&mut *env.level, id);
        }
    }
    settle(global, env, dimension);
}

/// The triggers of the connection tick: those its packets fired (Vanilla runs them as the
/// packet arrives) and `CriteriaTriggers.LOCATION` in the players' `doTick` (every 20 ticks of
/// a player), after it moved them. What they complete is rewarded at once, their progress
/// goes out with the next `flushDirty` of [`tick`]. The statistics the players' ticks awarded
/// reach their scores first.
pub(crate) fn tick_location(
    level: &mut Level,
    global: &Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
    world: WorldId,
    dimension: &str,
    compute: &crate::compute::Compute,
    caches: &StructureCaches,
) {
    let level_data = level.game_data_arc().cloned();
    apply_tick_scores(level, global, dimension);
    // The damage and effects of the connection tick whose triggers need the entities.
    let ids: Vec<EntityId> = level.entities.all_players().map(|(id, _)| id).collect();
    for id in ids {
        hybrid_game::advancements::resolve_combat(
            level_data.as_deref(),
            &mut level.entities,
            &global.world.level.damage_types,
            id,
        );
    }
    let due: Vec<EntityId> = level
        .entities
        .all_players()
        .filter(|(_, p)| connection_due(p))
        .map(|(id, _)| id)
        .collect();
    if due.is_empty() {
        return;
    }
    let tags = global.systems.game.tags();
    let no_biomes = Vec::new();
    let biomes = global
        .world
        .registries
        .get(names::registry::WORLDGEN_BIOME)
        .unwrap_or(&no_biomes);
    let spectators: Vec<EntityId> = level
        .entities
        .all_players()
        .filter(|(_, p)| p.game_mode == GameMode::Spectator)
        .map(|(id, _)| id)
        .collect();
    let mut players = level.entities.lend_players();
    {
        let ctx = Checks {
            level: &*level,
            global,
            dimension,
            tags: &tags,
            biomes,
            spectators: &spectators,
        };
        let mut rows: Vec<(EntityId, &mut PlayerData)> = players
            .iter_mut()
            .filter(|(_, p)| connection_due(p))
            .collect();
        let check = |_: usize, part: &mut [(EntityId, &mut PlayerData)]| {
            let structures = RefCell::new(caches.take());
            for (id, player) in part.iter_mut() {
                let location = if location_due(player) {
                    vec![Event::Location]
                } else {
                    Vec::new()
                };
                process_events(&ctx, &structures, *id, player, location);
            }
            caches.put(structures.into_inner());
        };
        compute.parts(&mut rows, PLAYERS_PER_PART, check);
    }
    level.entities.restore_players(players);
    drop(tags);
    let mut env = Env {
        frame: &**frame,
        level,
        global: &global.parts(),
        world,
        others: hybrid_command_exec::OtherLevels::none(),
    };
    for &id in &due {
        let completed = env
            .level
            .entities
            .player(id)
            .is_some_and(|p| p.advancements.has_completed());
        if completed {
            grant_rewards(global, &mut env, id);
        }
    }
    settle(global, &mut env, dimension);
}

/// Whether [`tick_location`] has triggers of a player to fire.
fn connection_due(player: &PlayerData) -> bool {
    player.advancements.has_events() || location_due(player)
}

/// Whether the `doTick` of a player fires its location triggers this tick.
fn location_due(player: &PlayerData) -> bool {
    player.survival.tick_count % 20 == 0 && player.advancements.listens(TriggerKind::LOCATION)
}

/// Rounds of [`settle`] at most: each gives the rewards of a completion and fires the
/// triggers queued or left after it; a reward that revokes and completes again stops here.
const SETTLE_ROUNDS: usize = 1024;

/// `CriterionTrigger.trigger` runs at once in Vanilla: the triggers that rewards (unlocked
/// recipes) or commands queued fire now, before anything else changes the progress, and
/// what they complete is rewarded in turn.
pub(crate) fn settle(global: &Global, env: &mut Env<'_>, dimension: &str) {
    settle_players(global, env, dimension, None);
}

/// [`settle`] of the player `id` alone (a kill's `PLAYER_KILLED_ENTITY` inside the death).
pub(crate) fn settle_player(global: &Global, env: &mut Env<'_>, dimension: &str, id: EntityId) {
    settle_players(global, env, dimension, Some(id));
}

/// [`settle`] of every player, or of `only`.
fn settle_players(global: &Global, env: &mut Env<'_>, dimension: &str, only: Option<EntityId>) {
    let due = |p: &PlayerData| p.advancements.has_events() || p.advancements.has_completed();
    for _ in 0..SETTLE_ROUNDS {
        let pending: Vec<EntityId> = match only {
            Some(id) => env
                .level
                .entities
                .player(id)
                .filter(|p| due(p))
                .map(|_| id)
                .into_iter()
                .collect(),
            None => env
                .level
                .entities
                .all_players()
                .filter(|(_, p)| due(p))
                .map(|(id, _)| id)
                .collect(),
        };
        if pending.is_empty() {
            return;
        }
        let tags = global.systems.game.tags();
        let no_biomes = Vec::new();
        let biomes = global
            .world
            .registries
            .get(names::registry::WORLDGEN_BIOME)
            .unwrap_or(&no_biomes);
        let spectators: Vec<EntityId> = env
            .level
            .entities
            .all_players()
            .filter(|(_, p)| p.game_mode == GameMode::Spectator)
            .map(|(id, _)| id)
            .collect();
        let mut players = env.level.entities.lend_players();
        {
            let ctx = Checks {
                level: &*env.level,
                global,
                dimension,
                tags: &tags,
                biomes,
                spectators: &spectators,
            };
            let structures = RefCell::new(StructureIndex::default());
            for (id, player) in players.iter_mut() {
                // Due rewards go first: `process` stops after the completion they follow.
                if pending.contains(&id) && !player.advancements.has_completed() {
                    process_events(&ctx, &structures, id, player, Vec::new());
                }
            }
        }
        env.level.entities.restore_players(players);
        drop(tags);
        for id in pending {
            let completed = env
                .level
                .entities
                .player(id)
                .is_some_and(|p| p.advancements.has_completed());
            if completed {
                grant_rewards(global, env, id);
            }
        }
    }
}

/// Players per part of the parallel advancement checks at least.
const PLAYERS_PER_PART: usize = 64;

/// The advancement checks of [`tick`] for one player: the awards and crafts of the tick, the
/// inventory, the tick, block and location triggers. Reads the level, changes only `player`.
/// What every player's checks read.
struct Checks<'a> {
    level: &'a Level,
    global: &'a Global,
    dimension: &'a str,
    tags: &'a RegistryTags,
    biomes: &'a [String],
    spectators: &'a [EntityId],
}

fn check_player(
    ctx: &Checks<'_>,
    structures: &RefCell<StructureIndex>,
    id: EntityId,
    player: &mut PlayerData,
) {
    if ctx.level.entities.store.get(id).is_none() {
        return;
    }
    inventory_checks(ctx.level.game_data(), player);
    let a = &player.advancements;
    let mut extra = Vec::new();
    if a.listens(TriggerKind::TICK) {
        extra.push(Event::Tick);
    }
    process_events(ctx, structures, id, player, extra);
}

/// The first checks of [`check_player`]: the awards and crafts of the tick and the inventory.
fn inventory_checks(data: Option<&hybrid_gamedata::GameData>, player: &mut PlayerData) {
    for award in std::mem::take(&mut player.inventory.awards) {
        award.apply(data, player, None);
    }
    // `ResultSlot.checkTakeAchievements`.
    for crafted in std::mem::take(&mut player.inventory.crafted) {
        crafted_checks(data, player, crafted, None);
    }
    player.advancements.check_inventory(&player.inventory, None);
}

/// [`inventory_checks`] of the player `id` of `level` where plugins listen: Bukkit's events of
/// recipe unlocks and inventory slot changes fire with the player in the level.
fn inventory_checks_in(level: &mut Level, id: EntityId, data: Option<&hybrid_gamedata::GameData>) {
    let Some(player) = level.entities.player_mut(id) else {
        return;
    };
    let awards = std::mem::take(&mut player.inventory.awards);
    let crafts = std::mem::take(&mut player.inventory.crafted);
    for award in awards {
        let names = award.recipes();
        let recipes: Vec<&str> = names.iter().map(String::as_str).collect();
        with_recipe_events(level, id, data, &recipes, |p, found| {
            award.apply(data, p, found);
        });
    }
    // `ResultSlot.checkTakeAchievements`.
    for crafted in crafts {
        let recipe = crafted.recipe.clone();
        let recipes: Vec<&str> = recipe.as_deref().into_iter().collect();
        with_recipe_events(level, id, data, &recipes, |p, found| {
            crafted_checks(data, p, crafted, found);
        });
    }
    hybrid_game::player::check_inventory_in(level, id);
}

/// One craft of [`inventory_checks`]: its statistic, `recipe_crafted`, then the recipe unlocked
/// (special ones stay out of the book), `found`: what its discover event decided.
fn crafted_checks(
    data: Option<&hybrid_gamedata::GameData>,
    player: &mut PlayerData,
    crafted: hybrid_game::inventory::Crafted,
    found: Option<&hybrid_game::player::Discoveries>,
) {
    if !crafted.stack.is_empty() {
        let stat = Stat::of(StatType::Crafted, crafted.stack.item);
        player.stats.award(stat, crafted.stack.count);
    }
    // `awardUsedRecipes`.
    if let Some(recipe) = crafted.recipe {
        let event = Event::RecipeCrafted(recipe.clone(), crafted.ingredients);
        player.advancements.trigger(event);
        player.unlock_recipes(data, found, &[recipe.as_str()]);
    }
}

/// Fires the player's queued triggers and `extra`.
fn process_events(
    ctx: &Checks<'_>,
    structures: &RefCell<StructureIndex>,
    id: EntityId,
    player: &mut PlayerData,
    extra: Vec<Event>,
) {
    let Checks {
        level,
        global,
        dimension,
        tags,
        biomes,
        spectators,
    } = *ctx;
    let Some(entity) = level.entities.store.get(id) else {
        return;
    };
    let a = &player.advancements;
    if !extra.is_empty() || a.has_events() {
        let PlayerData {
            profile,
            advancements,
            inventory,
            survival,
            stats,
            recipe_book,
            connection,
            game_mode,
            ..
        } = player;
        let view = player_view(
            level.game_data(),
            &level.entities,
            id,
            &entity,
            inventory,
            survival,
            stats,
            recipe_book,
            connection.vehicle.input,
            *game_mode,
            &profile.name,
        );
        let world = LevelWorld {
            level,
            entities: &level.entities,
            dimension,
            tags,
            biomes,
            structures,
            player: Some(id),
            spectators,
            looking_at: OnceCell::new(),
            global,
            random: RefCell::new(hybrid_base::random::LegacyRandom::new(
                level.game_time() ^ (entity.uuid() as i64),
            )),
        };
        // The award events' world: the level with the lent player in it.
        let uuid = entity.uuid();
        let events = level.hooks().map(|hooks| {
            let attributes = hybrid_game::player::lent_attributes(
                uuid, *game_mode, survival, inventory, connection,
            );
            let world = hybrid_game::hooks::HookWorld::of(level)
                .with_player(uuid, inventory)
                .with_attributes(Some(attributes));
            hybrid_game::hooks::AwardIn(&**hooks, world)
        });
        let events = events
            .as_ref()
            .map(|site| site as &dyn hybrid_game::advancements::AwardWorld);
        advancements.process(
            ctx.level.game_data(),
            extra,
            &TriggerContext::new(&world, &view, inventory).with_events(events),
        );
    }
}

/// The loot of `AdvancementRewards.grant`: the tables rolled with the player as `this`
/// (`ADVANCEMENT_REWARD`), each stack added to the inventory with a pickup sound or dropped
/// for the player alone.
fn give_loot(env: &mut Env<'_>, id: EntityId, tables: &[String]) {
    if tables.is_empty() {
        return;
    }
    let Some(pos) = env.level.entities.store.get(id).map(|e| e.pos()) else {
        return;
    };
    let params = crate::commands::loot_cmd::Params {
        origin: Some(pos),
        this_entity: Some(id),
        ..Default::default()
    };
    let mut stacks = Vec::new();
    crate::commands::loot_cmd::with_context(env, params, |data, ctx, rng| {
        for table in tables {
            data.loot.roll(Some(data), table, ctx, rng, &mut stacks);
        }
    });
    let mut changed = false;
    for mut stack in stacks {
        let level = &mut *env.level;
        let Some(player) = level.entities.player_mut(id) else {
            return;
        };
        let infinite = player.game_mode == hybrid_config::GameMode::Creative;
        if player.inventory.add(None, &mut stack, infinite) && stack.is_empty() {
            use hybrid_base::random::RandomSource;
            // `player.getRandom()`.
            let r = &mut player.survival.random;
            let pitch = ((r.next_float() - r.next_float()) * 0.7 + 1.0) * 2.0;
            if let Some(sound) =
                hybrid_data::registry::SOUND_EVENT.id(names::sound_event::ENTITY_ITEM_PICKUP)
            {
                level.play_sound(
                    None,
                    pos.x,
                    pos.y,
                    pos.z,
                    sound,
                    hybrid_game::level::SOUND_PLAYERS,
                    0.2,
                    pitch,
                );
            }
            changed = true;
        } else {
            crate::commands::items::drop_for(level, id, stack);
        }
    }
    if changed {
        crate::commands::items::sync_inventory(&mut env.level.entities, id);
    }
}

/// `ServerPlayer.awardRecipesByKey`.
fn award_recipes(level: &mut Level, id: EntityId, recipes: &[String]) {
    let level_data = level.game_data_arc().cloned();
    if recipes.is_empty() {
        return;
    }
    let ids: Vec<&str> = recipes.iter().map(String::as_str).collect();
    let data = level_data.as_deref();
    with_recipe_events(level, id, data, &ids, |player, found| {
        player.unlock_recipes(data, found, &ids);
    });
}

/// `AdvancementRewards.grant` and the chat announcement of the advancements a player of this
/// world completed.
/// The chat announcement of a completed advancement (`announce_to_chat` and the game rule),
/// `None` when it shows none.
fn announcement(
    global: &Global,
    a: &hybrid_game::advancements::Advancement,
    name: &str,
    uuid: u128,
) -> Option<Component> {
    let display = a.display.as_ref()?;
    let world = global
        .roster
        .players
        .world_of(crate::player_list::Uuid(uuid))
        .unwrap_or_default();
    (display.announce_to_chat
        && global
            .world
            .values(world)
            .rules
            .bool(Rule::SHOW_ADVANCEMENT_MESSAGES))
    .then(|| {
        Component::translatable(
            format!("chat.type.advancement.{}", display.frame.name()),
            vec![display_name(name, uuid), a.name()],
        )
    })
}

/// `PlayerAdvancements.award` of a completed advancement: the announcement, which Paper's
/// `PlayerAdvancementDoneEvent` may change or drop.
fn done_announcement(
    global: &Global,
    a: &hybrid_game::advancements::Advancement,
    (name, uuid): (&str, u128),
    events: hybrid_game::advancements::AwardEvents<'_>,
) -> Option<Component> {
    let message = announcement(global, a, name, uuid);
    let json = message.as_ref().map(Component::to_json_string);
    let json = json.as_deref().unwrap_or("");
    let text = match events {
        Some(events) => events.advancement_done(uuid, &a.id, json).map(|t| match t {
            hybrid_game::hooks::NewText::Plain(s) => hybrid_plugin_host::NewText::Plain(s),
            hybrid_game::hooks::NewText::Json(s) => hybrid_plugin_host::NewText::Json(s),
        }),
        None => global
            .plugin
            .plugins
            .advancement_done(None, uuid, &a.id, json),
    };
    match text {
        None => message,
        Some(text) if crate::plugins::text_is_empty(&text) => None,
        Some(text) => Some(crate::plugins::new_component(&text)),
    }
}

/// Paper's `PlayerAdvancementDoneEvent` of the player `uuid` (`name`) right after the criterion
/// that completes an advancement, as `PlayerAdvancements.award` fires it ([`grant_rewards`]
/// gives the rewards and sends the announcement it decided).
pub(crate) fn done_gate(
    global: std::sync::Weak<Global>,
    name: String,
    uuid: u128,
) -> hybrid_game::advancements::DoneGate {
    hybrid_game::advancements::DoneGate(std::sync::Arc::new(move |events, a| {
        let global = global.upgrade()?;
        done_announcement(&global, a, (&name, uuid), events)
    }))
}

/// `PlayerAdvancements.award` of a command or a plugin: the rewards of what it completed,
/// and the triggers they fire, before the next award.
pub(crate) fn rewards_now(global: &Global, env: &mut Env<'_>, id: EntityId) {
    grant_rewards(global, env, id);
    let dimension = global.world.dimensions.name_or_overworld(env.world);
    settle_player(global, env, dimension, id);
}

/// The rewards (`AdvancementRewards.grant`) and the announcement of the advancements the
/// player `id` completed: one, as the awards stop after each completion
/// ([`PlayerAdvancements::process`](hybrid_game::advancements::PlayerAdvancements::process)).
pub(crate) fn grant_rewards(global: &Global, env: &mut Env<'_>, id: EntityId) {
    let Some(uuid) = env.level.entities.store.get(id).map(|e| e.uuid()) else {
        return;
    };
    let Some(player) = env.level.entities.player_mut(id) else {
        return;
    };
    let completed = player.advancements.take_completed_announced();
    let set = std::sync::Arc::clone(player.advancements.advancements());
    let name = player.profile.name.clone();
    for (index, announced) in completed {
        let Some(a) = set.get(index) else {
            continue;
        };
        // The announcement the completion decided ([`done_gate`]), else decided now.
        let message =
            announced.unwrap_or_else(|| done_announcement(global, a, (&name, uuid), None));
        let rewards = &a.rewards;
        crate::commands::add_experience(env.level, id, rewards.experience, false);
        give_loot(env, id, &rewards.loot);
        award_recipes(env.level, id, &rewards.recipes);
        if let Some(function) = &rewards.function {
            let library = global.systems.game.functions();
            if let (Some(f), Some(mut source)) = (
                library.get(function),
                crate::commands::player_source(
                    &env.level.entities,
                    &global.parts(),
                    env.frame,
                    id,
                    env.world,
                ),
            ) {
                // `withSuppressedOutput().withPermission(GAMEMASTER)`.
                source.silent = true;
                source.level = hybrid_command_exec::syntax::level::GAMEMASTERS;
                crate::commands::functions::run_function(f, &source, env);
            }
        }
        if let Some(message) = message {
            log::info!("System chat: {}", global.edge.english(&message));
            global.roster.players.broadcast_system(message, false, None);
        }
    }
}

/// `PlayerAdvancements.reload` of every online player after `/reload`: the progress kept for
/// the advancements that still exist, sent again as a full update.
pub(crate) fn reload_advancements(global: &Global, frame: &std::sync::Arc<crate::frame::Frame>) {
    for index in global.world.dimensions.worlds().map(|w| w.0) {
        let Some(arc) = global.arc() else {
            return;
        };
        frame.run_in_world(WorldId(index), move |w| {
            let set = arc.systems.game.advancements();
            let entities = w.entities_mut();
            let ids: Vec<EntityId> = entities.all_players().map(|(id, _)| id).collect();
            for id in ids {
                if let Some(p) = entities.player_mut(id) {
                    let saved = p.advancements.to_json();
                    // `currentExplosionCause` is the player's, not the progress's.
                    let cause = p.advancements.explosion_cause.take();
                    let gate = p.advancements.grant_gate.take();
                    let done = p.advancements.done_gate.take();
                    p.advancements = hybrid_game::advancements::PlayerAdvancements::load(
                        std::sync::Arc::clone(&set),
                        Some(&saved),
                    );
                    p.advancements.explosion_cause = cause;
                    p.advancements.grant_gate = gate;
                    p.advancements.done_gate = done;
                }
            }
        });
    }
}

/// The level as the full predicates of data pack loot conditions read it
/// ([`hybrid_game::loot::LootWorld`]); `entities` are the level's (they may be taken out of
/// it meanwhile).
struct LootLevel<'a> {
    world: LevelWorld<'a>,
    entities: &'a hybrid_game::entities::Entities,
}

impl LootLevel<'_> {
    /// `EntityPredicate.createContext`: a player with its statistics, recipes and
    /// advancements, other entities as the triggers see them.
    /// `saved`: whether the test reads the saved data (`EntityPredicate::reads_saved_data`).
    fn matches(
        &self,
        id: EntityId,
        saved: bool,
        test: impl FnOnce(&mut EntityView<'_>, &dyn World) -> bool,
    ) -> bool {
        let data = self.world.level.game_data();
        if let (Some(p), Some(e)) = (self.entities.player(id), self.entities.store.get(id)) {
            let mut v = player_view(
                data,
                self.entities,
                id,
                &e,
                &p.inventory,
                &p.survival,
                &p.stats,
                &p.recipe_book,
                p.connection.vehicle.input,
                p.game_mode,
                &p.profile.name,
            );
            v.tags = self.entities.tags_of(id).to_vec();
            if saved {
                v.nbt = hybrid_game::mob::nbt_save_full(data, self.entities, id).map(Box::new);
            }
            let world = hybrid_game::advancements::WithProgress {
                world: &self.world,
                progress: &p.advancements,
            };
            return test(&mut v, &world);
        }
        advancements::snapshot_with(data, self.entities, id, saved)
            .is_some_and(|mut v| test(&mut v, &self.world))
    }
}

impl hybrid_game::loot::LootWorld for LootLevel<'_> {
    fn entity_matches(
        &self,
        entity: EntityId,
        predicate: &hybrid_game::advancements::predicate::EntityPredicate,
        origin: Option<hybrid_base::Vec3>,
    ) -> bool {
        self.matches(entity, predicate.reads_saved_data(), |v, world| {
            use crate::commands::items::{entity_slot, slot_get};
            let stack = |i| {
                let slot = entity_slot(self.entities, entity, i)?;
                Some((i, slot_get(self.entities, entity, slot)))
            };
            v.slots = predicate.slot_ids().filter_map(stack).collect();
            predicate.matches(self.world.level.game_data(), v, world, origin)
        })
    }

    fn location_matches(
        &self,
        predicate: &hybrid_game::advancements::predicate::LocationPredicate,
        at: hybrid_base::Vec3,
    ) -> bool {
        predicate.matches(self.world.level.game_data(), &self.world, at)
    }

    fn item_matches(
        &self,
        predicate: &hybrid_game::advancements::predicate::ItemPredicate,
        stack: &ItemStack,
    ) -> bool {
        predicate.test(self.world.level.game_data(), stack, &self.world)
    }

    fn clock_ticks(&self, clock: &str) -> Option<i64> {
        let clocks = self.world.level.values.clocks();
        let i = clocks.index(clock)?;
        clocks.ticks(i)
    }

    fn profile(&self, entity: EntityId) -> Option<hybrid_nbt::Tag> {
        self.entities.player(entity)?;
        let uuid = self.entities.store.get(entity)?.uuid();
        crate::commands::system_cmd::profile_nbt(&self.world.global.parts(), uuid)
    }

    fn entity_component(&self, entity: EntityId, component: u16) -> Option<Box<[u8]>> {
        hybrid_game::mob::entity_component(self.entities, entity, component)
    }

    fn entity_nbt(&self, entity: EntityId) -> Option<hybrid_nbt::Compound> {
        hybrid_game::mob::nbt_save_full(self.world.level.game_data(), self.entities, entity)
    }

    fn storage(&self, id: &str) -> Option<hybrid_nbt::Compound> {
        self.world.global.systems.game.storage().get(id).cloned()
    }

    fn score(&self, entity: EntityId, objective: &str) -> Option<i32> {
        crate::commands::loot_cmd::score_of(
            &self.world.global.parts(),
            self.entities,
            entity,
            objective,
        )
    }

    fn nbt_get(
        &self,
        path: &hybrid_command::nbt_path::NbtPath,
        root: &hybrid_nbt::Tag,
    ) -> Vec<hybrid_nbt::Tag> {
        crate::commands::nbt_ops::get(path, root).unwrap_or_default()
    }

    fn nbt_merge(
        &self,
        path: &hybrid_command::nbt_path::NbtPath,
        op: hybrid_game::loot::NbtMerge,
        sources: &[hybrid_nbt::Tag],
        target: &mut hybrid_nbt::Tag,
    ) {
        use crate::commands::nbt_ops;
        use hybrid_game::loot::NbtMerge;
        use hybrid_nbt::Tag;
        // A path that fails changes nothing (`CommandSyntaxException` is ignored).
        let _ = match op {
            NbtMerge::Replace => match sources.last() {
                Some(last) => nbt_ops::set(path, target, last),
                None => Ok(0),
            },
            NbtMerge::Append => nbt_ops::modify_or_create(
                path,
                target,
                &|| Tag::List(hybrid_nbt::List(Vec::new())),
                &mut |t| {
                    if matches!(t, Tag::List(_)) {
                        for s in sources {
                            nbt_ops::push_element(t, s);
                        }
                    }
                    Ok(0)
                },
            ),
            NbtMerge::Merge => nbt_ops::modify_or_create(
                path,
                target,
                &|| Tag::Compound(hybrid_nbt::Compound::new()),
                &mut |t| {
                    if let Tag::Compound(c) = t {
                        for s in sources {
                            if let Tag::Compound(from) = s {
                                c.merge(from);
                            }
                        }
                    }
                    Ok(0)
                },
            ),
        };
    }

    fn block_matches(
        &self,
        predicate: &hybrid_game::advancements::predicate::BlockPredicate,
        state: BlockState,
        nbt: Option<&hybrid_nbt::Compound>,
        components: Option<&hybrid_game::loot::ComponentList>,
    ) -> bool {
        predicate.matches_block(
            self.world.level.game_data(),
            state,
            nbt,
            components,
            &self.world,
        )
    }

    fn environment(
        &self,
        attribute: u16,
        at: Option<hybrid_base::Vec3>,
    ) -> Option<hybrid_gamedata::environment::Discrete> {
        let global = self.world.global;
        let level = self.world.level;
        let world = global.world.dimensions.world(self.world.dimension)?;
        let dimension_type = global.world.dimensions.kind(world).unwrap_or_default();
        // `EnvironmentAttributeSystem` of the level, as `loot_cmd::with_context` reads it.
        let weather = global.world.dimensions.can_have_weather(world).then(|| {
            let w = level.weather();
            (w.rain(), w.thunder())
        });
        let biome: Option<String> = at.and_then(|o| {
            let p = BlockPos::containing(o.x, o.y, o.z);
            level
                .climate()
                .map(|c| c.biomes.get(level.biome(p)).name.clone())
        });
        let clocks = level.values.clocks();
        let clock_ticks = |clock: usize| clocks.total_ticks(clock);
        Some(global.world.game().environment.discrete_value(
            attribute,
            &hybrid_gamedata::environment::Sample {
                dimension_type,
                biome: biome.as_deref(),
                clock_ticks: &clock_ticks,
                weather,
            },
        ))
    }
}

/// The server's [`hybrid_game::loot::LootAccess`] of a level: the level as data pack
/// loot conditions read it ([`with_loot_world`]).
pub(crate) struct ServerLootAccess(std::sync::Weak<Global>);

impl ServerLootAccess {
    pub(crate) fn new(global: &std::sync::Arc<Global>) -> ServerLootAccess {
        ServerLootAccess(std::sync::Arc::downgrade(global))
    }
}

impl hybrid_game::loot::LootAccess for Global {
    fn with_world(
        &self,
        level: &Level,
        entities: &hybrid_game::entities::Entities,
        this: Option<EntityId>,
        f: &mut dyn FnMut(&dyn hybrid_game::loot::LootWorld),
    ) {
        with_loot_world(level, entities, self, this, |w| f(w));
    }
}

impl hybrid_game::loot::LootAccess for ServerLootAccess {
    fn with_world(
        &self,
        level: &Level,
        entities: &hybrid_game::entities::Entities,
        this: Option<EntityId>,
        f: &mut dyn FnMut(&dyn hybrid_game::loot::LootWorld),
    ) {
        if let Some(global) = self.0.upgrade() {
            with_loot_world(level, entities, &global, this, |w| f(w));
        }
    }
}

/// Runs `f` with the level as data pack loot conditions read it; `this` is the entity the
/// predicates are tested for (what it looks at), `entities` the level's.
pub(crate) fn with_loot_world<R>(
    level: &Level,
    entities: &hybrid_game::entities::Entities,
    global: &Global,
    this: Option<EntityId>,
    f: impl FnOnce(&dyn hybrid_game::loot::LootWorld) -> R,
) -> R {
    let tags = global.systems.game.tags();
    let no_biomes = Vec::new();
    let biomes = global
        .world
        .registries
        .get(names::registry::WORLDGEN_BIOME)
        .unwrap_or(&no_biomes);
    let structures = RefCell::new(StructureIndex::default());
    let seed = entities.game_time
        ^ this
            .and_then(|id| entities.store.get(id))
            .map_or(0, |e| e.uuid() as i64);
    let world = LootLevel {
        world: LevelWorld {
            level,
            entities,
            dimension: &level.settings.dimension,
            tags: &tags,
            biomes,
            structures: &structures,
            player: this,
            spectators: &[],
            looking_at: OnceCell::new(),
            global,
            random: RefCell::new(hybrid_base::random::LegacyRandom::new(seed)),
        },
        entities,
    };
    f(&world)
}

/// Reads the advancements in the background if they are not loaded and no such read is under
/// way (a player logs in; many logins start one read). On a thread of its own at the caller's
/// priority ([`Compute::spawn_prompt`](crate::compute::Compute::spawn_prompt)), not on the
/// workers: the joins wait for it.
pub(crate) fn prefetch_advancements(
    global: &std::sync::Arc<Global>,
    compute: &crate::compute::Compute,
) {
    if !global.systems.game.begin_prefetch() {
        return;
    }
    // Clears `prefetching` when the job ends, or when it is dropped without running.
    let prefetch = Prefetch(std::sync::Arc::clone(global));
    compute.spawn_prompt("Advancements", move || {
        let Prefetch(global) = &prefetch;
        global.systems.game.advancements();
    });
}

/// A queued or running background read of the advancements; ends it when dropped.
struct Prefetch(std::sync::Arc<Global>);

impl Drop for Prefetch {
    fn drop(&mut self) {
        self.0.systems.game.end_prefetch();
    }
}
