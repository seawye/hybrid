//! Slot sources (`SlotSource`, the `minecraft:slot_source` registry and inline definitions) of
//! `/item` and `execute if items`: `group`, `filtered`, `limit_slots`, `slot_range`,
//! `contents` and `empty`, provided in the `command_slot_source` context (`ORIGIN`,
//! `CONTAINER` = the accessor's entity or block, `THIS_ENTITY` = the source's entity).
//!
//! The slot collections are walked as Vanilla's `SlotCollection`s: reading copies, replacing
//! with an item provider and modifying through a `SlotSelector` that filters and counts
//! (`limit_slots` shares the command's count, like `TrackingSelector.limit`).

use hybrid_data::names;
use std::cell::Cell;
use std::rc::Rc;

use serde_json::{Map, Value};
use hybrid_data::registry::{HolderSetRef, qualify};
use hybrid_game::advancements::predicate::ItemPredicate;
use hybrid_game::block::ContainerRef;
use hybrid_game::item::ItemStack;
use hybrid_protocol::components::ids;
use hybrid_world::entity::EntityId;

use hybrid_item::bundle::Contents;

use super::items::{EntitySlot, entity_slot, slot_get, slot_set, slot_set_in_place};
use super::{CommandError, Env};

/// The deepest chain of slot source references followed (Vanilla rejects cycles).
const MAX_DEPTH: u32 = 32;

/// A parsed slot source.
#[derive(Debug)]
pub enum Src {
    Group(Vec<Src>),
    Filtered(Box<Src>, Box<ItemPredicate>),
    Limit(Box<Src>, usize),
    Range(RangeSource, Vec<i32>),
    Contents(Box<Src>, u16),
    Empty,
}

/// The `source` of `slot_range`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeSource {
    /// `container`: the accessor's entity or block.
    Container,
    /// `this`: the command source's entity.
    This,
    /// A parameter the command context does not have.
    Absent,
}

/// Parses a slot source holder (`SlotSources.CODEC`): an id, a typed object or a list (an
/// inline `group`).
pub fn parse(v: &Value, loot: &hybrid_game::loot::LootTables) -> Result<Src, String> {
    holder(v, loot, 0)
}

fn holder(v: &Value, loot: &hybrid_game::loot::LootTables, depth: u32) -> Result<Src, String> {
    if depth > MAX_DEPTH {
        return Err("slot sources nested too deep".to_owned());
    }
    match v {
        Value::String(id) => reference(id, loot, depth),
        Value::Array(_) => Ok(Src::Group(holder_set(v, loot, depth)?)),
        Value::Object(o) => typed(o, loot, depth),
        other => Err(format!("not a slot source: {other}")),
    }
}

fn reference(id: &str, loot: &hybrid_game::loot::LootTables, depth: u32) -> Result<Src, String> {
    let id = qualify(id);
    let json = loot
        .slot_source(&id)
        .ok_or_else(|| format!("unknown slot source {id}"))?;
    holder(json, loot, depth + 1)
}

/// `SlotSources.LIST_CODEC`: `#tag`, one element or a list (ids or typed objects).
fn holder_set(
    v: &Value,
    loot: &hybrid_game::loot::LootTables,
    depth: u32,
) -> Result<Vec<Src>, String> {
    if let Some(HolderSetRef::Tag(tag)) = v.as_str().map(HolderSetRef::parse) {
        let entries = loot.slot_source_tag(&tag).unwrap_or_default();
        return entries
            .iter()
            .map(|id| reference(id, loot, depth))
            .collect();
    }
    let items: Vec<&Value> = match v {
        Value::Array(a) => a.iter().collect(),
        other => vec![other],
    };
    items
        .into_iter()
        .map(|e| match e {
            Value::String(id) => reference(id, loot, depth),
            Value::Object(o) => typed(o, loot, depth),
            other => Err(format!("not a slot source: {other}")),
        })
        .collect()
}

