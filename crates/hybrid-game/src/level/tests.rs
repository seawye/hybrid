//! Deterministic simulation tests on a classic superflat world (grass at Y -61).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "test data: golden counts, indices and hashes fit the target types"
)]

use hybrid_data::block::property::{
    ATTACHED, ENABLED, FACING, LEVEL, POWER, POWERED, RAIL_SHAPE, SCULK_SENSOR_PHASE, TRIGGERED,
};
use hybrid_data::block::values::{RailShape, SculkSensorPhase};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use hybrid_base::{BlockPos, ChunkPos, Direction};
use hybrid_block::StateExt;
use hybrid_chunk::ProtoChunk;
use hybrid_chunk::light::ChunkLight;
use hybrid_chunk::slots::{
    ChunkGenerator, ChunkStatus, FlatGenerator, LightEngine, Neighbours, NullCodec, NullStore,
    WorldInfo,
};
use hybrid_data::block::{BlockState, ids};
use hybrid_world::chunks::{
    ChunkSettings, ChunkSlots, Chunks, Executor, InlineExecutor, Visibility,
};
use hybrid_world::entity::NetworkIds;

use super::{Level, LevelSettings, update};
use crate::block::Behaviours;

struct NoLight;

impl LightEngine for NoLight {
    fn initialize_light(&self, _: &mut [ProtoChunk]) {}
    fn light_chunks(&self, _: &mut [ProtoChunk], _: &mut Neighbours<'_>) {}
    fn relight(&self, _: &[BlockPos], _: &Neighbours<'_>) -> Vec<(ChunkPos, ChunkLight)> {
        Vec::new()
    }
}

/// Loads the block tags behaviour reads from the Vanilla data pack, extracted into
/// `$HYBRID_CACHE` (default `<workspace>/target/vanilla-cache`) like the worldgen goldens.
fn install_tags() {
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| {
        let cache = std::env::var_os("HYBRID_CACHE").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/vanilla-cache"),
            PathBuf::from,
        );
        let jar = std::env::var_os("HYBRID_SERVER_JAR").map(PathBuf::from);
        let pack = hybrid_datapack::vanilla::ensure_vanilla_pack(&cache, jar.as_deref())
            .expect("Vanilla data pack (set HYBRID_SERVER_JAR for an offline copy)");
        let packs = hybrid_datapack::load(&[pack.as_path()]).expect("load Vanilla data pack");
        hybrid_block::init(&packs);
    });
}

/// A flat world with the chunks around the origin full and block ticking.
pub(crate) fn flat_level() -> Level {
    flat_level_with(Behaviours::vanilla())
}

/// [`flat_level`] with the given block behaviours.
pub(crate) fn flat_level_with(behaviours: Behaviours) -> Level {
    level_with(behaviours, |info| Arc::new(FlatGenerator::classic(info)))
}

/// [`flat_level_with`] with another chunk generator.
pub(crate) fn level_with(
    behaviours: Behaviours,
    generator: impl FnOnce(&WorldInfo) -> Arc<dyn ChunkGenerator>,
) -> Level {
    level_on(behaviours, generator, Arc::new(InlineExecutor))
}

/// [`level_with`] whose chunk jobs run on `executor`.
pub(super) fn level_on(
    behaviours: Behaviours,
    generator: impl FnOnce(&WorldInfo) -> Arc<dyn ChunkGenerator>,
    executor: Arc<dyn Executor>,
) -> Level {
    hybrid_chunk::facts::install_vanilla(&[], &[], 1);
    install_tags();
    let info = WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: std::env::temp_dir(),
        min_y: -64,
        height: 384,
        seed: 0,
        has_sky_light: true,
        biomes: Arc::from(["minecraft:plains".to_owned()]),
        default_biome: 0,
        air: BlockState::AIR.0,
    };
    let slots = ChunkSlots {
        store: Arc::new(NullStore),
        codec: Arc::new(NullCodec),
        generator: generator(&info),
        light: Arc::new(NoLight),
        executor,
    };
    let settings = ChunkSettings {
        view_distance: 3,
        simulation_distance: 3,
        ..ChunkSettings::default()
    };
    let mut chunks = Chunks::new(info, settings, slots);
    let center = ChunkPos::new(0, 0);
    let level = chunks.player_ticket_level();
    chunks.add_ticket(center, level);
    let simulation = chunks.player_simulation_level();
    chunks.add_simulation_ticket(center, simulation);
    for _ in 0..4 {
        chunks.tick();
    }
    let mut level = Level::new(
        chunks,
        LevelSettings::default(),
        Arc::new(behaviours),
        Arc::new(NetworkIds::new()),
        0,
    );
    level.tick_entity_manager();
    assert!(level.is_block_ticking(center));
    level
}

/// One tick of the simulation phases and falling block entities.
pub(crate) fn tick(level: &mut Level) {
    level.tick_time();
    level.run_scheduled_ticks();
    level.tick_chunk_runtime();
    level.run_block_events();
    let mut cursor = level.entities.store.tick_cursor();
    while let Some(id) = level.entities.store.next_to_tick(&mut cursor) {
        if !crate::entities::in_ticking_range(level, id) {
            continue;
        }
        if let Some(kind) = level.entities.store.get(id).map(|e| e.kind()) {
            crate::entities::tick_entity(level, id, kind);
        }
    }
    level.tick_block_entities();
    level.tick_entity_manager();
}

/// A flat generator whose chunk (8, 0) gets an end crystal from generation, kept in its stored
/// tags without a UUID like the `end_spike` feature leaves it.
struct CrystalGenerator(FlatGenerator);

impl ChunkGenerator for CrystalGenerator {
    fn new_chunk(&self, pos: ChunkPos) -> ProtoChunk {
        let mut chunk = self.0.new_chunk(pos);
        if pos == ChunkPos::new(8, 0) {
            let crystal = hybrid_nbt::Compound::new()
                .with("id", "minecraft:end_crystal")
                .with(
                    "Pos",
                    hybrid_nbt::List(vec![
                        hybrid_nbt::Tag::Double(136.5),
                        hybrid_nbt::Tag::Double(-60.0),
                        hybrid_nbt::Tag::Double(8.5),
                    ]),
                );
            let tags = hybrid_nbt::Compound::new().with(
                "entities",
                hybrid_nbt::Tag::List(hybrid_nbt::List(vec![hybrid_nbt::Tag::Compound(crystal)])),
            );
            let mut bytes = Vec::new();
            hybrid_nbt::write::write_network_compound(&tags, &mut bytes).unwrap();
            chunk.extra = Some(bytes.into());
        }
        chunk
    }

    fn generate(&self, status: ChunkStatus, targets: &mut [ProtoChunk], n: &mut Neighbours<'_>) {
        self.0.generate(status, targets, n);
    }
}

#[test]
fn generation_entities_come_alive_when_their_chunk_is_full() {
    let mut level = level_with(Behaviours::vanilla(), |info| {
        Arc::new(CrystalGenerator(FlatGenerator::classic(info)))
    });
    // The chunk becomes full after the level started, like a chunk a player walks into.
    let far = ChunkPos::new(8, 0);
    let ticket = level.chunks.player_ticket_level();
    level.chunks.add_ticket(far, ticket);
    let simulation = level.chunks.player_simulation_level();
    level.chunks.add_simulation_ticket(far, simulation);
    for _ in 0..8 {
        tick(&mut level);
    }
    assert!(level.chunks.entities_loaded(far));
    let crystals: Vec<_> = level
        .entities
        .store
        .ids()
        .filter_map(|id| level.entities.store.get(id))
        .filter(|e| e.kind() == hybrid_data::entity::ids::END_CRYSTAL)
        .map(|e| e.uuid())
        .collect();
    assert_eq!(crystals.len(), 1);
    assert_ne!(crystals[0], 0);
    let extra = level.chunks.chunk(far).unwrap().extra.clone();
    assert!(!extra.unwrap().windows(8).any(|w| w == b"entities"));
}

