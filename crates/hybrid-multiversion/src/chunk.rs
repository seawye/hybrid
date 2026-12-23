//! Chunk sections between versions: block states and biomes of paletted containers are
//! rewritten; the packed data is repacked only when the global palette's bit count differs.

use crate::Result;
use crate::io;
use hybrid_protocol::Error;
use hybrid_protocol::codec::{Reader, write_varint};

/// One kind of paletted container.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Kind {
    /// Entries per container (4096 block states, 64 biomes).
    pub entries: usize,
    /// Wire bits that select an indirect palette (others are direct).
    pub max_indirect: u8,
    /// Bits of the global palette on the newer side and the older side.
    pub global_new: u8,
    pub global_old: u8,
}

/// Bits of a global palette of `count` values (`Mth.ceillog2`).
pub(crate) fn global_bits(count: usize) -> u8 {
    let mut bits = 0u8;
    while (1usize << bits) < count {
        bits = bits.saturating_add(1);
    }
    bits
}

/// Longs of `entries` values of `bits` each (values do not span longs).
fn longs(entries: usize, bits: u8) -> usize {
    let per = 64usize.checked_div(usize::from(bits.max(1))).unwrap_or(1);
    entries.div_ceil(per.max(1))
}

/// Whether the data of a paletted container has a long count in front (before 1.21.5), as
/// read and as written.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Format {
    pub len_in: bool,
    pub len_out: bool,
}

/// Rewrites one paletted container with `map` (newer value → older value).
pub(crate) fn container(
    r: &mut Reader<'_>,
    out: &mut Vec<u8>,
    kind: Kind,
    map: &dyn Fn(i32) -> i32,
) -> Result<()> {
    container_in(r, out, kind, map, Format::default())
}

/// Reads the long count of a container's data (if `format` has one) and checks it.
fn data_len(r: &mut Reader<'_>, format: Format, expected: usize) -> Result<()> {
    if format.len_in && io::len(r, 1 << 12, 0)? != expected {
        return Err(Error::Invalid("palette data length"));
    }
    Ok(())
}

fn write_data_len(out: &mut Vec<u8>, format: Format, longs: usize) {
    if format.len_out {
        io::write_len(out, longs);
    }
}

/// [`container`] between formats with and without the long count.
pub(crate) fn container_in(
    r: &mut Reader<'_>,
    out: &mut Vec<u8>,
    kind: Kind,
    map: &dyn Fn(i32) -> i32,
    format: Format,
) -> Result<()> {
    let bits = r.u8()?;
    if bits == 0 {
        out.push(0);
        write_varint(out, map(r.varint()?));
        data_len(r, format, 0)?;
        write_data_len(out, format, 0);
        return Ok(());
    }
    if bits <= kind.max_indirect {
        out.push(bits);
        let n = io::len(r, 1 << bits, 1)?;
        write_varint(
            out,
            i32::try_from(n).map_err(|_| Error::Invalid("palette"))?,
        );
        for _ in 0..n {
            write_varint(out, map(r.varint()?));
        }
        let count = longs(kind.entries, bits);
        data_len(r, format, count)?;
        write_data_len(out, format, count);
        io::bytes(r, out, count.saturating_mul(8))?;
        return Ok(());
    }
    // Direct: every value from the global palette.
    if bits != kind.global_new {
        return Err(Error::Invalid("direct palette bits"));
    }
    data_len(r, format, longs(kind.entries, bits))?;
    let data = r.take(longs(kind.entries, bits).saturating_mul(8))?;
    let mut values = Vec::with_capacity(kind.entries);
    let per = 64usize.checked_div(usize::from(bits)).unwrap_or(1);
    let mask = (1u64 << bits).saturating_sub(1);
    for chunk in data.as_chunks::<8>().0 {
        let mut word = u64::from_be_bytes(*chunk);
        for _ in 0..per {
            if values.len() == kind.entries {
                break;
            }
            values.push(map(i32::try_from(word & mask).unwrap_or(0)));
            word >>= bits;
        }
    }
    let old_bits = kind.global_old.max(1);
    out.push(old_bits);
    write_data_len(out, format, longs(kind.entries, old_bits));
    let per = 64usize.checked_div(usize::from(old_bits)).unwrap_or(1);
    for chunk in values.chunks(per) {
        let mut word = 0u64;
        for (i, v) in chunk.iter().enumerate() {
            let shift = u32::try_from(i.saturating_mul(usize::from(old_bits))).unwrap_or(0);
            word |= u64::from(u32::try_from(*v).unwrap_or(0)) << shift;
        }
        out.extend_from_slice(&word.to_be_bytes());
    }
    Ok(())
}

