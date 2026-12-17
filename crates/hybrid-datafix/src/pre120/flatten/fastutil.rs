//! The iteration order of fastutil's open hash sets and maps of `int` keys (`IntOpenHashSet`,
//! `Int2ObjectOpenHashMap`), which decides in which order `LeavesFix` adds palette entries:
//! linear probing from `HashCommon.mix(key) & mask`, the table doubling when it is three
//! quarters full, iteration over the key 0 first and then the table from its end.

/// `HashCommon.mix`.
fn mix(x: i32) -> i32 {
    let h = x.wrapping_mul(0x9E37_79B9_u32 as i32);
    h ^ ((h as u32) >> 16) as i32
}

/// `HashCommon.arraySize(expected, 0.75f)`.
fn array_size(expected: usize) -> usize {
    #[allow(clippy::cast_precision_loss, reason = "fastutil's float arithmetic")]
    let needed = (expected as f32 / 0.75f32).ceil() as usize;
    needed.next_power_of_two().max(2)
}

/// `HashCommon.maxFill(n, 0.75f)`.
fn max_fill(n: usize) -> usize {
    #[allow(clippy::cast_precision_loss, reason = "fastutil's float arithmetic")]
    let fill = (n as f32 * 0.75f32).ceil() as usize;
    fill.min(n - 1)
}

/// An `IntOpenHashSet` (or the keys of an `Int2ObjectOpenHashMap`) without removal.
#[derive(Debug)]
pub(super) struct IntSet {
    /// The table; slot `n` is the key 0.
    key: Vec<i32>,
    contains_null: bool,
    n: usize,
    size: usize,
    max_fill: usize,
}

impl IntSet {
    /// `new IntOpenHashSet()`.
    pub(super) fn new() -> IntSet {
        IntSet::with_expected(16)
    }

    /// The set made for `expected` keys (`new Int2ObjectOpenHashMap(expected, 0.75f)`).
    pub(super) fn with_expected(expected: usize) -> IntSet {
        let n = array_size(expected);
        IntSet {
            key: vec![0; n + 1],
            contains_null: false,
            n,
            size: 0,
            max_fill: max_fill(n),
        }
    }

    /// The free slot for `k` or `None` if it is there.
    fn slot(key: &[i32], mask: usize, k: i32) -> Option<usize> {
        let mut pos = mix(k) as u32 as usize & mask;
        loop {
            match key.get(pos).copied() {
                Some(0) | None => return Some(pos),
                Some(current) if current == k => return None,
                Some(_) => pos = (pos + 1) & mask,
            }
        }
    }

    /// `add`: whether `k` was new.
    pub(super) fn add(&mut self, k: i32) -> bool {
        if k == 0 {
            if self.contains_null {
                return false;
            }
            self.contains_null = true;
        } else {
            let Some(pos) = Self::slot(&self.key, self.n - 1, k) else {
                return false;
            };
            self.key[pos] = k;
        }
        let full = self.size >= self.max_fill;
        self.size += 1;
        if full {
            self.rehash(array_size(self.size + 1));
        }
        true
    }

    fn rehash(&mut self, n: usize) {
        let mut key = vec![0; n + 1];
        for i in (0..self.n).rev() {
            let k = self.key[i];
            if k != 0
                && let Some(pos) = Self::slot(&key, n - 1, k)
            {
                key[pos] = k;
            }
        }
        self.key = key;
        self.n = n;
        self.max_fill = max_fill(n);
    }

    /// The keys in iteration order.
    pub(super) fn iter(&self) -> impl Iterator<Item = i32> + '_ {
        let null = self.contains_null.then_some(0);
        null.into_iter()
            .chain(self.key[..self.n].iter().rev().copied().filter(|&k| k != 0))
    }
}
