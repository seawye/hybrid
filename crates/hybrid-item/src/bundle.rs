//! Bundles (`BundleItem`, `BundleContents`): weights, inserting and removing items, the
//! selected item and the click overrides of menus (`overrideStackedOnOther`,
//! `overrideOtherStackedOnMe`).
//!
//! The selected item (`BundleContents.selectedItem`) is runtime state that no codec carries.
//! The client selects one item of one bundle at a time (`bundle_item_selected`), so the player
//! keeps one selection: the contents it belongs to and the index. A removal from a bundle with
//! those contents takes the selected item and clears the selection, as Vanilla's
//! `removeOne` does.

use hybrid_data::block::BlockKind;
use hybrid_data::names;
use hybrid_protocol::codec::{Reader, write_len};
use hybrid_protocol::components::ids;

use crate::item::{self, ItemStack};

/// An `ArithmeticException` of a fraction operation: Vanilla's bundle code computes with
/// 32-bit fractions and fails the whole operation when one overflows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overflow;

type Calc<T> = Result<T, Overflow>;

/// A fraction `num / den` (`org.apache.commons.lang3.math.Fraction`): 32-bit terms, every
/// operation fails where Apache Commons throws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fraction {
    num: i32,
    den: i32,
}

/// `(int) m` where it fits, else the operation overflows (`mulAndCheck`, `addAndCheck`).
fn int(m: i64) -> Calc<i32> {
    i32::try_from(m).map_err(|_| Overflow)
}

/// `mulPosAndCheck`: only a product above `Integer.MAX_VALUE` overflows.
fn mul_pos(x: i32, y: i32) -> Calc<i32> {
    let m = i64::from(x) * i64::from(y);
    // Two negative terms never meet here: both are denominators or their quotients.
    int(m)
}