/// Rewrites the sections of a chunk (`level_chunk_with_light` section data): non-air and fluid
/// counts, block states, biomes; until the data ends.
pub(crate) fn sections(
    data: &[u8],
    out: &mut Vec<u8>,
    blocks: Kind,
    biomes: Kind,
    block_map: &dyn Fn(i32) -> i32,
    biome_map: &dyn Fn(i32) -> i32,
) -> Result<()> {
    let mut r = Reader::new(data);
    while r.remaining() > 0 {
        io::bytes(&mut r, out, 4)?;
        container(&mut r, out, blocks, block_map)?;
        container(&mut r, out, biomes, biome_map)?;
    }
    Ok(())
}

/// Calls `found(section, index)` (index `y << 8 | z << 4 | x`) for every block whose state
/// `wanted` accepts in section data (block and fluid counts when `fluids`, block states,
/// biomes) whose containers have a long count in front when `len`. Only the containers whose
/// palette holds a wanted state are unpacked.
pub(crate) fn find_blocks(
    data: &[u8],
    fluids: bool,
    len: bool,
    wanted: &dyn Fn(i32) -> bool,
    found: &mut dyn FnMut(usize, usize),
) -> Result<()> {
    let format = Format {
        len_in: len,
        len_out: len,
    };
    let mut r = Reader::new(data);
    let mut section = 0usize;
    while r.remaining() > 0 {
        r.skip(if fluids { 4 } else { 2 })?;
        let bits = r.u8()?;
        let mut palette = Vec::new();
        if bits == 0 {
            let all = wanted(r.varint()?);
            data_len(&mut r, format, 0)?;
            if all {
                (0..4096).for_each(|i| found(section, i));
            }
        } else {
            if bits <= 8 {
                let n = io::len(&mut r, 1 << bits, 1)?;
                for _ in 0..n {
                    palette.push(wanted(r.varint()?));
                }
            }
            let count = longs(4096, bits);
            data_len(&mut r, format, count)?;
            let data = r.take(count.saturating_mul(8))?;
            if bits > 8 || palette.contains(&true) {
                let per = 64usize.checked_div(usize::from(bits)).unwrap_or(1).max(1);
                let mask = (1u64 << bits).saturating_sub(1);
                let mut index = 0usize;
                for word in data.as_chunks::<8>().0 {
                    let mut word = u64::from_be_bytes(*word);
                    for _ in 0..per.min(4096usize.saturating_sub(index)) {
                        let value = usize::try_from(word & mask).unwrap_or(usize::MAX);
                        let hit = if bits > 8 {
                            wanted(i32::try_from(value).unwrap_or(-1))
                        } else {
                            palette.get(value).copied().unwrap_or(false)
                        };
                        if hit {
                            found(section, index);
                        }
                        word >>= bits;
                        index = index.saturating_add(1);
                    }
                }
            }
        }
        // Biomes: single value, an indirect palette (up to 3 bits) or direct.
        let bits = r.u8()?;
        if bits == 0 {
            r.varint()?;
            data_len(&mut r, format, 0)?;
        } else {
            if bits <= 3 {
                let n = io::len(&mut r, 1 << bits, 1)?;
                for _ in 0..n {
                    r.varint()?;
                }
            }
            let count = longs(64, bits);
            data_len(&mut r, format, count)?;
            r.skip(count.saturating_mul(8))?;
        }
        section = section.saturating_add(1);
    }
    Ok(())
}

/// Rewrites only the biome containers of sections (`chunks_biomes` data).
pub(crate) fn biome_sections(
    data: &[u8],
    out: &mut Vec<u8>,
    biomes: Kind,
    biome_map: &dyn Fn(i32) -> i32,
) -> Result<()> {
    let mut r = Reader::new(data);
    while r.remaining() > 0 {
        container(&mut r, out, biomes, biome_map)?;
    }
    Ok(())
}

