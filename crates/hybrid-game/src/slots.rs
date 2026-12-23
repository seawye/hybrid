//! Slot transfers, click handling and synchronisation shared by all menu kinds.

use std::hash::BuildHasher;
use std::sync::{Mutex, PoisonError};

use hybrid_protocol::packets::play::clientbound::{
    ContainerSetContent, ContainerSetData, ContainerSetSlot, SetCursorItem,
};
use hybrid_protocol::packets::play::serverbound::{ContainerInput, HashedStack};

use crate::item::{self, ItemStack};
use crate::sink::PacketSink;
use crate::state::inventory::Drop;

pub use crate::state::inventory::MenuSlots;
pub use crate::state::menu::{CONTAINER_MAX, ClickContext, MenuState};
use crate::state::menu::{ComponentHashes, Remote};

/// `AbstractContainerMenu.SLOT_CLICKED_OUTSIDE`.
pub const CLICKED_OUTSIDE: i16 = -999;

impl Remote {
    /// Whether the client view is `stack`; a client prediction needs
    /// [`MenuState::predicted_matches`].
    fn matches(&self, stack: &ItemStack) -> bool {
        match self {
            Remote::Placeholder | Remote::Hashed(_) => false,
            Remote::Stack(s) => item::matches(s, stack),
        }
    }
}

/// `HashedStack.matches`: a client prediction against a stack. Component values compare by
/// their hash (`HashedPatchMap.matches`).
fn hashed_matches(h: &HashedStack, stack: &ItemStack, hashes: &Mutex<ComponentHashes>) -> bool {
    let Some(h) = &h.item else {
        return stack.is_empty();
    };
    if stack.is_empty() || h.count != stack.count || h.item != i32::from(stack.item) {
        return false;
    }
    let Some(patch) = stack.patch() else {
        return h.added.is_empty() && h.removed.is_empty();
    };
    patch.added.len().saturating_add(patch.removed.len())
        == h.added.len().saturating_add(h.removed.len())
        && patch
            .removed
            .iter()
            .all(|t| h.removed.contains(&i32::from(*t)))
        && patch.added.iter().all(|(t, value)| {
            h.added
                .iter()
                .find(|(ht, _)| *ht == i32::from(*t))
                .is_some_and(|(_, expected)| {
                    let mut hashes = hashes.lock().unwrap_or_else(PoisonError::into_inner);
                    hashes.get(*t, value) == Some(*expected)
                })
        })
}

impl ComponentHashes {
    const MAX: usize = 256;

    /// The hash of a value; `None` for values without a persistent form.
    fn get(&mut self, type_id: u16, value: &[u8]) -> Option<i32> {
        let key = (
            type_id,
            value.len(),
            hybrid_base::hash::FxBuildHasher.hash_one(value),
        );
        if let Some(h) = self.by_value.get(&key) {
            return *h;
        }
        let h = hybrid_protocol::components_nbt::hash(
            type_id,
            value,
            &hybrid_protocol::item::InstalledRegistries,
        )
        .ok();
        if self.by_value.len() >= Self::MAX {
            self.by_value.clear();
        }
        self.by_value.insert(key, h);
        h
    }
}

impl MenuState {
    /// A menu with `slots` slots and `data` data slots.
    pub fn new(container_id: i32, slots: usize, data: usize) -> MenuState {
        MenuState {
            container_id,
            carried: ItemStack::EMPTY,
            state_id: 0,
            remote: vec![Remote::Placeholder; slots],
            remote_carried: Remote::Placeholder,
            remote_data: vec![0; data],
            quickcraft_status: 0,
            quickcraft_type: -1,
            quickcraft_slots: Vec::new(),
            quickcraft_cursor: None,
            suppress_remote: false,
            creative: false,
            sounds: Vec::new(),
            hashes: std::sync::Arc::default(),
        }
    }

    /// Whether the client's prediction for `slot` matches `stack`; a match becomes the
    /// client's known stack (`RemoteSlot.Synchronized.matches`).
    fn predicted_matches(&mut self, slot: usize, stack: &ItemStack) -> bool {
        let Some(Remote::Hashed(h)) = self.remote.get(slot) else {
            return false;
        };
        let matched = hashed_matches(h, stack, &self.hashes);
        if matched && let Some(r) = self.remote.get_mut(slot) {
            *r = Remote::Stack(stack.clone());
        }
        matched
    }

    /// The client's state id (`getStateId`).
    pub fn state_id(&self) -> i32 {
        self.state_id
    }

    /// `incrementStateId`.
    pub fn next_state_id(&mut self) -> i32 {
        self.state_id = (self.state_id + 1) & 32767;
        self.state_id
    }

    /// `setRemoteSlot`: the client knows `stack` in `slot`.
    pub fn set_remote(&mut self, slot: usize, stack: &ItemStack) {
        if let Some(r) = self.remote.get_mut(slot) {
            *r = Remote::Stack(stack.clone());
        }
    }

    /// Forgets what the client knows: the next [`broadcast_changes`] sends every slot, the
    /// carried stack and every data slot (a plugin cancelled what the client predicted).
    pub fn forget_remote(&mut self) {
        self.remote.fill(Remote::Placeholder);
        self.remote_carried = Remote::Placeholder;
        // No data slot holds this value, so each is sent again.
        self.remote_data.fill(i32::MIN);
    }

    /// `resetQuickCraft`.
    pub(crate) fn reset_quickcraft(&mut self) {
        self.quickcraft_status = 0;
        self.quickcraft_slots.clear();
        self.quickcraft_cursor = None;
    }

