//! The light sections of full chunks that changed, for the light update packets.

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_chunk::light::{ChunkLight, LightNibbles, NIBBLE_BYTES};
use hybrid_chunk::packet::SectionMask;

/// The light sections of a chunk that changed: bit `i` is light section `i` (one below the
/// lowest block section first).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LightChange {
    /// Changed sky light sections.
    pub sky: SectionMask,
    /// Changed block light sections.
    pub block: SectionMask,
    /// Which light write of the world changed the chunk last (increasing from 1; 0 = none):
    /// a client that got the chunk encoded at this stamp has this light already.
    pub stamp: u64,
}

impl LightChange {
    /// The sections whose levels differ between two light states of a chunk. A layer that
    /// only comes or goes is no change (`LayerLightSectionStorage` reports the sections whose
    /// levels it set): an absent block layer reads as 0, an absent sky layer as the data above.
    pub fn between(old: &ChunkLight, new: &ChunkLight) -> LightChange {
        let diff = |a: &[LightNibbles], b: &[LightNibbles], sky: bool| {
            let mut mask = SectionMask::default();
            for index in 0..a.len().max(b.len()).min(256) {
                if a.get(index) != b.get(index)
                    && !reads(a, index, sky).same_levels(&reads(b, index, sky))
                {
                    mask.set(index);
                }
            }
            mask
        };
        LightChange {
            sky: diff(old.sky(), new.sky(), true),
            block: diff(old.block(), new.block(), false),
            stamp: 0,
        }
    }

    /// The sections of a chunk whose levels differ between `old` and `new`, and those of the
    /// same chunk next to a changed cell ([`Self::affected`]); the sections of the chunks
    /// around, whose levels stay, are left out.
    pub fn within(old: &ChunkLight, new: &ChunkLight) -> LightChange {
        let mut change = LightChange::between(old, new);
        let mut own = LightChange::default();
        change.affected(old, new, |dx, dz, sky, index| {
            if dx == 0 && dz == 0 {
                if sky {
                    own.sky.set(index);
                } else {
                    own.block.set(index);
                }
            }
        });
        change.add(&own);
        change
    }

    /// `LayerLightSectionStorage.setStoredLevel` reports the sections around every cell it
    /// sets (`SectionPos.aroundAndAtBlockPos`), so a level changed at a section's border is a
    /// light update of the section next to it too, its own levels unchanged. For the changed
    /// sections of `self` between `old` and `new`, calls `mark(dx, dz, sky, index)` for every
    /// section such a cell reaches: in this chunk (`dx = dz = 0`) or the one next to it.
    pub fn affected(
        &self,
        old: &ChunkLight,
        new: &ChunkLight,
        mut mark: impl FnMut(i32, i32, bool, usize),
    ) {
        for (sky, mask, a, b) in [
            (true, self.sky, old.sky(), new.sky()),
            (false, self.block, old.block(), new.block()),
        ] {
            let count = a.len().max(b.len()).min(256);
            for index in (0..count).filter(|&i| mask.contains(i)) {
                let around = around_changed(&reads(a, index, sky), &reads(b, index, sky));
                for bit in (0..27i32).filter(|&bit| around & (1u32 << bit) != 0) {
                    let (dx, dy, dz) = (bit % 3 - 1, bit / 3 % 3 - 1, bit / 9 - 1);
                    if let Some(index) = index.checked_add_signed(dy as isize)
                        && index < count
                    {
                        mark(dx, dz, sky, index);
                    }
                }
            }
        }
    }

    /// No section changed.
    pub fn is_empty(&self) -> bool {
        self.sky.is_empty() && self.block.is_empty()
    }

    /// Adds the sections of `other` (and its later stamp).
    pub fn add(&mut self, other: &LightChange) {
        for i in 0..4 {
            self.sky.0[i] |= other.sky.0[i];
            self.block.0[i] |= other.block.0[i];
        }
        self.stamp = self.stamp.max(other.stamp);
    }
}

