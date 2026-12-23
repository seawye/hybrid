use std::collections::{HashMap, HashSet};

/// Binary type id of a tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TagType {
    End = 0,
    Byte = 1,
    Short = 2,
    Int = 3,
    Long = 4,
    Float = 5,
    Double = 6,
    ByteArray = 7,
    String = 8,
    List = 9,
    Compound = 10,
    IntArray = 11,
    LongArray = 12,
}

impl TagType {
    /// The type for a binary id.
    pub const fn from_id(id: u8) -> Option<Self> {
        Some(match id {
            0 => Self::End,
            1 => Self::Byte,
            2 => Self::Short,
            3 => Self::Int,
            4 => Self::Long,
            5 => Self::Float,
            6 => Self::Double,
            7 => Self::ByteArray,
            8 => Self::String,
            9 => Self::List,
            10 => Self::Compound,
            11 => Self::IntArray,
            12 => Self::LongArray,
            _ => return None,
        })
    }

    /// The binary id.
    #[allow(
        clippy::as_conversions,
        reason = "fieldless `repr(u8)` enum to its discriminant"
    )]
    pub const fn id(self) -> u8 {
        self as u8
    }
}

/// An owned NBT value.
#[derive(Debug, Clone, PartialEq)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(String),
    List(List),
    Compound(Compound),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    /// Turns every `-0.0` float and double inside into `0.0`, as Vanilla's tags never hold
    /// one (`FloatTag.valueOf` and `DoubleTag.valueOf` return their cached zero for it).
    pub fn positive_zeros(&mut self) {
        match self {
            Tag::Float(v) if *v == 0.0 => *v = 0.0,
            Tag::Double(v) if *v == 0.0 => *v = 0.0,
            Tag::List(l) => l.0.iter_mut().for_each(Tag::positive_zeros),
            Tag::Compound(c) => c.positive_zeros(),
            _ => {}
        }
    }

    /// The binary type of this value.
    pub const fn tag_type(&self) -> TagType {
        match self {
            Self::Byte(_) => TagType::Byte,
            Self::Short(_) => TagType::Short,
            Self::Int(_) => TagType::Int,
            Self::Long(_) => TagType::Long,
            Self::Float(_) => TagType::Float,
            Self::Double(_) => TagType::Double,
            Self::ByteArray(_) => TagType::ByteArray,
            Self::String(_) => TagType::String,
            Self::List(_) => TagType::List,
            Self::Compound(_) => TagType::Compound,
            Self::IntArray(_) => TagType::IntArray,
            Self::LongArray(_) => TagType::LongArray,
        }
    }

    /// The string value, if this is a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    /// The compound value, if this is a compound.
    pub fn as_compound(&self) -> Option<&Compound> {
        match self {
            Self::Compound(c) => Some(c),
            _ => None,
        }
    }

    /// Any numeric value widened to `i64` (floating values are truncated like Java's casts).
    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        reason = "numeric tags widen like Java's casts, as documented"
    )]
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Self::Byte(v) => Some(i64::from(v)),
            Self::Short(v) => Some(i64::from(v)),
            Self::Int(v) => Some(i64::from(v)),
            Self::Long(v) => Some(v),
            // `as` saturates and maps NaN to 0, which is what Java's (long) cast does.
            Self::Float(v) => Some(v as i64),
            Self::Double(v) => Some(v as i64),
            _ => None,
        }
    }

    /// Any numeric value as `f64` (Java's `Number.doubleValue`).
    #[allow(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "numeric tags widen like Java's `doubleValue`, as documented"
    )]
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Self::Byte(v) => Some(f64::from(v)),
            Self::Short(v) => Some(f64::from(v)),
            Self::Int(v) => Some(f64::from(v)),
            Self::Long(v) => Some(v as f64),
            Self::Float(v) => Some(f64::from(v)),
            Self::Double(v) => Some(v),
            _ => None,
        }
    }
}

