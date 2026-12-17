//! A map from `int` keys with the iteration order of fastutil's `Int2ObjectOpenHashMap` (load
//! factor 0.75): open addressing with linear probing on `HashCommon.mix`, growing at its fill
//! limit, shrinking when a removal leaves it a quarter full. Its iterator (`values()`,
//! `keySet()`, `entrySet()` in a for-each) gives the key `0` first, then the slots from the
//! last one down, so the order follows from the slots the keys took and depends on what was
//! put and removed in which order. Vanilla iterates such a map where it walks the tracked
//! entities (`ChunkMap.entityMap`).

/// fastutil's `Int2ObjectOpenHashMap` with its default size and load factor; values are
/// copied in and out.
#[derive(Clone, Debug)]
pub struct JavaIntMap<V> {
    /// `n` slots; key `0` marks a free one.
    key: Vec<i32>,
    value: Vec<V>,
    mask: usize,
    min_n: usize,
    max_fill: usize,
    size: usize,
    /// The value of key `0`.
    null: Option<V>,
}

impl<V: Copy + Default> Default for JavaIntMap<V> {
    fn default() -> Self {
        Self::new()
    }
}

/// `HashCommon.mix(int)`.
#[inline]
fn mix(x: i32) -> u32 {
    let h = x.cast_unsigned().wrapping_mul(0x9E37_79B9);
    h ^ (h >> 16)
}

/// The home slot of `k` in a table with `mask`.
#[inline]
fn slot(k: i32, mask: usize) -> usize {
    usize::try_from(mix(k)).unwrap_or(0) & mask
}

/// `HashCommon.arraySize(expected, 0.75)`.
fn array_size(expected: usize) -> usize {
    let wanted = expected.saturating_mul(4).div_ceil(3);
    wanted.max(2).next_power_of_two()
}

/// `HashCommon.maxFill(n, 0.75)`.
fn max_fill(n: usize) -> usize {
    n.saturating_mul(3).div_ceil(4).min(n.saturating_sub(1))
}

impl<V: Copy + Default> JavaIntMap<V> {
    /// `new Int2ObjectOpenHashMap()`.
    pub fn new() -> Self {
        let n = array_size(16);
        JavaIntMap {
            key: vec![0; n],
            value: vec![V::default(); n],
            mask: n - 1,
            min_n: n,
            max_fill: max_fill(n),
            size: 0,
            null: None,
        }
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        self.size
    }

    /// Whether it holds nothing.
    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    /// The slot of `k`, `None` if it is not in the table (not for `0`).
    fn find(&self, k: i32) -> Option<usize> {
        let mut pos = slot(k, self.mask);
        loop {
            match self.key[pos] {
                0 => return None,
                c if c == k => return Some(pos),
                _ => pos = (pos + 1) & self.mask,
            }
        }
    }

    /// The value of `k`.
    pub fn get(&self, k: i32) -> Option<V> {
        if k == 0 {
            return self.null;
        }
        self.find(k).map(|pos| self.value[pos])
    }

    /// `put`: a present key keeps its slot and takes the new value; returns the old one.
    pub fn insert(&mut self, k: i32, v: V) -> Option<V> {
        if k == 0 {
            let old = self.null.replace(v);
            if old.is_none() {
                self.grown();
            }
            return old;
        }
        let mut pos = slot(k, self.mask);
        loop {
            match self.key[pos] {
                0 => break,
                c if c == k => return Some(std::mem::replace(&mut self.value[pos], v)),
                _ => pos = (pos + 1) & self.mask,
            }
        }
        self.key[pos] = k;
        self.value[pos] = v;
        self.grown();
        None
    }

    /// One more entry: the table doubles at its fill limit.
    fn grown(&mut self) {
        let before = self.size;
        self.size += 1;
        if before >= self.max_fill {
            self.rehash(array_size(self.size + 1));
        }
    }

    /// `remove`: the value `k` had.
    pub fn remove(&mut self, k: i32) -> Option<V> {
        let old = if k == 0 {
            self.null.take()?
        } else {
            let pos = self.find(k)?;
            let old = self.value[pos];
            self.shift_keys(pos);
            old
        };
        self.size -= 1;
        let n = self.key.len();
        if n > self.min_n && self.size < self.max_fill / 4 && n > 16 {
            self.rehash(n / 2);
        }
        Some(old)
    }

    /// `shiftKeys`: closes the gap a removal left in its probe run.
    fn shift_keys(&mut self, mut pos: usize) {
        'outer: loop {
            let last = pos;
            pos = (pos + 1) & self.mask;
            loop {
                let curr = self.key[pos];
                if curr == 0 {
                    self.key[last] = 0;
                    self.value[last] = V::default();
                    return;
                }
                let home = slot(curr, self.mask);
                let moves = if last <= pos {
                    last >= home || home > pos
                } else {
                    last >= home && home > pos
                };
                if moves {
                    self.key[last] = curr;
                    self.value[last] = self.value[pos];
                    continue 'outer;
                }
                pos = (pos + 1) & self.mask;
            }
        }
    }

    /// `rehash`: the entries move to a table of `n` slots, from the last slot down.
    fn rehash(&mut self, n: usize) {
        let mask = n - 1;
        let mut key = vec![0; n];
        let mut value = vec![V::default(); n];
        for (&k, &v) in self.key.iter().zip(&self.value).rev() {
            if k == 0 {
                continue;
            }
            let mut pos = slot(k, mask);
            while key[pos] != 0 {
                pos = (pos + 1) & mask;
            }
            key[pos] = k;
            value[pos] = v;
        }
        self.key = key;
        self.value = value;
        self.mask = mask;
        self.max_fill = max_fill(n);
    }

    /// The entries in the order of the map's iterator: key `0` first, then from the last slot
    /// down.
    pub fn iter(&self) -> impl Iterator<Item = (i32, V)> + '_ {
        self.null.map(|v| (0, v)).into_iter().chain(
            self.key
                .iter()
                .zip(&self.value)
                .rev()
                .filter(|&(&k, _)| k != 0)
                .map(|(&k, &v)| (k, v)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iterates_slots_downwards_through_growth_and_removal() {
        let mut map = JavaIntMap::new();
        for k in [12, 7, 5, 1, 2] {
            assert_eq!(map.insert(k, k * 10), None);
        }
        // `arraySize(16, 0.75)`: 32 slots; 2 → 28, 12 → 21, 1 → 14, 7 → 11, 5 → 8.
        let small = |map: &JavaIntMap<i32>| -> Vec<i32> {
            map.iter().map(|(k, _)| k).filter(|k| *k < 20).collect()
        };
        assert_eq!(small(&map), vec![2, 12, 1, 7, 5]);
        for k in 20..60 {
            map.insert(k, 0);
        }
        // 64 slots: 12 → 53 comes first.
        assert_eq!(small(&map), vec![12, 2, 1, 7, 5]);
        for k in 20..60 {
            assert_eq!(map.remove(k), Some(0));
        }
        // Back to 32 slots.
        assert_eq!(small(&map), vec![2, 12, 1, 7, 5]);
        assert_eq!(map.len(), 5);
        assert_eq!(map.get(7), Some(70));
        assert_eq!(map.remove(7), Some(70));
        assert_eq!(map.get(7), None);
        assert_eq!(small(&map), vec![2, 12, 1, 5]);
        map.insert(0, 1);
        assert_eq!(map.iter().next(), Some((0, 1)));
    }
}