/// `greatestCommonDivisor`: positive; 2^31 overflows.
fn gcd(u: i32, v: i32) -> Calc<i32> {
    let (mut a, mut b) = (i64::from(u).abs(), i64::from(v).abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    int(a)
}

impl Fraction {
    /// `ZERO`.
    pub const ZERO: Fraction = Fraction { num: 0, den: 1 };
    /// `ONE`.
    pub const ONE: Fraction = Fraction { num: 1, den: 1 };

    /// `getFraction(num, den)`: not reduced.
    pub fn new(num: i32, den: i32) -> Calc<Fraction> {
        if den == 0 {
            return Err(Overflow);
        }
        if den < 0 {
            if num == i32::MIN || den == i32::MIN {
                return Err(Overflow);
            }
            return Ok(Fraction {
                num: -num,
                den: -den,
            });
        }
        Ok(Fraction { num, den })
    }

    /// `getReducedFraction(num, den)`.
    fn reduced(mut num: i32, mut den: i32) -> Calc<Fraction> {
        if den == 0 {
            return Err(Overflow);
        }
        if num == 0 {
            return Ok(Fraction::ZERO);
        }
        if den == i32::MIN && num & 1 == 0 {
            num /= 2;
            den /= 2;
        }
        if den < 0 {
            if num == i32::MIN || den == i32::MIN {
                return Err(Overflow);
            }
            num = -num;
            den = -den;
        }
        let g = gcd(num, den)?;
        Ok(Fraction {
            num: num / g,
            den: den / g,
        })
    }

    /// `negate()`.
    fn negate(self) -> Calc<Fraction> {
        if self.num == i32::MIN {
            return Err(Overflow);
        }
        Ok(Fraction {
            num: -self.num,
            den: self.den,
        })
    }

    /// `add(o)`.
    pub fn checked_add(self, o: Fraction) -> Calc<Fraction> {
        self.add_sub(o, true)
    }

    /// `subtract(o)`.
    pub fn checked_sub(self, o: Fraction) -> Calc<Fraction> {
        self.add_sub(o, false)
    }

    /// `addSub`, step by step as Apache Commons, so the same sums overflow.
    fn add_sub(self, o: Fraction, add: bool) -> Calc<Fraction> {
        if self.num == 0 {
            return if add { Ok(o) } else { o.negate() };
        }
        if o.num == 0 {
            return Ok(self);
        }
        let d1 = gcd(self.den, o.den)?;
        if d1 == 1 {
            let uvp = i64::from(int(i64::from(self.num) * i64::from(o.den))?);
            let upv = i64::from(int(i64::from(o.num) * i64::from(self.den))?);
            let num = int(if add { uvp + upv } else { uvp - upv })?;
            return Ok(Fraction {
                num,
                den: mul_pos(self.den, o.den)?,
            });
        }
        let uvp = i128::from(self.num) * i128::from(o.den / d1);
        let upv = i128::from(o.num) * i128::from(self.den / d1);
        let t = if add { uvp + upv } else { uvp - upv };
        let t_mod_d1 = i32::try_from(t.rem_euclid(i128::from(d1))).map_err(|_| Overflow)?;
        let d2 = if t_mod_d1 == 0 {
            d1
        } else {
            gcd(t_mod_d1, d1)?
        };
        // `w.bitLength() > 31`.
        let num = i32::try_from(t / i128::from(d2)).map_err(|_| Overflow)?;
        Ok(Fraction {
            num,
            den: mul_pos(self.den / d1, o.den / d2)?,
        })
    }

    /// `multiplyBy(o)`.
    pub fn checked_mul(self, o: Fraction) -> Calc<Fraction> {
        if self.num == 0 || o.num == 0 {
            return Ok(Fraction::ZERO);
        }
        let d1 = gcd(self.num, o.den)?;
        let d2 = gcd(o.num, self.den)?;
        Fraction::reduced(
            int(i64::from(self.num / d1) * i64::from(o.num / d2))?,
            mul_pos(self.den / d2, o.den / d1)?,
        )
    }

    /// `divideBy(o)`: `multiplyBy(o.invert())`.
    pub fn checked_div(self, o: Fraction) -> Calc<Fraction> {
        if o.num == 0 || o.num == i32::MIN {
            return Err(Overflow);
        }
        let inverted = if o.num < 0 {
            Fraction {
                num: -o.den,
                den: -o.num,
            }
        } else {
            Fraction {
                num: o.den,
                den: o.num,
            }
        };
        self.checked_mul(inverted)
    }

    /// `getStackedWeight`: `multiplyBy(getFraction(count, 1))`.
    fn times(self, count: i32) -> Calc<Fraction> {
        self.checked_mul(Fraction::new(count, 1)?)
    }

    /// `compareTo(ONE) >= 0`.
    #[inline]
    pub fn is_full(self) -> bool {
        self.num >= self.den
    }

    /// `compareTo(ONE) > 0`.
    #[inline]
    fn over_one(self) -> bool {
        self.num > self.den
    }

    /// `max(ONE.subtract(weight).divideBy(itemWeight).intValue(), 0)`.
    fn max_amount(self, item_weight: Fraction) -> Calc<i32> {
        let q = Fraction::ONE.checked_sub(self)?.checked_div(item_weight)?;
        Ok((q.num / q.den).max(0))
    }
}

/// Whether the item is a bundle (its prototype has `bundle_contents`).
fn is_bundle_item(stack: &ItemStack) -> bool {
    let name = item::item_id(stack).name();
    name == names::item::BUNDLE || name.ends_with("_bundle")
}

/// `get(BUNDLE_CONTENTS) != null`.
pub fn has_contents(stack: &ItemStack) -> bool {
    !stack.is_empty()
        && (stack.component(ids::BUNDLE_CONTENTS).is_some()
            || (is_bundle_item(stack)
                && !stack
                    .patch()
                    .is_some_and(|p| p.is_removed(ids::BUNDLE_CONTENTS))))
}

/// The items of a bundle (`items()`), `None` without the component.
pub fn items(stack: &ItemStack) -> Option<Vec<ItemStack>> {
    if !has_contents(stack) {
        return None;
    }
    let Some(value) = stack.component(ids::BUNDLE_CONTENTS) else {
        return Some(Vec::new());
    };
    let mut r = Reader::new(value);
    let n = r.len_prefix("bundle contents", 1 << 16, 3).ok()?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(ItemStack::decode_template(&mut r).ok()?);
    }
    Some(out)
}

/// `set(BUNDLE_CONTENTS, contents)`: the default (empty) contents of a bundle item drop out of
/// the patch.
pub fn set_items(stack: &mut ItemStack, items: &[ItemStack]) {
    if items.is_empty() && is_bundle_item(stack) {
        let patch = stack.patch_mut();
        patch.unset(ids::BUNDLE_CONTENTS);
        patch.removed.retain(|&t| t != ids::BUNDLE_CONTENTS);
        return;
    }
    let mut out = Vec::new();
    write_len(&mut out, items.len());
    for s in items {
        s.encode_template(&mut out);
    }
    stack.set_component(ids::BUNDLE_CONTENTS, out.into_boxed_slice());
}