/// Runs chunk jobs at once, or while `hold` is set only when [`Held::run`] is called: jobs
/// that finish between ticks.
#[derive(Default)]
struct Held {
    hold: AtomicBool,
    jobs: Mutex<Vec<Box<dyn FnOnce() + Send>>>,
}

impl Executor for Held {
    fn spawn(&self, _: u32, job: Box<dyn FnOnce() + Send>) {
        if self.hold.load(Ordering::Relaxed) {
            self.jobs.lock().unwrap().push(job);
        } else {
            job();
        }
    }
}

impl Held {
    fn run(&self) -> bool {
        let jobs = std::mem::take(&mut *self.jobs.lock().unwrap());
        let any = !jobs.is_empty();
        for job in jobs {
            job();
        }
        any
    }
}

#[test]
fn chunk_unload_waits_for_light_and_fires_once() {
    use crate::hooks::{Event, EventKind, GameHooks, HookWorld};
    use std::sync::atomic::AtomicUsize;

    const TARGET: ChunkPos = ChunkPos::new(21, 0);
    struct Count(AtomicUsize);
    impl GameHooks for Count {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::ChunkUnload
        }

        fn event(&self, world: HookWorld<'_>, event: &mut Event) {
            if event.kind == EventKind::ChunkUnload
                && event.pos == BlockPos::new(TARGET.x, 0, TARGET.z)
            {
                assert!(world.level.unwrap().chunks.is_loaded_full(TARGET));
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    let held = Arc::new(Held::default());
    let mut level = level_on(
        Behaviours::vanilla(),
        |info| Arc::new(FlatGenerator::classic(info)),
        held.clone(),
    );
    let ticket = level.chunks.add_ticket(ChunkPos::new(20, 0), 31);
    for _ in 0..4 {
        level.tick_chunk_runtime();
    }
    let count = Arc::new(Count(AtomicUsize::new(0)));
    level.set_hooks(count.clone());
    held.hold.store(true, Ordering::Relaxed);
    level
        .chunks
        .set_block(BlockPos::new(335, -60, 8), ids::GLOWSTONE.default_state().0)
        .unwrap();
    level.chunks.end_tick();
    level.chunks.remove_ticket(ticket);
    level.tick_chunk_runtime();
    assert!(level.chunks.request_unload(TARGET, true));
    for _ in 0..5 {
        level.chunks.purge_stale_tickets();
        level.tick_chunk_runtime();
    }
    assert!(level.chunks.is_loaded_full(TARGET));
    assert_eq!(count.0.load(Ordering::Relaxed), 0);
    held.hold.store(false, Ordering::Relaxed);
    assert!(held.run());
    level.tick_chunk_runtime();
    assert!(!level.chunks.is_loaded_full(TARGET));
    assert_eq!(count.0.load(Ordering::Relaxed), 1);
}

#[test]
fn chunks_going_live_between_ticks_end_as_in_the_next_tick() {
    let far = ChunkPos::new(8, 0);
    let run = |between: bool| {
        let held = Arc::new(Held::default());
        let mut level = level_on(
            Behaviours::vanilla(),
            |info| Arc::new(CrystalGenerator(FlatGenerator::classic(info))),
            held.clone(),
        );
        held.hold.store(true, Ordering::Relaxed);
        let ticket = level.chunks.player_ticket_level();
        level.chunks.add_ticket(far, ticket);
        let simulation = level.chunks.player_simulation_level();
        level.chunks.add_simulation_ticket(far, simulation);
        let mut went_live_between = false;
        let mut due = Vec::new();
        for _ in 0..12 {
            // The jobs the tick started finish before the next one.
            while held.run() {
                level.chunks.pump();
            }
            level.chunks.take_due(&mut due);
            if between && level.promote_between_ticks(&due) {
                went_live_between |= level.chunks.chunk(far).is_some();
            }
            due.clear();
            tick(&mut level);
        }
        assert_eq!(went_live_between, between);
        level
    };
    let (in_tick, between) = (run(false), run(true));
    let crystals = |level: &Level| {
        level
            .entities
            .store
            .ids()
            .filter_map(|id| level.entities.store.get(id))
            .filter(|e| e.kind() == hybrid_data::entity::ids::END_CRYSTAL)
            .count()
    };
    assert_eq!(crystals(&in_tick), 1);
    assert_eq!(crystals(&between), 1);
    for level in [&in_tick, &between] {
        assert!(level.chunks.entities_loaded(far));
        assert!(level.is_block_ticking(far));
    }
    for y in -64..-56 {
        for z in 0..16 {
            for x in 0..16 {
                let pos = BlockPos::new(far.x * 16 + x, y, far.z * 16 + z);
                assert_eq!(in_tick.block(pos), between.block(pos), "{pos:?}");
            }
        }
    }
}

fn level_of(state: BlockState) -> Option<i32> {
    state.get(LEVEL)
}

#[test]
fn water_spreads_seven_blocks_and_lava_source_turns_to_obsidian() {
    let mut level = flat_level();
    let source = BlockPos::new(0, -60, 0);
    assert!(level.set_block(source, ids::WATER.default_state(), update::ALL));
    for _ in 0..100 {
        tick(&mut level);
    }
    for distance in 1..=7 {
        let state = level.block(BlockPos::new(distance, -60, 0));
        assert!(state.is(ids::WATER), "distance {distance}: {state:?}");
        assert_eq!(level_of(state), Some(distance));
    }
    assert!(level.block(BlockPos::new(8, -60, 0)).is_air());
    // Diagonal neighbours are reached around the corner.
    assert_eq!(level_of(level.block(BlockPos::new(3, -60, 3))), Some(6));

    // `LiquidBlock.shouldSpreadLiquid`: a lava source next to water becomes obsidian, flowing
    // lava becomes cobblestone.
    let lava = BlockPos::new(2, -60, 0);
    level.set_block(lava, ids::LAVA.default_state(), update::ALL);
    assert!(level.block(lava).is(ids::OBSIDIAN));
    let flowing = BlockPos::new(-2, -60, 0);
    let flowing_lava = ids::LAVA.default_state().with(LEVEL, 2).unwrap();
    level.set_block(flowing, flowing_lava, update::ALL);
    assert!(level.block(flowing).is(ids::COBBLESTONE));
}

#[test]
fn sand_falls_as_entity_and_lands_on_the_ground() {
    let mut level = flat_level();
    let start = BlockPos::new(5, -50, 5);
    level.set_block(start, ids::SAND.default_state(), update::ALL);
    // `FallingBlock.onPlace` schedules the fall in 2 ticks.
    tick(&mut level);
    assert!(level.block(start).is(ids::SAND));
    tick(&mut level);
    assert!(level.block(start).is_air());
    assert_eq!(level.entities.store.len(), 1);
    for _ in 0..60 {
        tick(&mut level);
    }
    assert!(level.block(BlockPos::new(5, -60, 5)).is(ids::SAND));
    assert_eq!(level.entities.store.len(), 0);
}

mod pistons {
    use hybrid_base::{BlockPos, Direction};
    use hybrid_block::StateExt;
    use hybrid_data::block::property::{EXTENDED, FACING};
    use hybrid_data::block::{BlockState, ids};

    use super::{flat_level_with, tick};
    use crate::block::{Behaviours, BlockBehaviour};
    use crate::level::{Level, update};

    /// Vanilla's behaviours with a redstone block that powers its neighbours (`PoweredBlock`),
    /// independent of the redstone port.
    fn level() -> Level {
        let mut behaviours = Behaviours::vanilla();
        behaviours.set(
            ids::REDSTONE_BLOCK,
            BlockBehaviour {
                signal: Some(|_, _, _, _| 15),
                ..*behaviours.get(ids::REDSTONE_BLOCK)
            },
        );
        flat_level_with(behaviours)
    }

    fn run(level: &mut Level, ticks: usize) {
        for _ in 0..ticks {
            tick(level);
        }
    }

    fn piston(block: hybrid_data::block::BlockId, facing: Direction) -> BlockState {
        block.default_state().set(FACING, facing)
    }

    const Y: i32 = -60;

    fn at(x: i32) -> BlockPos {
        BlockPos::new(x, Y, 0)
    }

    #[test]
    fn piston_event_names_the_moved_blocks_and_lends_the_level() {
        let mut level = level();
        let hooks = std::sync::Arc::new(super::hook_reads::Reads::default());
        level.set_hooks(hooks.clone());
        level.set_block_and_update(at(0), piston(ids::PISTON, Direction::East));
        level.set_block_and_update(at(1), ids::STONE.default_state());
        level.set_block_and_update(BlockPos::new(0, Y, 1), ids::REDSTONE_BLOCK.default_state());
        run(&mut level, 4);
        let seen = hooks.seen(crate::hooks::EventKind::BlockPiston);
        let (state, text) = seen.first().expect("piston event");
        assert!(state.is_some_and(|s| s.is(ids::PISTON)), "{state:?}");
        assert_eq!(text, &format!("1,{Y},0"));
    }

    #[test]
    fn piston_extends_and_retracts() {
        let mut level = level();
        level.set_block_and_update(at(0), piston(ids::PISTON, Direction::East));
        level.set_block_and_update(at(1), ids::STONE.default_state());
        let power = BlockPos::new(0, Y, 1);
        level.set_block_and_update(power, ids::REDSTONE_BLOCK.default_state());
        run(&mut level, 4);
        assert!(level.block(at(0)).flag(EXTENDED));
        assert!(level.block(at(1)).is(ids::PISTON_HEAD));
        assert!(level.block(at(2)).is(ids::STONE));
        assert!(level.block_entities.is_empty());

        level.set_block_and_update(power, BlockState::AIR);
        run(&mut level, 4);
        assert!(level.block(at(0)).is(ids::PISTON));
        assert!(!level.block(at(0)).flag(EXTENDED));
        assert!(level.block(at(1)).is_air());
        assert!(level.block(at(2)).is(ids::STONE));
    }

    #[test]
    fn sticky_piston_pulls_back() {
        let mut level = level();
        level.set_block_and_update(at(0), piston(ids::STICKY_PISTON, Direction::East));
        level.set_block_and_update(at(1), ids::STONE.default_state());
        let power = BlockPos::new(0, Y, 1);
        level.set_block_and_update(power, ids::REDSTONE_BLOCK.default_state());
        run(&mut level, 4);
        assert!(level.block(at(2)).is(ids::STONE));
        level.set_block_and_update(power, BlockState::AIR);
        run(&mut level, 4);
        assert!(level.block(at(1)).is(ids::STONE));
        assert!(level.block(at(2)).is_air());
        assert!(level.block(at(0)).is(ids::STICKY_PISTON));
    }

    #[test]
    fn pushes_twelve_blocks_but_not_thirteen() {
        for (count, moves) in [(12, true), (13, false)] {
            let mut level = level();
            level.set_block_and_update(at(0), piston(ids::PISTON, Direction::East));
            for x in 1..=count {
                level.set_block_and_update(at(x), ids::STONE.default_state());
            }
            level.set_block_and_update(BlockPos::new(0, Y, 1), ids::REDSTONE_BLOCK.default_state());
            run(&mut level, 4);
            assert_eq!(level.block(at(0)).flag(EXTENDED), moves, "{count} blocks");
            assert_eq!(
                level.block(at(count + 1)).is(ids::STONE),
                moves,
                "{count} blocks"
            );
        }
    }

    #[test]
    fn slime_block_carries_its_neighbours() {
        let mut level = level();
        // In the air: a slime block on the ground would try to take the ground along.
        let at = |x: i32| BlockPos::new(x, Y + 5, 0);
        let y = Y + 5;
        level.set_block_and_update(at(0), piston(ids::STICKY_PISTON, Direction::East));
        level.set_block_and_update(at(1), ids::SLIME_BLOCK.default_state());
        let above = BlockPos::new(1, y + 1, 0);
        level.set_block_and_update(above, ids::STONE.default_state());
        let side = BlockPos::new(1, y, -1);
        level.set_block_and_update(side, ids::OAK_PLANKS.default_state());
        let power = BlockPos::new(0, y, 1);
        level.set_block_and_update(power, ids::REDSTONE_BLOCK.default_state());
        run(&mut level, 4);
        assert!(level.block(at(2)).is(ids::SLIME_BLOCK));
        assert!(level.block(BlockPos::new(2, y + 1, 0)).is(ids::STONE));
        assert!(level.block(BlockPos::new(2, y, -1)).is(ids::OAK_PLANKS));
        assert!(level.block(above).is_air());
        // Pulled back together.
        level.set_block_and_update(power, BlockState::AIR);
        run(&mut level, 4);
        assert!(level.block(at(1)).is(ids::SLIME_BLOCK));
        assert!(level.block(above).is(ids::STONE));
        assert!(level.block(side).is(ids::OAK_PLANKS));
    }

    #[test]
    fn obsidian_does_not_move() {
        let mut level = level();
        level.set_block_and_update(at(0), piston(ids::PISTON, Direction::East));
        level.set_block_and_update(at(1), ids::OBSIDIAN.default_state());
        level.set_block_and_update(BlockPos::new(0, Y, 1), ids::REDSTONE_BLOCK.default_state());
        run(&mut level, 4);
        assert!(!level.block(at(0)).flag(EXTENDED));
        assert!(level.block(at(1)).is(ids::OBSIDIAN));
        let _ = update::ALL;
    }

    /// With the `*-duplication` rules off, a TNT, carpet or rail block that is gone when the
    /// piston moves it moves as air; other blocks and present ones move as read before.
    #[test]
    fn duplication_rules_move_vanished_blocks_as_air() {
        use crate::block::tnt::piston_moved_state;
        let mut level = level();
        let cases = [
            ids::TNT.default_state(),
            ids::WHITE_CARPET.default_state(),
            ids::PALE_MOSS_CARPET.default_state(),
            ids::RAIL.default_state(),
            ids::POWERED_RAIL.default_state(),
            ids::DETECTOR_RAIL.default_state(),
        ];
        for allowed in [true, false] {
            let exploits = &mut level.settings.exploits;
            exploits.tnt_duplication = allowed;
            exploits.carpet_duplication = allowed;
            exploits.rail_duplication = allowed;
            for cached in cases {
                let moved = piston_moved_state(&level, cached, BlockState::AIR);
                assert_eq!(moved, if allowed { cached } else { BlockState::AIR });
                assert_eq!(piston_moved_state(&level, cached, cached), cached);
            }
            let stone = ids::STONE.default_state();
            assert_eq!(piston_moved_state(&level, stone, BlockState::AIR), stone);
        }
    }

    /// A rail on a slime block that a sticky piston pushes stays one rail (block or item).
    #[test]
    fn rail_on_pushed_slime_is_not_duplicated_without_the_rule() {
        use hybrid_data::item::ids as items;
        for allowed in [true, false] {
            let mut level = level();
            level.settings.exploits.rail_duplication = allowed;
            let y = Y + 5;
            let pos = |x: i32, dy: i32| BlockPos::new(x, y + dy, 0);
            level.set_block_and_update(pos(0, 0), piston(ids::STICKY_PISTON, Direction::East));
            level.set_block_and_update(pos(1, 0), ids::SLIME_BLOCK.default_state());
            level.set_block_and_update(pos(1, 1), ids::RAIL.default_state());
            level.set_block_and_update(pos(0, 1), ids::REDSTONE_BLOCK.default_state());
            run(&mut level, 4);
            let blocks = [pos(1, 1), pos(2, 1)]
                .into_iter()
                .filter(|&p| level.block(p).is(ids::RAIL))
                .count();
            let dropped: i32 = level
                .entities
                .all_items()
                .filter(|(_, d)| d.stack.item == items::RAIL.0)
                .map(|(_, d)| d.stack.count)
                .sum();
            let total = i32::try_from(blocks).unwrap_or(i32::MAX) + dropped;
            assert_eq!(
                total, 1,
                "rule {allowed}: {blocks} rail blocks, {dropped} dropped"
            );
        }
    }
}

#[test]
fn powered_rails_carry_power_eight_rails_from_the_source() {
    let mut level = flat_level();
    let y = -60;
    for x in 0..12 {
        level.set_block_and_update(BlockPos::new(x, y, 0), ids::POWERED_RAIL.default_state());
    }
    assert_eq!(
        level.block(BlockPos::new(5, y, 0)).get(RAIL_SHAPE),
        Some(RailShape::EastWest)
    );
    // A powered target block as the source (it emits its `power` to every side).
    let source = BlockPos::new(-1, y, 0);
    let target = |power: i32| ids::TARGET.default_state().with(POWER, power).unwrap();
    level.set_block(source, target(15), update::ALL | update::SKIP_ON_PLACE);
    for x in 0..12 {
        let state = level.block(BlockPos::new(x, y, 0));
        assert_eq!(state.flag(POWERED), x <= 8, "rail {x}: {state:?}");
    }
    // Removing the source turns the whole line off.
    level.set_block(source, target(0), update::ALL | update::SKIP_ON_PLACE);
    for x in 0..12 {
        assert!(
            !level.block(BlockPos::new(x, y, 0)).flag(POWERED),
            "rail {x}"
        );
    }
}

#[test]
fn rail_curves_towards_two_neighbours() {
    let mut level = flat_level();
    let y = -60;
    let center = BlockPos::new(0, y, 0);
    level.set_block_and_update(center, ids::RAIL.default_state());
    level.set_block_and_update(BlockPos::new(1, y, 0), ids::RAIL.default_state());
    assert_eq!(
        level.block(center).get(RAIL_SHAPE),
        Some(RailShape::EastWest)
    );
    level.set_block_and_update(BlockPos::new(0, y, 1), ids::RAIL.default_state());
    assert_eq!(
        level.block(center).get(RAIL_SHAPE),
        Some(RailShape::SouthEast)
    );
}

#[test]
fn tripwire_hooks_attach_over_string() {
    let mut level = flat_level();
    let y = -60;
    level.set_block_and_update(BlockPos::new(-1, y, 0), ids::STONE.default_state());
    level.set_block_and_update(BlockPos::new(5, y, 0), ids::STONE.default_state());
    let hook = |facing: Direction| {
        ids::TRIPWIRE_HOOK
            .default_state()
            .with(FACING, facing)
            .unwrap()
    };
    let a = BlockPos::new(0, y, 0);
    let b = BlockPos::new(4, y, 0);
    level.set_block_and_update(a, hook(Direction::East));
    let state = level.block(a);
    crate::block::tripwire::hook_set_placed_by(&mut level, a, state);
    for x in 1..4 {
        level.set_block_and_update(BlockPos::new(x, y, 0), ids::TRIPWIRE.default_state());
    }
    level.set_block_and_update(b, hook(Direction::West));
    let state = level.block(b);
    crate::block::tripwire::hook_set_placed_by(&mut level, b, state);
    assert!(level.block(a).flag(ATTACHED), "{:?}", level.block(a));
    assert!(level.block(b).flag(ATTACHED), "{:?}", level.block(b));
    for x in 1..4 {
        assert!(
            level.block(BlockPos::new(x, y, 0)).flag(ATTACHED),
            "string {x}"
        );
    }
    assert!(!level.block(a).flag(POWERED));
}

#[test]
fn note_block_plays_on_rising_signal() {
    let mut level = flat_level();
    let note = BlockPos::new(2, -60, 2);
    level.set_block(note, ids::NOTE_BLOCK.default_state(), update::ALL);
    level.output().block_events.clear();
    // A powered lectern next to it gives a signal of 15.
    let lectern = ids::LECTERN.default_state().set(POWERED, true);
    level.set_block(BlockPos::new(3, -60, 2), lectern, update::ALL);
    assert!(level.block(note).flag(POWERED));
    tick(&mut level);
    let events = &level.output().block_events;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].pos, note);
    assert_eq!(events[0].block, ids::NOTE_BLOCK);
    assert_eq!(level.output().sounds.len(), 1);
    // A steady signal does not play again.
    level.output().block_events.clear();
    tick(&mut level);
    let got = &level.output().block_events;
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn sculk_sensor_activates_after_the_vibration_travelled() {
    let mut level = flat_level();
    let sensor = BlockPos::new(0, -60, 0);
    level.set_block(sensor, ids::SCULK_SENSOR.default_state(), update::ALL);
    assert!(level.block_entity(sensor).is_some());
    tick(&mut level);
    // A block placed 8 blocks away: the vibration is selected the next tick and arrives 8 block
    // entity ticks after the event (the selecting tick already travels one block).
    let place = super::game_event::events().block_place;
    level.game_event_at(None, place, BlockPos::new(8, -60, 0));
    for i in 0..7 {
        tick(&mut level);
        assert_eq!(
            level.block(sensor).get(SCULK_SENSOR_PHASE),
            Some(SculkSensorPhase::Inactive),
            "tick {i}"
        );
    }
    tick(&mut level);
    let state = level.block(sensor);
    assert_eq!(
        state.get(SCULK_SENSOR_PHASE),
        Some(SculkSensorPhase::Active)
    );
    // `getRedstoneStrengthForDistance(8, 8)`: 15 - floor(15 / 8 * 8), at least 1.
    assert_eq!(state.get(POWER), Some(1));
    assert_eq!(level.signal(sensor, hybrid_base::Direction::West), 1);
    // `block_place` has frequency 13.
    assert_eq!(
        level.analog_output(state, sensor, hybrid_base::Direction::North),
        13
    );
    // Active for 30 ticks, then 10 ticks of cooldown.
    for _ in 0..30 {
        tick(&mut level);
    }
    assert_eq!(
        level.block(sensor).get(SCULK_SENSOR_PHASE),
        Some(SculkSensorPhase::Cooldown)
    );
    assert_eq!(level.block(sensor).get(POWER), Some(0));
    for _ in 0..10 {
        tick(&mut level);
    }
    assert_eq!(
        level.block(sensor).get(SCULK_SENSOR_PHASE),
        Some(SculkSensorPhase::Inactive)
    );
}

#[test]
fn wool_occludes_vibrations() {
    let mut level = flat_level();
    let sensor = BlockPos::new(0, -60, 0);
    level.set_block(sensor, ids::SCULK_SENSOR.default_state(), update::ALL);
    // A wool wall between the sensor and the event, high enough for every nudged line.
    for y in -61..=-58 {
        for z in -2..=2 {
            level.set_block(
                BlockPos::new(2, y, z),
                ids::WHITE_WOOL.default_state(),
                update::ALL,
            );
        }
    }
    let place = super::game_event::events().block_place;
    level.game_event_at(None, place, BlockPos::new(4, -60, 0));
    for _ in 0..10 {
        tick(&mut level);
    }
    assert_eq!(
        level.block(sensor).get(SCULK_SENSOR_PHASE),
        Some(SculkSensorPhase::Inactive)
    );
}

/// A flat level where redstone blocks emit 15 to every side.
fn powered_level() -> Level {
    let mut level = flat_level();
    let behaviours = Arc::get_mut(&mut level.behaviours).expect("unshared behaviours");
    let mut redstone = *behaviours.get(ids::REDSTONE_BLOCK);
    redstone.signal = Some(|_, _, _, _| 15);
    behaviours.set(ids::REDSTONE_BLOCK, redstone);
    level
}

#[test]
fn signal_primes_tnt_and_it_explodes_after_80_ticks() {
    let mut level = powered_level();
    let tnt = BlockPos::new(4, -60, 4);
    let other = BlockPos::new(6, -60, 4);
    level.set_block(tnt, ids::TNT.default_state(), update::ALL);
    level.set_block(other, ids::TNT.default_state(), update::ALL);
    assert!(level.block(tnt).is(ids::TNT));
    level.set_block(
        BlockPos::new(3, -60, 4),
        ids::REDSTONE_BLOCK.default_state(),
        update::ALL,
    );
    assert!(level.block(tnt).is_air());
    assert_eq!(level.entities.store.len(), 1);
    for _ in 0..79 {
        tick(&mut level);
    }
    assert_eq!(level.entities.store.len(), 1);
    tick(&mut level);
    // The first TNT exploded; the second one was primed by it with a short fuse.
    assert_eq!(level.output().explosions.len(), 1);
    assert!(level.output().explosions[0].block_count > 0);
    assert!(level.block(other).is_air());
    assert_eq!(level.entities.store.len(), 1);
    let id = level.entities.store.ids().next().unwrap();
    let fuse = level.entities.primed_tnt(id).unwrap().fuse;
    assert!((10..30).contains(&fuse), "short fuse {fuse}");
    // The ground below the TNT is gone.
    assert!(level.block(BlockPos::new(4, -61, 4)).is_air());
}

#[test]
fn dispenser_triggers_and_fails_empty_and_hopper_locks() {
    let mut level = powered_level();
    let dispenser = BlockPos::new(2, -60, 2);
    let hopper = BlockPos::new(2, -60, 4);
    level.set_block(dispenser, ids::DISPENSER.default_state(), update::ALL);
    level.set_block(hopper, ids::HOPPER.default_state(), update::ALL);
    assert!(level.block_entity(hopper).is_some());
    level.set_block(
        BlockPos::new(2, -60, 3),
        ids::REDSTONE_BLOCK.default_state(),
        update::ALL,
    );
    assert_eq!(level.block(dispenser).get(TRIGGERED), Some(true));
    assert_eq!(level.block(hopper).get(ENABLED), Some(false));
    level.output().level_events.clear();
    for _ in 0..4 {
        tick(&mut level);
    }
    let events = &level.output().level_events;
    assert_eq!(events.len(), 1);
    assert_eq!((events[0].event, events[0].pos), (1001, dispenser));
}

#[test]
fn chest_minecart_loads_positive_zero_motion_before_its_first_tick() {
    let mut level = flat_level();
    let nbt = hybrid_nbt::snbt::parse_compound(
        r#"{id:"minecraft:chest_minecart",UUID:[I;0,0,0,1],Pos:[4.5d,-60.0d,4.5d],
            Motion:[-0.125d,-0.0d,0.0d],Rotation:[-0.0f,0.0f]}"#,
    )
    .expect("snbt");
    assert!(level.load_entity(nbt));
    let store = &level.entities.store;
    let cart = store.get(store.by_uuid(1).expect("cart id")).expect("cart");
    let v = cart.velocity();
    assert_eq!(v.x.to_bits(), (-0.125_f64).to_bits());
    assert_eq!(v.y.to_bits(), 0);
    assert_eq!(cart.rot().y_rot.to_bits(), 0);
}

