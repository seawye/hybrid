//! Tests of the chunk scheduler: the job steps a chunk skips (#798) and the log of chunks
//! that may have become ready to be sent.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::light::ChunkLight;
use hybrid_chunk::slots::{
    ChunkGenerator, ChunkStatus, LightEngine, MemoryStore, Neighbours, NullCodec, NullStore,
    ProtoChunk, WorldInfo,
};

use crate::chunks::{ChunkSettings, ChunkSlots, Chunks, Executor};

/// Empty chunks, every step a no-op.
pub(super) struct Blank(pub(super) WorldInfo);

impl ChunkGenerator for Blank {
    fn new_chunk(&self, pos: ChunkPos) -> ProtoChunk {
        ProtoChunk::empty(pos, &self.0)
    }

    fn generate(&self, _: ChunkStatus, _: &mut [ProtoChunk], _: &mut Neighbours<'_>) {}
}

pub(super) struct NoLight;

impl LightEngine for NoLight {
    fn initialize_light(&self, _: &mut [ProtoChunk]) {}
    fn light_chunks(&self, _: &mut [ProtoChunk], _: &mut Neighbours<'_>) {}
    fn relight(&self, _: &[BlockPos], _: &Neighbours<'_>) -> Vec<(ChunkPos, ChunkLight)> {
        Vec::new()
    }
}

/// A pool that runs only as many jobs per tick as the test lets it.
#[derive(Default)]
struct Slow(Mutex<VecDeque<Box<dyn FnOnce() + Send>>>);

impl Executor for Slow {
    fn spawn(&self, _: u32, job: Box<dyn FnOnce() + Send>) {
        self.0.lock().unwrap().push_back(job);
    }
}

impl Slow {
    fn queued(&self) -> usize {
        self.0.lock().unwrap().len()
    }

    fn run(&self, jobs: usize) {
        for _ in 0..jobs {
            let Some(job) = self.0.lock().unwrap().pop_front() else {
                return;
            };
            job();
        }
    }
}

/// Empty chunks with one post-processing mark each (at their lowest corner).
struct Marked(WorldInfo);

impl ChunkGenerator for Marked {
    fn new_chunk(&self, pos: ChunkPos) -> ProtoChunk {
        let mut chunk = ProtoChunk::empty(pos, &self.0);
        chunk
            .post_processing
            .push(BlockPos::new(pos.x << 4, 0, pos.z << 4));
        chunk
    }

    fn generate(&self, _: ChunkStatus, _: &mut [ProtoChunk], _: &mut Neighbours<'_>) {}
}

/// Each light step lights one cell of every chunk around its target, a different cell per
/// target: a neighbour lit later changes the levels of a full chunk.
struct Glow;

impl LightEngine for Glow {
    fn initialize_light(&self, _: &mut [ProtoChunk]) {}
    fn light_chunks(&self, targets: &mut [ProtoChunk], area: &mut Neighbours<'_>) {
        for target in targets.iter() {
            let (x, z) = (target.pos.x.rem_euclid(16), target.pos.z.rem_euclid(16));
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let pos = ChunkPos::new(target.pos.x + dx, target.pos.z + dz);
                    if let Some(chunk) = area.get_mut(pos) {
                        chunk.chunk.light_mut().block_mut()[1].set(
                            x.cast_unsigned(),
                            0,
                            z.cast_unsigned(),
                            15,
                        );
                    }
                }
            }
        }
    }
    fn relight(&self, _: &[BlockPos], _: &Neighbours<'_>) -> Vec<(ChunkPos, ChunkLight)> {
        Vec::new()
    }
}

/// An empty world (view distance 6) on a slow pool.
fn world() -> (Chunks, Arc<Slow>) {
    world_from(false, Arc::new(NoLight))
}

/// [`world`], with [`Marked`] chunks.
fn world_marked() -> (Chunks, Arc<Slow>) {
    world_from(true, Arc::new(NoLight))
}

/// [`world`], lit by `light`.
fn world_lit_by(light: Arc<dyn LightEngine>) -> (Chunks, Arc<Slow>) {
    world_from(false, light)
}

/// [`world`], with [`Marked`] chunks if `marked`, lit by `light`.
fn world_from(marked: bool, light: Arc<dyn LightEngine>) -> (Chunks, Arc<Slow>) {
    hybrid_chunk::facts::install_vanilla(&[], &[], 1);
    let info = WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: std::env::temp_dir(),
        min_y: 0,
        height: 16,
        seed: 0,
        has_sky_light: true,
        biomes: Arc::from(["minecraft:plains".to_owned()]),
        default_biome: 0,
        air: 0,
    };
    let pool = Arc::new(Slow::default());
    let slots = ChunkSlots {
        store: Arc::new(NullStore),
        codec: Arc::new(NullCodec),
        generator: if marked {
            Arc::new(Marked(info.clone()))
        } else {
            Arc::new(Blank(info.clone()))
        },
        light,
        executor: pool.clone(),
    };
    let settings = ChunkSettings {
        view_distance: 6,
        simulation_distance: 6,
        max_jobs: 4,
        vanilla_feature_order: false,
        ..ChunkSettings::default()
    };
    (Chunks::new(info, settings, slots), pool)
}

