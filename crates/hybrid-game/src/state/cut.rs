//! What a journal cut must capture (design B+ of the incremental cut, see
//! `docs/architecture/journal-cut.md`): the item-relevant state of the entities is held in
//! [`Tracked`] fields, which note every mutable access. A cut writes only the records whose
//! item-relevant state changed since they were last written; everything else (positions,
//! AI, timers) comes from the save rounds ahead of it.
//!
//! Completeness rests on the types: a [`Tracked`] field hands out `&mut` only through
//! [`DerefMut`], which marks it; `#[derive(CutTracked)]` takes every field whose type is
//! [`CutTracked`] into the check, nested structs and enums included; a bare
//! [`ItemStack`](crate::item::ItemStack) or NBT compound counts as always changed. Any other
//! field type must be `Copy` (it holds no stack) or [`CutState`] (named item-free), or the
//! derive does not compile. A field that is item-free in fact but of another type is named
//! with `#[cut(state = "why")]`.

use std::hash::Hash;
use std::ops::{Deref, DerefMut};

use hybrid_base::hash::FxHashSet;

/// A value whose mutable accesses are noted for the next journal cut. New values, clones and
/// defaults count as changed.
pub struct Tracked<T> {
    value: T,
    dirty: bool,
}

impl<T> Tracked<T> {
    /// A value that counts as changed.
    #[inline]
    pub const fn new(value: T) -> Self {
        Tracked { value, dirty: true }
    }

    /// The value, taken out.
    #[inline]
    pub fn into_inner(self) -> T {
        self.value
    }

    /// Whether the value was accessed mutably since [`Tracked::clean`].
    #[inline]
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// The value is written: it counts as unchanged until the next mutable access.
    #[inline]
    pub fn clean(&mut self) {
        self.dirty = false;
    }
}

impl<T: Clone> Tracked<T> {
    /// A copy of the value (`field.clone()` reads like on the bare value; the field itself is
    /// cloned with `Clone::clone`, as derived `Clone` does).
    #[allow(
        clippy::should_implement_trait,
        reason = "`Clone` is implemented too: this one copies the value, not the field"
    )]
    #[inline]
    pub fn clone(&self) -> T {
        self.value.clone()
    }
}

impl<T> Deref for Tracked<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for Tracked<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        self.dirty = true;
        &mut self.value
    }
}

impl<T: Clone> Clone for Tracked<T> {
    fn clone(&self) -> Self {
        Tracked::new(self.value.clone())
    }
}

impl<T: Default> Default for Tracked<T> {
    fn default() -> Self {
        Tracked::new(T::default())
    }
}

impl<T: PartialEq> PartialEq for Tracked<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Tracked<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.value.fmt(f)
    }
}

impl<T> From<T> for Tracked<T> {
    fn from(value: T) -> Self {
        Tracked::new(value)
    }
}

/// State a journal cut looks at: whether it changed since it was last written
/// ([`CutTracked::cut_dirty`]) and the mark that it is written ([`CutTracked::cut_clean`]).
/// Derived with `#[derive(CutTracked)]` from the fields.
pub trait CutTracked {
    /// Whether the item-relevant state changed since [`CutTracked::cut_clean`].
    fn cut_dirty(&self) -> bool;
    /// Marks the state as written.
    fn cut_clean(&mut self);
}

impl<T> CutTracked for Tracked<T> {
    #[inline]
    fn cut_dirty(&self) -> bool {
        self.dirty
    }

    #[inline]
    fn cut_clean(&mut self) {
        self.dirty = false;
    }
}

impl<T: CutTracked> CutTracked for Option<T> {
    #[inline]
    fn cut_dirty(&self) -> bool {
        self.as_ref().is_some_and(CutTracked::cut_dirty)
    }

    #[inline]
    fn cut_clean(&mut self) {
        if let Some(v) = self {
            v.cut_clean();
        }
    }
}

impl<T: CutTracked + ?Sized> CutTracked for Box<T> {
    #[inline]
    fn cut_dirty(&self) -> bool {
        (**self).cut_dirty()
    }

    #[inline]
    fn cut_clean(&mut self) {
        (**self).cut_clean();
    }
}

impl<T: CutTracked> CutTracked for [T] {
    fn cut_dirty(&self) -> bool {
        self.iter().any(CutTracked::cut_dirty)
    }

    fn cut_clean(&mut self) {
        self.iter_mut().for_each(CutTracked::cut_clean);
    }
}

impl<T: CutTracked> CutTracked for Vec<T> {
    fn cut_dirty(&self) -> bool {
        self.as_slice().cut_dirty()
    }