    /// `transferState(other)` for the player inventory slots both menus show: what the client
    /// knows of them carries over. `map` gives the slot of `other` for a slot of `self`.
    pub fn transfer_from(&mut self, other: &MenuState, map: impl Fn(usize) -> Option<usize>) {
        for (i, r) in self.remote.iter_mut().enumerate() {
            if let Some(o) = map(i).and_then(|o| other.remote.get(o)) {
                *r = o.clone();
            }
        }
    }
}

/// `Slot.setByPlayer(stack)` = `set`: the container's `setItem`, then `setChanged`.
pub fn set_by_player<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    slot: usize,
    stack: ItemStack,
) {
    let previous = s.item(slot).clone();
    set_by_player_from(data, s, slot, stack, &previous);
}

/// `Slot.setByPlayer(stack, previous)`.
pub fn set_by_player_from<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    slot: usize,
    stack: ItemStack,
    previous: &ItemStack,
) {
    s.before_set_by_player(slot, &stack, previous);
    s.set_item(data, slot, stack);
    s.set_changed(data, slot);
}

/// `Slot.allowModification`.
fn allow_modification<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &S,
    slot: usize,
) -> bool {
    s.may_pickup(data, slot) && s.may_place(data, slot, s.item(slot))
}

/// `Slot.tryRemove`.
pub fn try_remove<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    slot: usize,
    amount: i32,
    max_amount: i32,
) -> Option<ItemStack> {
    if !s.may_pickup(data, slot) {
        return None;
    }
    if !allow_modification(data, s, slot) && max_amount < s.item(slot).count {
        return None;
    }
    let removed = s.remove(data, slot, amount.min(max_amount));
    if removed.is_empty() {
        return None;
    }
    if s.item(slot).is_empty() {
        set_by_player_from(data, s, slot, ItemStack::EMPTY, &removed);
    }
    Some(removed)
}

/// `Slot.safeTake`.
pub fn safe_take<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    slot: usize,
    amount: i32,
    max_amount: i32,
    ctx: ClickContext,
    drops: &mut Vec<Drop>,
) -> ItemStack {
    match try_remove(data, s, slot, amount, max_amount) {
        Some(mut taken) => {
            s.on_take(data, slot, &mut taken, ctx, drops);
            taken
        }
        None => ItemStack::EMPTY,
    }
}

/// `Slot.safeInsert(input, amount)`: moves up to `amount` of `input` into the slot.
pub fn safe_insert<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    slot: usize,
    input: &mut ItemStack,
    amount: i32,
) {
    if input.is_empty() || !s.may_place(data, slot, input) {
        return;
    }
    let in_slot = s.item(slot).clone();
    let n = amount
        .min(input.count)
        .min(s.max_stack(slot, input).saturating_sub(in_slot.count));
    if n <= 0 {
        return;
    }
    if in_slot.is_empty() {
        let part = input.split(n);
        set_by_player(data, s, slot, part);
    } else if in_slot.same_item_same_components(input) {
        input.shrink(n);
        let grown = in_slot.with_count(in_slot.count.saturating_add(n));
        set_by_player(data, s, slot, grown);
    }
}

/// `moveItemStackTo(stack, start, end, backwards)`.
pub fn move_to<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    stack: &mut ItemStack,
    start: usize,
    end: usize,
    backwards: bool,
) -> bool {
    let mut changed = false;
    let end = end.min(s.slot_count());
    if start >= end {
        return false;
    }
    let order = |i: usize| if backwards { end - 1 - i } else { start + i };
    let n = end - start;
    if item::is_stackable(stack) {
        for i in 0..n {
            if stack.is_empty() {
                break;
            }
            let dest = order(i);
            let target = s.item(dest);
            if target.is_empty() || !target.same_item_same_components(stack) {
                continue;
            }
            let max = s.max_stack(dest, target);
            let count = target.count;
            let total = count.saturating_add(stack.count);
            if total <= max {
                stack.count = 0;
                *stack = ItemStack::EMPTY;
                if let Some(t) = s.item_mut(dest) {
                    t.count = total;
                }
                s.set_changed(data, dest);
                changed = true;
            } else if count < max {
                stack.shrink(max - count);
                if let Some(t) = s.item_mut(dest) {
                    t.count = max;
                }
                s.set_changed(data, dest);
                changed = true;
            }
        }
    }
    if !stack.is_empty() {
        for i in 0..n {
            let dest = order(i);
            if s.item(dest).is_empty() && s.may_place(data, dest, stack) {
                let max = s.max_stack(dest, stack);
                let part = stack.split(stack.count.min(max));
                set_by_player(data, s, dest, part);
                s.set_changed(data, dest);
                changed = true;
                break;
            }
        }
    }
    changed
}

/// The usual end of a `quickMoveStack`: the slot keeps the rest of `stack` (or is emptied);
/// returns the original stack if anything moved, else the empty stack (which ends the shift
/// click loop).
pub fn finish_quick_move<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    slot: usize,
    stack: ItemStack,
    original: &ItemStack,
    ctx: ClickContext,
    drops: &mut Vec<Drop>,
) -> ItemStack {
    finish_quick_move_taking(data, s, slot, stack, original, Taken::Rest, ctx, drops)
}

/// What `slot.onTake` of a `quickMoveStack` gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// The stack the slot keeps (`slot.onTake(player, stack)`, most menus).
    Rest,
    /// The slot's stack before the move (`slot.onTake(player, clicked)`, the brewing stand).
    Original,
}