/// Why an item's bundle weight is unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WeightError {
    /// `DataResult.error`: the nested contents weigh too much to compute.
    Invalid,
    /// An `ArithmeticException` outside `computeContentWeight` (adding the nested bundle's
    /// own weight).
    Overflow,
}

/// `BundleContents.getWeight(item)`.
fn weight_of(stack: &ItemStack, depth: u32) -> Result<Fraction, WeightError> {
    if has_contents(stack) {
        if depth > 16 {
            return Err(WeightError::Invalid);
        }
        let items = items(stack).ok_or(WeightError::Invalid)?;
        let nested = content_weight(&items, depth + 1).ok_or(WeightError::Invalid)?;
        let own = Fraction::new(1, 16).map_err(|_| WeightError::Overflow)?;
        return nested.checked_add(own).map_err(|_| WeightError::Overflow);
    }
    let bees = stack
        .component(ids::BEES)
        .and_then(|v| Reader::new(v).varint().ok())
        .is_some_and(|n| n > 0);
    if bees {
        return Ok(Fraction::ONE);
    }
    Fraction::new(1, item::max_stack_size(stack)).map_err(|_| WeightError::Overflow)
}

/// `BundleContents.getWeight(item)` of one item.
#[inline]
pub fn item_weight(stack: &ItemStack) -> Option<Fraction> {
    weight_of(stack, 0).ok()
}

/// `computeContentWeight`: `None` for `Excessive total bundle weight` (any overflow).
fn content_weight(items: &[ItemStack], depth: u32) -> Option<Fraction> {
    let mut w = Fraction::ZERO;
    for s in items {
        let stacked = weight_of(s, depth).ok()?.times(s.count).ok()?;
        w = w.checked_add(stacked).ok()?;
    }
    Some(w)
}

/// The weight of a bundle's contents, `ONE` on an error (`getWeightSafe`).
#[inline]
pub fn weight(stack: &ItemStack) -> Fraction {
    items(stack)
        .and_then(|i| content_weight(&i, 0))
        .unwrap_or(Fraction::ONE)
}

/// `getWeightWithAddedItems`: the weight with `stack` added, `None` when it does not fit
/// (no bundle item, an invalid weight, more than one bundle).
fn weight_with_added(weight: Fraction, stack: &ItemStack) -> Calc<Option<Fraction>> {
    if !can_be_in_bundle(stack) {
        return Ok(None);
    }
    let w = match weight_of(stack, 0) {
        Ok(w) => w,
        Err(WeightError::Invalid) => return Ok(None),
        Err(WeightError::Overflow) => return Err(Overflow),
    };
    let new = weight.checked_add(w.times(stack.count)?)?;
    Ok((!new.over_one()).then_some(new))
}

/// `canItemBeInBundle`: not empty and not a shulker box (`canFitInsideContainerItems`).
#[inline]
pub fn can_be_in_bundle(stack: &ItemStack) -> bool {
    !stack.is_empty()
        && !item::item_id(stack)
            .block()
            .is_some_and(|b| b.info().kind == BlockKind::ShulkerBoxBlock)
}

/// A key of a bundle's contents, to find the bundle a selection belongs to.
pub fn key(stack: &ItemStack) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    stack.item.hash(&mut h);
    stack.component(ids::BUNDLE_CONTENTS).hash(&mut h);
    h.finish()
}

/// `BundleContents.Mutable`.
#[derive(Clone, Debug)]
pub struct Contents {
    /// The stacks, newest first.
    pub items: Vec<ItemStack>,
    weight: Fraction,
    /// `selectedItem` (`-1`: none).
    pub selected: i32,
    /// `needsFlattening`: a slot was set, so empty and identical stacks merge when stored.
    needs_flattening: bool,
}

impl Contents {
    /// `new BundleContents.Mutable()`: no stacks.
    pub fn empty() -> Contents {
        Contents {
            items: Vec::new(),
            weight: Fraction::ZERO,
            selected: -1,
            needs_flattening: false,
        }
    }

    /// `asMutable()` of a stack with the bundle selection `selection` of its player.
    pub fn of(stack: &ItemStack, selection: Option<(u64, i32)>) -> Option<Contents> {
        let items = items(stack)?;
        let selected = selection
            .filter(|(k, _)| *k == key(stack))
            .map_or(-1, |(_, i)| i);
        Some(match content_weight(&items, 0) {
            Some(weight) => Contents {
                items,
                weight,
                selected,
                needs_flattening: false,
            },
            // An invalid weight gives an empty mutable copy.
            None => Contents::empty(),
        })
    }