/// `Entity.customData` (`data`) of a mob survives loading and saving (#242).
#[test]
fn entity_custom_data_round_trips() {
    let mut level = flat_level();
    let nbt = hybrid_nbt::snbt::parse_compound(
        "{id:\"minecraft:pig\",Pos:[4.5d,-60.0d,4.5d],data:{quest:\"apple\",n:3b}}",
    )
    .expect("snbt");
    assert!(level.load_entity(nbt));
    let pig = level
        .entities
        .all_mobs()
        .map(|(id, _)| id)
        .next()
        .expect("pig");
    let saved = level.save_entity(pig).expect("saved");
    let data = hybrid_nbt::snbt::parse_compound("{quest:\"apple\",n:3b}").expect("data");
    assert_eq!(saved.get("data"), Some(&hybrid_nbt::Tag::Compound(data)));
}

/// A slime keeps its size through loading and saving (#461: it grew by one on every load).
#[test]
fn slime_size_round_trips() {
    for size in [0, 1, 3] {
        let mut level = flat_level();
        let nbt = hybrid_nbt::snbt::parse_compound(&format!(
            "{{id:\"minecraft:slime\",Pos:[4.5d,-60.0d,4.5d],Size:{size}}}"
        ))
        .expect("snbt");
        assert!(level.load_entity(nbt));
        let slime = level
            .entities
            .all_mobs()
            .map(|(id, _)| id)
            .next()
            .expect("slime");
        let saved = level.save_entity(slime).expect("saved");
        assert_eq!(saved.get("Size"), Some(&hybrid_nbt::Tag::Int(size)));
    }
}