/// [`finish_quick_move`] whose `onTake` gets `taken`.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn finish_quick_move_taking<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    slot: usize,
    stack: ItemStack,
    original: &ItemStack,
    taken: Taken,
    ctx: ClickContext,
    drops: &mut Vec<Drop>,
) -> ItemStack {
    let same_count = stack.count == original.count;
    if stack.is_empty() {
        set_by_player(data, s, slot, ItemStack::EMPTY);
    } else {
        // Vanilla changed the slot's stack in place: no `setItem`.
        if let Some(target) = s.item_mut(slot) {
            *target = stack.clone();
        }
        s.set_changed(data, slot);
    }
    if same_count {
        return ItemStack::EMPTY;
    }
    let mut taken = match taken {
        Taken::Rest => stack,
        Taken::Original => original.clone(),
    };
    s.on_take(data, slot, &mut taken, ctx, drops);
    original.clone()
}

/// `canItemQuickReplace`.
fn can_quick_replace<S: MenuSlots + ?Sized>(
    s: &S,
    slot: usize,
    stack: &ItemStack,
    ignore_size: bool,
) -> bool {
    let in_slot = s.item(slot);
    if in_slot.is_empty() {
        return true;
    }
    in_slot.same_item_same_components(stack)
        && in_slot
            .count
            .saturating_add(if ignore_size { 0 } else { stack.count })
            <= item::max_stack_size(stack)
}

/// `ItemStack.isSameItem` of two stacks (empty stacks are air).
fn same_item(a: &ItemStack, b: &ItemStack) -> bool {
    let id = |s: &ItemStack| if s.is_empty() { 0 } else { s.item };
    id(a) == id(b)
}

/// What a menu's plugin events name: the player, the menu type (`minecraft:inventory` for the
/// player's own) and the `crate::hooks::codes::menu_flag` bits, with what their handlers may read of
/// the player's world.
#[derive(Clone, Copy, Debug)]
pub struct MenuEventInfo<'a> {
    /// The player's UUID.
    pub player: u128,
    /// The menu type.
    pub key: &'a str,
    /// `crate::hooks::codes::menu_flag` bits.
    pub flags: u32,
    /// The player's world, as far as the caller can lend it besides the menu
    /// ([`crate::hooks::LentMenu::level`]).
    pub world: crate::hooks::HookWorld<'a>,
}

/// The plugin event of a click before it runs: `EventKind::InventoryDrag` for the end of a drag over
/// slots, `EventKind::InventoryClick` for other clicks (drag steps fire none; a drag over one slot
/// is a click on it). `false` when a plugin
/// cancelled it: the caller then skips the click and corrects the client ([`send_all`],
/// Vanilla's `sendAllDataToRemote`); a cancelled drag is forgotten.
pub fn click_event<S: crate::hooks::LentMenu>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    hooks: &dyn crate::hooks::GameHooks,
    info: MenuEventInfo<'_>,
    slot: i16,
    button: i8,
    input: ContainerInput,
) -> bool {
    let Some(mut ev) = click_record(data, s.slots(), hooks, info, slot, button, input) else {
        return true;
    };
    // The handlers' changes to the player's slots, cursor and menu are made at once: the
    // click goes on with them (Bukkit's `setCurrentItem`, `setCursor`).
    hooks.event_lent(info.world, &mut ev, info.player, s);
    if input == ContainerInput::QuickCraft {
        let state = s.slots_mut().state();
        if ev.cancelled {
            state.reset_quickcraft();
        } else {
            state.quickcraft_cursor = ev.item_out.as_deref().and_then(crate::hooks::parse_item);
        }
    }
    !ev.cancelled
}

pub(crate) fn click_record(
    data: Option<&hybrid_gamedata::GameData>,
    s: &(impl MenuSlots + ?Sized),
    hooks: &dyn crate::hooks::GameHooks,
    info: MenuEventInfo<'_>,
    slot: i16,
    button: i8,
    input: ContainerInput,
) -> Option<crate::hooks::Event> {
    use crate::hooks::EventKind;
    let st = s.state_ref();
    let (mut slot, mut button, mut input) = (slot, button, input);
    if input == ContainerInput::QuickCraft {
        let ends = i32::from(button) & 3 == 2 && st.quickcraft_status == 1;
        if !ends || st.quickcraft_slots.is_empty() {
            return None;
        }
        // `doClick` runs a drag over one slot as a click on it.
        if let [only] = st.quickcraft_slots[..] {
            slot = i16::try_from(only).ok()?;
            button = i8::try_from(st.quickcraft_type).ok()?;
            input = ContainerInput::Pickup;
        }
    }
    let ev = if input == ContainerInput::QuickCraft {
        if !hooks.wants(EventKind::InventoryDrag) {
            return None;
        }
        let (results, rest) = drag_results(data, s);
        let slots: Vec<usize> = results.iter().map(|&(slot, _)| slot).collect();
        crate::hooks::Event {
            entity: info.player,
            key: info.key.to_owned(),
            value: i64::from(slot),
            extra: i64::from(st.quickcraft_type),
            cause: crate::hooks::codes::click::QUICK_CRAFT,
            // The stacks of the slots after the drag, then what is left on the cursor.
            item: crate::hooks::items_snbt(results.iter().map(|(_, stack)| stack).chain([&rest])),
            other_item: crate::hooks::item_snbt(&st.carried),
            text: serde_json::to_string(&slots).unwrap_or_default(),
            flags: info.flags,
            ..crate::hooks::Event::new(EventKind::InventoryDrag)
        }
    } else {
        if !hooks.wants(EventKind::InventoryClick) {
            return None;
        }
        let item = usize::try_from(slot)
            .ok()
            .filter(|&i| i < s.slot_count())
            .map_or_else(|| "{}".to_owned(), |i| crate::hooks::item_snbt(s.item(i)));
        crate::hooks::Event {
            entity: info.player,
            key: info.key.to_owned(),
            value: i64::from(slot),
            extra: i64::from(button),
            cause: click_code(input),
            item,
            other_item: crate::hooks::item_snbt(&st.carried),
            flags: info.flags,
            ..crate::hooks::Event::new(EventKind::InventoryClick)
        }
    };
    Some(ev)
}