impl Tag {
    /// Java's `NumericTag.byteValue()`: integers truncated to their low byte, floating values
    /// floored to an int first (`(byte) (Mth.floor(v) & 0xFF)`).
    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        reason = "Java's narrowing casts, as documented"
    )]
    pub fn as_byte(&self) -> Option<i8> {
        Some(match *self {
            Self::Byte(v) => v,
            Self::Short(v) => v as i8,
            Self::Int(v) => v as i8,
            Self::Long(v) => v as i8,
            Self::Float(v) => v.floor() as i32 as i8,
            Self::Double(v) => v.floor() as i32 as i8,
            _ => return None,
        })
    }

    /// Java's `Tag.asBoolean()`: a numeric tag whose [`Self::as_byte`] is not 0; `None` for
    /// other tags.
    pub fn as_bool(&self) -> Option<bool> {
        self.as_byte().map(|b| b != 0)
    }

    /// `UUIDUtil.CODEC`'s form of a UUID: an int array of four, most significant first.
    pub fn uuid(uuid: u128) -> Self {
        Self::IntArray(crate::uuid::to_ints(uuid).to_vec())
    }

    /// The UUID of an int array of exactly four ints (`UUIDUtil.CODEC`); `None` otherwise.
    pub fn as_uuid(&self) -> Option<u128> {
        match self {
            Self::IntArray(ints) => crate::uuid::from_ints(ints),
            _ => None,
        }
    }
}

macro_rules! from_impl {
    ($($t:ty => $v:ident),* $(,)?) => {
        $(impl From<$t> for Tag {
            fn from(v: $t) -> Self {
                Self::$v(v.into())
            }
        })*
    };
}

from_impl! {
    i8 => Byte, i16 => Short, i32 => Int, i64 => Long, f32 => Float, f64 => Double,
    String => String, &str => String, List => List, Compound => Compound,
    Vec<i8> => ByteArray, Vec<i32> => IntArray, Vec<i64> => LongArray,
}

impl From<bool> for Tag {
    fn from(v: bool) -> Self {
        Self::Byte(i8::from(v))
    }
}

/// A list of values. Lists of one element type are written as such; lists with mixed types are
/// written like Vanilla does since 1.21.5: as a compound list where each non-compound element (and
/// each compound that would read back ambiguously) is wrapped as `{"": value}`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct List(pub Vec<Tag>);

impl List {
    /// An empty list.
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    /// The element type the list is written with.
    pub fn element_type(&self) -> TagType {
        let mut iter = self.0.iter();
        let Some(first) = iter.next() else {
            return TagType::End;
        };
        let t = first.tag_type();
        if iter.all(|e| e.tag_type() == t) {
            t
        } else {
            TagType::Compound
        }
    }

    /// Whether elements are written wrapped (mixed types).
    pub fn is_heterogeneous(&self) -> bool {
        self.0
            .first()
            .is_some_and(|f| self.0.iter().any(|e| e.tag_type() != f.tag_type()))
    }
}

/// Up to this many entries are compared by name; more go through an index.
const SCANNED: usize = 16;

/// A compound: named values in insertion order. Lookups take the last entry of a name, so
/// duplicate names in input behave like Java's map (last one wins) without quadratic checks while
/// reading.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Compound(Vec<(String, Tag)>);

impl Compound {
    /// An empty compound.
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    /// An empty compound with room for `n` entries.
    pub fn with_capacity(n: usize) -> Self {
        Self(Vec::with_capacity(n))
    }