/// A job step a chunk no longer needs after its level rose is skipped if it did not start.
#[test]
fn steps_beyond_the_new_requirement_are_skipped() {
    let (mut chunks, pool) = world();
    let pos = ChunkPos::new(30, 0);
    let ticket = chunks.add_ticket(pos, 33);
    let ring = ChunkStatus::around_full(1);
    let mut held = None;
    for _ in 0..20_000 {
        pool.run(3);
        chunks.tick();
        if let Some(holder) = chunks.system.as_ref().and_then(|s| s.protos.get(&pos))
            && holder.busy
            && holder.planned > ring
            && holder.unneeded.is_some()
        {
            held = holder.planned;
            break;
        }
    }
    let step = held.expect("a held step");
    // Only the ring around the full chunk next to it from now on.
    chunks.add_ticket(ChunkPos::new(pos.x + 1, pos.z), 33);
    chunks.remove_ticket(ticket);
    chunks.tick();
    let holder = chunks
        .system
        .as_ref()
        .and_then(|s| s.protos.get(&pos))
        .expect("kept");
    assert_eq!(super::required_status(holder.level), ring);
    let unneeded = holder.unneeded.as_ref().expect("in flight");
    assert!(unneeded.load(std::sync::atomic::Ordering::Relaxed));
    pool.run(usize::MAX);
    chunks.tick();
    let status = chunks.system.as_ref().and_then(|s| s.status(pos));
    assert!(status < Some(step), "{status:?} {step:?}");
}

/// Every chunk that becomes ready to be sent (its 3 x 3 area full) or full is in the next
/// [`Chunks::take_ready_changes`], while tickets come and go, chunks unload and load again and
/// jobs finish between ticks and in ticks: a chunk the log missed would never be sent to a
/// player waiting for it.
#[test]
fn every_chunk_that_becomes_ready_is_logged() {
    let (mut chunks, pool) = world();
    let area: Vec<ChunkPos> = (-12..=40)
        .flat_map(|x| (-12..=12).map(move |z| ChunkPos::new(x, z)))
        .collect();
    let readiness = |chunks: &Chunks| -> Vec<(bool, bool)> {
        area.iter()
            .map(|&p| (chunks.is_ready_to_send(p), chunks.is_loaded_full(p)))
            .collect()
    };
    let mut before = readiness(&chunks);
    let mut changes = crate::chunks::ReadyChanges::default();
    let mut ticket = chunks.add_ticket(ChunkPos::new(0, 0), 30);
    let mut became = 0;
    for step in 0_i32..6000 {
        if step % 1000 == 999 {
            // The player moves on: the old area unloads after the delay, later the first ones
            // load again.
            chunks.remove_ticket(ticket);
            ticket = chunks.add_ticket(ChunkPos::new((step / 1000 % 4) * 9, 0), 30);
        }
        pool.run(usize::try_from(step % 7 * 8).unwrap_or(1));
        if step % 3 == 0 {
            chunks.pump();
        } else {
            chunks.tick();
        }
        chunks.take_ready_changes(&mut changes);
        let now = readiness(&chunks);
        for ((pos, was), is) in area.iter().zip(&before).zip(&now) {
            for (was, is) in [(was.0, is.0), (was.1, is.1)] {
                if is && !was {
                    became += 1;
                    assert!(
                        changes.all()
                            || changes
                                .chunks()
                                .binary_search_by_key(&(pos.x, pos.z), |p| (p.x, p.z))
                                .is_ok(),
                        "{pos:?} became ready at step {step} unlogged"
                    );
                }
            }
        }
        before = now;
    }
    assert!(became > 300, "the scenario made chunks ready: {became}");
}