/// The id of the crafting recipe a `width` × `height` grid makes (empty for none): the `key`
/// of craft events.
fn crafting_recipe_id(
    game_data: Option<&hybrid_gamedata::GameData>,
    grid: &[ItemStack],
    width: usize,
    height: usize,
) -> String {
    let Some(data) = game_data else {
        return String::new();
    };
    let input = crate::recipe::CraftingInput::of(width, height, grid);
    data.recipes
        .crafting_for(&input)
        .and_then(|i| data.recipes.crafting.get(i))
        .map(|r| r.id.clone())
        .unwrap_or_default()
}

/// What a crafting click's `CRAFT_ITEM` names of the menu: its result, the cursor and the
/// crafting grid (`width` × `height`).
pub type CraftParts<'a> = (
    &'a ItemStack,
    &'a ItemStack,
    (&'a [ItemStack], usize, usize),
);

/// `CRAFT_ITEM` (Bukkit's `CraftItemEvent`) before a click on the crafting `result` slot that
/// takes it; `parts` reads the result, cursor and grid of `lent`, which the handlers get lent
/// ([`crate::hooks::LentMenu`]). `false` when cancelled.
#[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
pub fn craft_item_event<L: crate::hooks::LentMenu>(
    data: Option<&hybrid_gamedata::GameData>,
    hooks: &dyn crate::hooks::GameHooks,
    info: MenuEventInfo<'_>,
    lent: &mut L,
    parts: impl for<'a> FnOnce(&'a L) -> CraftParts<'a>,
    slot: i16,
    button: i8,
    input: ContainerInput,
) -> bool {
    let takes = matches!(
        input,
        ContainerInput::Pickup
            | ContainerInput::QuickMove
            | ContainerInput::Swap
            | ContainerInput::Throw
    );
    if !takes || !hooks.wants(crate::hooks::EventKind::CraftItem) {
        return true;
    }
    let (result, carried, grid) = parts(lent);
    if result.is_empty() {
        return true;
    }
    let mut ev = crate::hooks::Event {
        entity: info.player,
        key: crafting_recipe_id(data, grid.0, grid.1, grid.2),
        value: i64::from(slot),
        extra: i64::from(button),
        cause: click_code(input),
        item: crate::hooks::item_snbt(result),
        other_item: crate::hooks::item_snbt(carried),
        flags: info.flags,
        ..crate::hooks::Event::new(crate::hooks::EventKind::CraftItem)
    };
    hooks.event_lent(info.world, &mut ev, info.player, lent);
    !ev.cancelled
}

/// `CRAFT_PREPARE` (Bukkit's `PrepareItemCraftEvent`) for the crafting result just computed
/// from `grid` (`width` × `height`): the result as plugins change it (`None`: unchanged).
pub fn craft_prepare_event(
    data: Option<&hybrid_gamedata::GameData>,
    hooks: &dyn crate::hooks::GameHooks,
    world: crate::hooks::HookWorld<'_>,
    player: u128,
    result: &ItemStack,
    grid: (&[ItemStack], usize, usize),
) -> Option<ItemStack> {
    let mut ev = craft_prepare(data, hooks, player, result, grid, 0)?;
    hooks.event(world, &mut ev);
    ev.item_out.as_deref().and_then(crate::hooks::parse_item)
}

/// [`craft_prepare_event`] of an open container's crafting grid: `parts` reads the result and
/// grid of `lent`, which the handlers get lent ([`crate::hooks::LentMenu`]) so that they read
/// the grid as it is now (Bukkit's `CraftingInventory.getMatrix`). `flags`:
/// `crate::hooks::codes::craft_prepare`.
pub fn craft_prepare_event_lent<L: crate::hooks::LentMenu>(
    data: Option<&hybrid_gamedata::GameData>,
    hooks: &dyn crate::hooks::GameHooks,
    player: u128,
    lent: &mut L,
    flags: u32,
    parts: impl for<'a> FnOnce(&'a L) -> (&'a ItemStack, (&'a [ItemStack], usize, usize)),
) -> Option<ItemStack> {
    let (result, grid) = parts(lent);
    let mut ev = craft_prepare(data, hooks, player, result, grid, flags)?;
    hooks.event_lent(crate::hooks::HookWorld::NONE, &mut ev, player, lent);
    ev.item_out.as_deref().and_then(crate::hooks::parse_item)
}

/// The `CRAFT_PREPARE` event of a crafting result, `None` when no handler wants it.
fn craft_prepare(
    data: Option<&hybrid_gamedata::GameData>,
    hooks: &dyn crate::hooks::GameHooks,
    player: u128,
    result: &ItemStack,
    grid: (&[ItemStack], usize, usize),
    flags: u32,
) -> Option<crate::hooks::Event> {
    if !hooks.wants(crate::hooks::EventKind::CraftPrepare) {
        return None;
    }
    Some(crate::hooks::Event {
        entity: player,
        key: crafting_recipe_id(data, grid.0, grid.1, grid.2),
        item: crate::hooks::item_snbt(result),
        flags,
        ..crate::hooks::Event::new(crate::hooks::EventKind::CraftPrepare)
    })
}

/// The `crate::hooks::codes::click` code of a click type.
pub fn click_code(input: ContainerInput) -> u32 {
    use crate::hooks::codes::click;
    match input {
        ContainerInput::Pickup => click::PICKUP,
        ContainerInput::QuickMove => click::QUICK_MOVE,
        ContainerInput::Swap => click::SWAP,
        ContainerInput::Clone => click::CLONE,
        ContainerInput::Throw => click::THROW,
        ContainerInput::QuickCraft => click::QUICK_CRAFT,
        ContainerInput::PickupAll => click::PICKUP_ALL,
    }
}