fn typed(
    o: &Map<String, Value>,
    loot: &hybrid_game::loot::LootTables,
    depth: u32,
) -> Result<Src, String> {
    let field = |k: &str| o.get(k).ok_or_else(|| format!("missing field `{k}`"));
    let ty = qualify(field("type")?.as_str().ok_or("`type` is not a string")?);
    let inner = || holder(field("slot_source")?, loot, depth + 1).map(Box::new);
    Ok(match &*ty {
        names::slot_source_type::GROUP => Src::Group(holder_set(field("terms")?, loot, depth + 1)?),
        names::slot_source_type::FILTERED => Src::Filtered(
            inner()?,
            Box::new(ItemPredicate::parse(field("item_filter")?)?),
        ),
        names::slot_source_type::LIMIT_SLOTS => {
            let limit = field("limit")?
                .as_i64()
                .filter(|l| *l > 0)
                .ok_or("`limit` is not a positive int")?;
            Src::Limit(inner()?, usize::try_from(limit).unwrap_or(usize::MAX))
        }
        names::slot_source_type::SLOT_RANGE => {
            let source = match o.get("source").and_then(Value::as_str) {
                None | Some("container") => RangeSource::Container,
                Some("this") => RangeSource::This,
                Some(
                    "attacker" | "direct_attacker" | "attacking_player" | "target_entity"
                    | "interacting_entity" | "block_entity",
                ) => RangeSource::Absent,
                Some(other) => return Err(format!("unknown slot source {other}")),
            };
            let name = field("slots")?.as_str().ok_or("`slots` is not a string")?;
            let slots = hybrid_command::slot_range(name)
                .ok_or_else(|| format!("unknown slot range {name}"))?;
            Src::Range(source, slots)
        }
        names::slot_source_type::CONTENTS => Src::Contents(
            inner()?,
            hybrid_game::loot::container_component(field("component")?)?,
        ),
        names::slot_source_type::EMPTY => Src::Empty,
        other => return Err(format!("unknown slot source type {other}")),
    })
}

/// A `SlotProvider`: an entity or a block container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holder {
    Entity(EntityId),
    Block(ContainerRef),
}

/// One slot of a holder.
#[derive(Debug, Clone, Copy)]
enum Leaf {
    Entity(EntityId, EntitySlot),
    Block(ContainerRef, usize),
}

/// The context of one provision: the accessor (`CONTAINER`) and the source's entity, with
/// the holders whose slots changed.
#[derive(Debug)]
pub struct Ctx {
    pub container: Holder,
    pub this: Option<EntityId>,
    touched: Vec<Holder>,
}

impl Ctx {
    pub fn new(container: Holder, this: Option<EntityId>) -> Ctx {
        Ctx {
            container,
            this,
            touched: Vec::new(),
        }
    }

    /// Sends what changed: the inventories of the entities, `setChanged` of the blocks.
    pub fn finish(self, env: &mut Env<'_>) {
        for h in self.touched {
            match h {
                Holder::Entity(id) => super::items::sync_inventory(&mut env.level.entities, id),
                Holder::Block(c) => c.set_changed(env.level),
            }
        }
    }
}

/// `SlotSelector`: filters, and the count of selected slots with its limit (one counter
/// shared down the chain).
#[derive(Debug, Clone)]
pub struct Selector<'p> {
    non_empty: bool,
    filters: Vec<&'p ItemPredicate>,
    track: Option<(usize, Rc<Cell<usize>>)>,
}

