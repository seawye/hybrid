//! `performance.chunks.trim-block-entities`: a chunk whose block entities (signs, shelves or
//! pots holding oversized items) make its packet too large to send goes out without the largest
//! of their data, instead of closing the connection of everyone who loads it.

use hybrid_base::{BlockPos, ChunkPos};

/// Most bytes of block entity data in one chunk packet, so that the packet stays well below the
/// frame limit of the protocol.
const BUDGET: usize = 1 << 20;

/// Empties the largest block entity tags of a chunk until all of them fit [`BUDGET`].
pub(crate) fn trim_block_entities(tags: &mut [(BlockPos, u32, Vec<u8>)], pos: ChunkPos) {
    let mut total = tags
        .iter()
        .map(|(_, _, nbt)| nbt.len())
        .fold(0usize, usize::saturating_add);
    if total <= BUDGET {
        return;
    }
    tags.sort_unstable_by_key(|(_, _, nbt)| std::cmp::Reverse(nbt.len()));
    for (_, _, nbt) in tags.iter_mut() {
        if total <= BUDGET {
            break;
        }
        total = total.saturating_sub(nbt.len().saturating_sub(1));
        *nbt = vec![0];
    }
    log::warn!(
        "Chunk {}, {}: block entity data too large to send, the largest were left out",
        pos.x,
        pos.z
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_largest_tags_are_emptied() {
        let at = |x| BlockPos::new(x, 64, 0);
        let mut tags = vec![
            (at(0), 7, vec![1; 10]),
            (at(1), 7, vec![1; BUDGET]),
            (at(2), 7, vec![1; 20]),
        ];
        trim_block_entities(&mut tags, ChunkPos::new(0, 0));
        let sizes: Vec<usize> = tags.iter().map(|(_, _, nbt)| nbt.len()).collect();
        assert_eq!(sizes.iter().sum::<usize>(), 31);
        assert!(sizes.contains(&20) && sizes.contains(&10));
    }
}
