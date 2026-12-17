//! Block changes a generation job made in chunks: the light they can change, and what reaches
//! finished chunks (#774).
//!
//! A finished chunk (stored or promoted as `full`) is Vanilla's `ImposterProtoChunk` without
//! writes in a neighbour's features step: `setBlock` changes nothing there, but its sections are
//! its real ones (`getSection` goes through `getSections`), so what ores write into them stays,
//! without block updates for clients.

use std::sync::Arc;

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_chunk::slots::LightEngine;
use hybrid_chunk::{BlockStateId, ProtoChunk};

/// Blocks a job wrote into a finished chunk: position, the state it replaced, the new state.
pub(super) type Patch = (ChunkPos, Vec<(BlockPos, BlockStateId, BlockStateId)>);

/// Calls `f` with every block of `new` that differs from `old` (the chunk before a job wrote
/// it): position, old state, new state.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "cells (< 4096) and section indices (< 256) fit into i32"
)]
fn for_each_change(
    old: &ProtoChunk,
    new: &ProtoChunk,
    mut f: impl FnMut(BlockPos, BlockStateId, BlockStateId),
) {
    let (pos, min_y) = (old.pos, old.chunk.min_y());
    let at = |base_y: i32, cell: usize| {
        BlockPos::new(
            pos.x * 16 + (cell & 15) as i32,
            base_y + (cell >> 8) as i32,
            pos.z * 16 + ((cell >> 4) & 15) as i32,
        )
    };
    if old.chunk.is_dense() || new.chunk.is_dense() {
        // Section by section in entry order (`(y << 8) | (z << 4) | x`), as for paletted ones.
        let both = old.chunk.dense_blocks().zip(new.chunk.dense_blocks());
        let (mut a, mut b) = ([0u16; 4096], [0u16; 4096]);
        for index in 0..old.chunk.section_count().min(new.chunk.section_count()) {
            if both.is_some_and(|(before, after)| before.same_section(after, index)) {
                continue;
            }
            let (before, after) = (
                old.chunk.section_blocks(index),
                new.chunk.section_blocks(index),
            );
            before.copy_to(&mut a);
            after.copy_to(&mut b);
            if a == b {
                continue;
            }
            let base_y = min_y + index as i32 * 16;
            for (cell, (&a, &b)) in a.iter().zip(&b).enumerate() {
                if a != b {
                    f(at(base_y, cell), a, b);
                }
            }
        }
        return;
    }
    for (index, (before, after)) in old
        .chunk
        .sections()
        .iter()
        .zip(new.chunk.sections())
        .enumerate()
    {
        if Arc::ptr_eq(before, after) {
            continue;
        }
        let base_y = min_y + index as i32 * 16;
        before
            .blocks()
            .for_each_difference(after.blocks(), |cell, a, b| f(at(base_y, cell), a, b));
    }
}

/// The blocks of `new` whose change from `old` (the chunk before a job wrote it) can change
/// light (`ProtoChunk.setBlockState`: `updateSectionStatus`, `checkBlock`).
pub(super) fn light_changes(
    light: &dyn LightEngine,
    old: &ProtoChunk,
    new: &ProtoChunk,
) -> Vec<BlockPos> {
    let mut changed = Vec::new();
    for_each_change(old, new, |pos, a, b| {
        if light.changes_light(a, b) {
            changed.push(pos);
        }
    });
    changed
}

/// What a job wrote into the finished chunks it read (`before`, as it got them) by their
/// versions after it (`after`).
pub(super) fn patches(before: &[Arc<ProtoChunk>], after: &[Arc<ProtoChunk>]) -> Vec<Patch> {
    before
        .iter()
        .filter_map(|old| {
            let new = after.iter().find(|n| n.pos == old.pos)?;
            if Arc::ptr_eq(old, new) {
                return None;
            }
            let mut blocks = Vec::new();
            for_each_change(old, new, |pos, a, b| blocks.push((pos, a, b)));
            (!blocks.is_empty()).then_some((old.pos, blocks))
        })
        .collect()
}

/// Writes what a job wrote into a finished chunk, like Vanilla's section writes: heightmaps
/// and light follow, clients get no block update. A block changed since the job read it keeps
/// its change: no block is placed over another that was changed meanwhile. The blocks whose
/// change can change light go into `relight`; returns whether any block changed.
pub(super) fn apply_patch(
    chunk: &mut hybrid_chunk::Chunk,
    blocks: Vec<(BlockPos, BlockStateId, BlockStateId)>,
    light: &dyn LightEngine,
    relight: &mut Vec<BlockPos>,
) -> bool {
    let mut any = false;
    for (block, old, new) in blocks {
        let (x, z) = (
            (block.x & 15).cast_unsigned(),
            (block.z & 15).cast_unsigned(),
        );
        if chunk.block(x, block.y, z) != Some(old) {
            continue;
        }
        if chunk.set_block(x, block.y, z, new).is_some() {
            any = true;
            if light.changes_light(old, new) {
                relight.push(block);
            }
        }
    }
    any
}