impl<'p> Selector<'p> {
    /// `SlotSelector.tracking(ANY_SLOT | NON_EMPTY_SLOTS, selectedCount)`.
    pub fn tracking(non_empty: bool) -> Selector<'p> {
        Selector {
            non_empty,
            filters: Vec::new(),
            track: Some((usize::MAX, Rc::new(Cell::new(0)))),
        }
    }

    /// `ANY_SLOT`.
    fn any() -> Selector<'p> {
        Selector {
            non_empty: false,
            filters: Vec::new(),
            track: None,
        }
    }

    /// The number of slots selected so far.
    pub fn selected(&self) -> usize {
        self.track.as_ref().map_or(0, |(_, c)| c.get())
    }

    fn filter(&self, p: &'p ItemPredicate) -> Selector<'p> {
        let mut s = self.clone();
        s.filters.push(p);
        s
    }

    fn limit(&self, limit: usize) -> Selector<'p> {
        let mut s = self.clone();
        s.track = match &self.track {
            Some((l, c)) if limit < *l => Some((limit, Rc::clone(c))),
            Some(t) => Some(t.clone()),
            None => Some((limit, Rc::new(Cell::new(0)))),
        };
        s
    }

    fn try_select(&self, env: &Env<'_>, stack: &ItemStack) -> bool {
        let test = || {
            (!self.non_empty || !stack.is_empty())
                && self.filters.iter().all(|p| item_matches(env, p, stack))
        };
        match &self.track {
            Some((limit, count)) => {
                if count.get() < *limit && test() {
                    count.set(count.get() + 1);
                    true
                } else {
                    false
                }
            }
            None => test(),
        }
    }
}

fn item_matches(env: &Env<'_>, p: &ItemPredicate, stack: &ItemStack) -> bool {
    let level = &*env.level;
    crate::loot_world(env.frame.loot(), level, &level.entities, None, |w| {
        w.item_matches(p, stack)
    })
}

/// `ItemProvider`: what `replaceSlotItems` puts into the slots.
pub trait Supply {
    fn has_next(&self) -> bool;
    fn next(&mut self) -> ItemStack;
    /// `peek`: the stack `next` gives next.
    fn peek(&self) -> ItemStack;
    /// `findNextNonEmpty`: skips empty stacks; whether a non-empty one comes next.
    fn find_next_non_empty(&mut self) -> bool;
}

/// The slots of a range on a holder (`getSlotsFromRange`: the ones it has).
fn leaves(env: &Env<'_>, holder: Holder, slots: &[i32]) -> Vec<Leaf> {
    match holder {
        Holder::Entity(id) => slots
            .iter()
            .filter_map(|&i| entity_slot(&env.level.entities, id, i))
            .map(|s| Leaf::Entity(id, s))
            .collect(),
        Holder::Block(c) => {
            let size = c.size(env.level);
            slots
                .iter()
                .filter_map(|&i| usize::try_from(i).ok().filter(|&i| i < size))
                .map(|i| Leaf::Block(c, i))
                .collect()
        }
    }
}

fn range_holder(ctx: &Ctx, source: RangeSource) -> Option<Holder> {
    match source {
        RangeSource::Container => Some(ctx.container),
        RangeSource::This => ctx.this.map(Holder::Entity),
        RangeSource::Absent => None,
    }
}

fn leaf_get(env: &Env<'_>, leaf: Leaf) -> ItemStack {
    match leaf {
        Leaf::Entity(id, s) => slot_get(&env.level.entities, id, s),
        Leaf::Block(c, i) => c.get(env.level, i),
    }
}

fn leaf_set(env: &mut Env<'_>, ctx: &mut Ctx, leaf: Leaf, stack: ItemStack) -> bool {
    leaf_write(env, ctx, leaf, stack, false)
}

/// `SlotAccess.set` of a holder's slot; `in_place`: the slot's own stack after an edit of
/// its contents, which every slot keeps.
fn leaf_write(
    env: &mut Env<'_>,
    ctx: &mut Ctx,
    leaf: Leaf,
    stack: ItemStack,
    in_place: bool,
) -> bool {
    let (holder, ok) = match leaf {
        Leaf::Entity(id, s) => {
            let ok = if in_place {
                slot_set_in_place(env.level, id, s, stack)
            } else {
                slot_set(env.level, id, s, stack)
            };
            (Holder::Entity(id), ok)
        }
        Leaf::Block(c, i) => {
            // `BaseContainerBlockEntity.setItem`: `limitSize(getMaxStackSize(stack))`.
            let mut stack = stack;
            let max = hybrid_game::item::max_stack_size(&stack);
            if stack.count > max {
                stack.count = max;
            }
            c.set(env.level, i, stack);
            (Holder::Block(c), true)
        }
    };
    if ok && !ctx.touched.contains(&holder) {
        ctx.touched.push(holder);
    }
    ok
}