/// Biomes per block (26.4: 16³ entries, a palette up to 8 bits, else the global palette of
/// `global_new` bits) → biomes per 4³ cell (`old`, 64 entries): each cell takes the biome of
/// the block at its centre.
#[allow(clippy::many_single_char_names, reason = "cell coordinates x, z, y")]
pub(crate) fn block_biomes_to_cells(
    r: &mut Reader<'_>,
    out: &mut Vec<u8>,
    global_new: u8,
    old: Kind,
    map: &dyn Fn(i32) -> i32,
) -> Result<()> {
    const BLOCKS: usize = 4096;
    let bits = r.u8()?;
    let mut cells = [0i32; 64];
    if bits == 0 {
        cells = [map(r.varint()?); 64];
    } else {
        let palette = if bits <= 8 {
            let n = io::len(r, 1 << bits, 1)?;
            let mut p = Vec::with_capacity(n);
            for _ in 0..n {
                p.push(r.varint()?);
            }
            Some(p)
        } else if bits == global_new {
            None
        } else {
            return Err(Error::Invalid("direct biome palette bits"));
        };
        let data = r.take(longs(BLOCKS, bits).saturating_mul(8))?;
        let per = 64usize.checked_div(usize::from(bits)).unwrap_or(1).max(1);
        let mask = (1u64 << bits).saturating_sub(1);
        for (cell, value) in cells.iter_mut().enumerate() {
            // Cell index (y << 4 | z << 2 | x), block index (y << 8 | z << 4 | x).
            let (x, z, y) = (cell & 3, (cell >> 2) & 3, cell >> 4);
            let block = (((y << 2) | 2) << 8) | (((z << 2) | 2) << 4) | ((x << 2) | 2);
            let start = block.checked_div(per).unwrap_or(0).saturating_mul(8);
            let word = data
                .get(start..start.saturating_add(8))
                .and_then(|w| <[u8; 8]>::try_from(w).ok())
                .map_or(0, u64::from_be_bytes);
            let index = block.checked_rem(per).unwrap_or(0);
            let shift = u32::try_from(index.saturating_mul(usize::from(bits))).unwrap_or(0);
            let raw = i32::try_from((word >> shift) & mask).unwrap_or(0);
            let id = match &palette {
                Some(p) => usize::try_from(raw)
                    .ok()
                    .and_then(|i| p.get(i))
                    .copied()
                    .unwrap_or(0),
                None => raw,
            };
            *value = map(id);
        }
    }
    write_cells(out, &cells, old);
    Ok(())
}

/// Writes 64 biome cells as the smallest container of `kind`.
fn write_cells(out: &mut Vec<u8>, cells: &[i32; 64], kind: Kind) {
    let mut palette: Vec<i32> = Vec::new();
    for v in cells {
        if !palette.contains(v) {
            palette.push(*v);
        }
    }
    if palette.len() == 1 {
        out.push(0);
        write_varint(out, cells[0]);
        return;
    }
    let bits = global_bits(palette.len()).max(1);
    let (bits, values): (u8, Vec<i32>) = if bits <= kind.max_indirect {
        out.push(bits);
        io::write_len(out, palette.len());
        for v in &palette {
            write_varint(out, *v);
        }
        let index = |v: &i32| {
            palette
                .iter()
                .position(|p| p == v)
                .and_then(|i| i32::try_from(i).ok())
                .unwrap_or(0)
        };
        (bits, cells.iter().map(index).collect())
    } else {
        let bits = kind.global_old.max(1);
        out.push(bits);
        (bits, cells.to_vec())
    };
    let per = 64usize.checked_div(usize::from(bits)).unwrap_or(1).max(1);
    for chunk in values.chunks(per) {
        let mut word = 0u64;
        for (i, v) in chunk.iter().enumerate() {
            let shift = u32::try_from(i.saturating_mul(usize::from(bits))).unwrap_or(0);
            word |= u64::from(u32::try_from(*v).unwrap_or(0)) << shift;
        }
        out.extend_from_slice(&word.to_be_bytes());
    }
}

/// Copies the heightmaps of a chunk packet: a map of type id → long array.
pub(crate) fn heightmaps(r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    let n = io::len(r, 16, 2)?;
    io::write_len(out, n);
    for _ in 0..n {
        io::varint(r, out)?;
        let longs = io::len(r, 1024, 8)?;
        io::write_len(out, longs);
        io::bytes(r, out, longs.saturating_mul(8))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_bits_match_vanilla() {
        assert_eq!(global_bits(35_723), 16);
        assert_eq!(global_bits(32_366), 15);
        assert_eq!(global_bits(67), 7);
        assert_eq!(global_bits(1), 0);
    }
}