#[test]
fn villager_checks_a_stored_bed_only_when_the_search_is_due() {
    use crate::mob::brain::behavior::{Behavior, FamBehavior};
    use crate::mob::fam::village::ai::{Acquire, Behavior as Village};
    use hybrid_data::block::{property::PART, values::BedPart};

    let mut level = flat_level();
    let bed = BlockPos::new(96, -60, 4);
    level.load_chunk(bed.chunk());
    level.tick_chunk_runtime();
    let head = ids::YELLOW_BED.default_state().set(PART, BedPart::Head);
    level.set_block(bed, head, 2);
    for _ in 0..2 {
        level.chunks.purge_stale_tickets();
        level.tick_chunk_runtime();
    }
    assert!(!level.is_loaded(bed));
    assert!(level.chunks.stored_poi(bed.chunk()).is_some());

    let villager = r#"{id:"minecraft:villager",Pos:[50.5d,-60.0d,4.5d]}"#;
    assert!(level.load_entity(hybrid_nbt::snbt::parse_compound(villager).expect("villager")));
    let mut ents = std::mem::take(&mut level.entities);
    let id = ents.all_mobs().next().expect("villager").0;
    let brain = ents
        .mob_mut(id)
        .expect("mob")
        .brain
        .as_mut()
        .expect("brain");
    for node in &mut brain.nodes {
        if let Behavior::Fam(FamBehavior::Village(Village::AcquirePoi {
            which: Acquire::Home,
            next_start,
        })) = &mut node.behavior
        {
            *next_start = 20;
        }
    }
    let before = level.random().state();
    crate::mob::prepare_villager_beds(&mut level, &mut ents, id, 19);
    assert!(!level.is_loaded(bed));
    crate::mob::prepare_villager_beds(&mut level, &mut ents, id, 20);
    assert!(level.is_loaded(bed));
    assert_eq!(level.random().state(), before);
    assert!(ents.poi.acquire(bed));
    level.entities = ents;
    level.tick_chunk_runtime();
    assert!(!level.entities.poi.acquire(bed));
}

