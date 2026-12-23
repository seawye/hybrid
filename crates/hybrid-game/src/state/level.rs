use crate::state::block::Behaviours;
use crate::state::block::weather::Climate;
use crate::state::callback::{World, WorldTypes};
use crate::state::level::block_entity::BlockEntities;
use crate::state::level::generation::Generation;
use crate::state::level::neighbors::NeighborUpdater;
use crate::state::level::settings::LevelSettings;
use crate::state::{Entities, block};
use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_base::random::LegacyRandom;
use hybrid_base::{BlockPos, ChunkPos, SectionPos};
use hybrid_data::block::BlockId;
use hybrid_world::chunks::Chunks;
use hybrid_world::entity::{EntityId, NetworkIds};
use std::sync::Arc;

/// A block event (`BlockEventData`): run at the end of the tick, then sent to nearby players.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockEvent {
    /// Position.
    pub pos: BlockPos,
    /// The block that queued it; the event is dropped if the block changed.
    pub block: BlockId,
    /// First parameter.
    pub a: i32,
    /// Second parameter.
    pub b: i32,
}

/// A level event (`levelEvent`: sounds and particles of the client), sent to players within 64
/// blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelEvent {
    /// Event id (`LevelEvent`).
    pub event: i32,
    /// Position.
    pub pos: BlockPos,
    /// Event data.
    pub data: i32,
    /// The player that caused it and predicted it locally; it is not sent to them.
    pub source: Option<EntityId>,
}

/// A sound at a position (`playSound`, `ClientboundSoundPacket`), sent to players within its
/// range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    /// `minecraft:sound_event` id.
    pub sound: u16,
    /// `SoundSource` ordinal.
    pub source: u8,
    /// Position.
    pub x: f64,
    /// Position.
    pub y: f64,
    /// Position.
    pub z: f64,
    /// Volume; the range is `16 * max(volume, 1)` blocks.
    pub volume: f32,
    /// Pitch.
    pub pitch: f32,
    /// Seed of the client's random variation.
    pub seed: i64,
    /// The player that caused it and played it locally; it is not sent to them.
    pub except: Option<EntityId>,
}

/// The changed positions of one section, each once, in change order. Long lists check for
/// duplicates with a bit per block instead of a scan (a `fill` changes whole sections).
#[derive(Debug, Default, Clone)]
pub struct SectionChanges {
    pub(crate) positions: Vec<BlockPos>,
    pub(crate) seen: Option<Box<[u64; 64]>>,
}

/// What the world sends after a tick: changed blocks per section, block events, level events
/// and sounds. Filled by the simulation, drained by the server.
#[derive(Debug, Default)]
pub struct LevelOutput {
    /// Changed positions (`ChunkHolder.blockChanged`), deduplicated per section, in change
    /// order.
    pub changed: FxHashMap<SectionPos, SectionChanges>,
    /// Block events that ran (`ClientboundBlockEventPacket`).
    pub block_events: Vec<BlockEvent>,
    /// Level events.
    pub level_events: Vec<LevelEvent>,
    /// Sounds.
    pub sounds: Vec<Sound>,
    /// Server particles (`sendParticles`).
    pub particles: Vec<hybrid_protocol::packets::play::clientbound::LevelParticles>,
    /// Explosions.
    pub explosions: Vec<explosion::ExplosionEvent>,
    /// The damage of the living entities explosions hit, for the mob system.
    pub explosion_hurts: Vec<explosion::ExplosionHurt>,
    /// The damage of the living entities falling blocks land on, for the mob system.
    pub falling_hurts: Vec<crate::state::block::falling::FallingHurt>,
    /// Magic damage block entities deal (conduits): target and amount.
    pub magic_hurts: Vec<(hybrid_world::entity::EntityId, f32)>,
    /// The explosion damage of rockets in other worlds attached to players here.
    pub rocket_hurts: Vec<(hybrid_world::entity::EntityId, crate::output::RocketHurt)>,
    /// Experience to award at a position (`ExperienceOrb.award`; orbs are not simulated yet).
    pub experience: Vec<(hybrid_base::Vec3, i32)>,
    /// Block entities whose client data changed (`sendBlockUpdated` of a block entity).
    pub block_entity_updates: Vec<BlockPos>,
    /// Global level events (`globalLevelEvent`: event, position, data), heard by every player
    /// of the server.
    pub global_level_events: Vec<(i32, BlockPos, i32)>,
    /// Wither skeleton skulls players placed, for the wither's summon check
    /// (`WitherSkullBlock.setPlacedBy`).
    pub summon_checks: Vec<BlockPos>,
    /// `PiglinAi.angerNearbyPiglins` calls of the players' block uses and breaks (player,
    /// `onlyIfTheySeeThePlayer`), run before the entities tick.
    pub piglin_anger: Vec<(hybrid_world::entity::EntityId, bool)>,
    /// An end crystal was placed: the End fight tries to respawn the dragon (`tryRespawn`).
    pub try_dragon_respawn: bool,
    /// What the dragon and the crystals reported outside the entity tick (commands), handed
    /// to the End fight before its next tick.
    pub dragon_events: Vec<crate::state::mob::boss::dragon::fight::DragonEvent>,
    /// Packets for the players near a position (position, range, packet, the player that
    /// does not get it): equipment a dispenser put on an armor stand, crack progress.
    pub nearby_packets: Vec<(
        hybrid_base::Vec3,
        f64,
        Arc<hybrid_protocol::SharedPacket>,
        Option<EntityId>,
    )>,
    /// The kinds of the events above in the order they happened: Vanilla sends each when it
    /// happens. Events added without an entry follow those of their kind that have one.
    pub order: Vec<EventKind>,
    /// How many of [`Self::order`] happened before `broadcastChangedChunks`.
    pub before_chunks: usize,
    /// The players that get sounds, level events and particles at once while the server
    /// handles packets ([`live`]).
    pub live: live::LiveReceivers,
}