/// `isValidSlotIndex`: -1, -999 or a slot of the menu.
pub fn is_valid_slot_index<S: MenuSlots + ?Sized>(s: &S, slot: i16) -> bool {
    slot == -1 || slot == CLICKED_OUTSIDE || usize::try_from(slot).is_ok_and(|i| i < s.slot_count())
}

/// `AbstractContainerMenu.doClick`. Dropped stacks go to `drops`. The slot index must have
/// passed [`is_valid_slot_index`].
pub fn click<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    slot: i16,
    button: i8,
    input: ContainerInput,
    ctx: ClickContext,
    drops: &mut Vec<Drop>,
) {
    let button = i32::from(button);
    s.state().creative = ctx.infinite;
    let index = usize::try_from(slot).ok().filter(|&i| i < s.slot_count());
    if input == ContainerInput::QuickCraft {
        quick_craft(data, s, index, button, ctx, drops);
        return;
    }
    if s.state_ref().quickcraft_status != 0 {
        s.state().reset_quickcraft();
        return;
    }
    match input {
        ContainerInput::Pickup | ContainerInput::QuickMove if button == 0 || button == 1 => {
            let primary = button == 0;
            if slot == CLICKED_OUTSIDE {
                let carried = &mut s.state().carried;
                if !carried.is_empty() {
                    let stack = if primary {
                        std::mem::take(carried)
                    } else {
                        carried.split(1)
                    };
                    drops.push(Drop {
                        stack,
                        thrown: true,
                    });
                }
                return;
            }
            let Some(index) = index else {
                return;
            };
            if input == ContainerInput::QuickMove {
                if !s.may_pickup(data, index) {
                    return;
                }
                let mut clicked = s.quick_move(data, index, ctx, drops);
                while !clicked.is_empty() && same_item(s.item(index), &clicked) {
                    clicked = s.quick_move(data, index, ctx, drops);
                }
                return;
            }
            if !bundle_override(data, s, index, primary, ctx, drops) {
                pickup(data, s, index, primary, ctx, drops);
            }
            s.set_changed(data, index);
        }
        ContainerInput::Swap if (0..9).contains(&button) || button == 40 => {
            let (Some(index), Ok(source_index)) = (index, usize::try_from(button)) else {
                return;
            };
            swap(data, s, index, source_index, ctx, drops);
        }
        ContainerInput::Clone if ctx.infinite && s.state_ref().carried.is_empty() => {
            let Some(index) = index else {
                return;
            };
            let stack = s.item(index);
            if !stack.is_empty() {
                let clone = stack.with_count(item::max_stack_size(stack));
                s.state().carried = clone;
            }
        }
        ContainerInput::Throw if s.state_ref().carried.is_empty() => {
            let Some(index) = index else {
                return;
            };
            let amount = if button == 0 { 1 } else { s.item(index).count };
            let mut taken = safe_take(data, s, index, amount, i32::MAX, ctx, drops);
            let item_id = taken.item;
            let first = !taken.is_empty();
            if first {
                drops.push(Drop {
                    stack: std::mem::take(&mut taken),
                    thrown: true,
                });
            }
            if button == 1 && first {
                while !s.item(index).is_empty() && s.item(index).item == item_id {
                    let taken = safe_take(data, s, index, amount, i32::MAX, ctx, drops);
                    if taken.is_empty() {
                        break;
                    }
                    drops.push(Drop {
                        stack: taken,
                        thrown: true,
                    });
                }
            }
        }
        ContainerInput::PickupAll => {
            let Some(index) = index else {
                return;
            };
            pickup_all(data, s, index, button, ctx, drops);
        }
        _ => {}
    }
}

/// What a drag over the quick craft slots makes of them: the slots that take some of the carried
/// stack with their stacks afterwards, and what is left on the cursor.
fn drag_results<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &S,
) -> (Vec<(usize, ItemStack)>, ItemStack) {
    let st = s.state_ref();
    let (source, kind) = (&st.carried, st.quickcraft_type);
    let n = i32::try_from(st.quickcraft_slots.len()).unwrap_or(i32::MAX);
    let mut remaining = source.count;
    let mut results = Vec::with_capacity(st.quickcraft_slots.len());
    for &slot in &st.quickcraft_slots {
        if can_quick_replace(s, slot, source, true)
            && s.may_place(data, slot, source)
            && (kind == 2 || source.count >= n)
            && s.can_drag_to(slot)
        {
            let carry = s.item(slot).count;
            let max = item::max_stack_size(source).min(s.max_stack(slot, source));
            // A plugin may have lowered the limit since the stack was stored. A drag
            // must never shrink that stack and credit the difference to the cursor.
            if carry > max {
                continue;
            }
            let place = match kind {
                0 => source.count / n,
                1 => 1,
                2 => item::max_stack_size(source),
                _ => source.count,
            };
            let new_count = place.saturating_add(carry).min(max);
            remaining -= new_count - carry;
            results.push((slot, source.with_count(new_count)));
        }
    }
    (results, source.with_count(remaining))
}