/// A neighbour's light step that changes no level of a full chunk is no light update: a
/// chunk sent before its neighbours were lit (`fast-view-fill`) must not get a light update
/// of all its sections for every neighbour lit after it.
#[test]
fn neighbour_light_that_changes_nothing_is_no_light_update() {
    let (mut chunks, pool) = world();
    let _ticket = chunks.add_ticket(ChunkPos::new(0, 0), 30);
    let mut changes = Vec::new();
    for step in 0_i32..3000 {
        // Few jobs per tick: chunks become full while the ones around are still being lit.
        pool.run(usize::try_from(step % 5 * 4).unwrap_or(1));
        chunks.tick();
        chunks.take_light_changes(&mut changes);
    }
    assert!(
        chunks.is_ready_to_send(ChunkPos::new(0, 0)),
        "the area loaded"
    );
    assert!(
        changes.is_empty(),
        "light changes without a changed level: {:?}",
        changes.iter().take(8).collect::<Vec<_>>()
    );
}

/// Runs the pool and the chunk system until the chunks in `xs` x `zs` are full.
fn settle(
    chunks: &mut Chunks,
    pool: &Slow,
    xs: std::ops::RangeInclusive<i32>,
    zs: std::ops::RangeInclusive<i32>,
) {
    for _ in 0..20_000 {
        pool.run(usize::MAX);
        chunks.tick();
        if zs
            .clone()
            .all(|z| xs.clone().all(|x| chunks.is_promoted(ChunkPos::new(x, z))))
        {
            chunks.tick();
            return;
        }
    }
    panic!("the chunks do not become full");
}

/// `ChunkMap.prepareTickingChunk`: generation's post-processing runs once the chunk's level
/// reaches block ticking (32), not as soon as it and its eight neighbours are full. A full
/// chunk at level 33 next to full chunks (the border of a loaded area) keeps its marks, or
/// the water its generation left flows a tick or more before Vanilla's.
#[test]
fn post_processing_waits_for_block_ticking() {
    let (mut chunks, pool) = world_marked();
    let center = ChunkPos::new(0, 0);
    // The 3 x 3 area full at level 33: the center is full, not block ticking.
    let _tickets: Vec<_> = (-1..=1)
        .flat_map(|z| (-1..=1).map(move |x| ChunkPos::new(x, z)))
        .map(|pos| chunks.add_ticket(pos, 33))
        .collect();
    settle(&mut chunks, &pool, -1..=1, -1..=1);
    let mut ready = Vec::new();
    chunks.take_post_processing(&mut ready);
    assert!(ready.is_empty(), "post-processed before ticking: {ready:?}");
    chunks.add_ticket(center, 32);
    chunks.tick();
    chunks.take_post_processing(&mut ready);
    assert_eq!(ready, vec![(center, vec![BlockPos::new(0, 0, 0)])]);
}