/// The kind of an event of [`LevelOutput`], for [`LevelOutput::order`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// [`LevelOutput::global_level_events`].
    Global,
    /// [`LevelOutput::level_events`].
    Level,
    /// [`LevelOutput::particles`].
    Particles,
    /// [`LevelOutput::explosions`].
    Explosion,
    /// [`LevelOutput::sounds`].
    Sound,
    /// [`LevelOutput::nearby_packets`].
    Nearby,
    /// [`LevelOutput::block_events`].
    Block,
}

/// What entity work outside the world's tick (commands, plugin calls) runs with besides the
/// entities: a mob context and the effects it produces. Owned by its [`Level`] and lent like
/// the entities, so that their lists keep their capacity from one use to the next.
pub struct EntitySession<C: WorldTypes = World> {
    pub cx: C::MobContext,
    pub out: Vec<crate::output::Effect>,
}

impl<C: WorldTypes> Default for EntitySession<C>
where
    C::MobContext: Default,
{
    fn default() -> Self {
        EntitySession {
            cx: C::MobContext::default(),
            out: Vec::new(),
        }
    }
}

impl<C: WorldTypes> std::fmt::Debug for EntitySession<C>
where
    C::MobContext: std::fmt::Debug,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntitySession")
            .field("cx", &self.cx)
            .field("out", &self.out)
            .finish()
    }
}

