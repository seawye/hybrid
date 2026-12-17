//! The pass against Vanilla's loop, written out literally: same tickers, same order, same
//! world.

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_data::block::{BlockId, ids};
use hybrid_data::item::ids as items;

use crate::block::container::items_mut;
use crate::item::ItemStack;
use crate::level::block_entity::{is_valid, ticker_of};
use crate::level::tests::flat_level;
use crate::level::{Level, update};

/// `tickBlockEntities` as Vanilla writes it: every ticker's slot first, then its chunk.
fn vanilla_pass(level: &mut Level) {
    let store = &mut level.block_entities;
    let pending = std::mem::take(&mut store.pending);
    store.tickers.extend(pending);
    let mut kept = 0;
    let mut index = 0;
    while index < level.block_entities.tickers.len() {
        let (pos, id) = level.block_entities.tickers[index];
        index += 1;
        let ticker = match level.block_entities.entry(pos) {
            Some(entry) if entry.ticker == Some(id) => ticker_of(&entry.entity),
            _ => continue,
        };
        level.block_entities.tickers[kept] = (pos, id);
        kept += 1;
        let Some(ticker) = ticker else { continue };
        if !level.border.is_block_within_bounds(pos) || !level.is_block_ticking(pos.chunk()) {
            continue;
        }
        let state = level.block(pos);
        if level
            .block_entities
            .get(pos)
            .is_some_and(|entity| is_valid(entity, state))
        {
            ticker(level, pos, state);
        }
    }
    level.block_entities.tickers.truncate(kept);
}

/// The live tickers in list order.
fn live(level: &Level) -> Vec<(BlockPos, u32)> {
    let store = &level.block_entities;
    store
        .tickers
        .iter()
        .copied()
        .filter(|&(pos, id)| store.entry(pos).is_some_and(|e| e.ticker == Some(id)))
        .collect()
}

/// Hopper chains into chests and daylight detectors in every loaded chunk, ticking or not.
fn build(level: &mut Level) -> Vec<BlockPos> {
    let mut placed = Vec::new();
    let mut put = |level: &mut Level, pos: BlockPos, block: BlockId| {
        level.set_block(pos, block.default_state(), update::ALL);
        placed.push(pos);
    };
    for cz in -6..=6 {
        for cx in -6..=6 {
            if !level.chunks.is_loaded_full(ChunkPos::new(cx, cz)) {
                continue;
            }
            for i in 0..4 {
                let (x, z) = (cx * 16 + 2 + i * 3, cz * 16 + 5);
                put(level, BlockPos::new(x, -60, z), ids::CHEST);
                put(level, BlockPos::new(x, -59, z), ids::HOPPER);
                put(level, BlockPos::new(x, -58, z), ids::HOPPER);
                if let Some(slots) = items_mut(level, BlockPos::new(x, -58, z)) {
                    slots[0] = ItemStack::new(items::COBBLESTONE.0, 10 + i);
                }
                put(level, BlockPos::new(x, -60, z + 4), ids::DAYLIGHT_DETECTOR);
            }
        }
    }
    placed
}