    /// `asMutable()` for an edit of the slots (`ContainerComponentManipulator`): the default
    /// (empty) contents without the component, `None` when the stored contents have no valid
    /// weight. Vanilla would start such an edit empty and drop the stored items; they are
    /// kept instead.
    pub fn for_edit(stack: &ItemStack) -> Option<Contents> {
        let Some(items) = items(stack) else {
            return Some(Contents::empty());
        };
        let weight = content_weight(&items, 0)?;
        Some(Contents {
            items,
            weight,
            selected: -1,
            needs_flattening: false,
        })
    }

    /// Writes the contents back to `stack` (`toImmutable` + `set`); the selection to keep.
    #[inline]
    pub fn store(&mut self, stack: &mut ItemStack) -> Option<(u64, i32)> {
        self.merge_identical_stacks();
        set_items(stack, &self.items);
        (self.selected >= 0).then(|| (key(stack), self.selected))
    }

    fn out_of_bounds(&self, i: i32) -> bool {
        usize::try_from(i).map_or(true, |i| i >= self.items.len())
    }

    /// `toggleSelectedItem`.
    pub fn toggle_selected(&mut self, i: i32) {
        self.selected = if self.selected != i && !self.out_of_bounds(i) {
            i
        } else {
            -1
        };
    }

    /// `getMaxAmountToAdd(weight)`; 0 where Vanilla's fraction overflows.
    #[inline]
    pub fn max_amount(&self, item_weight: Fraction) -> i32 {
        self.weight.max_amount(item_weight).unwrap_or(0)
    }

    /// `tryInsert`: moves what fits from `stack` to the front; the number moved. An overflow
    /// moves nothing.
    #[inline]
    pub fn try_insert(&mut self, stack: &mut ItemStack) -> i32 {
        self.try_insert_checked(stack).unwrap_or(0)
    }

    /// `tryInsert`, failing where Vanilla throws; then neither `self` nor `stack` changed.
    pub fn try_insert_checked(&mut self, stack: &mut ItemStack) -> Result<i32, Overflow> {
        if !can_be_in_bundle(stack) {
            return Ok(0);
        }
        let w = match weight_of(stack, 0) {
            Ok(w) => w,
            Err(WeightError::Invalid) => return Ok(0),
            Err(WeightError::Overflow) => return Err(Overflow),
        };
        let amount = stack.count.min(self.weight.max_amount(w)?);
        if amount <= 0 {
            return Ok(0);
        }
        self.weight = self.weight.checked_add(w.times(amount)?)?;
        let found = if item::is_stackable(stack) {
            self.items
                .iter()
                .position(|s| s.same_item_same_components(stack))
        } else {
            None
        };
        if let Some(i) = found {
            let old = self.items.remove(i);
            let merged = old.with_count(old.count.saturating_add(amount));
            stack.shrink(amount);
            self.items.insert(0, merged);
        } else {
            let part = stack.split(amount);
            self.items.insert(0, part);
        }
        Ok(amount)
    }

    /// `removeOne`: the selected stack (or the first), clearing the selection.
    pub fn remove_one(&mut self) -> Option<ItemStack> {
        if self.items.is_empty() {
            return None;
        }
        let i = if self.out_of_bounds(self.selected) {
            0
        } else {
            usize::try_from(self.selected).unwrap_or(0)
        };
        let stack = self.items.remove(i);
        if let Some(w) = stacked_weight(&stack).and_then(|w| self.weight.checked_sub(w).ok()) {
            self.weight = w;
        }
        self.toggle_selected(-1);
        Some(stack)
    }

    /// `setItem(slot, stack)` of a slot edit: whether the slot took `stack` (the bundle
    /// weighs at most one afterwards); an overflow fails before anything changed.
    pub fn set_slot(&mut self, slot: usize, stack: ItemStack) -> Result<bool, Overflow> {
        let Some(current) = self.items.get(slot) else {
            return Ok(false);
        };
        let adjusted = if current.is_empty() {
            self.weight
        } else {
            self.weight
                .checked_sub(stacked_weight(current).ok_or(Overflow)?)?
        };
        let new = if stack.is_empty() {
            Some(adjusted)
        } else {
            weight_with_added(adjusted, &stack)?
        };
        let (Some(new), Some(target)) = (new, self.items.get_mut(slot)) else {
            return Ok(false);
        };
        *target = stack;
        self.weight = new;
        self.needs_flattening = true;
        Ok(true)
    }