/// The game state of one world.
pub struct Level {
    /// Chunks, tickets, scheduled ticks.
    pub chunks: Chunks,
    /// Entities; boxed, so lending them out of the level ([`Level::lend_entities`]) moves a
    /// pointer, not the whole set.
    pub entities: Box<Entities>,
    /// The empty set that stands in for the entities while they are lent out.
    pub(crate) spare_entities: Option<Box<Entities>>,
    /// The mob context and effect list of entity work outside the tick, kept between uses
    /// ([`Level::lend_session`]); `None` while lent out. Reached through `&mut` only
    /// (`get_mut`, never locked): the mutex just lets the level be shared while the context's
    /// search caches are not.
    pub(crate) session: std::sync::Mutex<Option<Box<EntitySession>>>,
    /// Rules and budgets.
    pub settings: LevelSettings,
    /// The world's game rules, weather, clocks and difficulty: the server's or its own.
    pub values: Arc<values::WorldValues>,
    pub(crate) behaviours: Arc<Behaviours>,
    /// The server's game data (loot tables, recipes, tags), replaced by `/reload`; `None`
    /// without data packs ([`Level::set_game_data`]).
    pub(crate) game_data: Option<Arc<hybrid_gamedata::GameData>>,
    /// The seeds of new entities, their UUIDs and sounds (not the level random).
    pub seeds: crate::seeds::Seeds,
    pub(crate) network_ids: Arc<NetworkIds>,
    pub(crate) climate: Option<Arc<Climate>>,
    /// The trees saplings grow into.
    pub(crate) tree_features: Option<Arc<crate::state::block::tree::TreeFeatures>>,
    pub(crate) updater: NeighborUpdater,
    /// Live block entities.
    pub block_entities: BlockEntities,
    /// Players `pushEntitiesUp` moved while their data was out of the level (during packet
    /// handling) and how far up; [`crate::block::contact::push_up_deferred`] teleports them.
    pub pushed_up_players: Vec<(hybrid_world::entity::EntityId, f64)>,
    /// Tracking effects of commands and plugins outside the world's delivery: the world
    /// sends them to the entities' trackers with its next one.
    pub tracking_effects: Vec<crate::output::Effect>,
    /// This world's own spawn, when it does not use the server spawn.
    pub own_spawn: OwnSpawn,
    /// The world border (`getWorldBorder`).
    pub border: border::WorldBorder,
    /// Force-loaded chunks (`getForceLoadedChunks`).
    pub forced: forced::ForcedChunks,
    /// The world's noise generator, for commands that ask it (`/locate`); `None` for other
    /// generators.
    pub generation: Option<Generation>,
    /// Reused buffers of the piston code.
    pub(crate) pistons: crate::state::block::piston::Scratch,
    /// `ServerLevel.handlingTick`: the simulation phases of the tick run (scheduled ticks to
    /// block events).
    pub(crate) handling_tick: bool,
    /// The block costs of a running measurement (`/hybrid lag`); `None` without one.
    pub timings: Option<Box<timings::BlockTimings>>,
    /// `RedstoneWireBlock.shouldSignal`: `false` while a wire computes its power.
    pub(crate) wire_signals: bool,
    /// What redstone wire cascades read again and again ([`redstone_memo`]).
    pub(crate) redstone_memo: redstone_memo::RedstoneMemo,
    /// `RedstoneTorchBlock.RECENT_TOGGLES` of this level: torch positions and when they turned
    /// off, oldest first.
    pub(crate) torch_toggles: Vec<(BlockPos, i64)>,
    /// Already active during world preparation, awaiting their normal chunk load events.
    pub(crate) prepared_chunks: Vec<ChunkPos>,
    /// Scratch list of [`Level::tick_chunk_runtime`].
    pub(crate) chunk_scratch: Vec<ChunkPos>,
    /// Scratch list of the visibility changes.
    pub(crate) visibility_scratch: Vec<hybrid_world::chunks::VisibilityChange>,
    /// Chunks whose entities the next [`Level::tick_entity_manager`] adds
    /// (`PersistentEntitySectionManager.loadingInbox`).
    pub(crate) pending_entity_loads: Vec<ChunkPos>,
    /// Chunks that became visible in a synchronous load during this tick: Vanilla deserializes
    /// their entities on the server's task queue after the tick, so they join
    /// [`Level::pending_entity_loads`] once this tick's entity manager ran.
    pub(crate) entity_loads_next_tick: Vec<ChunkPos>,
    /// The stored data live entities were loaded from: written back with their modelled
    /// fields replaced, so stored fields the game does not model are kept.
    pub(crate) entity_nbt: FxHashMap<EntityId, hybrid_nbt::Compound>,
    /// Stored entities of kinds the game does not model, per live chunk; written back
    /// unchanged.
    pub(crate) parked_entities: FxHashMap<ChunkPos, Vec<Arc<[u8]>>>,
    /// The journal cut's settings and running record round ([`crate::level::cut`]).
    pub(crate) record_cut: crate::state::cut::RecordCut,
    /// Live chunks whose stored entities are not empty.
    pub(crate) entity_chunks: FxHashSet<ChunkPos>,
    /// `blockEvents`, a linked set: an event already queued is not queued again.
    pub(crate) block_events: Vec<BlockEvent>,
    pub(crate) block_event_set: FxHashSet<BlockEvent>,
    pub(crate) random: LegacyRandom,
    /// `soundSeedGenerator`: the seeds of sounds without an explicit seed; separate from the
    /// level random so sounds do not shift the simulation's random sequence.
    pub(crate) sound_seeds: LegacyRandom,
    /// The seed of the next entity [`Level::load_entity`] creates instead of one from its UUID
    /// (an entity arriving from another world, [`Level::load_travelled_entity`]).
    pub(crate) next_entity_seed: Option<i64>,
    /// `randValue` of `getBlockRandomPos`.
    pub(crate) rand_value: i32,
    /// Seeds the tiles' random streams of parallel chunk ticks ([`Level::tile_key`]).
    pub(crate) tile_key: i64,
    /// The server's fluid shapes for clips (`FlowingFluid.shapes`): shared by the levels that
    /// tick one after another, the level's own otherwise ([`fluid_shapes`]).
    pub(crate) fluid_shapes: Arc<fluid_shapes::FluidShapes>,
    /// The server's named random sequences (loot tables).
    pub(crate) random_sequences: Arc<std::sync::Mutex<crate::random_sequences::RandomSequences>>,
    /// Rain and thunder levels (`Level.rainLevel`, `thunderLevel`), set by the world's weather.
    pub(crate) weather: crate::state::survival::weather::LevelWeather,
    pub(crate) game_time: i64,
    pub(crate) output: LevelOutput,
    /// The block phase of the last explosion, waiting for the entities it hit to take their
    /// damage ([`Level::finish_explosion`]).
    pub(crate) pending_blast: Option<explosion::PendingBlast>,
    /// Reused buffers of the explosions and their per-tick exposure cache.
    pub(crate) explosion_scratch: explosion::Scratch,
    /// The navigating mobs' path checks while a [`Level::block_batch`] runs.
    pub(crate) path_batch: Option<crate::state::mob::nav::recompute::PathBatch>,
    /// Players excluded from path targets while packet handling borrows player data.
    pub(crate) lent_path_exclusions: Option<FxHashSet<EntityId>>,
    /// The immune blocks and look of the enchantment explosion in progress
    /// ([`Level::explode_custom`]).
    pub(crate) custom_explosion: Option<hybrid_gamedata::explosion::CustomExplosion>,
    /// Menus blocks asked to open for the player that used them (`player.openMenu`); taken
    /// by the player handlers.
    pub(crate) menu_requests: Vec<crate::state::menu::container::MenuRequest>,
    /// Sign editors blocks asked to open: player, position, front side.
    pub(crate) sign_editors: Vec<(EntityId, BlockPos, bool)>,
    pub(crate) player_block_uses:
        Vec<(EntityId, BlockPos, crate::state::block::bed::PlayerBlockUse)>,
    /// `ServerLevel.sleepStatus`.
    pub sleep_status: crate::state::survival::sleep::SleepStatus,
    /// Stacks blocks hand to the player that used them (`player.getInventory().add`, else
    /// dropped); taken by the player handlers.
    pub(crate) player_gives: Vec<(EntityId, crate::item::ItemStack)>,
    /// What blocks did to the player that used them; taken by the player handlers.
    pub(crate) player_effects: Vec<(EntityId, block::PlayerEffect)>,
    /// Statistics and criterion triggers for players (`awardStat`, `CriteriaTriggers`) from
    /// block code; the server applies them after the players' tick.
    pub(crate) player_awards: Vec<(EntityId, crate::state::advancements::award::Award)>,
    /// `test_instance_block_action` packets of the tick; the server's game tests handle them
    /// after the players' packets.
    pub test_instance_actions: Vec<crate::state::block::technical::test_instance::Action>,
    /// The server's maps (shared by all worlds).
    pub(crate) maps: Option<Arc<crate::state::map::Maps>>,
    /// The references exploration maps added to structure starts.
    pub(crate) structure_refs: Arc<structure_refs::StructureReferences>,
    /// The structure searches that run beside the tick.
    pub(crate) searches: searches::LevelSearches,
    /// The server's structure templates (`getStructureTemplateManager`, shared by all worlds).
    pub(crate) templates: Option<Arc<hybrid_worldgen::template::manager::StructureTemplateManager>>,
    /// The data packs loaded at start (template pools of jigsaw blocks).
    pub(crate) packs: Option<Arc<hybrid_datapack::LoadedPacks>>,
    pub(crate) min_y: i32,
    pub(crate) max_y: i32,
    /// The seed the level was created with (`getSeed`).
    pub(crate) seed: i64,
    /// What spawner blocks read of this tick's rules and sky (set by the world each tick).
    pub spawner_env: crate::state::block::spawner::SpawnerEnv,
    /// What the environment attribute layers read this tick besides the position (set by
    /// the world with [`Self::spawner_env`]).
    pub attribute_inputs: attributes::LevelEnvironment,
    /// The plugin hooks of this world; `None` without plugins, so hook sites cost one
    /// branch ([`Level::hooks_for`]).
    pub(crate) hooks: Option<Arc<dyn crate::state::hooks::GameHooks + Send>>,
    /// Set while plugin writes wait for this world's next apply point
    /// ([`Level::plugin_safe_point`]); `None` without plugins.
    pub(crate) safe_point_due: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Set while plugin writes wait for this world's next phase boundary
    /// ([`Level::plugin_phase_due`]); `None` without plugins.
    pub(crate) phase_due: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// How many writes plugins made to this level through a hook site's lent level
    /// ([`crate::hooks::LentLevel`]): the site compares it around the event to know whether
    /// the world changed under its running action. Only the plugin write path bumps it.
    pub(crate) plugin_writes: u64,
    /// The server's dispatcher for command blocks and command block minecarts.
    pub(crate) command_runner:
        Option<Arc<dyn crate::state::block::technical::command_block::CommandRunner>>,
    /// The server's access to the full predicates of data pack loot conditions.
    pub(crate) loot_access: Option<Arc<dyn crate::state::loot::LootAccess>>,
    /// POI changes of block changes made while the entities (with the POI manager) were out
    /// of the level; applied by [`Level::flush_poi_changes`].
    pub(crate) poi_changes: Vec<(
        BlockPos,
        Option<crate::poi::PoiType>,
        Option<crate::poi::PoiType>,
    )>,
}
pub(crate) mod attributes;
pub(crate) mod block_entity;
pub(crate) mod border;
pub(crate) mod explosion;
pub(crate) mod fluid_shapes;
pub(crate) mod forced;