/// The recorder's settle of a snapshot ([`Chunks::set_defer_ticking`]): chunks that reach block
/// ticking wait, and then start ticking by x, then z, whatever order they became ticking in.
#[test]
fn deferred_ticking_starts_by_x_then_z() {
    let (mut chunks, pool) = world_marked();
    chunks.set_defer_ticking(true);
    let _far = chunks.add_ticket(ChunkPos::new(3, -2), 31);
    settle(&mut chunks, &pool, 1..=5, -4..=0);
    let _near = chunks.add_ticket(ChunkPos::new(-3, 2), 31);
    settle(&mut chunks, &pool, -5..=-1, 0..=4);
    let mut ready = Vec::new();
    chunks.take_post_processing(&mut ready);
    assert!(ready.is_empty(), "post-processed while deferred: {ready:?}");
    let starts = chunks.ticking_starts();
    let mut sorted = starts.clone();
    sorted.sort_by_key(|p| (p.x, p.z));
    assert_eq!(starts, sorted);
    // The 3 x 3 around each ticket ticks (level 31 and 32).
    assert_eq!(starts.len(), 18);
    for pos in starts {
        assert_eq!(
            chunks.take_post_processing_of(pos),
            vec![BlockPos::new(pos.x << 4, 0, pos.z << 4)]
        );
        chunks.start_ticking_chunk(pos);
    }
    assert_eq!(chunks.ticking_starts(), Vec::<ChunkPos>::new());
}

/// Once no light step of a full chunk's neighbours is still to come
/// ([`Chunks::neighbours_lit`]), no neighbour's light step changes the chunk any more: the
/// light updates held back until then are the last ones of the chunk's neighbours (a client
/// that got the chunk early, with `fast-view-fill`, gets one light update instead of one per
/// neighbour lit after it).
#[test]
fn neighbour_light_ends_once_neighbours_are_lit() {
    let (mut chunks, pool) = world_lit_by(Arc::new(Glow));
    let _ticket = chunks.add_ticket(ChunkPos::new(0, 0), 30);
    let area: Vec<ChunkPos> = (-12..=12)
        .flat_map(|x| (-12..=12).map(move |z| ChunkPos::new(x, z)))
        .collect();
    let mut settled = std::collections::HashSet::new();
    let mut changes = Vec::new();
    let mut noted = 0;
    for step in 0_i32..3000 {
        // Few jobs per tick: chunks become full while the ones around are still being lit.
        pool.run(usize::try_from(step % 5 * 4).unwrap_or(1));
        chunks.tick();
        chunks.take_light_changes(&mut changes);
        for (pos, _) in changes.drain(..) {
            noted += 1;
            assert!(
                !settled.contains(&pos),
                "{pos:?} got a neighbour's light after its neighbours were lit (step {step})"
            );
        }
        settled.extend(
            area.iter()
                .copied()
                .filter(|&p| chunks.is_loaded_full(p) && chunks.neighbours_lit(p)),
        );
    }
    assert!(
        chunks.is_ready_to_send(ChunkPos::new(0, 0)),
        "the area loaded"
    );
    assert!(noted > 0, "neighbours' light steps changed full chunks");
    // Ticket level 30: the 7 x 7 chunks around the ticket are full.
    assert_eq!(settled.len(), 49, "chunks whose neighbours were lit");
}

#[test]
fn stored_ticks_survive_light_updates_before_promotion() {
    use super::system::{Adopted, LivePort};
    use hybrid_chunk::slots::SavedTick;

    let (mut chunks, pool) = world();
    let pos = ChunkPos::new(0, -1);
    let fluid = SavedTick {
        pos: BlockPos::new(7, 3, -7),
        kind: 1,
        delay: -5,
        priority: 0,
    };
    let block = SavedTick {
        kind: 7,
        delay: 4,
        ..fluid
    };
    let mut chunk = ProtoChunk::empty(pos, chunks.info());
    chunk.status = ChunkStatus::Full;
    chunk.block_ticks.push(block);
    chunk.fluid_ticks.push(fluid);
    let chunk = Arc::new(chunk);
    chunks.adopt(
        pos,
        Adopted {
            chunk: Arc::clone(&chunk),
            level: super::levels::UNLOADED,
            unload_at: Some(0),
            saved: super::system::SaveState::default(),
        },
    );
    let check = |saved: &ProtoChunk| {
        assert_eq!(saved.block_ticks, [block]);
        assert_eq!(saved.fluid_ticks, [fluid]);
    };
    chunks.merge_light(&chunk);
    check(&chunks.checkpoint(pos).unwrap().into_chunk());
    chunks
        .with_system(|system, world| {
            check(&world.capture(pos, system).unwrap().chunk);
            world.merge_light(&chunk);
            let (save_allowed, ready) = world.ready_to_unload(system).unwrap();
            world.unload(system, save_allowed, ready);
        })
        .unwrap();
    let saved = chunks.encoding(pos).unwrap();
    check(&saved);
    chunks.adopt(
        pos,
        Adopted {
            chunk: saved,
            level: super::FULL_LEVEL,
            unload_at: None,
            saved: super::system::SaveState::default(),
        },
    );
    chunks.relight.entry(pos).or_default().push(block.pos);
    chunks.end_tick();
    pool.run(usize::MAX);
    assert_eq!(chunks.relights().computed, 0);
    chunks.finish_updates();
    assert_eq!(chunks.relights().computed, 1);
    assert_eq!(chunks.scheduled_ticks(), (1, 1));
    check(&chunks.checkpoint(pos).unwrap().into_chunk());
}