    /// Sets `name` to `value`, replacing an existing entry of that name.
    pub fn insert(&mut self, name: impl Into<String>, value: impl Into<Tag>) {
        let name = name.into();
        let value = value.into();
        match self.0.iter_mut().rev().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = value,
            None => self.0.push((name, value)),
        }
    }

    /// Builder form of [`Compound::insert`].
    #[must_use]
    pub fn with(mut self, name: impl Into<String>, value: impl Into<Tag>) -> Self {
        self.insert(name, value);
        self
    }

    /// A compound of entries whose names are known to be distinct (no duplicate checks).
    pub fn from_unique(entries: Vec<(String, Tag)>) -> Self {
        Self(entries)
    }

    /// Appends without checking for an existing entry (used by readers).
    pub(crate) fn push_unchecked(&mut self, name: String, value: Tag) {
        self.0.push((name, value));
    }

    /// The value of `name`.
    /// `CompoundTag.getBoolean(name)`: the value as [`Tag::as_bool`]; `None` when missing or
    /// not numeric.
    pub fn get_bool(&self, name: &str) -> Option<bool> {
        self.get(name).and_then(Tag::as_bool)
    }

    /// `CompoundTag.getBooleanOr(name, default)`.
    pub fn get_bool_or(&self, name: &str, default: bool) -> bool {
        self.get_bool(name).unwrap_or(default)
    }

    /// `UUIDUtil.CODEC` read from `name` ([`Tag::as_uuid`]).
    pub fn get_uuid(&self, name: &str) -> Option<u128> {
        self.get(name).and_then(Tag::as_uuid)
    }

    pub fn get(&self, name: &str) -> Option<&Tag> {
        self.0.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    /// The value of `name`, mutably.
    pub fn get_mut(&mut self, name: &str) -> Option<&mut Tag> {
        self.0
            .iter_mut()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v)
    }

    /// Removes and returns the value of `name`.
    pub fn remove(&mut self, name: &str) -> Option<Tag> {
        let idx = self.0.iter().rposition(|(n, _)| n == name)?;
        Some(self.0.remove(idx).1)
    }

    /// [`Tag::positive_zeros`] of every value.
    pub fn positive_zeros(&mut self) {
        self.0.iter_mut().for_each(|(_, v)| v.positive_zeros());
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there are no entries.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `CompoundTag.merge`: compounds merge, other values replace.
    pub fn merge(&mut self, from: &Compound) {
        self.take_over(from, true);
    }

    /// [`Self::insert`] of every entry of `from`: compounds are replaced too.
    pub fn insert_all(&mut self, from: &Compound) {
        self.take_over(from, false);
    }

    /// The entries `keep` chooses.
    #[must_use]
    pub fn filtered(&self, keep: impl Fn(&str, &Tag) -> bool) -> Compound {
        let mut entries = self.distinct();
        entries.retain(|(name, value)| keep(name, value));
        Compound(entries.into_iter().cloned().collect())
    }

    fn take_over(&mut self, from: &Compound, deep: bool) {
        let from = from.distinct();
        // All looked up before the first new entry: the names are distinct.
        let places: Vec<Option<usize>> = if from.len() <= SCANNED {
            let place = |name: &String| self.0.iter().rposition(|(n, _)| n == name);
            from.iter().map(|(name, _)| place(name)).collect()
        } else {
            let index: HashMap<&str, usize> = self
                .0
                .iter()
                .enumerate()
                .map(|(i, (n, _))| (n.as_str(), i))
                .collect();
            from.iter()
                .map(|(name, _)| index.get(name.as_str()).copied())
                .collect()
        };
        for ((name, value), place) in from.into_iter().zip(places) {
            match (place.and_then(|i| self.0.get_mut(i)), value) {
                (Some((_, Tag::Compound(a))), Tag::Compound(b)) if deep => a.merge(b),
                (Some((_, old)), _) => *old = value.clone(),
                (None, _) => self.0.push((name.clone(), value.clone())),
            }
        }
    }

    /// The entries without those a later one of the same name replaces.
    fn distinct(&self) -> Vec<&(String, Tag)> {
        if self.0.len() <= SCANNED {
            let replaced = |i: usize, name: &String| {
                self.0
                    .iter()
                    .skip(i.saturating_add(1))
                    .any(|(n, _)| n == name)
            };
            return self
                .0
                .iter()
                .enumerate()
                .filter(|(i, (name, _))| !replaced(*i, name))
                .map(|(_, entry)| entry)
                .collect();
        }
        let mut seen = HashSet::with_capacity(self.0.len());
        let mut entries: Vec<_> = self
            .0
            .iter()
            .rev()
            .filter(|(name, _)| seen.insert(name.as_str()))
            .collect();
        entries.reverse();
        entries
    }

    /// Leaves each name once, at its first place with its last value, as
    /// [`Self::insert`] of every entry would.
    pub(crate) fn settle(&mut self) {
        let mut index = HashMap::with_capacity(self.0.len());
        let places: Vec<usize> = self
            .0
            .iter()
            .map(|(name, _)| {
                let next = index.len();
                *index.entry(name.as_str()).or_insert(next)
            })
            .collect();
        if index.len() == self.0.len() {
            return;
        }
        for ((name, value), place) in std::mem::take(&mut self.0).into_iter().zip(places) {
            match self.0.get_mut(place) {
                Some((_, old)) => *old = value,
                None => self.0.push((name, value)),
            }
        }
    }

    /// Entries in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Tag)> {
        self.0.iter().map(|(n, v)| (n.as_str(), v))
    }

    /// Entries in insertion order, the values mutable.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&str, &mut Tag)> {
        self.0.iter_mut().map(|(n, v)| (n.as_str(), v))
    }

    /// Entries in insertion order, by value.
    pub fn into_entries(self) -> impl Iterator<Item = (String, Tag)> {
        self.0.into_iter()
    }

    /// The wrapped value if this compound is the `{"": value}` wrapper of a heterogeneous list
    /// element, otherwise the compound itself.
    pub(crate) fn into_list_wrapper(mut self) -> std::result::Result<Tag, Self> {
        if self.as_list_wrapper().is_none() {
            return Err(self);
        }
        match self.0.pop() {
            Some((_, value)) => Ok(value),
            None => Err(self),
        }
    }

    /// Whether this compound is the `{"": value}` wrapper of a heterogeneous list element.
    pub(crate) fn as_list_wrapper(&self) -> Option<&Tag> {
        match self.0.as_slice() {
            [(name, value)] if name.is_empty() => Some(value),
            _ => None,
        }
    }

    /// Reorders the entries into the iteration order of a `java.util.HashMap` that got them in
    /// the current order. Vanilla's `CompoundTag` is such a map, so codec output written by
    /// Vanilla has this order on the wire, and command output (`TextComponentTagVisitor`) lists
    /// keys in it. Exact for list bins; tree bins (9+ keys in one bucket of a table of 64+,
    /// only with crafted keys) keep the insertion order here.
    pub fn sort_java_hash_order(&mut self) {
        let mask = self.java_hash_mask();
        // A stable sort keeps the insertion order inside a bucket, like the bucket lists
        // (a resize splits a list without reordering it).
        self.0
            .sort_by_cached_key(|(name, _)| java_spread_hash(name) & mask);
    }

    /// The entries in the order of [`Compound::sort_java_hash_order`], leaving this compound
    /// as it is: how Vanilla lists the keys of a compound in command output.
    pub fn java_hash_ordered(&self) -> Vec<(&str, &Tag)> {
        let mask = self.java_hash_mask();
        let mut out: Vec<(&str, &Tag)> = self.iter().collect();
        out.sort_by_cached_key(|(name, _)| java_spread_hash(name) & mask);
        out
    }

    /// The bucket mask of the `java.util.HashMap` these entries fill in their order.
    fn java_hash_mask(&self) -> u32 {
        java_table_size(self.0.iter().map(|(name, _)| java_spread_hash(name))).wrapping_sub(1)
    }

    /// [`Compound::sort_java_hash_order`] of this compound and of every compound inside it
    /// (in values and lists): what Vanilla writes of a tag its codecs built.
    pub fn sort_java_hash_order_deep(&mut self) {
        fn deep(tag: &mut Tag) {
            match tag {
                Tag::Compound(c) => c.sort_java_hash_order_deep(),
                Tag::List(l) => l.0.iter_mut().for_each(deep),
                _ => {}
            }
        }
        self.0.iter_mut().for_each(|(_, v)| deep(v));
        self.sort_java_hash_order();
    }

    /// Builder form of [`Compound::sort_java_hash_order`].
    #[must_use]
    pub fn in_java_hash_order(mut self) -> Self {
        self.sort_java_hash_order();
        self
    }
}