/// An entity whose UUID is in the world already is not added again
/// (`addEntityUuid`), so an entity stored twice cannot come back twice (#536).
#[test]
fn entity_with_a_live_uuid_is_not_loaded_twice() {
    let mut level = flat_level();
    let pig = "{id:\"minecraft:pig\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;1,2,3,4]}";
    for _ in 0..2 {
        level.load_entity(hybrid_nbt::snbt::parse_compound(pig).expect("snbt"));
    }
    assert_eq!(level.entities.all_mobs().count(), 1);
}

/// A chunk that unloads takes its root vehicles with all their passengers, also one sitting
/// in the next chunk (it was saved with the vehicle); a passenger of a vehicle in another
/// chunk stays with that vehicle (#536: duplicated or lost riders).
#[test]
fn unloading_a_chunk_takes_the_passengers_of_its_vehicles() {
    use hybrid_base::Vec3;
    for vehicle_in_unloaded in [true, false] {
        let mut level = flat_level();
        let x = if vehicle_in_unloaded { 15.5 } else { 16.5 };
        for (kind, n) in [("pig", 1), ("chicken", 2)] {
            let nbt = format!(
                "{{id:\"minecraft:{kind}\",Pos:[{x}d,-60.0d,4.5d],UUID:[I;{n},{n},{n},{n}]}}"
            );
            assert!(level.load_entity(hybrid_nbt::snbt::parse_compound(&nbt).expect("snbt")));
        }
        let find = |level: &Level, kind| {
            level.entities.all_mobs().map(|(id, _)| id).find(|&id| {
                level
                    .entities
                    .store
                    .get(id)
                    .is_some_and(|e| e.kind() == kind)
            })
        };
        let pig = find(&level, hybrid_data::entity::ids::PIG).expect("pig");
        let chicken = find(&level, hybrid_data::entity::ids::CHICKEN).expect("chicken");
        level.entities.add_passenger(chicken, pig, false);
        // The rider sits across the chunk line.
        let rider_x = if vehicle_in_unloaded { 16.2 } else { 15.8 };
        if let Some(mut e) = level.entities.store.get_mut(chicken) {
            e.set_pos(Vec3::new(rider_x, -60.0, 4.5));
        }
        level.remove_entities(ChunkPos::new(0, 0));
        let pig = find(&level, hybrid_data::entity::ids::PIG);
        let chicken = find(&level, hybrid_data::entity::ids::CHICKEN);
        if vehicle_in_unloaded {
            assert!(pig.is_none() && chicken.is_none(), "rider stayed behind");
        } else {
            let (pig, chicken) = (pig.expect("pig"), chicken.expect("chicken"));
            assert_eq!(level.entities.vehicle_of(chicken), Some(pig));
        }
    }
}

