//! `CarvingMask` (`net.minecraft.world.level.chunk.CarvingMask`): the blocks of one chunk that
//! carvers cut out, one bit per block between a minimum and a maximum Y.

use hybrid_base::jcast;

/// The carved blocks of one chunk (`CarvingMask`, Vanilla's only `CarverOutput`).
///
/// Bits are stored column by column like Vanilla's `BitSet`
/// (`index = y - min_y + (z + (x << 4)) * height`), so [`CarvingMask::visit`] reports the same
/// column segments in the same order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CarvingMask {
    min_y: i32,
    max_y: i32,
    height: i32,
    words: Box<[u64]>,
}

impl CarvingMask {
    /// An empty mask for `min_y..=max_y`.
    pub fn new(min_y: i32, max_y: i32) -> Self {
        let height = max_y - min_y + 1;
        assert!(height > 0, "carving mask height must be positive");
        let bits = 256 * jcast::index(height);
        Self {
            min_y,
            max_y,
            height,
            words: vec![0; bits.div_ceil(64)].into_boxed_slice(),
        }
    }

    #[inline]
    fn index(&self, x: i32, y: i32, z: i32) -> usize {
        jcast::index(y - self.min_y + (z + (x << 4)) * self.height)
    }

    /// `minY()`: the lowest Y carvers may cut.
    pub const fn min_y(&self) -> i32 {
        self.min_y
    }

    /// `maxY()`: the highest Y carvers may cut.
    pub const fn max_y(&self) -> i32 {
        self.max_y
    }

    /// `carve(x, y, z)`: marks a block (`x`, `z` chunk-relative, `y` absolute within range).
    #[inline]
    pub fn carve(&mut self, x: i32, y: i32, z: i32) {
        let index = self.index(x, y, z);
        self.words[index / 64] |= 1 << (index % 64);
    }

    /// Whether a block is carved (`x`, `z` chunk-relative); `false` outside the Y range.
    pub fn get(&self, x: i32, y: i32, z: i32) -> bool {
        if !(0..16).contains(&x) || !(0..16).contains(&z) || y < self.min_y || y > self.max_y {
            return false;
        }
        let index = self.index(x, y, z);
        self.words[index / 64] & (1 << (index % 64)) != 0
    }

