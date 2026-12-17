//! A set of `long`s with the iteration order of fastutil's `LongOpenHashSet` (load factor
//! 0.75): open addressing with linear probing on `HashCommon.mix`, growing at its fill limit,
//! shrinking when a removal leaves it a quarter full, `0` kept aside and streamed first. The
//! order of the elements follows from the slots they took, so it depends on what was added and
//! removed in which order: Vanilla breaks ties by it where it streams such a set.

/// fastutil's `LongOpenHashSet` with its default size and load factor.
#[derive(Clone, Debug)]
pub struct JavaLongSet {
    /// `n` slots; `0` marks a free one.
    key: Vec<i64>,
    mask: usize,
    min_n: usize,
    max_fill: usize,
    size: usize,
    contains_null: bool,
}

impl Default for JavaLongSet {
    fn default() -> Self {
        Self::new()
    }
}

/// `HashCommon.mix`.
#[inline]
fn mix(x: i64) -> u64 {
    let mut h = x.wrapping_mul(-7_046_029_254_386_353_131).cast_unsigned();
    h ^= h >> 32;
    h ^ (h >> 16)
}

/// The home slot of `k` in a table with `mask`.
#[inline]
fn slot(k: i64, mask: usize) -> usize {
    usize::try_from(mix(k) & u64::try_from(mask).unwrap_or(u64::MAX)).unwrap_or(0)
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

impl JavaLongSet {
    /// `new LongOpenHashSet()`.
    pub fn new() -> Self {
        let n = array_size(16);
        JavaLongSet {
            key: vec![0; n],
            mask: n - 1,
            min_n: n,
            max_fill: max_fill(n),
            size: 0,
            contains_null: false,
        }
    }

    /// The number of elements.
    pub fn len(&self) -> usize {
        self.size
    }

    /// Whether it holds nothing.
    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    #[inline]
    fn slot(&self, k: i64) -> usize {
        slot(k, self.mask)
    }

    /// Whether `k` is in the set.
    pub fn contains(&self, k: i64) -> bool {
        if k == 0 {
            return self.contains_null;
        }
        let mut pos = self.slot(k);
        loop {
            match self.key[pos] {
                0 => return false,
                c if c == k => return true,
                _ => pos = (pos + 1) & self.mask,
            }
        }
    }

    /// `add`: whether `k` was new.
    pub fn add(&mut self, k: i64) -> bool {
        if k == 0 {
            if self.contains_null {
                return false;
            }
            self.contains_null = true;
        } else {
            let mut pos = self.slot(k);
            loop {
                match self.key[pos] {
                    0 => break,
                    c if c == k => return false,
                    _ => pos = (pos + 1) & self.mask,
                }
            }
            self.key[pos] = k;
        }
        let before = self.size;
        self.size += 1;
        if before >= self.max_fill {
            self.rehash(array_size(self.size + 1));
        }
        true
    }

    /// `remove`: whether `k` was there.
    pub fn remove(&mut self, k: i64) -> bool {
        if k == 0 {
            if !self.contains_null {
                return false;
            }
            self.contains_null = false;
        } else {
            let mut pos = self.slot(k);
            loop {
                match self.key[pos] {
                    0 => return false,
                    c if c == k => break,
                    _ => pos = (pos + 1) & self.mask,
                }
            }
            self.shift_keys(pos);
        }
        self.size -= 1;
        let n = self.key.len();
        if n > self.min_n && self.size < self.max_fill / 4 && n > 16 {
            self.rehash(n / 2);
        }
        true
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
                    return;
                }
                let slot = self.slot(curr);
                let moves = if last <= pos {
                    last >= slot || slot > pos
                } else {
                    last >= slot && slot > pos
                };
                if moves {
                    self.key[last] = curr;
                    continue 'outer;
                }
                pos = (pos + 1) & self.mask;
            }
        }
    }

    /// `rehash`: the elements move to a table of `n` slots, from the last slot down.
    fn rehash(&mut self, n: usize) {
        let mask = n - 1;
        let mut key = vec![0; n];
        for &k in self.key.iter().rev() {
            if k == 0 {
                continue;
            }
            let mut pos = slot(k, mask);
            while key[pos] != 0 {
                pos = (pos + 1) & mask;
            }
            key[pos] = k;
        }
        self.key = key;
        self.mask = mask;
        self.max_fill = max_fill(n);
    }

    /// The elements in the order of the set's spliterator (`stream()`): `0` first, then by
    /// slot.
    pub fn iter(&self) -> impl Iterator<Item = i64> + '_ {
        self.contains_null
            .then_some(0)
            .into_iter()
            .chain(self.key.iter().copied().filter(|&k| k != 0))
    }

    /// Removes everything; the table keeps its size (`clear`).
    pub fn clear(&mut self) {
        self.key.fill(0);
        self.size = 0;
        self.contains_null = false;
    }
}

