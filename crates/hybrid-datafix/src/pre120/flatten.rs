//! The fixes of 1.13 and 1.14 that read and write the numeric or early paletted block data of
//! chunk sections: the flattening (`ChunkPalettedStorageFix`, `1451_1`), leaves distances
//! (`LeavesFix`, 1496) and trapped chests (`TrappedChestBlockEntityFix`, 1624).
//!
//! The palettes they write keep Vanilla's order exactly, duplicates included: the flattening
//! tells states apart by identity, `LeavesFix` adds states in the order fastutil's hash sets
//! hand out positions.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    reason = "Vanilla's int arithmetic on positions, ids and packed longs; the ranges are checked"
)]

mod chunk;
mod fastutil;
mod leaves;
mod states;

use hybrid_nbt::Compound;

use super::Fix;

/// `ChunkPalettedStorageFix` on the chunk's `Level` compound: sections of numeric block ids
/// and metadata become block state palettes. Refuses block ids Vanilla does not know.
pub(super) fn level(level: &mut Compound) -> Fix {
    chunk::level(level)
}

/// `LeavesFix` on the chunk's `Level` compound; refuses the sections Vanilla fails on.
pub(super) fn leaves(level: &mut Compound) -> Fix {
    leaves::leaves(level)
}

/// `TrappedChestBlockEntityFix` on the chunk's `Level` compound; refuses the sections Vanilla
/// fails on (`BlockStates` that do not fit the palette).
pub(super) fn trapped_chests(level: &mut Compound) -> Fix {
    leaves::trapped_chests(level)
}

/// `ChunkPalettedStorageFix.getSideMask` (also `LeavesFix.getSideMask`): the sides and corners
/// of the chunk a block at `x`, `z` of its section touches.
fn side_mask(x: usize, z: usize) -> i32 {
    let (west, east, north, south) = (x == 0, x == 15, z == 0, z == 15);
    if north {
        if east {
            2
        } else if west {
            128
        } else {
            1
        }
    } else if south {
        if west {
            32
        } else if east {
            8
        } else {
            16
        }
    } else if east {
        4
    } else if west {
        64
    } else {
        0
    }
}

/// `PackedBitStorage` of 4096 values (the packing before 1.16: a value may span two longs).
struct Storage {
    data: Vec<i64>,
    bits: u32,
}

impl Storage {
    const SIZE: usize = 4096;

    /// An empty storage of `bits` per value.
    fn new(bits: u32) -> Storage {
        Storage {
            data: vec![0; Self::SIZE * bits as usize / 64],
            bits,
        }
    }

    /// The storage of `data`, `None` if its length is not the one of `bits`.
    fn of(data: Vec<i64>, bits: u32) -> Option<Storage> {
        (data.len() == Self::SIZE * bits as usize / 64).then_some(Storage { data, bits })
    }

    fn mask(&self) -> u64 {
        (1u64 << self.bits) - 1
    }

    fn get(&self, index: usize) -> u32 {
        let bits = self.bits as usize;
        let position = index * bits;
        let start = position >> 6;
        let end = ((index + 1) * bits - 1) >> 6;
        let bit = position & 63;
        let word = |i: usize| self.data.get(i).copied().unwrap_or(0) as u64;
        let value = if start == end {
            word(start) >> bit
        } else {
            word(start) >> bit | word(end) << (64 - bit)
        };
        (value & self.mask()) as u32
    }

    fn set(&mut self, index: usize, value: u32) {
        let bits = self.bits as usize;
        let mask = self.mask();
        let value = u64::from(value) & mask;
        let position = index * bits;
        let start = position >> 6;
        let end = ((index + 1) * bits - 1) >> 6;
        let bit = position & 63;
        if let Some(word) = self.data.get_mut(start) {
            *word = ((*word as u64) & !(mask << bit) | value << bit) as i64;
        }
        if start != end
            && let Some(word) = self.data.get_mut(end)
        {
            let shift = 64 - bit;
            let wanted = bits - shift;
            *word = ((*word as u64) >> wanted << wanted | value >> shift) as i64;
        }
    }
}

/// The values of `buffer` (4096) packed with `bits` per value.
fn pack(buffer: &[u32], bits: u32) -> Vec<i64> {
    let mut storage = Storage::new(bits);
    for (i, &value) in buffer.iter().enumerate() {
        storage.set(i, value);
    }
    storage.data
}