    /// [`get`](Self::get) for the blocks of the column at `(x, z)` (chunk-relative, in 0..16).
    pub fn column(&self, x: i32, z: i32) -> impl Fn(i32) -> bool + '_ {
        let base = self.index(x, self.min_y, z);
        move |y| {
            (self.min_y..=self.max_y).contains(&y) && {
                let index = base + jcast::index(y - self.min_y);
                self.words[index / 64] & (1 << (index % 64)) != 0
            }
        }
    }

    /// The lowest and the highest carved Y of the column at `(x, z)` (chunk-relative) from
    /// `from_y` through `to_y`, if any: [`get`](Self::get) over the column, a word at a time.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "bit offsets within a word: below 64"
    )]
    pub fn carved_range(&self, x: i32, z: i32, from_y: i32, to_y: i32) -> Option<(i32, i32)> {
        let (from_y, to_y) = (from_y.max(self.min_y), to_y.min(self.max_y));
        if from_y > to_y || !(0..16).contains(&x) || !(0..16).contains(&z) {
            return None;
        }
        let (from, to) = (self.index(x, from_y, z), self.index(x, to_y, z));
        let (first, last) = (from / 64, to / 64);
        let word = |index: usize| {
            let mut word = self.words[index];
            if index == last && to % 64 < 63 {
                word &= (1u64 << (to % 64 + 1)) - 1;
            }
            if index == first {
                word &= !0u64 << (from % 64);
            }
            word
        };
        let low = (first..=last).find_map(|i| {
            let w = word(i);
            (w != 0).then(|| i * 64 + w.trailing_zeros() as usize)
        })?;
        let high = (first..=last).rev().find_map(|i| {
            let w = word(i);
            (w != 0).then(|| i * 64 + 63 - w.leading_zeros() as usize)
        })?;
        let y_of = |index: usize| from_y + jcast::len(index - from);
        Some((y_of(low), y_of(high)))
    }

    /// `applyFilter(filter)`: clears the carved blocks `keep` rejects (`x`, `z` chunk-relative,
    /// `y` absolute).
    pub fn retain(&mut self, keep: impl Fn(i32, i32, i32) -> bool) {
        let height = jcast::index(self.height);
        for index in self.set_bits().collect::<Vec<_>>() {
            let (x, rest) = (index / (16 * height), index % (16 * height));
            let (z, y) = (rest / height, rest % height);
            if !keep(jcast::len(x), jcast::len(y) + self.min_y, jcast::len(z)) {
                self.words[index / 64] &= !(1 << (index % 64));
            }
        }
    }

    /// `isEmpty()`.
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&w| w == 0)
    }

    /// Number of carved blocks.
    pub fn count(&self) -> usize {
        self.words.iter().map(|w| w.count_ones() as usize).sum()
    }

    /// Indices of the set bits in ascending order (Vanilla's `BitSet` order).
    pub fn set_bits(&self) -> impl Iterator<Item = usize> + '_ {
        self.words.iter().enumerate().flat_map(|(i, &word)| {
            let mut w = word;
            std::iter::from_fn(move || {
                if w == 0 {
                    return None;
                }
                let bit = w.trailing_zeros() as usize;
                w &= w - 1;
                Some(i * 64 + bit)
            })
        })
    }

    /// `visit(visitor)`: calls `visitor(x, z, bottom_y, top_y)` for every run of carved blocks
    /// within a column, in ascending bit order.
    pub fn visit(&self, mut visitor: impl FnMut(i32, i32, i32, i32)) {
        let total = self.words.len() * 64;
        let mut start = self.next_set_bit(0);
        while let Some(start_index) = start {
            let end_index = self.next_clear_bit(start_index).min(total) - 1;
            self.visit_segment(&mut visitor, start_index, end_index);
            start = self.next_set_bit(end_index + 1);
        }
    }

    fn visit_segment(
        &self,
        visitor: &mut impl FnMut(i32, i32, i32, i32),
        start: usize,
        end: usize,
    ) {
        let height = jcast::index(self.height);
        let start_column = start / height;
        let end_column = end / height;
        for column in start_column..=end_column {
            let column_x = jcast::len(column >> 4 & 15);
            let column_z = jcast::len(column & 15);
            let base = column * height;
            let bottom = jcast::len(start.saturating_sub(base)) + self.min_y;
            let top = jcast::len((end - base).min(height - 1)) + self.min_y;
            visitor(column_x, column_z, bottom, top);
        }
    }

    fn next_set_bit(&self, from: usize) -> Option<usize> {
        let mut word_index = from / 64;
        if word_index >= self.words.len() {
            return None;
        }
        let mut word = self.words[word_index] & (u64::MAX << (from % 64));
        loop {
            if word != 0 {
                return Some(word_index * 64 + word.trailing_zeros() as usize);
            }
            word_index += 1;
            if word_index == self.words.len() {
                return None;
            }
            word = self.words[word_index];
        }
    }

    fn next_clear_bit(&self, from: usize) -> usize {
        let mut word_index = from / 64;
        if word_index >= self.words.len() {
            return from;
        }
        let mut word = !self.words[word_index] & (u64::MAX << (from % 64));
        loop {
            if word != 0 {
                return word_index * 64 + word.trailing_zeros() as usize;
            }
            word_index += 1;
            if word_index == self.words.len() {
                return self.words.len() * 64;
            }
            word = !self.words[word_index];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visit_reports_column_runs() {
        let mut mask = CarvingMask::new(-63, 312);
        for y in 10..=20 {
            mask.carve(3, y, 5);
        }
        mask.carve(3, 312, 5);
        mask.carve(3, -63, 6);
        mask.carve(15, 312, 15);
        let mut runs = Vec::new();
        mask.visit(|x, z, bottom, top| runs.push((x, z, bottom, top)));
        // The run at the top of column (3, 5) continues into the bottom of column (3, 6): one
        // Vanilla segment spanning two columns.
        assert_eq!(
            runs,
            vec![
                (3, 5, 10, 20),
                (3, 5, 312, 312),
                (3, 6, -63, -63),
                (15, 15, 312, 312)
            ]
        );
        assert_eq!(mask.count(), 14);
        assert!(mask.get(3, 15, 5) && !mask.get(3, 21, 5));
    }
}
