//! The squares of chunks around viewers and the cells of `nearby` they register in.

use hybrid_base::ChunkPos;
use rustc_hash::FxHashMap;

pub(super) fn in_square(center: ChunkPos, radius: i32, chunk: ChunkPos) -> bool {
    (chunk.x - center.x).abs() <= radius && (chunk.z - center.z).abs() <= radius
}

pub(super) fn for_square(center: ChunkPos, radius: i32, mut f: impl FnMut(ChunkPos)) {
    for x in center.x - radius..=center.x + radius {
        for z in center.z - radius..=center.z + radius {
            f(ChunkPos::new(x, z));
        }
    }
}

/// Chunks per side of a cell of `nearby`, as a shift: a viewer registers in the cells its
/// square overlaps, so a crowd moving between chunks rewrites few, rarely changing lists.
const CELL_SHIFT: i32 = 2;

/// The cells `[min x, min z, max x, max z]` the square around `center` overlaps.
fn cells_of(center: ChunkPos, radius: i32) -> [i32; 4] {
    [
        (center.x - radius) >> CELL_SHIFT,
        (center.z - radius) >> CELL_SHIFT,
        (center.x + radius) >> CELL_SHIFT,
        (center.z + radius) >> CELL_SHIFT,
    ]
}

/// The key in `nearby` of the cell holding `chunk`.
pub(super) fn cell_of(chunk: ChunkPos) -> i64 {
    ChunkPos::new(chunk.x >> CELL_SHIFT, chunk.z >> CELL_SHIFT).as_long()
}

/// Moves a viewer's registration from the cells of the square around `old` to those around
/// `new`, touching only the cells that differ. The lists stay sorted by slot: a removal is a
/// binary search in a list of every viewer of a crowd, and the pair checks visit the viewers
/// in memory order.
pub(super) fn move_square(
    nearby: &mut FxHashMap<i64, Vec<u32>>,
    viewer: u32,
    old: Option<ChunkPos>,
    new: Option<ChunkPos>,
    radius: i32,
) {
    let old = old.map(|center| cells_of(center, radius));
    let new = new.map(|center| cells_of(center, radius));
    if old == new {
        return;
    }
    let inside = |cells: Option<[i32; 4]>, x: i32, z: i32| {
        cells.is_some_and(|[x0, z0, x1, z1]| (x0..=x1).contains(&x) && (z0..=z1).contains(&z))
    };
    if let Some([x0, z0, x1, z1]) = old {
        for x in x0..=x1 {
            for z in z0..=z1 {
                let key = ChunkPos::new(x, z).as_long();
                if !inside(new, x, z)
                    && let Some(list) = nearby.get_mut(&key)
                {
                    if let Ok(index) = list.binary_search(&viewer) {
                        list.remove(index);
                    }
                    if list.is_empty() {
                        nearby.remove(&key);
                    }
                }
            }
        }
    }
    if let Some([x0, z0, x1, z1]) = new {
        for x in x0..=x1 {
            for z in z0..=z1 {
                if !inside(old, x, z) {
                    let list = nearby.entry(ChunkPos::new(x, z).as_long()).or_default();
                    if let Err(index) = list.binary_search(&viewer) {
                        list.insert(index, viewer);
                    }
                }
            }
        }
    }
}

pub(super) fn remove_from(map: &mut FxHashMap<i64, Vec<u32>>, key: i64, id: u32) {
    if let Some(list) = map.get_mut(&key) {
        remove_unordered(list, id);
        if list.is_empty() {
            map.remove(&key);
        }
    }
}

pub(super) fn remove_unordered<T: PartialEq + Copy>(list: &mut Vec<T>, id: T) {
    if let Some(index) = list.iter().position(|e| *e == id) {
        list.swap_remove(index);
    }
}