/// An entity moved into a hidden chunk (a teleport, a plugin) is stored there at the next
/// save and removed, like Vanilla's `saveAll` (#540); it was never saved before.
#[test]
fn entity_moved_into_a_hidden_chunk_is_saved_with_it() {
    let mut level = flat_level();
    let pig = "{id:\"minecraft:pig\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;1,2,3,4]}";
    assert!(level.load_entity(hybrid_nbt::snbt::parse_compound(pig).expect("snbt")));
    let id = level
        .entities
        .all_mobs()
        .map(|(id, _)| id)
        .next()
        .expect("pig");
    let far = ChunkPos::new(40, 0);
    assert_eq!(level.chunks.visibility(far), Visibility::Hidden);
    if let Some(mut e) = level.entities.store.get_mut(id) {
        e.set_pos(hybrid_base::Vec3::new(640.5, -60.0, 4.5));
    }
    level.save(false);
    assert_eq!(level.entities.all_mobs().count(), 0);
    assert_eq!(level.chunks.stored_entities(far).len(), 1);
}

/// The server unloads the hidden chunks' entities of every world before it captures the first
/// one of a joint cut: their removal events all come then, none while a world is captured.
#[test]
fn hidden_entities_leave_before_a_cut_captures_the_level() {
    use crate::hooks::{Event, EventKind, GameHooks, HookWorld};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct Removals(AtomicUsize);
    impl GameHooks for Removals {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntityWorldChange
        }

        fn event(&self, _: HookWorld<'_>, event: &mut Event) {
            if event.kind == EventKind::EntityWorldChange {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    let mut level = flat_level();
    let removals = std::sync::Arc::new(Removals::default());
    level.set_hooks(removals.clone());
    let far = ChunkPos::new(40, 0);
    let pig = "{id:\"minecraft:pig\",Pos:[640.5d,-60.0d,4.5d],UUID:[I;1,2,3,4]}";
    assert!(level.load_entity(hybrid_nbt::snbt::parse_compound(pig).expect("snbt")));
    level.unload_hidden();
    let fired = removals.0.load(Ordering::Relaxed);
    assert!(fired > 0);
    assert_eq!(level.entities.all_mobs().count(), 0);
    assert_eq!(level.chunks.stored_entities(far).len(), 1);
    level.save_cut(&super::tiles::inline_fork);
    assert_eq!(removals.0.load(Ordering::Relaxed), fired);
    assert_eq!(level.chunks.stored_entities(far).len(), 1);
}

/// A session checkpoint of a chunk whose entities are not loaded yet keeps its stored
/// entities instead of writing only those that moved in (#540).
#[test]
fn checkpoint_keeps_the_stored_entities_of_a_chunk_still_loading() {
    let mut level = flat_level();
    let center = ChunkPos::new(0, 0);
    let chicken = hybrid_nbt::snbt::parse_compound(
        "{id:\"minecraft:chicken\",Pos:[2.5d,-60.0d,2.5d],UUID:[I;5,6,7,8]}",
    )
    .expect("snbt");
    let mut bytes = Vec::new();
    hybrid_nbt::write::write_network_compound(&chicken, &mut bytes).expect("encode");
    level.chunks.set_stored_entities(center, vec![bytes.into()]);
    level.chunks.set_entities_loaded(center, false);
    let pig = "{id:\"minecraft:pig\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;1,2,3,4]}";
    assert!(level.load_entity(hybrid_nbt::snbt::parse_compound(pig).expect("snbt")));
    assert_eq!(level.checkpoint(&[center]).len(), 1);
    let stored = level.chunks.stored_entities(center);
    assert_eq!(stored.len(), 1);
    assert!(stored[0].windows(7).any(|w| w == b"chicken"));
}

/// `EntitiesLoadEvent` handlers write the loaded entities at once, as on Paper (a block logger
/// clears its tracking data): a removed entity is not stored again, a changed one keeps the
/// change, and nothing is stored twice.
#[test]
fn entities_load_listeners_write_the_loaded_entities() {
    use crate::hooks::{Event, EventKind, GameHooks};
    use crate::state::Entities;

    struct Listener;
    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntitiesLoad
        }

        fn event_entities(
            &self,
            level: Option<&Level>,
            entities: &mut Entities,
            event: &mut Event,
        ) {
            assert!(level.is_some());
            assert_eq!(event.entities.len(), 2);
            for &uuid in &event.entities {
                let id = entities.store.by_uuid(uuid).expect("loaded entity");
                if entities
                    .store
                    .get(id)
                    .is_some_and(|e| e.kind() == hybrid_data::entity::ids::CHICKEN)
                {
                    assert!(entities.remove_by_plugin(id));
                } else {
                    let data = entities.persistent_data_mut(id).expect("data");
                    assert!(data.remove("test:pending").is_some());
                    data.insert("test:seen", hybrid_nbt::Tag::Int(1));
                }
            }
        }
    }

    let mut level = flat_level();
    let center = ChunkPos::new(0, 0);
    let mut stored = Vec::new();
    for snbt in [
        "{id:\"minecraft:chicken\",Pos:[2.5d,-60.0d,2.5d],UUID:[I;5,6,7,8]}",
        "{id:\"minecraft:pig\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;1,2,3,4],\
         BukkitValues:{\"test:pending\":1b}}",
    ] {
        let nbt = hybrid_nbt::snbt::parse_compound(snbt).expect("snbt");
        let mut bytes = Vec::new();
        hybrid_nbt::write::write_network_compound(&nbt, &mut bytes).expect("encode");
        stored.push(bytes.into());
    }
    level.chunks.set_stored_entities(center, stored);
    level.chunks.set_entities_loaded(center, false);
    level.set_hooks(Arc::new(Listener));
    level.pending_entity_loads.push(center);
    level.load_pending_entities();
    assert!(level.entities_loaded(center));
    let mobs: Vec<_> = level.entities.all_mobs().map(|(id, _)| id).collect();
    assert_eq!(mobs.len(), 1);
    assert_eq!(
        level
            .entities
            .persistent_data(mobs[0])
            .map(hybrid_nbt::Compound::len),
        Some(1)
    );
    assert_eq!(level.checkpoint(&[center]).len(), 1);
    let stored = level.chunks.stored_entities(center);
    assert_eq!(stored.len(), 1);
    assert!(stored[0].windows(9).any(|w| w == b"test:seen"));
    assert!(!stored[0].windows(7).any(|w| w == b"chicken"));
}