/// Table size of a `java.util.HashMap` after putting keys with these spread hashes in this
/// order: 16 at first, doubled when the size passes three quarters of it, and doubled when a
/// bucket's list reaches 9 entries while the table is smaller than 64 (`treeifyBin` resizes
/// there instead of making a tree).
fn java_table_size(hashes: impl ExactSizeIterator<Item = u32>) -> u32 {
    const TREEIFY: u8 = 9;
    // `MIN_TREEIFY_CAPACITY`: from this table size on, full buckets become trees.
    const TREE_TABLE: u32 = 64;
    let threshold = |capacity: u32| (capacity >> 2).saturating_mul(3);
    let len = hashes.len();
    let mut capacity: u32 = 16;
    if len >= usize::from(TREEIFY) {
        // Only the first 48 keys can meet a table under 64.
        let mut seen = [0u32; 48];
        let mut counts = [0u8; 32];
        for (i, hash) in hashes.take(seen.len()).enumerate() {
            if capacity >= TREE_TABLE {
                break;
            }
            if let Some(slot) = seen.get_mut(i) {
                *slot = hash;
            }
            let bucket = usize::try_from(hash & capacity.wrapping_sub(1)).unwrap_or(0);
            let full = counts.get_mut(bucket).is_some_and(|c| {
                *c = c.saturating_add(1);
                *c >= TREEIFY
            });
            let old = capacity;
            if full {
                capacity = capacity.saturating_mul(2);
            }
            if i >= usize::try_from(threshold(capacity)).unwrap_or(usize::MAX) {
                capacity = capacity.saturating_mul(2);
            }
            if capacity != old {
                counts = [0; 32];
                let mask = capacity.wrapping_sub(1);
                for &h in seen.iter().take(i.saturating_add(1)) {
                    if let Some(c) = counts.get_mut(usize::try_from(h & mask).unwrap_or(0)) {
                        *c = c.saturating_add(1);
                    }
                }
            }
        }
    }
    while len > usize::try_from(threshold(capacity)).unwrap_or(usize::MAX) {
        capacity = capacity.saturating_mul(2);
    }
    capacity
}

