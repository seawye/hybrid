//! The game state of one world and Vanilla's level operations on it (`Level`, `ServerLevel`).
//!
//! [`Level`] owns the world's chunks and entities plus everything the simulation keeps between
//! ticks: the neighbour updater, block events, the level random, the blocks changed for clients
//! and the level events to broadcast. It is owned by the world's thread; block behaviours are
//! plain functions over `&mut Level` ([`crate::block`]).
//!
//! - [`Level::set_block`] is Vanilla's `setBlock` with its update flags ([`update`]): the chunk
//!   write with `affectNeighborsAfterRemoval` and `onPlace`, the client update, neighbour
//!   updates and shape updates, all through Vanilla's chained [`neighbors`] updater.
//! - [`Level::tick`] runs the world's simulation phases in Vanilla's order (scheduled block and
//!   fluid ticks, random ticks, block events); entities tick in the world's entity phase.

pub(crate) mod attributes;
pub(crate) mod block_entity;
pub(crate) mod border;
pub(crate) mod cut;
mod detached;
pub(crate) mod difficulty;
mod entity_storage;
pub use detached::load_detached;
pub(crate) use detached::{finalize_loaded, save_detached_mob};
use hybrid_base::jcast;
pub(crate) mod explosion;
pub(crate) use crate::state::level::fluid_shapes;
pub(crate) use crate::state::level::forced;
pub(crate) mod game_event;
use crate::state::level::generation;
pub(crate) mod live;
pub(crate) use crate::locate;
mod loads;
pub(crate) mod mob_env;
mod neighbors;
mod root_vehicle;
pub(crate) use crate::particles;
pub(crate) use crate::place_area as place;
pub(crate) use crate::state::level::redstone_memo;
pub use hybrid_gamedata::particle_options;
#[cfg(test)]
pub(crate) use neighbors::STEPS as NEIGHBOR_STEPS;
pub(crate) mod signal;
pub(crate) use crate::state::level::structure_refs;
pub(super) mod tick;
pub(crate) mod tiles;
pub(crate) use crate::level_view as view;
pub(crate) use crate::state::level::timings;
pub mod update {
    pub use crate::update::*;
}

pub use crate::random_sequences::RandomSequences;

mod block_changes;
mod block_level;
mod travelled;

/// The loot random sequences the levels of a server share.
pub type SharedRandomSequences = Arc<std::sync::Mutex<RandomSequences>>;

#[cfg(test)]
mod block_entity_runtime_tests;
#[cfg(test)]
mod cut_tests;
#[cfg(test)]
mod load_tests;
#[cfg(test)]
mod physics_batch_tests;
#[cfg(test)]
pub(crate) mod tests;

use std::sync::Arc;

use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, ChunkPos, Direction};
use hybrid_chunk::ProtoChunk;
use hybrid_data::block::{BlockId, BlockState};
use hybrid_data::fluid::FluidState;
use hybrid_world::chunks::Chunks;
use hybrid_world::entity::{EntityId, NetworkIds};
use hybrid_world::ticks::TickPriority;

use crate::block::weather::Climate;
use crate::block::{self, Behaviours};
use crate::state::Entities;

pub use crate::state::level::values::WorldValues;
pub use crate::state::level::{EntitySession, OwnSpawn};
pub use block_entity::{BlockEntities, BlockEntity};
pub use neighbors::NeighborUpdater;

mod settings;

pub use attributes::{LevelEnvironment, center as attributes_center};
pub use block_entity::{
    collect_component_with, foreign_key, read_state_codec, save_full as block_entity_save_full,
    update_packet as block_entity_update_packet, update_tag as block_entity_update_tag,
};
pub use border::{MAX_CENTER_COORDINATE, MAX_SIZE, Settings, WorldBorder, initialize_packet};
pub use explosion::{BlockInteraction, BlockResistance, ExplosionEvent, ExplosionStyle};
pub use fluid_shapes::FluidShapes;
pub use forced::{
    FORCED_TICKET_LEVEL, PortalTicket, SAVED_DATA as FORCED_SAVED_DATA, SavedTickets,
};
pub use game_event::{GameEventContext, frequency, notification_radius};
pub use live::{
    EVENT_RANGE, level_event_packet, particles_reach, sound_packet, sound_range,
    within as live_within,
};
pub use locate::{
    MAX_STRUCTURE_SEARCH_RADIUS, Search, StructuresLocate, claim_structure_at, search_with_event,
};
pub use particles::LevelParticles;
pub use place::PlaceArea;
pub use structure_refs::{SAVED_DATA as STRUCTURE_REFS_SAVED_DATA, StructureReferences};
pub use tiles::{Fork, MIN_CHUNKS, Phases, TileCosts, TileRun, inline_fork};
pub use timings::{BlockCost, BlockTimings};

pub use generation::Generation;
pub use settings::{
    ExploitSettings, LevelSettings, SpawnProtection, StructureSearchSettings, VoidDamage,
    WritingSettings,
};

pub use crate::update::UPDATE_LIMIT;

/// The state the level random holds while lent out ([`Level::lend_random`]).
const LENT_RANDOM: i64 = 0x4C45_4E54;

pub use crate::state::level::{
    BlockEvent, EventKind, Level, LevelEvent, LevelOutput, SectionChanges, Sound,
};

pub use crate::output::{
    SOUND_AMBIENT, SOUND_BLOCKS, SOUND_HOSTILE, SOUND_NEUTRAL, SOUND_PLAYERS, SOUND_RECORDS,
};
impl SectionChanges {
    /// Up to this many positions are checked by a scan.
    const SCAN: usize = 16;

    /// Adds `pos` unless it is already there.
    pub fn insert(&mut self, pos: BlockPos) {
        if let Some(seen) = &mut self.seen {
            if Self::mark(seen, pos) {
                self.positions.push(pos);
            }
        } else if !self.positions.contains(&pos) {
            self.positions.push(pos);
            if self.positions.len() > Self::SCAN {
                let mut seen = Box::new([0; 64]);
                for &p in &self.positions {
                    Self::mark(&mut seen, p);
                }
                self.seen = Some(seen);
            }
        }
    }