/// The keys Paper, Spigot and Bukkit add to a saved entity survive loading and saving, so a
/// world goes back to Paper with them (#461).
#[test]
fn foreign_entity_keys_round_trip() {
    let mut level = flat_level();
    let nbt = hybrid_nbt::snbt::parse_compound(
        "{id:\"minecraft:zombie\",Pos:[4.5d,-60.0d,4.5d],\"Paper.SpawnReason\":\"NATURAL\",\
         \"Bukkit.Aware\":0b,\"Paper.ShouldBurnInDay\":0b,\"Spigot.ticksLived\":42,\
         WorldUUIDMost:5L,WorldUUIDLeast:6L}",
    )
    .expect("snbt");
    assert!(level.load_entity(nbt.clone()));
    let zombie = level
        .entities
        .all_mobs()
        .map(|(id, _)| id)
        .next()
        .expect("zombie");
    let saved = level.save_entity(zombie).expect("saved");
    for key in [
        "Paper.SpawnReason",
        "Bukkit.Aware",
        "Paper.ShouldBurnInDay",
        "Spigot.ticksLived",
        "WorldUUIDMost",
        "WorldUUIDLeast",
    ] {
        assert_eq!(saved.get(key), nbt.get(key), "{key}");
    }
}

/// A world editor's fast section write (batch block ABI, #371): the new chest gets its block
/// entity, the NBT written next keeps its items, and writing the block away removes it.
#[test]
fn section_write_keeps_block_entity_nbt() {
    let mut level = flat_level();
    let pos = BlockPos::new(5, -60, 5);
    let index: usize = (4 * 16 + 5) * 16 + 5;
    let chest = ids::CHEST.default_state();
    let write = |level: &mut Level, state: BlockState| {
        level.set_section_blocks(ChunkPos::new(0, 0), -4, |i| (i == index).then_some(state.0))
    };
    assert_eq!(write(&mut level, chest), Some(1));
    let placed = level.block_entity_nbt(pos).expect("chest block entity");
    let nbt = hybrid_nbt::snbt::parse_compound(
        "{id:\"minecraft:chest\",x:5,y:-60,z:5,Items:[{id:\"minecraft:diamond\",count:3,Slot:0b}]}",
    )
    .expect("snbt");
    assert!(level.load_block_entity_nbt(pos, &nbt));
    let saved = level.block_entity_nbt(pos).expect("saved");
    assert_ne!(saved.get("Items"), placed.get("Items"));
    assert_eq!(saved.get("Items"), nbt.get("Items"));
    assert_eq!(write(&mut level, ids::STONE.default_state()), Some(1));
    assert!(level.block_entity_nbt(pos).is_none());
}

/// A container Paper saved with its loot table still set (`lootables.auto-replenish`, plugins)
/// keeps its stacks through load and save, as on Paper.
#[test]
fn loot_table_container_keeps_its_items() {
    let mut level = flat_level();
    let pos = BlockPos::new(5, -60, 5);
    let index: usize = (4 * 16 + 5) * 16 + 5;
    let barrel = ids::BARREL.default_state();
    let placed = level.set_section_blocks(ChunkPos::new(0, 0), -4, |i| {
        (i == index).then_some(barrel.0)
    });
    assert_eq!(placed, Some(1));
    let nbt = hybrid_nbt::snbt::parse_compound(
        "{id:\"minecraft:barrel\",x:5,y:-60,z:5,LootTable:\"minecraft:chests/simple_dungeon\",\
         LootTableSeed:7L,Items:[{id:\"minecraft:diamond\",count:3,Slot:0b}]}",
    )
    .expect("snbt");
    assert!(level.load_block_entity_nbt_paper(pos, &nbt));
    let saved = level.block_entity_nbt(pos).expect("saved");
    assert_eq!(saved.get("Items"), nbt.get("Items"));
    // A command's load (`/data merge`) drops them, as Vanilla's `tryLoadLootTable` does.
    assert!(level.load_block_entity_nbt(pos, &nbt));
    let saved = level.block_entity_nbt(pos).expect("saved");
    assert_eq!(saved.get("Items"), None);
    assert_eq!(saved.get("LootTable"), nbt.get("LootTable"));
    assert_eq!(saved.get("LootTableSeed"), nbt.get("LootTableSeed"));
}

mod hook_reads;
/// Plugin hooks that read the world they are lent while the level fires its events.
mod ridden_vehicles;