#[test]
fn empty_section_hides_stored_cave_air_until_filled_again() {
    use hybrid_data::block::{BlockId, BlockState};

    let (mut chunks, pool) = world();
    let pos = BlockPos::new(0, 0, 0);
    let other = BlockPos::new(1, 0, 0);
    chunks.add_ticket(pos.chunk(), 31);
    settle(&mut chunks, &pool, 0..=0, 0..=0);
    let stone = BlockId::by_name("minecraft:stone")
        .unwrap()
        .default_state()
        .0;
    let cave = BlockId::by_name("minecraft:cave_air")
        .unwrap()
        .default_state()
        .0;
    let air = BlockState::AIR.0;
    chunks.set_block(other, stone);
    chunks.set_block(pos, cave);
    for (state, expected) in [(air, air), (stone, cave)] {
        chunks.set_block(other, state);
        assert_eq!(chunks.block(pos), Some(expected));
        assert_eq!(chunks.view().block(pos), Some(expected));
        assert_eq!(chunks.accessible_block(pos), Some(expected));
        let mut section = [0; 4096];
        assert!(chunks.accessible_section(pos.chunk(), 0, &mut section));
        assert_eq!(section[0], expected);
        let mut reads = Vec::new();
        chunks.view().blocks_in(pos, pos, |block| reads.push(block));
        assert_eq!(reads, [Some(expected)]);
    }
}

/// Block reads after a write go on with the sections the thread cached before it: they see the
/// write also when a checkpoint shares the chunk (the write copies the section), and reads in
/// the chunk beside it stay right.
#[test]
fn cached_reads_see_writes_into_a_shared_chunk() {
    use hybrid_data::block::BlockId;

    let (mut chunks, pool) = world();
    let (pos, beside) = (BlockPos::new(15, 0, 0), BlockPos::new(16, 0, 0));
    chunks.add_ticket(pos.chunk(), 31);
    chunks.add_ticket(beside.chunk(), 31);
    settle(&mut chunks, &pool, 0..=1, 0..=0);
    let state = |name: &str| BlockId::by_name(name).unwrap().default_state().0;
    let (stone, dirt) = (state("minecraft:stone"), state("minecraft:dirt"));
    chunks.set_block(beside, dirt);
    for new in [stone, dirt, stone] {
        assert_eq!(chunks.block(beside), Some(dirt));
        assert!(chunks.view().block(pos).is_some());
        assert!(chunks.block(pos).is_some());
        let shared = chunks.checkpoint(pos.chunk()).unwrap();
        chunks.set_block(pos, new);
        assert_eq!(chunks.block(pos), Some(new));
        assert_eq!(chunks.view().block(pos), Some(new));
        assert_eq!(chunks.block(beside), Some(dirt));
        assert_eq!(chunks.view().block(beside), Some(dirt));
        drop(shared);
    }
}