/// The `QUICK_CRAFT` (drag) branch of `doClick`.
fn quick_craft<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    index: Option<usize>,
    button: i32,
    ctx: ClickContext,
    drops: &mut Vec<Drop>,
) {
    let st = s.state();
    let expected = st.quickcraft_status;
    st.quickcraft_status = button & 3;
    if ((expected != 1 || st.quickcraft_status != 2) && expected != st.quickcraft_status)
        || st.carried.is_empty()
    {
        st.reset_quickcraft();
    } else if st.quickcraft_status == 0 {
        st.quickcraft_type = (button >> 2) & 3;
        let valid = st.quickcraft_type == 0
            || st.quickcraft_type == 1
            || (st.quickcraft_type == 2 && ctx.infinite);
        if valid {
            st.quickcraft_status = 1;
            st.quickcraft_slots.clear();
            st.quickcraft_cursor = None;
        } else {
            st.reset_quickcraft();
        }
    } else if st.quickcraft_status == 1 {
        let Some(index) = index else {
            return;
        };
        let carried = s.state_ref().carried.clone();
        let kind = s.state_ref().quickcraft_type;
        let n = s.state_ref().quickcraft_slots.len();
        if can_quick_replace(s, index, &carried, true)
            && s.may_place(data, index, &carried)
            && (kind == 2 || usize::try_from(carried.count).is_ok_and(|c| c > n))
            && s.can_drag_to(index)
            && !s.state_ref().quickcraft_slots.contains(&index)
        {
            s.state().quickcraft_slots.push(index);
        }
    } else if st.quickcraft_status == 2 {
        if st.quickcraft_slots.is_empty() {
            st.reset_quickcraft();
            return;
        }
        if let [only] = st.quickcraft_slots[..] {
            let kind = st.quickcraft_type;
            st.reset_quickcraft();
            click(
                data,
                s,
                i16::try_from(only).unwrap_or(CLICKED_OUTSIDE),
                i8::try_from(kind).unwrap_or(0),
                ContainerInput::Pickup,
                ctx,
                drops,
            );
            return;
        }
        if st.carried.is_empty() {
            st.reset_quickcraft();
            return;
        }
        let (results, rest) = drag_results(data, s);
        for (slot, stack) in results {
            set_by_player(data, s, slot, stack);
        }
        let st = s.state();
        st.carried = st.quickcraft_cursor.take().unwrap_or(rest);
        st.reset_quickcraft();
    } else {
        st.reset_quickcraft();
    }
}

/// `tryItemClickBehaviourOverride`: the bundle overrides of a `PICKUP` click
/// (`BundleItem.overrideStackedOnOther` of the carried stack, then
/// `overrideOtherStackedOnMe` of the clicked one). Returns whether the click was handled.
fn bundle_override<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    index: usize,
    primary: bool,
    ctx: ClickContext,
    drops: &mut Vec<Drop>,
) -> bool {
    use hybrid_item::bundle::{self, Contents, Sound};
    let carried = s.state_ref().carried.clone();
    let clicked = s.item(index).clone();
    let selection = s.inventory().bundle_selection;
    if let Some(mut contents) = Contents::of(&carried, selection) {
        let mut handled = false;
        if primary && !clicked.is_empty() {
            // `tryTransfer`.
            let moved = match bundle::item_weight(&clicked) {
                Some(w) if bundle::can_be_in_bundle(&clicked) => {
                    let max = contents.max_amount(w);
                    match try_remove(data, s, index, clicked.count, max) {
                        Some(mut taken) => {
                            s.on_take(data, index, &mut taken, ctx, drops);
                            contents.try_insert(&mut taken)
                        }
                        None => 0,
                    }
                }
                _ => 0,
            };
            s.state().sounds.push(if moved > 0 {
                Sound::Insert
            } else {
                Sound::InsertFail
            });
            handled = true;
        } else if !primary && clicked.is_empty() {
            if let Some(mut one) = contents.remove_one() {
                let count = one.count;
                safe_insert(data, s, index, &mut one, count);
                if one.count > 0 {
                    contents.try_insert(&mut one);
                } else {
                    s.state().sounds.push(Sound::RemoveOne);
                }
            }
            handled = true;
        }
        if handled {
            let mut carried = carried;
            let keep = contents.store(&mut carried);
            s.inventory().bundle_selection = keep;
            s.state().carried = carried;
            s.inventory_slots_changed(data);
            return true;
        }
    }
    let Some(mut contents) = Contents::of(&clicked, selection) else {
        return false;
    };
    // `toggleSelectedItem(self, -1)`.
    let deselect = |s: &mut S| {
        if selection.is_some_and(|(k, _)| k == bundle::key(&clicked)) {
            s.inventory().bundle_selection = None;
        }
    };
    if primary && carried.is_empty() {
        deselect(s);
        return false;
    }
    let mut carried = carried;
    if primary {
        if allow_modification(data, s, index) && contents.try_insert(&mut carried) > 0 {
            s.state().sounds.push(Sound::Insert);
        } else {
            s.state().sounds.push(Sound::InsertFail);
        }
    } else if carried.is_empty() {
        if allow_modification(data, s, index)
            && let Some(removed) = contents.remove_one()
        {
            s.state().sounds.push(Sound::RemoveOne);
            carried = removed;
        }
    } else {
        deselect(s);
        return false;
    }
    let mut bundle_stack = clicked.clone();
    let keep = contents.store(&mut bundle_stack);
    s.inventory().bundle_selection = keep;
    if let Some(slot) = s.item_mut(index) {
        *slot = bundle_stack;
    }
    s.state().carried = carried;
    s.inventory_slots_changed(data);
    true
}