    /// Whether `pos` changed.
    pub fn contains(&self, pos: BlockPos) -> bool {
        match &self.seen {
            Some(seen) => {
                let (word, bit) = Self::bit(pos);
                seen[word] & bit != 0
            }
            None => self.positions.contains(&pos),
        }
    }

    /// The index of `pos` in its section: `(y * 16 + z) * 16 + x`, below 4096.
    #[inline]
    pub fn place(pos: BlockPos) -> usize {
        jcast::index((pos.y & 15) << 8 | (pos.z & 15) << 4 | (pos.x & 15))
    }

    /// The word and bit of `pos`.
    fn bit(pos: BlockPos) -> (usize, u64) {
        let index = Self::place(pos);
        (index >> 6, 1u64 << (index & 63))
    }

    /// Sets the bit of `pos`; whether it was clear.
    fn mark(seen: &mut [u64; 64], pos: BlockPos) -> bool {
        let (word, bit) = Self::bit(pos);
        let new = seen[word] & bit == 0;
        seen[word] |= bit;
        new
    }

    /// The positions in change order.
    pub fn positions(&self) -> &[BlockPos] {
        &self.positions
    }

    /// Whether no position changed.
    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }
}

impl LevelOutput {
    /// Adds a packet for the players near a position (position, range, packet).
    pub fn push_nearby(
        &mut self,
        entry: (hybrid_base::Vec3, f64, Arc<hybrid_protocol::SharedPacket>),
    ) {
        let (pos, range, packet) = entry;
        self.nearby_packets.push((pos, range, packet, None));
        self.order.push(EventKind::Nearby);
    }
}

/// Range of `destroyBlockProgress` in blocks (squared distance below 1024).
const DESTROY_PROGRESS_RANGE: f64 = 32.0;

// Read-only phases share the level between threads (parallel chunk ticks, `tiles`).
const _: () = {
    const fn shareable<T: Sync>() {}
    shareable::<Level>();
};

impl std::fmt::Debug for Level {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Level")
            .field("chunks", &self.chunks)
            .field("game_time", &self.game_time)
            .finish_non_exhaustive()
    }
}

/// Whether the block at `pos` touches no transparent block. Blocks that are not loaded or outside
/// the world count as opaque.
pub fn covered(chunks: &Chunks, pos: BlockPos) -> bool {
    Direction::ALL.iter().all(|&side| {
        chunks
            .block(pos.relative(side))
            .is_none_or(|s| BlockState(s).has(hybrid_data::block::flags::SOLID_RENDER))
    })
}

impl Level {
    /// Installs the plugin hooks of this world (only when plugins are loaded).
    pub fn set_hooks(&mut self, hooks: Arc<dyn crate::hooks::GameHooks + Send>) {
        self.entities.set_hooks(Arc::clone(&hooks));
        self.safe_point_due = hooks.safe_point_flag();
        self.phase_due = hooks.phase_flag();
        self.hooks = Some(hooks);
    }

    /// An apply point of plugin writes (`docs/architecture/plugin-world-access.md`): called
    /// after each step of the world (a scheduled tick with its updates, a block event, a block
    /// entity, a random tick, an entity's tick) where no borrow of the step is alive. The
    /// writes plugins queued during the step apply here; without them it is one relaxed load.
    #[inline]
    pub fn plugin_safe_point(&mut self) {
        self.plugin_safe_point_holding(None);
    }

    /// [`Self::plugin_safe_point`] while the step still holds `held` out of the level (the
    /// player whose packets are handled): writes to it wait for the next one.
    #[inline]
    pub fn plugin_safe_point_holding(&mut self, held: Option<u128>) {
        if self.plugin_safe_point_due()
            && let Some(hooks) = self.hooks.clone()
        {
            hooks.safe_point(self, held);
        }
    }