/// A pregeneration's hold shortens the wait before unloading only while no player ticket is in
/// the world, and never beyond the unload delay; without a hold the delay applies.
#[test]
fn pregen_hold_applies_only_without_players() {
    let (mut chunks, _pool) = world();
    let delay = chunks.settings().unload_delay;
    let now = chunks.tick;
    assert_eq!(chunks.unload_at(), now + delay);
    chunks.set_pregen_hold(Some(7));
    assert_eq!(chunks.unload_at(), now + 7);
    chunks.set_pregen_hold(Some(0));
    assert_eq!(chunks.unload_at(), now + 1);
    chunks.set_pregen_hold(Some(delay * 10));
    assert_eq!(chunks.unload_at(), now + delay);
    chunks.set_pregen_hold(Some(7));
    let player = chunks.add_player_ticket(ChunkPos::new(100, 100));
    assert_eq!(chunks.unload_at(), now + delay);
    chunks.remove_ticket(player);
    assert_eq!(chunks.unload_at(), now + 7);
    chunks.set_pregen_hold(None);
    assert_eq!(chunks.unload_at(), now + delay);
}

/// A joint save point captures its chunks between ticks without waiting for their encoding
/// (a tick of up to a second while flying, #1706); until the writer took the point's records
/// and releases the fence, later encode jobs stay behind them.
#[test]
fn a_joint_save_point_leaves_its_encoding_to_the_pool() {
    let (mut chunks, pool) = world();
    let fence = Arc::new(crate::chunks::SaveFence::default());
    chunks.share_save_fence(Arc::clone(&fence));
    let pos = ChunkPos::new(0, 0);
    let _ticket = chunks.add_ticket(pos, 30);
    for _ in 0..20_000 {
        pool.run(usize::MAX);
        chunks.tick();
        if chunks.is_loaded_full(pos) && pool.queued() == 0 {
            break;
        }
    }
    assert!(chunks.is_loaded_full(pos));
    chunks.save_all(false);
    // The pool runs nothing here: waiting for the encoding would never return.
    chunks.begin_group(&|n, job| (0..n).for_each(job));
    let queued = pool.queued();
    assert!(queued > 0 && !fence.drained(), "{queued} encode jobs");
    fence.hold();
    chunks.finish_group();
    // The generated chunks around it are no part of the point: a round after it saves them.
    assert!(chunks.save_round_running());

    chunks.set_stored_poi(pos, Some(Arc::from(&[1_u8][..])));
    chunks.save_all(false);
    chunks.autosave_step(std::time::Duration::from_secs(1));
    assert_eq!(
        pool.queued(),
        queued,
        "a later job started before the point's"
    );
    pool.run(usize::MAX);
    assert!(fence.drained());
    fence.release();
    chunks.autosave_step(std::time::Duration::from_secs(1));
    assert!(
        pool.queued() > 0,
        "the kept jobs start once the fence is released"
    );
}

/// Empty chunks that note the order of their features steps.
struct Decorations(WorldInfo, Mutex<Vec<ChunkPos>>);

impl ChunkGenerator for Decorations {
    fn new_chunk(&self, pos: ChunkPos) -> ProtoChunk {
        ProtoChunk::empty(pos, &self.0)
    }

    fn generate(&self, status: ChunkStatus, chunks: &mut [ProtoChunk], _: &mut Neighbours<'_>) {
        if status == ChunkStatus::Features {
            self.1.lock().unwrap().extend(chunks.iter().map(|c| c.pos));
        }
    }
}