/// The pass sees the same world as Vanilla's loop tick after tick, while chunks start and stop
/// ticking between ticks and block entities in chunks that do not tick are replaced; dead slots
/// it keeps never run and leave the list once their chunk ticks.
#[test]
fn pass_equals_vanilla_loop() {
    let mut levels = [Box::new(flat_level()), Box::new(flat_level())];
    let mut placed = Vec::new();
    for level in &mut levels {
        placed = build(level);
    }
    let mut extra = [None, None];
    for tick in 0..40 {
        for (i, level) in levels.iter_mut().enumerate() {
            if tick == 5 {
                let simulation = level.chunks.player_simulation_level();
                extra[i] = Some(
                    level
                        .chunks
                        .add_simulation_ticket(ChunkPos::new(3, 0), simulation),
                );
            }
            if tick == 15
                && let Some(id) = extra[i].take()
            {
                level.chunks.remove_simulation_ticket(id);
            }
            if tick % 7 == 3 {
                // Replace the daylight detectors of every chunk: those in idle chunks leave
                // dead slots behind.
                for &pos in &placed {
                    if level.block(pos).block() == ids::DAYLIGHT_DETECTOR {
                        level.set_block(pos, ids::AIR.default_state(), update::ALL);
                        level.set_block(pos, ids::DAYLIGHT_DETECTOR.default_state(), update::ALL);
                    }
                }
            }
            level.tick_time();
            if i == 0 {
                vanilla_pass(level);
            } else {
                level.tick_block_entities();
            }
        }
        let [vanilla, ours] = &levels;
        assert_eq!(live(vanilla), live(ours), "tick {tick}");
        assert!(ours.block_entities.tickers.len() >= vanilla.block_entities.tickers.len());
        for &pos in &placed {
            assert_eq!(vanilla.block(pos), ours.block(pos), "tick {tick} {pos:?}");
            assert_eq!(
                vanilla.block_entity(pos),
                ours.block_entity(pos),
                "tick {tick} {pos:?}"
            );
        }
    }
    // Not vacuous: the hoppers of the centre chunk moved items into their chest.
    let chest = BlockPos::new(2, -60, 5);
    assert!(
        crate::block::container::items(&levels[0], chest)
            .is_some_and(|s| s.iter().any(|s| s.count > 0))
    );
    // A dead slot in a chunk that does not tick stays; once dead slots add up, a pass sweeps
    // them.
    let ours = &mut levels[1];
    let idle = placed
        .iter()
        .copied()
        .find(|&pos| {
            ours.block(pos).block() == ids::DAYLIGHT_DETECTOR && !ours.is_block_ticking(pos.chunk())
        })
        .expect("a daylight detector in a chunk that does not tick");
    ours.set_block(idle, ids::AIR.default_state(), update::ALL);
    ours.tick_block_entities();
    assert!(ours.block_entities.tickers.len() > live(ours).len());
    ours.block_entities.ticker_deaths = usize::MAX / 2;
    ours.tick_block_entities();
    assert_eq!(ours.block_entities.tickers, live(ours));
}

/// Microbenchmark of the pass (`cargo test --release -p hybrid-game --lib pass_bench --
/// --ignored --nocapture`): ~50 000 daylight detectors in 9 areas of loaded chunks, one of
/// them ticking, like a server whose players flew far: most tickers do not run.
#[test]
#[ignore = "benchmark"]
fn pass_bench() {
    let mut level = flat_level();
    let ticket = level.chunks.player_ticket_level();
    for (dx, dz) in [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ] {
        level
            .chunks
            .add_ticket(ChunkPos::new(dx * 9, dz * 9), ticket);
    }
    for _ in 0..8 {
        level.chunks.tick();
    }
    let mut tickers = 0;
    for cz in -14..=14 {
        for cx in -14..=14 {
            if !level.chunks.is_loaded_full(ChunkPos::new(cx, cz)) {
                continue;
            }
            for i in 0..64 {
                let pos = BlockPos::new(cx * 16 + i % 8 * 2, -60, cz * 16 + i / 8 * 2);
                level.set_block(pos, ids::DAYLIGHT_DETECTOR.default_state(), update::ALL);
                tickers += 1;
            }
        }
    }
    level.tick_block_entities();
    let rounds = 200;
    let mut best = [std::time::Duration::MAX; 2];
    for _ in 0..4 {
        for (i, best) in best.iter_mut().enumerate() {
            let start = std::time::Instant::now();
            for _ in 0..rounds {
                level.tick_time();
                if i == 0 {
                    vanilla_pass(&mut level);
                } else {
                    level.tick_block_entities();
                }
            }
            *best = (*best).min(start.elapsed() / rounds);
        }
    }
    let running = level
        .block_entities
        .tickers
        .iter()
        .filter(|&&(pos, _)| level.is_block_ticking(pos.chunk()))
        .count();
    println!(
        "{tickers} tickers, {running} in ticking chunks: Vanilla's loop {:?}, the pass {:?} \
         (best of 4 × {rounds})",
        best[0], best[1]
    );
}