pub(crate) mod generation;
pub(crate) mod live;

pub(crate) mod neighbors;
pub(crate) mod redstone_memo;
pub(crate) mod searches;
pub(crate) mod settings;
pub(crate) mod structure_refs;
pub(crate) mod timings;
pub(crate) mod values;

/// A world's own spawn ([`Level::own_spawn`]), shared with the world's plugin hooks: their
/// views without the level read it too.
#[derive(Clone, Debug, Default)]
pub struct OwnSpawn(Arc<std::sync::Mutex<Option<crate::event::Place>>>);

impl OwnSpawn {
    /// The spawn, `None` when the world uses the server spawn.
    pub fn get(&self) -> Option<crate::event::Place> {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Sets the spawn (`None`: the server spawn).
    pub fn set(&self, spawn: Option<crate::event::Place>) {
        *self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = spawn;
    }
}

#[cfg(test)]
mod tests {
    use super::EntitySession;
    use crate::state::context::{KEPT_CAPACITY, MobContext};
    use hybrid_base::SlotKey;

    /// A session comes back as a fresh one (its context equal to a new context, no effects),
    /// keeping the capacity of small lists only.
    #[test]
    fn a_returned_session_is_fresh_and_keeps_small_lists() {
        let mut session: EntitySession = EntitySession::default();
        for _ in 0..3 {
            crate::output::game_event(&mut session.out, 1, hybrid_base::Vec3::ZERO, None);
        }
        let id = hybrid_world::entity::EntityId::from_raw(
            hybrid_base::RawKey::from_bits(1 << 32 | 1).expect("live key"),
        );
        let cx = &mut session.cx;
        cx.discarded.push(id);
        cx.discard_causes.insert(id, 3);
        cx.ids.push(id);
        cx.sensor_range = Some(5.0);
        cx.has_players = true;
        cx.ai_throttled = true;
        cx.path_budget = 7;
        cx.finder.visited = 4;
        cx.finder
            .types
            .insert(1, crate::state::mob::path::PathType::Walkable);
        cx.paths.enabled = true;
        cx.paths.ticket = 2;
        session.reset();
        assert!(session.out.is_empty() && session.out.capacity() >= 3);
        assert_eq!(
            format!("{:?}", session.cx),
            format!("{:?}", MobContext::default())
        );
        assert!(session.cx.ids.capacity() >= 1);
        for _ in 0..=KEPT_CAPACITY {
            crate::output::game_event(&mut session.out, 1, hybrid_base::Vec3::ZERO, None);
        }
        session.reset();
        assert_eq!(
            session.out.capacity(),
            0,
            "a large list goes back to the allocator"
        );
    }
}