/// The `PICKUP` branch of `doClick` on a slot (without bundle overrides).
fn pickup<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    index: usize,
    primary: bool,
    ctx: ClickContext,
    drops: &mut Vec<Drop>,
) {
    let clicked = s.item(index).clone();
    let carried = s.state_ref().carried.clone();
    if clicked.is_empty() {
        if !carried.is_empty() {
            let amount = if primary { carried.count } else { 1 };
            let mut carried = std::mem::take(&mut s.state().carried);
            safe_insert(data, s, index, &mut carried, amount);
            s.state().carried = carried;
        }
    } else if s.may_pickup(data, index) {
        if carried.is_empty() {
            let amount = if primary {
                clicked.count
            } else {
                (clicked.count + 1) / 2
            };
            if let Some(mut taken) = try_remove(data, s, index, amount, i32::MAX) {
                s.state().carried = taken.clone();
                s.on_take(data, index, &mut taken, ctx, drops);
                // `onTake` changed the carried stack itself (map post-processing).
                s.state().carried = taken;
            }
        } else if s.may_place(data, index, &carried) {
            if clicked.same_item_same_components(&carried) {
                let amount = if primary { carried.count } else { 1 };
                let mut carried = std::mem::take(&mut s.state().carried);
                safe_insert(data, s, index, &mut carried, amount);
                s.state().carried = carried;
            } else if carried.count <= s.max_stack(index, &carried) {
                s.state().carried = clicked;
                set_by_player(data, s, index, carried);
            }
        } else if clicked.same_item_same_components(&carried) {
            let space = item::max_stack_size(&carried) - carried.count;
            if let Some(mut taken) = try_remove(data, s, index, clicked.count, space) {
                // `onTake` first: a cancelled trade takes the stack back.
                s.on_take(data, index, &mut taken, ctx, drops);
                s.state().carried.grow(taken.count);
            }
        }
    }
}

/// The `SWAP` branch of `doClick` (number keys and F).
fn swap<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    index: usize,
    source_index: usize,
    ctx: ClickContext,
    drops: &mut Vec<Drop>,
) {
    let mut source = s.inventory().get(source_index).clone();
    let target = s.item(index).clone();
    if source.is_empty() && target.is_empty() {
        return;
    }
    if source.is_empty() {
        if s.may_pickup(data, index) {
            s.inventory().set(source_index, target.clone());
            s.on_swap_craft(index, target.count);
            set_by_player(data, s, index, ItemStack::EMPTY);
            let mut taken = target;
            s.on_take(data, index, &mut taken, ctx, drops);
            s.inventory().set(source_index, taken);
        }
    } else if target.is_empty() {
        if s.may_place(data, index, &source) {
            let max = s.max_stack(index, &source);
            if source.count > max {
                let part = source.split(max);
                s.inventory().set(source_index, source);
                set_by_player(data, s, index, part);
            } else {
                s.inventory().set(source_index, ItemStack::EMPTY);
                set_by_player(data, s, index, source);
            }
        }
    } else if s.may_pickup(data, index) && s.may_place(data, index, &source) {
        let max = s.max_stack(index, &source);
        if source.count > max {
            let part = source.split(max);
            s.inventory().set(source_index, source);
            set_by_player(data, s, index, part);
            let mut rest = target;
            s.on_take(data, index, &mut rest, ctx, drops);
            if !s.inventory().add(None, &mut rest, ctx.infinite) || !rest.is_empty() {
                drops.push(Drop {
                    stack: rest,
                    thrown: true,
                });
            }
        } else {
            s.inventory().set(source_index, target.clone());
            set_by_player(data, s, index, source);
            let mut taken = target;
            s.on_take(data, index, &mut taken, ctx, drops);
            s.inventory().set(source_index, taken);
        }
    }
}

/// The `PICKUP_ALL` branch of `doClick` (double click).
fn pickup_all<S: MenuSlots + ?Sized>(
    data: Option<&hybrid_gamedata::GameData>,
    s: &mut S,
    index: usize,
    button: i32,
    ctx: ClickContext,
    drops: &mut Vec<Drop>,
) {
    let carried = s.state_ref().carried.clone();
    if carried.is_empty() || (!s.item(index).is_empty() && s.may_pickup(data, index)) {
        return;
    }
    let len = s.slot_count();
    let max = item::max_stack_size(&carried);
    for pass in 0..2 {
        for step in 0..len {
            let i = if button == 0 { step } else { len - 1 - step };
            let carried = s.state_ref().carried.clone();
            if carried.count >= max {
                break;
            }
            let target = s.item(i).clone();
            if !target.is_empty()
                && can_quick_replace(s, i, &carried, true)
                && s.may_pickup(data, i)
                && s.can_take_for_pick_all(i)
                && (pass != 0 || target.count != item::max_stack_size(&target))
            {
                let taken = safe_take(data, s, i, target.count, max - carried.count, ctx, drops);
                s.state().carried.grow(taken.count);
            }
        }
    }
}

/// Takes over the client's predictions of a click (`setRemoteSlotUnsafe`,
/// `setRemoteCarried`).
pub fn receive_predictions(
    state: &mut MenuState,
    changed: &[(i16, HashedStack)],
    carried: &HashedStack,
) {
    for (slot, stack) in changed {
        if let Some(r) = usize::try_from(*slot)
            .ok()
            .and_then(|s| state.remote.get_mut(s))
        {
            *r = Remote::Hashed(Box::new(stack.clone()));
        }
    }
    state.remote_carried = Remote::Hashed(Box::new(carried.clone()));
}

/// `sendAllDataToRemote`: all slots, the carried stack and the data slots.
pub fn send_all<S: MenuSlots + ?Sized>(s: &mut S, sink: &dyn PacketSink) {
    let items: Vec<ItemStack> = (0..s.slot_count()).map(|i| s.item(i).clone()).collect();
    let data: Vec<i32> = (0..s.data_count()).map(|i| s.data(i)).collect();
    let st = s.state();
    st.remote.resize(items.len(), Remote::Placeholder);
    for (r, stack) in st.remote.iter_mut().zip(&items) {
        *r = Remote::Stack(stack.clone());
    }
    st.remote_carried = Remote::Stack(st.carried.clone());
    st.remote_data.clone_from(&data);
    let state_id = st.next_state_id();
    sink.send(&ContainerSetContent {
        container_id: st.container_id,
        state_id,
        items,
        carried: st.carried.clone(),
    });
    for (i, value) in data.into_iter().enumerate() {
        send_data(sink, st.container_id, i, value);
    }
}