/// Guava's `Comparators.least(k, comparator)` over `items` in their order: the `k` least by
/// `key`, ascending, equal keys in the order `TopKSelector` leaves them.
pub fn least_k<T: Copy, K: Ord>(
    items: impl IntoIterator<Item = T>,
    k: usize,
    key: impl Fn(&T) -> K,
) -> Vec<T> {
    if k == 0 {
        return Vec::new();
    }
    let mut buffer: Vec<T> = Vec::with_capacity(2 * k);
    let mut threshold: Option<T> = None;
    for elem in items {
        match threshold {
            None => {
                buffer.push(elem);
                threshold = Some(elem);
            }
            Some(t) if buffer.len() < k => {
                buffer.push(elem);
                if key(&elem) > key(&t) {
                    threshold = Some(elem);
                }
            }
            Some(t) => {
                if key(&elem) < key(&t) {
                    buffer.push(elem);
                    if buffer.len() == 2 * k {
                        threshold = Some(trim(&mut buffer, k, &key));
                    }
                }
            }
        }
    }
    buffer.sort_by_key(|e| key(e));
    buffer.truncate(k);
    buffer
}

/// `TopKSelector.trim`: keeps the `k` least of a full buffer and returns the new threshold.
fn trim<T: Copy, K: Ord>(buffer: &mut Vec<T>, k: usize, key: &impl Fn(&T) -> K) -> T {
    let mut left = 0;
    let mut right = 2 * k - 1;
    let mut min_threshold = 0;
    let max_iterations = 3 * ceil_log2(right - left);
    let mut iterations = 0;
    while left < right {
        let pivot = (left + right + 1) >> 1;
        let new_pivot = partition(buffer, left, right, pivot, key);
        match new_pivot.cmp(&k) {
            std::cmp::Ordering::Greater => right = new_pivot - 1,
            std::cmp::Ordering::Less => {
                left = new_pivot.max(left + 1);
                min_threshold = new_pivot;
            }
            std::cmp::Ordering::Equal => break,
        }
        iterations += 1;
        if iterations >= max_iterations {
            buffer[left..=right].sort_by_key(|e| key(e));
            break;
        }
    }
    buffer.truncate(k);
    let mut threshold = buffer[min_threshold];
    for &e in &buffer[min_threshold + 1..] {
        if key(&e) > key(&threshold) {
            threshold = e;
        }
    }
    threshold
}

/// `TopKSelector.partition`.
fn partition<T: Copy, K: Ord>(
    buffer: &mut [T],
    left: usize,
    right: usize,
    pivot: usize,
    key: &impl Fn(&T) -> K,
) -> usize {
    let value = buffer[pivot];
    buffer[pivot] = buffer[right];
    let mut new_pivot = left;
    for i in left..right {
        if key(&buffer[i]) < key(&value) {
            buffer.swap(new_pivot, i);
            new_pivot += 1;
        }
    }
    buffer[right] = buffer[new_pivot];
    buffer[new_pivot] = value;
    new_pivot
}

/// `IntMath.log2(x, CEILING)`.
fn ceil_log2(x: usize) -> usize {
    usize::try_from(x.next_power_of_two().trailing_zeros()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_slot_order_through_growth_and_removal() {
        let mut set = JavaLongSet::new();
        for k in 1..=40 {
            assert!(set.add(k));
        }
        assert!(!set.add(7));
        assert_eq!(set.len(), 40);
        for k in 1..=35 {
            assert!(set.remove(k));
        }
        assert!(!set.contains(3));
        assert!(set.contains(38));
        let mut left: Vec<i64> = set.iter().collect();
        left.sort_unstable();
        assert_eq!(left, vec![36, 37, 38, 39, 40]);
        set.add(0);
        assert_eq!(set.iter().next(), Some(0));
    }

    #[test]
    fn least_k_is_a_stable_selection() {
        let items: Vec<(i32, i32)> = (0..50).map(|i| ((i * 7) % 5, i)).collect();
        let least = least_k(items.iter().copied(), 6, |e| e.0);
        assert_eq!(least.len(), 6);
        assert!(least.iter().all(|e| e.0 == 0 || e.0 == 1));
        assert!(least.windows(2).all(|w| w[0].0 <= w[1].0));
    }
}