/// `HashMap.hash(key)` of a `String`: `hashCode()` over UTF-16 code units, spread by
/// `h ^ (h >>> 16)`.
fn java_spread_hash(s: &str) -> u32 {
    let mut buf = [0u16; 2];
    let h = s.chars().fold(0u32, |h, c| {
        c.encode_utf16(&mut buf).iter().fold(h, |h, &unit| {
            h.wrapping_mul(31).wrapping_add(u32::from(unit))
        })
    });
    h ^ (h >> 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered(range: std::ops::Range<i32>, value: i32) -> Compound {
        range.fold(Compound::new(), |mut c, i| {
            c.push_unchecked(format!("k{i}"), Tag::Int(value));
            c
        })
    }

    #[test]
    fn merge_replaces_adds_and_goes_into_compounds() {
        // Below and above the number of entries that go through an index.
        for n in [4, 400] {
            let mut into = numbered(0..n, 1).with("in", numbered(0..n, 1));
            let mut from = numbered(n / 2..n * 2, 2).with("in", numbered(n / 2..n * 2, 2));
            // Of two entries of one name the last counts.
            from.push_unchecked("k0".to_owned(), Tag::Int(7));
            from.push_unchecked("k0".to_owned(), Tag::Int(8));
            into.merge(&from);
            for c in [&into, into.get("in").and_then(Tag::as_compound).unwrap()] {
                assert_eq!(c.get("k1"), Some(&Tag::Int(1)));
                assert_eq!(c.get(&format!("k{}", n - 1)), Some(&Tag::Int(2)));
                assert_eq!(c.get(&format!("k{}", n * 2 - 1)), Some(&Tag::Int(2)));
            }
            assert_eq!(into.get("k0"), Some(&Tag::Int(8)));
            assert_eq!(into.len(), usize::try_from(n * 2 + 1).unwrap());
        }
    }

    #[test]
    fn insert_all_replaces_compounds_and_filtered_keeps_the_last_of_a_name() {
        let mut into = numbered(0..2, 1).with("in", numbered(0..2, 1));
        into.insert_all(&numbered(1..3, 2).with("in", numbered(5..6, 2)));
        let expected = Compound::new()
            .with("k0", 1)
            .with("k1", 2)
            .with("in", numbered(5..6, 2))
            .with("k2", 2);
        assert_eq!(into, expected);
        into.push_unchecked("k0".to_owned(), Tag::Int(9));
        let kept = into.filtered(|name, _| name != "in" && name != "k2");
        assert_eq!(kept, numbered(1..2, 2).with("k0", 9));
    }

    #[test]
    fn merging_many_entries_takes_no_time() {
        let mut into = numbered(0..200_000, 1);
        let start = std::time::Instant::now();
        into.merge(&numbered(100_000..300_000, 2));
        assert_eq!(into.len(), 300_000);
        // Entry by entry this takes minutes.
        assert!(start.elapsed() < std::time::Duration::from_secs(20));
    }

    #[test]
    fn settle_keeps_first_places_and_last_values() {
        let mut c = numbered(0..3, 1);
        c.push_unchecked("k1".to_owned(), Tag::Int(5));
        c.push_unchecked("k3".to_owned(), Tag::Int(6));
        c.settle();
        let expected = numbered(0..3, 1).with("k1", 5).with("k3", 6);
        assert_eq!(c, expected);
    }

    /// Key sets put into a `java.util.HashMap` in this order, and the order the map lists them
    /// in (taken from Java 25).
    #[test]
    fn java_hash_order_matches_java() {
        let cases: &[(&[&str], &[&str])] = &[
            (
                &["blocklocker:u", "blocklocker:n"],
                &["blocklocker:n", "blocklocker:u"],
            ),
            // Same `hashCode`: insertion order inside the bucket.
            (&["BB", "Aa", "x"], &["BB", "Aa", "x"]),
            (&["Aa", "BB", "x"], &["Aa", "BB", "x"]),
            // 13 keys: the table grows to 32.
            (
                &[
                    "id",
                    "Count",
                    "Slot",
                    "tag",
                    "components",
                    "Pos",
                    "Motion",
                    "Rotation",
                    "Health",
                    "UUID",
                    "Air",
                    "Fire",
                    "OnGround",
                ],
                &[
                    "Motion",
                    "components",
                    "Health",
                    "Count",
                    "Air",
                    "OnGround",
                    "Rotation",
                    "Pos",
                    "Fire",
                    "Slot",
                    "id",
                    "tag",
                    "UUID",
                ],
            ),
            // A ninth key in one bucket of 16 grows the table to 32 (`treeifyBin`).
            (
                &[
                    "k120", "k0", "k70", "k81", "k92", "k131", "k142", "k153", "k164",
                ],
                &[
                    "k0", "k70", "k81", "k92", "k120", "k131", "k142", "k153", "k164",
                ],
            ),
            (
                &["k120", "k0", "k70", "k81", "k92", "k131", "k142", "k153"],
                &["k120", "k0", "k70", "k81", "k92", "k131", "k142", "k153"],
            ),
            // Nine and then ten keys in one bucket: 16 -> 32 -> 64.
            (
                &[
                    "q8", "q1080", "q1091", "q1190", "q2070", "q2081", "q2092", "q2180", "q2191",
                    "q2290",
                ],
                &[
                    "q1080", "q2070", "q2092", "q2191", "q2290", "q8", "q1091", "q1190", "q2081",
                    "q2180",
                ],
            ),
            (
                &[
                    "q8", "q1080", "q1091", "q1190", "q2070", "q2081", "q2092", "q2180", "q2191",
                    "q2290", "q3009", "a",
                ],
                &[
                    "q1080", "q2070", "q2092", "q2191", "q2290", "q3009", "a", "q8", "q1091",
                    "q1190", "q2081", "q2180",
                ],
            ),
        ];
        for (put, listed) in cases {
            let mut c = Compound::default();
            for k in *put {
                c.insert(*k, Tag::Byte(0));
            }
            let keys: Vec<&str> = c.java_hash_ordered().into_iter().map(|(k, _)| k).collect();
            assert_eq!(&keys, listed, "put {put:?}");
            c.sort_java_hash_order();
            assert!(c.iter().map(|(k, _)| k).eq(listed.iter().copied()));
        }
    }
}