fn send_data(sink: &dyn PacketSink, container_id: i32, index: usize, value: i32) {
    sink.send(&ContainerSetData {
        container_id,
        id: i16::try_from(index).unwrap_or(0),
        // `writeShort`: the low 16 bits.
        value: i16::from_ne_bytes(value.to_ne_bytes()[..2].try_into().unwrap_or([0, 0])),
    });
}

/// `broadcastChanges`: every slot, the carried stack and every data slot whose client view
/// differs.
pub fn broadcast_changes<S: MenuSlots + ?Sized>(s: &mut S, sink: &dyn PacketSink) {
    broadcast_changes_of(s, sink, |_| true);
}

/// The slot part of [`broadcast_changes`] for the slots `pick` selects only; the others wait
/// for a later broadcast.
pub fn broadcast_slot_changes<S: MenuSlots + ?Sized>(
    s: &mut S,
    sink: &dyn PacketSink,
    pick: impl Fn(usize) -> bool,
) {
    s.trigger_slot_listeners();
    if s.state_ref().suppress_remote {
        return;
    }
    sync_slots(s, sink, &pick);
}

/// [`broadcast_changes`] with only the slots `pick` selects; the carried stack and the data
/// slots always.
pub fn broadcast_changes_of<S: MenuSlots + ?Sized>(
    s: &mut S,
    sink: &dyn PacketSink,
    pick: impl Fn(usize) -> bool,
) {
    s.trigger_slot_listeners();
    if s.state_ref().suppress_remote {
        return;
    }
    sync_slots(s, sink, &pick);
    sync_carried_and_data(s, sink);
}

/// `synchronizeSlotToRemote` of every slot `pick` selects, in slot order.
fn sync_slots<S: MenuSlots + ?Sized>(
    s: &mut S,
    sink: &dyn PacketSink,
    pick: &dyn Fn(usize) -> bool,
) {
    for i in (0..s.slot_count()).filter(|&i| pick(i)) {
        let differs = match s.state_ref().remote.get(i) {
            Some(Remote::Hashed(_)) => {
                let current = s.item(i).clone();
                !s.state().predicted_matches(i, &current)
            }
            r => r.is_none_or(|r| !r.matches(s.item(i))),
        };
        if differs {
            let current = s.item(i).clone();
            let st = s.state();
            if let Some(r) = st.remote.get_mut(i) {
                *r = Remote::Stack(current.clone());
            }
            let state_id = st.next_state_id();
            sink.send(&ContainerSetSlot {
                container_id: st.container_id,
                state_id,
                slot: i16::try_from(i).unwrap_or(0),
                item: current,
            });
        }
    }
}

/// `synchronizeCarriedToRemote` and `synchronizeDataSlotToRemote` of every data slot.
fn sync_carried_and_data<S: MenuSlots + ?Sized>(s: &mut S, sink: &dyn PacketSink) {
    let st = s.state();
    let carried_matches = match &st.remote_carried {
        Remote::Hashed(h) => {
            let matched = hashed_matches(h, &st.carried, &st.hashes);
            if matched {
                st.remote_carried = Remote::Stack(st.carried.clone());
            }
            matched
        }
        r => r.matches(&st.carried),
    };
    if !carried_matches {
        st.remote_carried = Remote::Stack(st.carried.clone());
        sink.send(&SetCursorItem {
            item: st.carried.clone(),
        });
    }
    for i in 0..s.data_count() {
        let value = s.data(i);
        let st = s.state();
        if st.remote_data.len() <= i {
            st.remote_data.resize(i + 1, 0);
        }
        if st.remote_data.get(i) != Some(&value) {
            if let Some(r) = st.remote_data.get_mut(i) {
                *r = value;
            }
            send_data(sink, st.container_id, i, value);
        }
    }
}

/// `broadcastFullState`.
pub fn broadcast_full_state<S: MenuSlots + ?Sized>(s: &mut S, sink: &dyn PacketSink) {
    send_all(s, sink);
}

/// `AbstractContainerMenu.getRedstoneSignalFromContainer`: the comparator signal of a
/// container's stacks.
pub fn redstone_signal(items: &[ItemStack], slot_max: i32) -> i32 {
    if items.is_empty() {
        return 0;
    }
    let mut total = 0.0f32;
    for stack in items {
        if !stack.is_empty() {
            #[allow(clippy::cast_precision_loss, reason = "Java's primitive cast")]
            let part = stack.count as f32 / slot_max.min(item::max_stack_size(stack)) as f32;
            total += part;
        }
    }
    #[allow(clippy::cast_precision_loss, reason = "Java's primitive cast")]
    let len = items.len() as f32;
    total /= len;
    // `Mth.lerpDiscrete(total, 0, 15)`: `floor(total * 15) + (total > 0 ? 1 : 0)` capped.
    lerp_discrete(total, 0, 15)
}

/// `Mth.lerpDiscrete(alpha, min, max)`.
fn lerp_discrete(alpha: f32, min: i32, max: i32) -> i32 {
    let range = max - min;
    #[allow(clippy::cast_precision_loss, reason = "Java's primitive cast")]
    let scaled = alpha * (range - 1) as f32;
    #[allow(clippy::cast_possible_truncation, reason = "Java's primitive cast")]
    let floor = scaled.floor() as i32;
    min + floor + i32::from(alpha > 0.0)
}