/// Microbenchmark of a TNT chain like `cargo xtask bench`'s `tnt` scenario: a 16 × 10 × 16
/// block of TNT ignited once; prints the tick times. Run with
/// `cargo test --release -p hybrid-game tnt_chain_bench -- --ignored --nocapture`.
#[test]
#[ignore = "benchmark"]
fn tnt_chain_bench() {
    let mut level = flat_level();
    for x in 0..16 {
        for y in -40..-30 {
            for z in 0..16 {
                level.set_block(
                    BlockPos::new(x, y, z),
                    ids::TNT.default_state(),
                    update::CLIENTS,
                );
            }
        }
    }
    crate::block::tnt::spawn_primed(
        &mut level,
        hybrid_base::Vec3::new(8.0, -35.0, 8.0),
        None,
        Some(|_| 0),
    );
    let mut times = Vec::new();
    let mut explosions = 0;
    let mut print_hash = 0u64;
    let mut quiet = 0;
    while quiet < 20 {
        let started = std::time::Instant::now();
        tick(&mut level);
        times.push(started.elapsed().as_secs_f64() * 1000.0);
        let n = level.output().explosions.len();
        for e in &level.output().explosions {
            for v in [e.center.x, e.center.y, e.center.z] {
                print_hash = print_hash.wrapping_mul(31) ^ v.to_bits();
            }
        }
        explosions += n;
        *level.output() = super::LevelOutput::default();
        quiet = if n == 0 { quiet + 1 } else { 0 };
    }
    let total: f64 = times.iter().sum();
    times.sort_by(f64::total_cmp);
    let p = |q: f64| times[((times.len() - 1) as f64 * q) as usize];
    println!(
        "tnt chain: {explosions} explosions (centres {print_hash:x}), {} ticks, total \
         {total:.1} ms, p50 {:.2} ms, p99 {:.2} ms, max {:.2} ms",
        times.len(),
        p(0.5),
        p(0.99),
        p(1.0)
    );
}

/// Microbenchmark of a TNT cannon shot: 100 TNT at one spot explode in one tick and push 20
/// TNT next to them. Run like [`tnt_chain_bench`].
#[test]
#[ignore = "benchmark"]
fn tnt_cannon_bench() {
    let mut level = flat_level();
    let at = hybrid_base::Vec3::new(8.5, -40.0, 8.5);
    // A cannon lines its charge up at one spot (water, walls): the same position and motion.
    for _ in 0..100 {
        let id = crate::block::tnt::spawn_primed(&mut level, at, None, Some(|_| 2));
        if let Some(mut e) = level.entities.store.get_mut(id) {
            e.set_velocity(hybrid_base::Vec3::ZERO);
        }
    }
    for i in 0..20 {
        let pos = hybrid_base::Vec3::new(9.5 + f64::from(i % 4) * 0.25, -40.0, 8.5);
        crate::block::tnt::spawn_primed(&mut level, pos, None, Some(|_| 60));
    }
    let mut times = Vec::new();
    let mut moved = 0.0;
    for _ in 0..4 {
        let started = std::time::Instant::now();
        tick(&mut level);
        times.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    for v in &level.entities.store.columns().velocity {
        moved += v.length_sqr();
    }
    println!("tnt cannon: tick times {times:.2?} ms, velocity² sum {moved:.3}");
}

/// Cold chunks (#298): a chunk that does not tick is packed after `cold-after`, reads and
/// writes see its blocks, and it is packed again once it stayed cold.
#[test]
fn cold_chunks_pack_and_unpack() {
    hybrid_chunk::facts::install_vanilla(&[], &[], 1);
    let info = WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: std::env::temp_dir(),
        min_y: -64,
        height: 384,
        seed: 0,
        has_sky_light: true,
        biomes: Arc::from(["minecraft:plains".to_owned()]),
        default_biome: 0,
        air: BlockState::AIR.0,
    };
    let slots = ChunkSlots {
        store: Arc::new(NullStore),
        codec: Arc::new(NullCodec),
        generator: Arc::new(FlatGenerator::classic(&info)),
        light: Arc::new(NoLight),
        executor: Arc::new(InlineExecutor),
    };
    let settings = ChunkSettings {
        view_distance: 3,
        simulation_distance: 3,
        cold_chunks: Some(hybrid_chunk::ColdCodec::Lz4),
        cold_after: 2,
        ..ChunkSettings::default()
    };
    let mut chunks = Chunks::new(info, settings, slots);
    let center = ChunkPos::new(0, 0);
    let level = chunks.player_ticket_level();
    chunks.add_ticket(center, level);
    let simulation = chunks.player_simulation_level();
    chunks.add_simulation_ticket(center, simulation);
    chunks.tick();
    // A chunk of the border ring, with blocks in several sections so packing pays.
    let at = |i: i32| BlockPos::new(5 * 16 + (i & 15), -60 + i * 3, i % 7);
    assert!(chunks.is_full(ChunkPos::new(5, 0)));
    let stone = ids::STONE.default_state().0;
    let water = ids::WATER.default_state().0;
    for i in 0..100 {
        chunks.set_block(at(i), if i % 3 == 0 { water } else { stone });
    }
    let live = chunks.memory_bytes();
    for _ in 0..4 {
        chunks.tick();
    }
    let packed = chunks.memory_bytes();
    assert!(packed < live, "cold chunks are packed: {packed} >= {live}");
    for i in 0..100 {
        let expected = if i % 3 == 0 { water } else { stone };
        assert_eq!(
            chunks.block(at(i)),
            Some(expected),
            "block {i} of a cold chunk"
        );
    }
    chunks.tick();
    assert!(chunks.memory_bytes() > packed, "a read chunk is live again");
    for _ in 0..4 {
        chunks.tick();
    }
    assert_eq!(chunks.memory_bytes(), packed, "packed again");
    chunks.set_block(at(0), stone);
    assert_eq!(chunks.block(at(0)), Some(stone), "a write unpacks");
}

/// `ServerLevel.mayInteract`: spawn protection holds for everyone but operators, and only
/// inside its square.
#[test]
fn spawn_protection_denies_non_operators() {
    use hybrid_world::entity::EntityId;
    let mut ids = hybrid_base::slot_map::SlotMap::<EntityId, ()>::new();
    let (op, player) = (ids.insert(()), ids.insert(()));
    let mut level = flat_level();
    let inside = BlockPos::new(16, 4, -16);
    let outside = BlockPos::new(17, 4, 0);
    assert!(level.may_interact(player, inside), "off: everyone may");
    level.settings.spawn_protection = super::SpawnProtection {
        area: Some((0, 0, 16)),
        operators: vec![op],
    };
    assert!(!level.may_interact(player, inside));
    assert!(level.may_interact(player, outside));
    assert!(level.may_interact(op, inside));
}

/// `ClientboundBlockDestructionPacket` writes the progress with `writeByte`: a dig that goes on
/// long past its end (361 tenths) sends its low byte, not 255 (which removes the overlay).
#[test]
fn destroy_progress_sends_the_low_byte() {
    let mut level = flat_level();
    let pos = BlockPos::new(0, -61, 0);
    for (progress, byte) in [(361, 0x69), (5, 5), (-1, 0xff)] {
        level.destroy_block_progress(1, None, pos, progress);
        let (_, _, packet, _) = level.output.nearby_packets.last().expect("a packet");
        assert_eq!(packet.body().last(), Some(&byte), "progress {progress}");
    }
}

/// `execute if loaded` asks for the entity ticking full status (`isChunkLoaded`): around a
/// forced chunk (level 31) the first ring is block ticking at level 32 but not loaded for it.
#[test]
fn entity_ticking_status_ends_at_the_forced_chunk() {
    use crate::level::FORCED_TICKET_LEVEL;
    let mut level = flat_level();
    let forced = ChunkPos::new(20, 0);
    level.chunks.add_ticket(forced, FORCED_TICKET_LEVEL);
    level
        .chunks
        .add_simulation_ticket(forced, FORCED_TICKET_LEVEL);
    for _ in 0..4 {
        level.chunks.tick();
    }
    level.apply_visibility();
    level.tick_entity_manager();
    let (ring1, ring2) = (ChunkPos::new(20, 1), ChunkPos::new(20, 2));
    assert!(level.chunks.is_entity_ticking_loaded(forced));
    assert!(level.is_block_ticking(ring1));
    assert!(!level.chunks.is_entity_ticking_loaded(ring1));
    assert!(!level.chunks.is_entity_ticking_loaded(ring2));
}