    /// The weight check of `addSlotWithItem` for the provider's next non-empty stack:
    /// whether it fits as a new slot.
    pub fn fits_new_slot(&self, stack: &ItemStack) -> Result<bool, Overflow> {
        Ok(weight_with_added(self.weight, stack)?.is_some())
    }

    /// `addSlotWithItem` after [`Self::fits_new_slot`]: appends `stack`.
    pub fn add_slot(&mut self, stack: ItemStack) -> Result<(), Overflow> {
        let new = weight_with_added(self.weight, &stack)?.ok_or(Overflow)?;
        self.items.push(stack);
        self.weight = new;
        self.needs_flattening = true;
        Ok(())
    }

    /// `canInsertNewSlots`: the contents weigh less than one bundle.
    #[inline]
    pub fn can_insert_new_slots(&self) -> bool {
        !self.weight.is_full()
    }

    /// `mergeIdenticalStacks`: after a slot edit, empty stacks drop out and each stack joins
    /// a later identical one.
    fn merge_identical_stacks(&mut self) {
        if !self.needs_flattening {
            return;
        }
        let mut index = 0;
        while index < self.items.len() {
            let stack = &self.items[index];
            if stack.is_empty() {
                self.items.remove(index);
                continue;
            }
            let later = if item::is_stackable(stack) {
                self.items[index + 1..]
                    .iter()
                    .position(|s| s.same_item_same_components(stack))
            } else {
                None
            };
            if let Some(offset) = later {
                let target = index + 1 + offset;
                let merged = self.items[index]
                    .count
                    .saturating_add(self.items[target].count);
                self.items[target] = self.items[index].with_count(merged);
                self.items.remove(index);
                continue;
            }
            index += 1;
        }
        self.needs_flattening = false;
    }
}

/// `getStackedWeight(stack)`: its weight times its count.
fn stacked_weight(stack: &ItemStack) -> Option<Fraction> {
    weight_of(stack, 0).ok()?.times(stack.count).ok()
}

/// A bundle sound of a menu click (`playInsertSound`, …), played for the players around.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// `BUNDLE_INSERT`, volume 0.8, pitch 0.8–1.2.
    Insert,
    /// `BUNDLE_INSERT_FAIL`, volume 1, pitch 1.
    InsertFail,
    /// `BUNDLE_REMOVE_ONE`, volume 0.8, pitch 0.8–1.2.
    RemoveOne,
}