/// The levels of light section `index` (an absent sky layer reads as the data above, an
/// absent block layer as 0).
fn reads(layers: &[LightNibbles], index: usize, sky: bool) -> LightNibbles {
    match layers.get(index) {
        Some(LightNibbles::Absent) | None if sky => {
            LightNibbles::sky_below(layers.get(index + 1..).unwrap_or(&[]))
        }
        Some(layer) => layer.clone(),
        None => LightNibbles::Absent,
    }
}

/// The sections (bit `dx+1 + 3*(dy+1) + 9*(dz+1)`) that `aroundAndAtBlockPos` of the cells
/// whose levels differ between `a` and `b` reaches.
fn around_changed(a: &LightNibbles, b: &LightNibbles) -> u32 {
    const ALL: u32 = (1 << 27) - 1;
    // The offsets a local coordinate reaches: the own section, and the one before or after
    // at the border.
    let reach = |c: usize| match c {
        0 => 0b011,
        15 => 0b110,
        _ => 0b010,
    };
    let (a, b) = (nibble_bytes(a), nibble_bytes(b));
    let mut around = 0;
    // Word `w` holds the 16 levels of row `y = w >> 4`, `z = w & 15`, level `x` in bits
    // `4x..4x + 4` (index `y << 8 | z << 4 | x`, the even index in the low nibble).
    for (w, (wa, wb)) in a
        .as_chunks::<8>()
        .0
        .iter()
        .zip(b.as_chunks::<8>().0)
        .enumerate()
    {
        let diff = u64::from_le_bytes(*wa) ^ u64::from_le_bytes(*wb);
        if diff == 0 {
            continue;
        }
        let mut rx = 0;
        if diff & 0xF != 0 {
            rx |= reach(0);
        }
        if diff & 0x0FFF_FFFF_FFFF_FFF0 != 0 {
            rx |= reach(1);
        }
        if diff >> 60 != 0 {
            rx |= reach(15);
        }
        let (ry, rz) = (reach(w >> 4), reach(w & 15));
        for dz in 0..3 {
            for dy in 0..3 {
                if rz & (1 << dz) != 0 && ry & (1 << dy) != 0 {
                    around |= rx << (3 * dy + 9 * dz);
                }
            }
        }
        if around == ALL {
            return around;
        }
    }
    around
}

/// The bytes of a light layer: an absent one reads as 0.
fn nibble_bytes(layer: &LightNibbles) -> std::borrow::Cow<'_, [u8; NIBBLE_BYTES]> {
    match layer {
        LightNibbles::Data(data) => std::borrow::Cow::Borrowed(data),
        LightNibbles::Uniform(level) => {
            std::borrow::Cow::Owned([(level & 15) | ((level & 15) << 4); NIBBLE_BYTES])
        }
        LightNibbles::Absent => std::borrow::Cow::Owned([0; NIBBLE_BYTES]),
    }
}

/// Adds a light change of a full chunk for the light update packets, stamped as the world's
/// next light write.
pub(super) fn note_light(
    changes: &mut FxHashMap<ChunkPos, LightChange>,
    stamp: &mut u64,
    pos: ChunkPos,
    change: &LightChange,
) {
    *stamp += 1;
    let entry = changes.entry(pos).or_default();
    entry.add(change);
    entry.stamp = *stamp;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A merge that raises one block light level at the bottom of a section reports that
    /// section and the one below it (the cell is at their border), nothing else; one that
    /// changes no level reports nothing.
    #[test]
    fn within_reports_the_changed_sections() {
        let mut old = ChunkLight::new(4);
        for layer in old.block_mut().iter_mut() {
            *layer = LightNibbles::Uniform(0);
        }
        let mut new = old.clone();
        assert!(LightChange::within(&old, &new).is_empty());
        new.block_mut()[3].set(5, 0, 5, 7);
        let change = LightChange::within(&old, &new);
        assert!(change.sky.is_empty());
        let sections: Vec<usize> = (0..6).filter(|&i| change.block.contains(i)).collect();
        assert_eq!(sections, [2, 3]);
    }
}