/// `SlotCollection.itemCopies`.
pub fn copies(env: &Env<'_>, ctx: &Ctx, src: &Src) -> Vec<ItemStack> {
    match src {
        Src::Empty => Vec::new(),
        Src::Group(terms) => terms.iter().flat_map(|t| copies(env, ctx, t)).collect(),
        Src::Filtered(inner, p) => copies(env, ctx, inner)
            .into_iter()
            .filter(|s| item_matches(env, p, s))
            .collect(),
        Src::Limit(inner, n) => copies(env, ctx, inner).into_iter().take(*n).collect(),
        Src::Range(source, slots) => match range_holder(ctx, *source) {
            Some(h) => leaves(env, h, slots)
                .into_iter()
                .map(|l| leaf_get(env, l))
                .collect(),
            None => Vec::new(),
        },
        // `ComponentSlotCollection.itemCopies`: nothing without the component.
        Src::Contents(inner, component) => copies(env, ctx, inner)
            .iter()
            .flat_map(|s| {
                hybrid_game::loot::container_contents(s, *component).unwrap_or_default()
            })
            .collect(),
    }
}

/// A slot handed to `modifySlots`' consumer.
enum Access<'a> {
    Leaf(Leaf),
    /// A slot of a container component being edited.
    Item(&'a mut Mutable, usize),
}

/// The error of an edit Vanilla fails with an `ArithmeticException`: a bundle weight that
/// overflows its 32-bit fraction. What the failing edit touched stays unchanged.
fn overflow(_: hybrid_item::bundle::Overflow) -> CommandError {
    CommandError::new("command.failed", vec![])
}

/// `SlotCollection.replaceSlotItems(items, selector)`: the slots that got an item.
pub fn replace(
    env: &mut Env<'_>,
    ctx: &mut Ctx,
    src: &Src,
    items: &mut dyn Supply,
    sel: &Selector<'_>,
) -> Result<usize, CommandError> {
    match src {
        Src::Empty => Ok(0),
        Src::Group(terms) => {
            let mut count = 0;
            for t in terms {
                count += replace(env, ctx, t, items, sel)?;
            }
            Ok(count)
        }
        Src::Filtered(inner, p) => replace(env, ctx, inner, items, &sel.filter(p)),
        Src::Limit(inner, n) => replace(env, ctx, inner, items, &sel.limit(*n)),
        Src::Range(source, slots) => {
            let Some(h) = range_holder(ctx, *source) else {
                return Ok(0);
            };
            let mut count = 0;
            for leaf in leaves(env, h, slots) {
                if !items.has_next() {
                    break;
                }
                let current = leaf_get(env, leaf);
                if sel.try_select(env, &current) && leaf_set(env, ctx, leaf, items.next()) {
                    count += 1;
                }
            }
            Ok(count)
        }
        // `FlatMapped.replaceSlotItems`: every slot of the inner collection, its component's
        // slots replaced with the same items and selector. Vanilla edits the slot's live
        // stack; a replacement counts once the edited stack is back in its slot.
        Src::Contents(inner, component) => modify(
            env,
            ctx,
            inner,
            &Selector::any(),
            &mut |env, ctx, access| {
                let mut stack = get(env, access);
                match replace_component(env, &mut stack, *component, items, sel)? {
                    Some(n) if put_back(env, ctx, access, stack) => Ok(n),
                    _ => Ok(0),
                }
            },
        ),
    }
}