    fn cut_clean(&mut self) {
        self.as_mut_slice().cut_clean();
    }
}

impl<T: CutTracked, const N: usize> CutTracked for [T; N] {
    fn cut_dirty(&self) -> bool {
        self.as_slice().cut_dirty()
    }

    fn cut_clean(&mut self) {
        self.as_mut_slice().cut_clean();
    }
}

/// A stack outside a [`Tracked`] field: always counts as changed.
impl CutTracked for crate::item::ItemStack {
    #[inline]
    fn cut_dirty(&self) -> bool {
        true
    }

    #[inline]
    fn cut_clean(&mut self) {}
}

/// NBT may hold items: outside a [`Tracked`] field it always counts as changed.
impl CutTracked for hybrid_nbt::Compound {
    #[inline]
    fn cut_dirty(&self) -> bool {
        true
    }

    #[inline]
    fn cut_clean(&mut self) {}
}

/// The field of a derived [`CutTracked`] (autoref dispatch): fields of a [`CutTracked`] type
/// take part; `Copy` and [`CutState`] fields are state (a `Copy` type holds no stack); any
/// other field type fails to compile until it is [`CutTracked`], [`CutState`] or named
/// `#[cut(state = "why")]`.
#[doc(hidden)]
pub struct CutField<'a, T: ?Sized>(pub &'a T);

/// A field type that holds no items (no [`crate::item::ItemStack`], no NBT), so a derived
/// [`CutTracked`] may treat it as state.
pub trait CutState {}

impl<T: Copy> CutState for [T] {}
impl<T: Copy> CutState for Vec<T> {}
impl<T: CutState + ?Sized> CutState for Box<T> {}
impl<T: CutState> CutState for Option<T> {}
impl CutState for str {}
impl CutState for String {}
impl<T: CutState + ?Sized> CutState for std::sync::Arc<T> {}
impl<T: CutState, const N: usize> CutState for [T; N] {}
impl CutState for hybrid_base::LegacyRandom {}
impl CutState for hybrid_protocol::text::Component {}
impl CutState for hybrid_item::effect::EffectInstance {}
impl CutState for hybrid_item::effect::potion::PotionContents {}
impl CutState for hybrid_item::effect::attribute::Modifiers {}
/// A spawner's entries are templates: what it spawns is a new entity with its own record.
impl CutState for hybrid_gamedata::spawn_data::SpawnData {}
impl CutState for hybrid_gamedata::spawn_data::SpawnPotentials {}

/// The field of a derived [`CutTracked::cut_clean`].
#[doc(hidden)]
pub struct CutFieldMut<'a, T: ?Sized>(pub &'a mut T);

#[doc(hidden)]
pub trait CutFieldTracked {
    fn field_dirty(&self) -> bool;
}

#[doc(hidden)]
pub trait CutFieldState {
    fn field_dirty(&self) -> bool {
        false
    }
}

#[doc(hidden)]
pub trait CutFieldCopy {
    fn field_dirty(&self) -> bool {
        false
    }
}

impl<T: CutTracked + ?Sized> CutFieldTracked for &&CutField<'_, T> {
    #[inline]
    fn field_dirty(&self) -> bool {
        self.0.cut_dirty()
    }
}

impl<T: Copy> CutFieldCopy for &CutField<'_, T> {}

impl<T: CutState + ?Sized> CutFieldState for CutField<'_, T> {}

#[doc(hidden)]
pub trait CutFieldTrackedMut {
    fn field_clean(&mut self);
}

#[doc(hidden)]
pub trait CutFieldStateMut {
    fn field_clean(&mut self) {}
}

impl<T: CutTracked + ?Sized> CutFieldTrackedMut for CutFieldMut<'_, T> {
    #[inline]
    fn field_clean(&mut self) {
        self.0.cut_clean();
    }
}

impl<T: ?Sized> CutFieldStateMut for &mut CutFieldMut<'_, T> {}

/// What a journal cut must write besides the [`Tracked`] fields: the entities whose
/// item-relevant state may have changed outside them (an interaction, an NBT merge, what
/// their own tick spawned or changed in the world), and the chunks whose entity records
/// changed when riding changed.
#[derive(Debug, Default)]
pub struct CutMarks {
    pub(crate) entities: FxHashSet<hybrid_world::entity::EntityId>,
    pub(crate) chunks: FxHashSet<hybrid_base::ChunkPos>,
}

/// A side table of entity data (tags, plugin data, kept keys, leashes) that notes the keys
/// changed since they were cleaned: every mutation goes through its methods, reads through
/// [`Deref`].
pub struct TrackedMap<K, V, S = std::collections::hash_map::RandomState> {
    map: std::collections::HashMap<K, V, S>,
    changed: FxHashSet<K>,
}