/// Within a ticket level, the task nearer to the player decorates first, as in every measured
/// Vanilla 26.4.1 run around a player at 0,0 (view distance 4): 5,-4 (task 4,-3) before 5,-5
/// (task 4,-4). By position alone 5,-5 went first, and the ticks fluids left next to a
/// shipwreck across that border differed.
#[test]
fn nearer_tasks_decorate_first() {
    hybrid_chunk::facts::install_vanilla(&[], &[], 1);
    let info = WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: std::env::temp_dir(),
        min_y: 0,
        height: 16,
        seed: 0,
        has_sky_light: true,
        biomes: Arc::from(["minecraft:plains".to_owned()]),
        default_biome: 0,
        air: 0,
    };
    let pool = Arc::new(Slow::default());
    let generator = Arc::new(Decorations(info.clone(), Mutex::new(Vec::new())));
    let slots = ChunkSlots {
        store: Arc::new(NullStore),
        codec: Arc::new(NullCodec),
        generator: generator.clone(),
        light: Arc::new(NoLight),
        executor: pool.clone(),
    };
    let settings = ChunkSettings {
        view_distance: 4,
        simulation_distance: 4,
        max_jobs: 4,
        vanilla_feature_order: true,
        ..ChunkSettings::default()
    };
    let mut chunks = Chunks::new(info, settings, slots);
    let _ticket = chunks.add_player_ticket(ChunkPos::new(0, 0));
    let radius = chunks.player_full_radius();
    settle(&mut chunks, &pool, -radius..=radius, -radius..=radius);
    let order = generator.1.lock().unwrap().clone();
    let at = |x, z| order.iter().position(|&p| p == ChunkPos::new(x, z));
    assert!(at(5, -4) < at(5, -5), "{order:?}");
    assert!(at(-5, 4) < at(-5, 5), "{order:?}");
}

/// A pool that runs its jobs by priority (lowest first, like the server's) and lets the test
/// hold back those at or above a priority.
#[derive(Default)]
struct Ranked(Mutex<Vec<(u32, Job)>>);

type Job = Box<dyn FnOnce() + Send>;

impl Executor for Ranked {
    fn spawn(&self, priority: u32, job: Box<dyn FnOnce() + Send>) {
        self.0.lock().unwrap().push((priority, job));
    }
}

impl Ranked {
    /// Runs the queued jobs below `limit`, most urgent first.
    fn run_below(&self, limit: u32) {
        loop {
            let job = {
                let mut queue = self.0.lock().unwrap();
                let next = (0..queue.len())
                    .filter(|&i| queue[i].0 < limit)
                    .min_by_key(|&i| queue[i].0);
                next.map(|i| queue.remove(i).1)
            };
            let Some(job) = job else {
                return;
            };
            job();
        }
    }
}

/// An empty world (view distance 6) on a [`Ranked`] pool, with its store.
fn ranked_world() -> (Chunks, Arc<Ranked>, Arc<MemoryStore>) {
    hybrid_chunk::facts::install_vanilla(&[], &[], 1);
    let info = WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: std::env::temp_dir(),
        min_y: 0,
        height: 16,
        seed: 0,
        has_sky_light: true,
        biomes: Arc::from(["minecraft:plains".to_owned()]),
        default_biome: 0,
        air: 0,
    };
    let pool = Arc::new(Ranked::default());
    let store = Arc::new(MemoryStore::default());
    let slots = ChunkSlots {
        store: store.clone(),
        codec: Arc::new(NullCodec),
        generator: Arc::new(Blank(info.clone())),
        light: Arc::new(NoLight),
        executor: pool.clone(),
    };
    let settings = ChunkSettings {
        view_distance: 6,
        simulation_distance: 6,
        max_jobs: 4,
        ..ChunkSettings::default()
    };
    (Chunks::new(info, settings, slots), pool, store)
}