/// `SlotCollection.modifySlots(consumer, selector)`; the slots the consumer set, counted
/// once every enclosing stack is back in its slot. The first failure stops the walk.
fn modify(
    env: &mut Env<'_>,
    ctx: &mut Ctx,
    src: &Src,
    sel: &Selector<'_>,
    visit: &mut dyn FnMut(&mut Env<'_>, &mut Ctx, &mut Access<'_>) -> Result<usize, CommandError>,
) -> Result<usize, CommandError> {
    match src {
        Src::Empty => Ok(0),
        Src::Group(terms) => {
            let mut count = 0;
            for t in terms {
                count += modify(env, ctx, t, sel, visit)?;
            }
            Ok(count)
        }
        Src::Filtered(inner, p) => modify(env, ctx, inner, &sel.filter(p), visit),
        Src::Limit(inner, n) => modify(env, ctx, inner, &sel.limit(*n), visit),
        Src::Range(source, slots) => {
            let Some(h) = range_holder(ctx, *source) else {
                return Ok(0);
            };
            let mut count = 0;
            for leaf in leaves(env, h, slots) {
                let current = leaf_get(env, leaf);
                if sel.try_select(env, &current) {
                    count += visit(env, ctx, &mut Access::Leaf(leaf))?;
                }
            }
            Ok(count)
        }
        // `ComponentSlotCollection.modifySlots` on the live stack of every inner slot:
        // `getOrDefault(type, empty)` edited, then set (also when it was absent).
        Src::Contents(inner, component) => modify(
            env,
            ctx,
            inner,
            &Selector::any(),
            &mut |env, ctx, access| {
                let mut stack = get(env, access);
                let Some(mut contents) = Mutable::of(&stack, *component) else {
                    return Ok(0);
                };
                let mut count = 0;
                for i in 0..contents.items().len() {
                    let selected = contents
                        .items()
                        .get(i)
                        .is_some_and(|s| sel.try_select(env, s));
                    if selected {
                        count += visit(env, ctx, &mut Access::Item(&mut contents, i))?;
                    }
                }
                contents.store(&mut stack, *component)?;
                Ok(if put_back(env, ctx, access, stack) {
                    count
                } else {
                    0
                })
            },
        ),
    }
}

fn get(env: &Env<'_>, access: &Access<'_>) -> ItemStack {
    match access {
        Access::Leaf(leaf) => leaf_get(env, *leaf),
        Access::Item(contents, i) => contents.items().get(*i).cloned().unwrap_or_default(),
    }
}

/// `SlotAccess.set`: whether the slot took `stack`.
fn set(
    env: &mut Env<'_>,
    ctx: &mut Ctx,
    access: &mut Access<'_>,
    stack: ItemStack,
) -> Result<bool, CommandError> {
    match access {
        Access::Leaf(leaf) => Ok(leaf_set(env, ctx, *leaf, stack)),
        Access::Item(contents, i) => contents.set(*i, stack),
    }
}

/// Puts back the slot's own stack after an edit of its contents, as Vanilla changes the
/// live stack: no slot restriction or bundle weight check applies.
fn put_back(env: &mut Env<'_>, ctx: &mut Ctx, access: &mut Access<'_>, stack: ItemStack) -> bool {
    match access {
        Access::Leaf(leaf) => leaf_write(env, ctx, *leaf, stack, true),
        Access::Item(contents, i) => match contents.items_mut().get_mut(*i) {
            Some(slot) => {
                *slot = stack;
                true
            }
            None => false,
        },
    }
}

/// `ContainerComponent.Mutable` of the container component being edited.
enum Mutable {
    /// `BundleContents.Mutable`: slots take what keeps the bundle at most full.
    Bundle(Contents),
    /// Containers (256 slots) and charged projectiles (1024): any stack.
    Plain(u16, Vec<ItemStack>),
}

impl Mutable {
    /// `getOrDefault(type, empty).asMutable()`; `None` for an empty slot (Vanilla would edit
    /// the shared empty stack) and for bundle contents without a valid weight (Vanilla edits
    /// them as empty and drops the stored items): those stay untouched.
    fn of(stack: &ItemStack, component: u16) -> Option<Mutable> {
        if stack.is_empty() {
            return None;
        }
        if component == ids::BUNDLE_CONTENTS {
            return Contents::for_edit(stack).map(Mutable::Bundle);
        }
        let items = hybrid_game::loot::container_contents(stack, component).unwrap_or_default();
        Some(Mutable::Plain(component, items))
    }

    fn items(&self) -> &[ItemStack] {
        match self {
            Mutable::Bundle(c) => &c.items,
            Mutable::Plain(_, items) => items,
        }
    }