impl<K, V, S: Default> Default for TrackedMap<K, V, S> {
    fn default() -> Self {
        TrackedMap {
            map: std::collections::HashMap::default(),
            changed: FxHashSet::default(),
        }
    }
}

impl<K: std::fmt::Debug, V: std::fmt::Debug, S> std::fmt::Debug for TrackedMap<K, V, S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.map.fmt(f)
    }
}

impl<K, V, S> Deref for TrackedMap<K, V, S> {
    type Target = std::collections::HashMap<K, V, S>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.map
    }
}

impl<K: Copy + Eq + Hash, V, S: std::hash::BuildHasher> TrackedMap<K, V, S> {
    /// `HashMap::insert`, noting `key`.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        self.changed.insert(key);
        self.map.insert(key, value)
    }

    /// `HashMap::remove`, noting `key` if it was there.
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let old = self.map.remove(key);
        if old.is_some() {
            self.changed.insert(*key);
        }
        old
    }

    /// `HashMap::get_mut`, noting `key` if it is there.
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let value = self.map.get_mut(key);
        if value.is_some() {
            self.changed.insert(*key);
        }
        value
    }

    /// The value of `key`, inserted with `default` if missing; noted.
    pub fn get_or_insert_with(&mut self, key: K, default: impl FnOnce() -> V) -> &mut V {
        self.changed.insert(key);
        self.map.entry(key).or_insert_with(default)
    }

    /// The keys changed since they were cleaned, in no order.
    pub fn changed_keys(&self) -> impl Iterator<Item = K> + '_ {
        self.changed.iter().copied()
    }

    /// Drops the entry of an entity that left the world, unnoted: its record changes with its
    /// chunk's membership.
    pub fn forget(&mut self, key: &K) {
        if self.map.remove(key).is_some() || !self.changed.is_empty() {
            self.changed.remove(key);
        }
    }

    /// Marks `key` as written.
    #[inline]
    pub fn clean(&mut self, key: &K) {
        if !self.changed.is_empty() {
            self.changed.remove(key);
        }
    }

    /// Keeps the change notes of the keys `keep` accepts.
    pub fn retain_changed(&mut self, keep: impl FnMut(&K) -> bool) {
        if !self.changed.is_empty() {
            self.changed.retain(keep);
        }
    }
}

/// The level's cut settings and its running record round.
#[derive(Default)]
pub struct RecordCut {
    /// `storage.journal-cut`.
    pub(crate) mode: hybrid_config::JournalCut,
    /// `storage.journal-cut-verify`: every incremental cut is checked against a full one.
    pub(crate) verify: bool,
    /// Chunks the running record round still writes back.
    pub(crate) round: Vec<hybrid_base::ChunkPos>,
    /// The time a record of the record round took lately (with the threads it had), to
    /// leave a chunk to the next step that would not fit this one's budget.
    pub(crate) per_record: std::time::Duration,
}

#[cfg(test)]
mod tests {
    use super::{CutTracked, Tracked, TrackedMap};
    use crate::item::ItemStack;

    #[test]
    fn tracked_marks_mutable_access_only() {
        let mut t = Tracked::new(ItemStack::new(1, 1));
        assert!(t.is_dirty(), "a new value counts as changed");
        t.clean();
        assert_eq!(t.count, 1);
        let _ = t.is_empty();
        assert!(!t.is_dirty(), "reading leaves it unchanged");
        t.count += 1;
        assert!(t.is_dirty());
        t.clean();
        assert_eq!(t.clone(), ItemStack::new(1, 2), "`clone` copies the value");
        let mut clone = Clone::clone(&t);
        assert!(clone.cut_dirty(), "a clone counts as changed");
        clone.cut_clean();
        assert!(!clone.cut_dirty());
        assert!(
            Some(ItemStack::EMPTY).cut_dirty(),
            "a bare stack is always changed"
        );
    }

    #[test]
    fn tracked_map_notes_changed_keys() {
        let mut m: TrackedMap<u32, u32> = TrackedMap::default();
        let changed = |m: &TrackedMap<u32, u32>, k: u32| m.changed_keys().any(|c| c == k);
        m.insert(1, 1);
        assert!(changed(&m, 1));
        m.clean(&1);
        assert_eq!(m.get(&1), Some(&1));
        assert!(!changed(&m, 1));
        assert!(m.remove(&2).is_none());
        assert!(!changed(&m, 2), "removing nothing changes nothing");
        *m.get_or_insert_with(3, || 0) += 1;
        assert!(changed(&m, 3));
    }
}