impl Sound {
    /// Sound event name, volume and whether the pitch is random.
    pub fn params(self) -> (&'static str, f32, bool) {
        match self {
            Sound::Insert => (names::sound_event::ITEM_BUNDLE_INSERT, 0.8, true),
            Sound::InsertFail => (names::sound_event::ITEM_BUNDLE_INSERT_FAIL, 1.0, false),
            Sound::RemoveOne => (names::sound_event::ITEM_BUNDLE_REMOVE_ONE, 0.8, true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack(name: &str, count: i32) -> ItemStack {
        ItemStack::new(
            hybrid_data::registry::ITEM.id(name).expect("item"),
            count,
        )
    }

    #[test]
    fn a_bundle_holds_one_stack_worth() {
        let mut bundle = stack("minecraft:bundle", 1);
        let mut c = Contents::of(&bundle, None).expect("bundle");
        let mut dirt = stack("minecraft:dirt", 64);
        assert_eq!(c.try_insert(&mut dirt), 64);
        let mut more = stack("minecraft:dirt", 1);
        assert_eq!(c.try_insert(&mut more), 0);
        c.store(&mut bundle);
        assert!(weight(&bundle).is_full());
        let mut c = Contents::of(&bundle, None).expect("bundle");
        let out = c.remove_one().expect("stack");
        assert_eq!(out.count, 64);
        c.store(&mut bundle);
        assert!(bundle.component(ids::BUNDLE_CONTENTS).is_none());
    }

    #[test]
    fn insert_merges_and_moves_to_front() {
        let mut c = Contents::of(&stack("minecraft:bundle", 1), None).expect("bundle");
        c.try_insert(&mut stack("minecraft:dirt", 4));
        c.try_insert(&mut stack("minecraft:stone", 4));
        c.try_insert(&mut stack("minecraft:dirt", 4));
        assert_eq!(c.items.len(), 2);
        assert_eq!(c.items[0].count, 8);
        c.toggle_selected(1);
        let out = c.remove_one().expect("stack");
        assert_eq!(item::item_id(&out).name(), "minecraft:stone");
        assert_eq!(c.selected, -1);
    }

    #[test]
    fn shulker_boxes_do_not_fit() {
        let mut c = Contents::of(&stack("minecraft:bundle", 1), None).expect("bundle");
        assert_eq!(c.try_insert(&mut stack("minecraft:shulker_box", 1)), 0);
    }

    /// A stone with its own `max_stack_size`.
    fn stone(max: i32) -> ItemStack {
        let mut s = stack("minecraft:stone", 1);
        let mut v = Vec::new();
        hybrid_protocol::codec::write_varint(&mut v, max);
        s.set_component(ids::MAX_STACK_SIZE, v.into_boxed_slice());
        s
    }

    fn bundle_of(items: &[ItemStack]) -> ItemStack {
        let mut b = stack("minecraft:bundle", 1);
        set_items(&mut b, items);
        b
    }

    fn sizes(sizes: &[i32]) -> Vec<ItemStack> {
        sizes.iter().map(|&n| stone(n)).collect()
    }

    // Vanilla 26.4 measured: [61,59,53,47,43] weighs 37294369/385499687, one more stone of
    // 41 overflows the 32-bit fraction (`computeContentWeight` error, `mul`, `mulPos`).
    #[test]
    fn weights_overflow_like_vanilla_fractions() {
        let a = sizes(&[61, 59, 53, 47, 43]);
        assert_eq!(
            content_weight(&a, 0),
            Some(Fraction {
                num: 37_294_369,
                den: 385_499_687
            })
        );
        assert_eq!(content_weight(&sizes(&[61, 59, 53, 47, 43, 41]), 0), None);
        let nested = [
            bundle_of(&sizes(&[61])),
            stone(59),
            stone(53),
            stone(47),
            stone(43),
        ];
        assert_eq!(content_weight(&nested, 0), None);

        // Appending: `getWeightWithAddedItems` throws before the provider is taken from.
        let c = Contents::for_edit(&bundle_of(&a)).expect("valid");
        assert_eq!(c.fits_new_slot(&stone(41)), Err(Overflow));
        let inner = Contents::for_edit(&bundle_of(&nested[..4])).expect("valid");
        assert_eq!(inner.fits_new_slot(&stone(43)), Err(Overflow));
        assert!(Contents::for_edit(&bundle_of(&nested)).is_none());
        let control = Contents::for_edit(&bundle_of(&a[..4])).expect("valid");
        assert_eq!(control.fits_new_slot(&stone(43)), Ok(true));

        // Replacing the first of [61,61,59,53,47,43] with 41 throws; nothing changes.
        let mut z = sizes(&[61]);
        z.extend(a.iter().cloned());
        let mut c = Contents::for_edit(&bundle_of(&z)).expect("valid");
        assert_eq!(c.set_slot(0, stone(41)), Err(Overflow));
        assert_eq!(c.items, z);

        // Loot (`copyWithContents`): `tryInsert` throws on the sixth stack.
        let mut loot = Contents::empty();
        let mut results: Vec<_> = sizes(&[61, 59, 53, 47, 43, 41])
            .into_iter()
            .map(|mut s| loot.try_insert_checked(&mut s))
            .collect();
        assert_eq!(results.pop(), Some(Err(Overflow)));
        assert!(results.iter().all(|r| *r == Ok(1)));
    }

    // A replacement that would overfill the bundle is refused and keeps every stack; a
    // fitting one keeps the order of the others.
    #[test]
    fn slot_edits_keep_the_other_stacks() {
        let dirt = |n| stack("minecraft:dirt", n);
        let full = [dirt(1), stack("minecraft:stone", 63)];
        let mut c = Contents::for_edit(&bundle_of(&full)).expect("valid");
        assert_eq!(c.set_slot(0, dirt(2)), Ok(false));
        let mut b = bundle_of(&full);
        c.store(&mut b);
        assert_eq!(items(&b).expect("bundle"), full);

        let mut c = Contents::for_edit(&bundle_of(&full)).expect("valid");
        assert_eq!(c.set_slot(0, stack("minecraft:stone", 1)), Ok(true));
        c.store(&mut b);
        assert_eq!(items(&b).expect("bundle"), [stack("minecraft:stone", 64)]);

        // 14 stones of coprime sizes have no valid weight: an edit leaves them alone.
        let many = sizes(&[61, 59, 53, 47, 43, 41, 37, 31, 29, 23, 19, 17, 13, 11]);
        assert!(Contents::for_edit(&bundle_of(&many)).is_none());
    }
}