/// A save round's snapshot of a new chunk (its blocks) waits behind the urgent unload
/// snapshot that writes only its entities (a pregeneration without players). Until the
/// round's job submitted the blocks, the store holds entities without terrain: a load must
/// still take the chunk from the save pipeline, else it is refused as torn and the
/// pregeneration waits for it forever (#1763).
#[test]
fn a_reload_between_two_saves_of_a_chunk_takes_the_newest_snapshot() {
    let (mut chunks, pool, _) = ranked_world();
    let pos = ChunkPos::new(0, 0);
    let ticket = chunks.add_ticket(pos, super::FULL_LEVEL);
    for _ in 0..20_000 {
        pool.run_below(u32::MAX);
        chunks.tick();
        if chunks.is_loaded_full(pos) && pool.0.lock().unwrap().is_empty() {
            break;
        }
    }
    assert!(chunks.is_loaded_full(pos));
    // The round captures the new chunk's blocks; its encode job waits in the pool.
    chunks.save_all(false);
    chunks.autosave_step(std::time::Duration::from_secs(1));
    assert!(!pool.0.lock().unwrap().is_empty(), "the round's encode job");
    // Then its entities change, and it unloads during a pregeneration: that snapshot (only
    // entities) is encoded first.
    chunks.set_stored_entities(pos, vec![Arc::from(&[1_u8][..])]);
    chunks.set_pregen_hold(Some(0));
    chunks.remove_ticket(ticket);
    for _ in 0..20 {
        pool.run_below(1);
        chunks.tick();
    }
    assert!(!chunks.is_loaded_full(pos), "unloaded");
    assert!(
        !pool.0.lock().unwrap().is_empty(),
        "the round's job still waits"
    );
    // Loaded again before the round's job ran (it has the lowest priority, every other job
    // runs): the newest snapshot, not torn records.
    let round = behind_generation();
    let ticket = chunks.add_ticket(pos, super::FULL_LEVEL);
    for _ in 0..20 {
        pool.run_below(round);
        chunks.tick();
        if chunks.is_loaded_full(pos) {
            break;
        }
    }
    assert!(!chunks.blocked_by_refusal(pos), "refused as torn");
    assert!(chunks.is_loaded_full(pos), "loaded from the save pipeline");
    chunks.remove_ticket(ticket);
}

/// The priority of a save round's encode jobs: behind all generation.
fn behind_generation() -> u32 {
    super::job_priority(
        super::MAX_LEVEL + 1 + super::NOT_URGENT,
        super::MAX_LEVEL + 1,
        0,
    )
}

/// A joint save point is published once every encode job started before it submitted its
/// records. While players explored, generation kept the save rounds' jobs waiting, so no
/// point was published for over a minute and `save-all flush` had to write every new chunk.
#[test]
fn a_joint_save_point_does_not_wait_behind_generation() {
    use hybrid_chunk::store::{
        ChunkStore, Completion, CompletionTarget, DimensionId, Priority, RecordKey, StoreOp,
        StoreResult, Token,
    };
    let (mut chunks, pool, store) = ranked_world();
    let fence = Arc::new(crate::chunks::SaveFence::default());
    chunks.share_save_fence(Arc::clone(&fence));
    let _ticket = chunks.add_ticket(ChunkPos::new(0, 0), 30);
    let area = || (-3..=3).flat_map(|x| (-3..=3).map(move |z| ChunkPos::new(x, z)));
    for _ in 0..20_000 {
        pool.run_below(u32::MAX);
        chunks.tick();
        if area().all(|pos| chunks.is_loaded_full(pos)) && pool.0.lock().unwrap().is_empty() {
            break;
        }
    }
    assert!(area().all(|pos| chunks.is_loaded_full(pos)));
    let written = || {
        let (to, inbox) = CompletionTarget::channel();
        let ops: Vec<_> = area()
            .map(|pos| StoreOp::Meta(RecordKey::chunk(DimensionId(0), pos)))
            .collect();
        let asked = ops.len();
        store.submit(Token(0), ops, Priority::Background, to);
        (0..asked)
            .filter(|_| {
                matches!(
                    inbox.recv(),
                    Ok(Completion::Op {
                        result: StoreResult::Meta(_),
                        ..
                    })
                )
            })
            .count()
    };
    chunks.save_all(false);
    chunks.autosave_step(std::time::Duration::from_secs(1));
    // Generation keeps the workers busy: they take none of the round's jobs.
    pool.run_below(behind_generation());
    assert_eq!((written(), fence.drained()), (0, false));

    chunks.begin_group(&|n, job| (0..n).for_each(job));
    fence.hold();
    pool.run_below(behind_generation());
    assert!(fence.drained(), "the point still waits for a round's job");
    assert_eq!(written(), area().count());
    fence.release();
    chunks.finish_group();
    // The jobs' own places in the pool are empty now.
    pool.run_below(u32::MAX);
    chunks.tick();
    assert_eq!(written(), area().count());
}