    /// The stacks to edit in place (the consumer of `FlatMapped` changes the live stack).
    fn items_mut(&mut self) -> &mut [ItemStack] {
        match self {
            Mutable::Bundle(c) => &mut c.items,
            Mutable::Plain(_, items) => items,
        }
    }

    /// `setItem(slot, stack)`.
    fn set(&mut self, slot: usize, stack: ItemStack) -> Result<bool, CommandError> {
        match self {
            Mutable::Bundle(c) => c.set_slot(slot, stack).map_err(overflow),
            Mutable::Plain(_, items) => Ok(items.get_mut(slot).is_some_and(|s| {
                *s = stack;
                true
            })),
        }
    }

    /// `canInsertNewSlots`.
    fn can_insert_new_slots(&self) -> bool {
        match self {
            Mutable::Bundle(c) => c.can_insert_new_slots(),
            Mutable::Plain(ids::CHARGED_PROJECTILES, items) => items.len() < 1024,
            Mutable::Plain(_, items) => items.len() < 256,
        }
    }

    /// `addSlotWithItem`: whether a new slot took the provider's next stack (bundles and
    /// projectiles skip empty stacks, a bundle takes only what fits).
    fn add_slot(&mut self, items: &mut dyn Supply) -> Result<bool, CommandError> {
        match self {
            Mutable::Bundle(c) => {
                if !items.find_next_non_empty()
                    || !c.fits_new_slot(&items.peek()).map_err(overflow)?
                {
                    return Ok(false);
                }
                c.add_slot(items.next()).map_err(overflow)?;
                Ok(true)
            }
            Mutable::Plain(component, slots) => {
                if *component == ids::CHARGED_PROJECTILES && !items.find_next_non_empty() {
                    return Ok(false);
                }
                slots.push(items.next());
                Ok(true)
            }
        }
    }

    /// `set(type, toImmutable())` on `stack`.
    fn store(self, stack: &mut ItemStack, component: u16) -> Result<(), CommandError> {
        match self {
            Mutable::Bundle(mut c) => {
                c.store(stack);
                Ok(())
            }
            Mutable::Plain(_, items) => {
                hybrid_game::loot::set_container_contents(stack, component, items)
                    .map_err(overflow)
            }
        }
    }
}

/// `ComponentSlotCollection.replaceSlotItems`: the component's `Mutable` (growable up to its
/// size limit: 256 container slots, 1024 projectiles, a full bundle); `None` when the stack
/// stays as it was (bundle contents without a valid weight).
fn replace_component(
    env: &Env<'_>,
    stack: &mut ItemStack,
    component: u16,
    items: &mut dyn Supply,
    sel: &Selector<'_>,
) -> Result<Option<usize>, CommandError> {
    let Some(mut contents) = Mutable::of(stack, component) else {
        return Ok(None);
    };
    let mut count = 0;
    let mut i = 0;
    while i < contents.items().len() && items.has_next() {
        let selected = contents
            .items()
            .get(i)
            .is_some_and(|s| sel.try_select(env, s));
        if selected && contents.set(i, items.next())? {
            count += 1;
        }
        i += 1;
    }
    while items.has_next()
        && contents.can_insert_new_slots()
        && sel.try_select(env, &ItemStack::EMPTY)
        && contents.add_slot(items)?
    {
        count += 1;
    }
    contents.store(stack, component)?;
    Ok(Some(count))
}

/// `CountingModifier` through `modifySlots`: `f` on a copy of every selected stack, set back;
/// the number of slots set.
pub fn modify_with(
    env: &mut Env<'_>,
    ctx: &mut Ctx,
    src: &Src,
    sel: &Selector<'_>,
    f: &mut dyn FnMut(&mut Env<'_>, &ItemStack) -> Result<ItemStack, CommandError>,
) -> Result<usize, CommandError> {
    modify(env, ctx, src, sel, &mut |env, ctx, access| {
        let current = get(env, access);
        let result = f(env, &current)?;
        Ok(usize::from(set(env, ctx, access, result)?))
    })
}