    /// Whether [`Self::plugin_safe_point`] has work: for apply points that first have to put
    /// back what the step took out of the level.
    #[inline]
    pub fn plugin_safe_point_due(&self) -> bool {
        self.safe_point_due
            .as_ref()
            .is_some_and(|due| due.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// Whether the world's phase boundary has plugin work: writes of its steps, or writes that
    /// wait for the whole world. Without plugins one branch.
    #[inline]
    pub fn plugin_phase_due(&self) -> bool {
        self.plugin_safe_point_due()
            || self
                .phase_due
                .as_ref()
                .is_some_and(|due| due.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// The plugin hooks when a plugin listens to `kind` ([`crate::hooks::EventKind`]): without
    /// plugins one branch, with plugins one bit of the subscription mask. Build the
    /// [`crate::hooks::Event`] only when this returns hooks.
    #[inline]
    pub fn hooks_for(
        &self,
        kind: crate::hooks::EventKind,
    ) -> Option<Arc<dyn crate::hooks::GameHooks + Send>> {
        match &self.hooks {
            Some(h) if h.wants(kind) => Some(Arc::clone(h)),
            _ => None,
        }
    }

    /// How many writes plugins made to this level so far ([`Self::note_plugin_write`]).
    #[inline]
    pub fn plugin_writes(&self) -> u64 {
        self.plugin_writes
    }

    /// Counts one plugin write (the server's plugin write path, never the game's own changes).
    #[inline]
    pub fn note_plugin_write(&mut self) {
        self.plugin_writes = self.plugin_writes.wrapping_add(1);
    }

    /// Whether a plugin listens to `kind` ([`Self::hooks_for`] without taking the hooks).
    #[inline]
    pub fn wants_hook(&self, kind: crate::hooks::EventKind) -> bool {
        self.hooks.as_ref().is_some_and(|h| h.wants(kind))
    }

    /// Installs the server's access to the full predicates of data pack loot conditions.
    pub fn set_loot_access(&mut self, access: Arc<dyn crate::state::loot::LootAccess>) {
        self.loot_access = Some(access);
    }

    /// The server's loot access ([`crate::loot::LevelLootWorld`]).
    pub fn loot_access(&self) -> Option<&dyn crate::state::loot::LootAccess> {
        self.loot_access.as_deref()
    }

    /// The installed plugin hooks, if any (for code that passes hooks on).
    pub fn hooks(&self) -> Option<&Arc<dyn crate::hooks::GameHooks + Send>> {
        self.hooks.as_ref()
    }

    /// The game state of a world over its chunk runtime.
    pub fn new(
        chunks: Chunks,
        settings: LevelSettings,
        behaviours: Arc<Behaviours>,
        network_ids: Arc<NetworkIds>,
        seed: i64,
    ) -> Level {
        let info = chunks.info();
        let min_y = info.min_y;
        let max_y = info.min_y + info.height.cast_signed() - 1;
        let mut entities = Entities::new();
        entities.item_obfuscation = settings.item_obfuscation;
        entities.dimension = info.dimension.as_str().into();
        let mut level = Level {
            chunks,
            entities: Box::new(entities),
            spare_entities: None,
            session: std::sync::Mutex::default(),
            tracking_effects: Vec::new(),
            updater: NeighborUpdater::new(settings.max_chained_neighbor_updates),
            settings,
            values: Arc::default(),
            behaviours,
            game_data: None,
            seeds: crate::seeds::Seeds::default(),
            network_ids,
            climate: None,
            tree_features: None,
            block_entities: BlockEntities::default(),
            pushed_up_players: Vec::new(),
            own_spawn: crate::state::level::OwnSpawn::default(),
            border: border::WorldBorder::default(),
            forced: forced::ForcedChunks::default(),
            generation: None,
            pistons: crate::block::piston::Scratch::default(),
            handling_tick: false,
            timings: None,
            wire_signals: true,
            redstone_memo: redstone_memo::RedstoneMemo::default(),
            torch_toggles: Vec::new(),
            prepared_chunks: Vec::new(),
            chunk_scratch: Vec::new(),
            visibility_scratch: Vec::new(),
            pending_entity_loads: Vec::new(),
            entity_loads_next_tick: Vec::new(),
            entity_nbt: FxHashMap::default(),
            parked_entities: FxHashMap::default(),
            record_cut: crate::state::cut::RecordCut::default(),
            entity_chunks: FxHashSet::default(),
            block_events: Vec::new(),
            block_event_set: FxHashSet::default(),
            random: LegacyRandom::new(seed),
            sound_seeds: LegacyRandom::new(seed ^ 0x50_4E_44_53),
            next_entity_seed: None,
            rand_value: LegacyRandom::new(seed ^ 0x5DEE_CE66).next_int(),
            tile_key: seed,
            fluid_shapes: Arc::default(),
            random_sequences: Arc::new(std::sync::Mutex::new(
                crate::random_sequences::RandomSequences::new(seed),
            )),
            weather: crate::state::survival::weather::LevelWeather::default(),
            game_time: 0,
            output: LevelOutput::default(),
            pending_blast: None,
            explosion_scratch: explosion::Scratch::default(),
            path_batch: None,
            lent_path_exclusions: None,
            custom_explosion: None,
            menu_requests: Vec::new(),
            sign_editors: Vec::new(),
            player_block_uses: Vec::new(),
            sleep_status: crate::state::survival::sleep::SleepStatus::default(),
            player_gives: Vec::new(),
            player_effects: Vec::new(),
            player_awards: Vec::new(),
            test_instance_actions: Vec::new(),
            maps: None,
            structure_refs: Arc::default(),
            searches: crate::state::level::searches::LevelSearches::default(),
            templates: None,
            packs: None,
            min_y,
            max_y,
            seed,
            spawner_env: crate::block::spawner::SpawnerEnv::default(),
            attribute_inputs: attributes::LevelEnvironment::default(),
            command_runner: None,
            loot_access: None,
            hooks: None,
            safe_point_due: None,
            phase_due: None,
            plugin_writes: 0,
            poi_changes: Vec::new(),
        };
        level.entities.poi = crate::poi::PoiManager::new_live();
        // Chunks that are visible already queue their entities for the end of the first tick.
        level.apply_visibility();
        level
    }

    /// Sets the server's structure templates.
    pub fn set_structure_templates(
        &mut self,
        templates: Arc<hybrid_worldgen::template::manager::StructureTemplateManager>,
    ) {
        self.templates = Some(templates);
    }

    /// Sets the data packs loaded at start.
    pub fn set_data_packs(&mut self, packs: Arc<hybrid_datapack::LoadedPacks>) {
        self.packs = Some(packs);
    }

    /// The data packs loaded at start (`registryAccess`), if the server has them.
    pub fn data_packs(&self) -> Option<&Arc<hybrid_datapack::LoadedPacks>> {
        self.packs.as_ref()
    }

    /// `getStructureTemplateManager`: the server's structure templates, if it has any.
    pub fn structure_templates(
        &self,
    ) -> Option<&Arc<hybrid_worldgen::template::manager::StructureTemplateManager>> {
        self.templates.as_ref()
    }

    /// Starts the level's own randoms anew from unique seeds, as `Level` makes them with
    /// `RandomSource.create()`. [`Self::new`] starts them from the world seed instead, so that
    /// scenarios repeat; a server's worlds call this first, as clients see what they draw.
    pub fn use_unique_randoms(&mut self) {
        let unique = || crate::seeds::generate_unique_seed().cast_signed();
        self.random = LegacyRandom::new(unique());
        self.sound_seeds = LegacyRandom::new(unique());
        self.rand_value = LegacyRandom::new(unique()).next_int();
        self.tile_key = unique();
    }

    /// What the tiles' random streams of parallel chunk ticks are seeded with
    /// ([`tiles::tile_seed`]).
    pub(crate) fn tile_key(&self) -> i64 {
        self.tile_key
    }

    /// `getSeed`.
    pub fn seed(&self) -> i64 {
        self.seed
    }

    /// `sendBlockUpdated` of a block entity whose client data changed: the block and a
    /// `block_entity_data` packet with its update tag go to the clients that see its chunk.
    pub fn send_block_entity_updated(&mut self, pos: BlockPos) {
        self.send_block_updated(pos);
        // The broadcast sends each position once.
        self.output.block_entity_updates.push(pos);
    }

    /// `player.openMenu(provider)` from block code: the player handlers open it.
    pub fn request_menu(&mut self, request: crate::state::menu::container::MenuRequest) {
        self.menu_requests.push(request);
    }

    /// The menus blocks asked to open since the last call.
    pub fn take_menu_requests(&mut self) -> Vec<crate::state::menu::container::MenuRequest> {
        std::mem::take(&mut self.menu_requests)
    }

    /// `player.openTextEdit(sign, side)` from block code.
    pub fn request_sign_editor(&mut self, player: EntityId, pos: BlockPos, front: bool) {
        self.sign_editors.push((player, pos, front));
    }

    /// Uses the server's map store.
    pub fn set_maps(&mut self, maps: Arc<crate::map::Maps>) {
        self.maps = Some(maps);
    }

    /// Uses saved structure start references.
    pub fn set_structure_refs(&mut self, refs: structure_refs::StructureReferences) {
        self.structure_refs = Arc::new(refs);
    }

    /// The references exploration maps added to structure starts.
    pub fn structure_refs(&self) -> &Arc<structure_refs::StructureReferences> {
        &self.structure_refs
    }

    /// The server's map store.
    pub fn maps_shared(&self) -> Option<Arc<crate::map::Maps>> {
        self.maps.clone()
    }

    /// The maps of the server.
    pub fn maps(&self) -> Option<&crate::map::Maps> {
        self.maps.as_deref()
    }

    /// `player.getInventory().add(stack)` (or drop) from block code.
    pub fn give_to_player(&mut self, player: EntityId, stack: crate::item::ItemStack) {
        if !stack.is_empty() {
            self.player_gives.push((player, stack));
        }
    }

    /// Takes the stacks blocks handed to players.
    pub fn take_player_gives(&mut self) -> Vec<(EntityId, crate::item::ItemStack)> {
        std::mem::take(&mut self.player_gives)
    }

    /// A block's effect on the player that used it ([`block::PlayerEffect`]).
    pub fn player_effect(&mut self, player: EntityId, effect: block::PlayerEffect) {
        self.player_effects.push((player, effect));
    }

    /// Takes the effects blocks had on players.
    pub fn take_player_effects(&mut self) -> Vec<(EntityId, block::PlayerEffect)> {
        std::mem::take(&mut self.player_effects)
    }

    /// `player.awardStat(stat, count)` from block code.
    pub fn award_stat(&mut self, player: EntityId, stat: crate::stats::Stat, count: i32) {
        self.player_awards
            .push((player, crate::advancements::award::Award::Stat(stat, count)));
    }

    /// `CriteriaTriggers.X.trigger(player, ...)` from block code.
    pub fn trigger(&mut self, player: EntityId, event: crate::state::advancements::trigger::Event) {
        self.player_awards
            .push((player, crate::advancements::award::Award::Trigger(event)));
    }

    /// `clearBlockEvents(bb)`: drops the queued block events inside `min..=max`.
    pub fn clear_block_events(&mut self, min: BlockPos, max: BlockPos) {
        let inside = |p: BlockPos| {
            (min.x..=max.x).contains(&p.x)
                && (min.y..=max.y).contains(&p.y)
                && (min.z..=max.z).contains(&p.z)
        };
        self.block_events.retain(|e| !inside(e.pos));
        self.block_event_set.retain(|e| !inside(e.pos));
    }

    /// Takes the statistics and triggers block code awarded since the last call.
    pub fn take_player_awards(&mut self) -> Vec<(EntityId, crate::advancements::award::Award)> {
        std::mem::take(&mut self.player_awards)
    }

    /// Marks that a plugin cancelled a block interaction, so the caller resyncs inventory.
    pub fn mark_plugin_denied(&mut self) {
        self.entities.membership.plugin_denied = true;
    }

    /// Takes and clears the flag set by [`Self::mark_plugin_denied`].
    pub fn take_plugin_denied(&mut self) -> bool {
        std::mem::take(&mut self.entities.membership.plugin_denied)
    }

    /// Takes the sign editors blocks asked to open.
    pub fn take_sign_editors(&mut self) -> Vec<(EntityId, BlockPos, bool)> {
        std::mem::take(&mut self.sign_editors)
    }

    /// A bed or respawn anchor a player used: the player's side runs after its packets
    /// ([`crate::survival::sleep::run_block_uses`]).
    pub fn player_block_use(
        &mut self,
        player: EntityId,
        pos: BlockPos,
        kind: crate::block::bed::PlayerBlockUse,
    ) {
        self.player_block_uses.push((player, pos, kind));
    }

    /// Takes the bed and anchor uses since the last call.
    pub fn take_player_block_uses(
        &mut self,
    ) -> Vec<(EntityId, BlockPos, crate::block::bed::PlayerBlockUse)> {
        std::mem::take(&mut self.player_block_uses)
    }

    /// `setChanged` + `sendBlockUpdated` of a block entity whose client data changed: the
    /// clients near it get its data again.
    pub fn block_entity_changed(&mut self, pos: BlockPos) {
        self.block_entities.touch(pos.chunk());
        self.output.block_entity_updates.push(pos);
    }

    /// `state.attack(level, pos, player)` of the block at `pos`.
    pub fn attack_block(&mut self, pos: BlockPos, player: EntityId) {
        let state = self.block(pos);
        if let Some(f) = self.behaviours.get(state.block()).attack {
            f(self, state, pos, player);
        }
    }

    /// `state.useItemOn(stack, level, player, hand, hit)` of the block at `pos`.
    pub fn use_item_on(
        &mut self,
        pos: BlockPos,
        context: &block::UseContext,
        stack: &mut crate::item::ItemStack,
    ) -> block::ItemInteraction {
        let state = self.block(pos);
        match self.behaviours.get(state.block()).use_item_on {
            Some(f) => f(self, state, pos, context, stack),
            None => block::ItemInteraction::TryWithEmptyHand,
        }
    }

    /// Replaces the rules and budgets (config reload between ticks).
    pub fn set_settings(&mut self, settings: LevelSettings) {
        self.updater
            .set_max_chained(settings.max_chained_neighbor_updates);
        self.entities.item_obfuscation = settings.item_obfuscation;
        self.settings = settings;
    }

    /// Sets the world's biomes, for the biome dependent simulation (freezing).
    pub fn set_climate(&mut self, climate: Arc<Climate>) {
        self.climate = Some(climate);
    }

    /// The world's biomes, if known.
    pub fn climate(&self) -> Option<&Climate> {
        self.climate.as_deref()
    }

    /// Sets the tree features saplings grow into (none: saplings do not grow into trees).
    pub fn set_tree_features(&mut self, trees: Arc<crate::block::tree::TreeFeatures>) {
        self.tree_features = Some(trees);
    }

    /// The tree features saplings grow into.
    pub fn tree_features(&self) -> Option<&Arc<crate::block::tree::TreeFeatures>> {
        self.tree_features.as_ref()
    }

    /// `getBiome(pos)`: the biome of the block in its chunk (Vanilla 26.4 keeps biomes per
    /// block; Y clamped to the chunk, `ChunkAccess.getBiome`); the default biome outside live
    /// chunks.
    pub fn biome(&self, pos: BlockPos) -> u16 {
        self.biome_near(pos, None)
    }

    /// [`Level::biome`] with a full chunk already looked up (`near`), used when the biome
    /// lies in it.
    pub fn biome_near(&self, pos: BlockPos, near: Option<&ProtoChunk>) -> u16 {
        let default = self.chunks.info().default_biome;
        let at = ChunkPos::new(pos.x >> 4, pos.z >> 4);
        let found = match near {
            Some(c) if c.pos == at => Some(c),
            _ => self.chunks.biome_chunk(at),
        };
        found.map_or(default, |chunk| stored_biome(&chunk.chunk, pos))
    }

    /// The server's game data (loot tables, recipes, tags); `None` without data packs.
    #[inline]
    pub fn game_data(&self) -> Option<&hybrid_gamedata::GameData> {
        self.game_data.as_deref()
    }

    /// The server's game data as a shared handle, for work handed to other threads.
    pub fn game_data_arc(&self) -> Option<&Arc<hybrid_gamedata::GameData>> {
        self.game_data.as_ref()
    }

    /// Installs the server's game data (at start and after `/reload`, before the next tick).
    pub fn set_game_data(&mut self, data: Option<Arc<hybrid_gamedata::GameData>>) {
        let same = match (&self.game_data, &data) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.game_data = data;
        }
    }

    /// The block behaviours.
    pub fn behaviours(&self) -> &Arc<Behaviours> {
        &self.behaviours
    }

    /// The server-wide network id counter.
    pub fn network_ids(&self) -> &NetworkIds {
        &self.network_ids
    }

    /// The entities, the network ids and the level random at once.
    pub fn entity_parts(&mut self) -> (&mut Entities, &NetworkIds, &mut LegacyRandom) {
        (&mut self.entities, &self.network_ids, &mut self.random)
    }

    /// The server-wide network id counter, shared.
    pub fn network_ids_arc(&self) -> &Arc<NetworkIds> {
        &self.network_ids
    }

    /// The level random (`level.getRandom()`).
    pub fn random(&mut self) -> &mut LegacyRandom {
        &mut self.random
    }

    /// The level random, to read (e.g. to draw ahead on a copy).
    pub fn random_ref(&self) -> &LegacyRandom {
        &self.random
    }

    /// Lends the level random out for an [`Env`](crate::state::context::Env) while the level is
    /// borrowed elsewhere (entity ticks take `&Level` and draw `level.getRandom()` through the
    /// `Env`); [`Level::restore_random`] gives it back. Nothing may draw from the level's own
    /// random in between: it holds a marker that `restore_random` checks.
    pub fn lend_random(&mut self) -> LegacyRandom {
        std::mem::replace(&mut self.random, LegacyRandom::from_state(LENT_RANDOM))
    }

    /// Gives back the random of [`Level::lend_random`].
    pub fn restore_random(&mut self, random: LegacyRandom) {
        debug_assert_eq!(
            self.random.state(),
            LENT_RANDOM,
            "the level random was drawn from while lent out"
        );
        self.random = random;
    }

    /// Makes the level clip fluids with `shapes` (the server's, shared with its other levels).
    pub fn set_fluid_shapes(&mut self, shapes: Arc<fluid_shapes::FluidShapes>) {
        self.fluid_shapes = shapes;
    }

    /// The fluid shapes the level's clips use ([`fluid_shapes`]).
    #[inline]
    pub fn fluid_shapes(&self) -> &fluid_shapes::FluidShapes {
        &self.fluid_shapes
    }

    /// Shares the server's random sequences (every world of a server draws from the same).
    pub fn set_random_sequences(
        &mut self,
        sequences: Arc<std::sync::Mutex<crate::random_sequences::RandomSequences>>,
    ) {
        self.random_sequences = sequences;
    }

    /// The server's random sequences.
    pub fn random_sequences(
        &self,
    ) -> &Arc<std::sync::Mutex<crate::random_sequences::RandomSequences>> {
        &self.random_sequences
    }

    /// Sets `randValue`, the LCG of random tick positions (parity scenarios start it from a
    /// known value).
    pub fn set_rand_value(&mut self, value: i32) {
        self.rand_value = value;
    }

    /// Sets the rain and thunder levels (the world's weather after `advanceWeatherCycle`).
    pub fn set_weather(&mut self, weather: crate::state::survival::weather::LevelWeather) {
        self.weather = weather;
    }

    /// The rain and thunder levels.
    pub fn weather(&self) -> crate::state::survival::weather::LevelWeather {
        self.weather
    }

    /// `isRaining`.
    pub fn is_raining(&self) -> bool {
        self.weather.is_raining()
    }

    /// `isThundering`.
    pub fn is_thundering(&self) -> bool {
        self.weather.is_thundering()
    }

    /// `Level.precipitationAt(pos)`: what falls at `pos` now.
    pub fn precipitation_at(&self, pos: BlockPos) -> crate::block::weather::Precipitation {
        use crate::block::weather::Precipitation;
        if !self.is_raining() || self.light(pos).0 < 15 {
            return Precipitation::None;
        }
        if self.heightmap_y(hybrid_chunk::HeightmapKind::MotionBlocking, pos) > pos.y {
            return Precipitation::None;
        }
        crate::block::weather::biome_precipitation(self, pos, pos)
    }

    /// `Level.isRainingAt(pos)`.
    pub fn is_raining_at(&self, pos: BlockPos) -> bool {
        self.precipitation_at(pos) == crate::block::weather::Precipitation::Rain
    }

    /// `getHeightmapPos(kind, pos).getY()`: the first free y of the column; the world's bottom
    /// outside live chunks.
    pub fn heightmap_y(&self, kind: hybrid_chunk::HeightmapKind, pos: BlockPos) -> i32 {
        self.chunks
            .chunk(pos.chunk())
            .and_then(|c| {
                let map = c.chunk.heightmaps().get(kind)?;
                let relative = map.get((pos.x & 15).cast_unsigned(), (pos.z & 15).cast_unsigned());
                Some(c.chunk.min_y() + relative.cast_signed())
            })
            .unwrap_or(self.min_y)
    }

    /// `getRandomSequence(key)`: runs `f` with the named random of loot tables.
    pub fn with_random_sequence<R>(
        &self,
        key: &str,
        f: impl FnOnce(&mut hybrid_base::random::XoroshiroRandom) -> R,
    ) -> R {
        let mut sequences = self
            .random_sequences
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(sequences.get(key))
    }

    /// The game time.
    pub fn game_time(&self) -> i64 {
        self.game_time
    }

    /// `ServerLevel.isHandlingTick()`: between the start of the tick and the end of the block
    /// events.
    pub fn is_handling_tick(&self) -> bool {
        self.handling_tick
    }

    /// Sets `handlingTick`: `true` from the start of the world tick until its block events ran
    /// (`ServerLevel.tick`), `false` while players' packets are handled.
    pub fn set_handling_tick(&mut self, handling: bool) {
        self.handling_tick = handling;
    }

    /// Lowest block Y.
    pub fn min_y(&self) -> i32 {
        self.min_y
    }

    /// Highest block Y.
    pub fn max_y(&self) -> i32 {
        self.max_y
    }

    /// `isInsideBuildHeight` / `isInValidBounds` for Y.
    #[inline]
    pub fn in_height(&self, y: i32) -> bool {
        y >= self.min_y && y <= self.max_y
    }

    /// What to send to clients; the server drains it after the tick.
    pub fn output(&mut self) -> &mut LevelOutput {
        &mut self.output
    }

    // --- Reading -------------------------------------------------------------------------

    /// `getBlockState(pos)` of the world thread (the tick view, see [`view`]): void air below
    /// and above the world, air in chunks that are not live.
    #[inline(always)]
    pub fn block(&self, pos: BlockPos) -> BlockState {
        match self.chunks.block(pos) {
            Some(state) => BlockState(state),
            None if self.in_height(pos.y) => BlockState::AIR,
            None => block::VOID_AIR,
        }
    }

    /// Whether clients may not have the real block at `pos`: Anti-Xray is on and the block is
    /// covered. A player who asks for such a block (by clicking, digging or picking it) gets no
    /// answer, whatever the block is, so its client keeps the block it was last sent: the hidden
    /// one, or the real one after a change nearby.
    pub fn hides_block(&self, pos: BlockPos) -> bool {
        self.settings.hidden_below.is_some_and(|top| pos.y < top) && covered(&self.chunks, pos)
    }

    /// [`Level::block`] if the position is loaded ([`Level::is_loaded`]), with one chunk
    /// lookup inside the build height.
    #[inline]
    pub fn loaded_block(&self, pos: BlockPos) -> Option<BlockState> {
        if self.in_height(pos.y) {
            self.chunks.accessible_block(pos).map(BlockState)
        } else {
            self.is_loaded(pos).then_some(block::VOID_AIR)
        }
    }

    /// The pure read view ([`view`]): reads without side effects for collision, path finding
    /// and code on other threads.
    #[inline]
    pub fn view(&self) -> view::LevelView<'_> {
        view::LevelView::new(
            self.chunks.view(),
            &self.border,
            &self.block_entities,
            &self.fluid_shapes,
            self.min_y,
            self.max_y,
        )
    }

    /// `getBlockState(pos)` with the chunk loaded first like Vanilla: a chunk that is not
    /// accessible is loaded or generated synchronously and stays accessible for a tick
    /// ([`Level::load_chunk`]). [`Level::block`] reads without loading.
    pub fn block_loading(&mut self, pos: BlockPos) -> BlockState {
        if self.in_height(pos.y) {
            if let Some(state) = self.chunks.loaded_now_block(pos) {
                return BlockState(state);
            }
            self.load_chunk(pos.chunk());
        }
        self.block(pos)
    }

    /// `getChunk(x, z)` (`ServerChunkCache.getChunk(x, z, FULL, true)`): a chunk that is not
    /// accessible gets a temporary `unknown` ticket and is loaded or generated while the
    /// world thread waits; chunks that became live get their block entities.
    /// The `CHUNK_LOAD` handlers of a chunk loaded inside a running game action write only
    /// the chunks' plugin data ([`crate::hooks::LentWrites::PluginData`]): the action does not
    /// re-validate what it read before.
    #[inline]
    pub fn load_chunk(&mut self, chunk: ChunkPos) {
        if self.load_now(chunk) {
            self.finish_promotions(&mut Vec::new(), crate::hooks::LentWrites::PluginData);
        }
    }

    /// [`Level::load_chunk`] for a plugin that holds the level writable (its task, or a hook
    /// site that lent [`crate::hooks::LentWrites::World`] and re-validates on
    /// [`Level::plugin_writes`]): the `CHUNK_LOAD` handlers write blocks at once, as on Paper.
    pub fn load_chunk_for_plugin(&mut self, chunk: ChunkPos) {
        if self.load_now(chunk) {
            self.finish_promotions(&mut Vec::new(), crate::hooks::LentWrites::World);
        }
    }

    /// `ServerLevel.setChunkForced`: adds or removes the forced ticket; a newly forced chunk
    /// is loaded right away (`getChunk`), so the commands after `/forceload add` reach it in
    /// the same tick. Whether anything changed.
    pub fn set_chunk_forced(&mut self, chunk: ChunkPos, forced: bool) -> bool {
        let changed = self.forced.set(&mut self.chunks, chunk, forced);
        if forced && changed {
            self.load_chunk(chunk);
        }
        changed
    }

    /// Adds or removes forced tickets for a batch of chunks and loads newly forced ones in
    /// bounded parallel waves, preserving same-tick `/forceload` semantics without serializing
    /// chunk generation one-by-one.
    pub fn set_chunks_forced_batch(&mut self, chunks: &[ChunkPos], forced: bool) -> Vec<ChunkPos> {
        let mut changed = Vec::new();
        for &chunk in chunks {
            if self.forced.set(&mut self.chunks, chunk, forced) {
                changed.push(chunk);
            }
        }
        if forced && !changed.is_empty() {
            let max_in_flight = hybrid_platform::env::var("HYBRID_CHUNK_BATCH_IN_FLIGHT")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                .map_or(8, |n| n.clamp(1, 64));
            if self.chunks.load_batch_now(&changed, max_in_flight) > 0 {
                self.finish_promotions(&mut Vec::new(), crate::hooks::LentWrites::World);
            }
        }
        changed
    }

    /// `getFluidState(pos)`.
    #[inline]
    pub fn fluid(&self, pos: BlockPos) -> FluidState {
        self.block(pos).fluid_state()
    }

    /// `isLoaded(pos)` / `hasChunkAt`: the position is in an accessible full chunk (level up
    /// to full).
    #[inline]
    pub fn is_loaded(&self, pos: BlockPos) -> bool {
        self.chunks.is_accessible(pos.chunk())
    }

    /// `ServerLevel.mayInteract(player, pos)`: outside the spawn protection (unless an operator)
    /// and inside the world border.
    pub fn may_interact(&self, player: EntityId, pos: BlockPos) -> bool {
        !self.settings.spawn_protection.protects(player, pos)
            && self
                .border
                .is_within_bounds(f64::from(pos.x), f64::from(pos.z))
    }

    /// `getBrightness(LightLayer.SKY / BLOCK, pos)` as `(sky, block)`.
    pub fn light(&self, pos: BlockPos) -> (i32, i32) {
        let Some(chunk) = self.chunks.chunk(pos.chunk()) else {
            return (if self.settings.has_sky_light { 15 } else { 0 }, 0);
        };
        let light = chunk.chunk.light();
        let index = (pos.y >> 4) - (chunk.chunk.min_section() - 1);
        let (x, y, z) = (
            (pos.x & 15).cast_unsigned(),
            (pos.y & 15).cast_unsigned(),
            (pos.z & 15).cast_unsigned(),
        );
        let Ok(index) = usize::try_from(index) else {
            return (0, 0);
        };
        let block = light
            .block()
            .get(index)
            .map_or(0, |l| i32::from(l.get(x, y, z)));
        let sky = if !self.settings.has_sky_light {
            0
        } else if index >= light.len() {
            15
        } else {
            // Sections without sky data read like the data above them: full light above the
            // highest data, as the client does.
            light.sky()[index..]
                .iter()
                .find(|l| !matches!(l, hybrid_chunk::LightNibbles::Absent))
                .map_or(15, |l| {
                    if std::ptr::eq(l, &raw const light.sky()[index]) {
                        i32::from(l.get(x, y, z))
                    } else {
                        i32::from(l.get(x, 0, z))
                    }
                })
        };
        (sky, block)
    }

    /// `getRawBrightness(pos, 0)`.
    pub fn raw_brightness(&self, pos: BlockPos) -> i32 {
        let (sky, block) = self.light(pos);
        sky.max(block)
    }

    /// `getMaxLocalRawBrightness(pos)`: like [`Self::raw_brightness`] with the sky darkened by
    /// this tick's `skyDarken` (the time of day and the weather).
    pub fn max_local_raw_brightness(&self, pos: BlockPos) -> i32 {
        let (sky, block) = self.light(pos);
        (sky - self.spawner_env.env.sky_darken).max(block)
    }

    // --- Scheduled ticks and events --------------------------------------------------------

    /// `scheduleTick(pos, block, delay)`.
    pub fn schedule_block_tick(&mut self, pos: BlockPos, block: BlockId, delay: i32) {
        self.chunks
            .schedule_block_tick(pos, block.0, delay, TickPriority::NORMAL);
    }

    /// `scheduleTick(pos, block, delay, priority)`.
    pub fn schedule_block_tick_with(
        &mut self,
        pos: BlockPos,
        block: BlockId,
        delay: i32,
        priority: TickPriority,
    ) {
        self.chunks
            .schedule_block_tick(pos, block.0, delay, priority);
    }

    /// `scheduleTick(pos, fluid, delay)`; `fluid` is a fluid id.
    pub fn schedule_fluid_tick(&mut self, pos: BlockPos, fluid: u16, delay: i32) {
        self.chunks
            .schedule_fluid_tick(pos, fluid, delay, TickPriority::NORMAL);
    }

    /// `blockEvent(pos, block, a, b)`: queued unless the same event is queued already.
    pub fn block_event(&mut self, pos: BlockPos, block: BlockId, a: i32, b: i32) {
        let event = BlockEvent { pos, block, a, b };
        if self.block_event_set.insert(event) {
            self.block_events.push(event);
        }
    }

    /// `playSound(except, pos, sound, source, volume, pitch)` at the block's centre.
    pub fn play_block_sound(
        &mut self,
        except: Option<EntityId>,
        pos: BlockPos,
        sound: u16,
        source: u8,
        volume: f32,
        pitch: f32,
    ) {
        let (x, y, z) = (
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        );
        self.play_sound(except, x, y, z, sound, source, volume, pitch);
    }

    /// `playSound(except, x, y, z, sound, source, volume, pitch)`.
    #[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
    pub fn play_sound(
        &mut self,
        except: Option<EntityId>,
        x: f64,
        y: f64,
        z: f64,
        sound: u16,
        source: u8,
        volume: f32,
        pitch: f32,
    ) {
        if sound == hybrid_data::block::NO_SOUND {
            return;
        }
        let seed = self.sound_seeds.next_long();
        self.play_seeded_sound(except, x, y, z, sound, source, volume, pitch, seed);
    }

    /// `playSeededSound(except, x, y, z, sound, source, volume, pitch, seed)`.
    #[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
    pub fn play_seeded_sound(
        &mut self,
        except: Option<EntityId>,
        x: f64,
        y: f64,
        z: f64,
        sound: u16,
        source: u8,
        volume: f32,
        pitch: f32,
        seed: i64,
    ) {
        let sound = Sound {
            sound,
            source,
            x,
            y,
            z,
            volume,
            pitch,
            seed,
            except,
        };
        if self.sends_live() {
            let packet = live::sound_packet(&sound);
            let range = live::sound_range(volume);
            let entities = &self.entities;
            self.output
                .live
                .send_within(entities, (x, y, z), range, except, &packet);
            return;
        }
        self.output.sounds.push(sound);
        self.output.order.push(EventKind::Sound);
    }

    /// `playSound(null, entity, sound, source, volume, pitch)`: a sound that follows the entity
    /// on the client (`ClientboundSoundEntityPacket`).
    pub fn play_entity_sound(
        &mut self,
        entity: EntityId,
        sound: &str,
        source: hybrid_protocol::packets::play::clientbound::SoundSource,
        volume: f32,
        pitch: f32,
    ) {
        let Some((pos, entity_id)) = self
            .entities
            .store
            .get(entity)
            .map(|e| (e.pos(), e.network_id().0))
        else {
            return;
        };
        let packet = hybrid_protocol::SharedPacket::of(
            &hybrid_protocol::packets::play::clientbound::SoundEntity {
                sound: crate::output::sound_event(sound),
                source,
                entity_id,
                volume,
                pitch,
                seed: self.sound_seeds.next_long(),
            },
        );
        let range = f64::from(if volume > 1.0 { 16.0 * volume } else { 16.0 });
        self.output().push_nearby((pos, range, packet));
    }

    /// Whether events go out at once ([`live`]): while the server handles packets and no
    /// event that waits (an explosion, a global level event, an entity packet) came before.
    pub(crate) fn sends_live(&self) -> bool {
        !self.output.live.is_empty() && self.output.order.iter().all(|&k| k == EventKind::Block)
    }

    /// `globalLevelEvent(event, pos, data)`.
    pub fn global_level_event(&mut self, event: i32, pos: BlockPos, data: i32) {
        self.output.global_level_events.push((event, pos, data));
        self.output.order.push(EventKind::Global);
    }

    /// `destroyBlockProgress(id, pos, progress)`: the crack overlay of `breaker` (a network
    /// id) for the players closer than 32 blocks to the block's corner, except `except` (the
    /// breaker's entity). A value outside 0–9 removes it; the packet carries its low byte.
    pub fn destroy_block_progress(
        &mut self,
        breaker: i32,
        except: Option<EntityId>,
        pos: BlockPos,
        progress: i32,
    ) {
        use hybrid_protocol::packets::play::clientbound::BlockDestruction;
        let packet = hybrid_protocol::SharedPacket::of(&BlockDestruction {
            id: breaker,
            pos,
            // `writeByte`: the low eight bits (a dig that goes on long past its end counts
            // beyond 255).
            progress: u8::try_from(progress & 0xff).unwrap_or(u8::MAX),
        });
        let at = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
        if self.sends_live() {
            let entities = &self.entities;
            self.output
                .live
                .send_within(entities, at, DESTROY_PROGRESS_RANGE, except, &packet);
            return;
        }
        self.output.nearby_packets.push((
            hybrid_base::Vec3::new(at.0, at.1, at.2),
            DESTROY_PROGRESS_RANGE,
            packet,
            except,
        ));
        self.output.order.push(EventKind::Nearby);
    }

    /// `levelEvent(source, event, pos, data)`.
    pub fn level_event(&mut self, source: Option<EntityId>, event: i32, pos: BlockPos, data: i32) {
        if self.sends_live() {
            let packet = Arc::new(live::level_event_packet(event, pos, data, false));
            let at = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
            let entities = &self.entities;
            self.output
                .live
                .send_within(entities, at, live::EVENT_RANGE, source, &packet);
            return;
        }
        self.output.level_events.push(LevelEvent {
            event,
            pos,
            data,
            source,
        });
        self.output.order.push(EventKind::Level);
    }

    /// Restarts the seeds of new entities' randoms from `seed` (in the parity streams this
    /// level shares, see [`crate::seeds::ParitySeeds::set_entity_stream`]).
    pub fn set_entity_seed(&mut self, seed: i64) {
        self.seeds.parity_mut().set_entity_stream(Some(seed));
    }

    /// The own random of a new entity (`Entity.random`); every entity the level creates
    /// takes one, in creation order.
    pub fn new_entity_random(&mut self) -> LegacyRandom {
        LegacyRandom::new(self.seeds.entity_seed())
    }

    /// A random UUID for a new entity (`Mth.createInsecureUUID(entity.random)`): drawn from a
    /// random of its own, as Vanilla's entities draw it from theirs, so spawning entities does
    /// not shift the level random.
    pub fn new_uuid(&mut self) -> u128 {
        self.new_uuid_and_seed().0
    }

    /// [`Self::new_uuid`] with the seed of the new entity's own random.
    pub fn new_uuid_and_seed(&mut self) -> (u128, i64) {
        // A new entity: it takes its seed like Vanilla's constructor.
        let seed = crate::seeds::new_entity_seed(&self.seeds);
        // Unique per process like Vanilla's: a random seeded from the world seed would give
        // every dimension and every restart the same UUIDs, and a loaded entity whose UUID is
        // live already is discarded.
        (crate::seeds::new_uuid(&self.seeds), seed)
    }

    /// Whether `pos` lies in a chunk where blocks tick.
    pub fn is_block_ticking(&self, chunk: ChunkPos) -> bool {
        self.chunks.is_block_ticking(chunk)
    }
}

/// `ChunkAccess.getBiome`: the block's biome, Y clamped to the chunk.
#[allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "Java's primitive cast"
)]
pub fn stored_biome(chunk: &hybrid_chunk::Chunk, pos: BlockPos) -> u16 {
    let sections = chunk.biome_sections();
    let min_y = chunk.min_section() * 16;
    let max_y = (min_y + jcast::len(sections.len()) * 16 - 1).max(min_y);
    let y = pos.y.clamp(min_y, max_y);
    let index = usize::try_from((y - min_y) >> 4).unwrap_or(0);
    sections.get(index).map_or(0, |s| {
        s.biome((pos.x & 15) as u32, (y & 15) as u32, (pos.z & 15) as u32)
    })
}
