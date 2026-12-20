//! An unrestricted live view can outlive its block. Removal already accounts for
//! the original contents (drops, packed items or a saved chunk). Never copy those.
use super::{
    BlockPos, ContainerMenu, ContainerView, ItemStack, Level, MenuKind, SharedContainer,
    SharedItems, Storage,
};
use crate::state::menu::container::plugin::Fallback;
use std::sync::Arc;

impl SharedContainer {
    /// Track subsequent contributions without claiming plugin-provided contents.
    pub fn track(&self) {
        let mut state = self.lock();
        let size = state.items.len();
        state
            .contributions
            .get_or_insert_with(|| vec![Vec::new(); size]);
    }

    /// The remaining quantity of each player's stack, by slot.
    pub fn deposits(&self) -> Vec<(usize, u128, i32)> {
        let state = self.lock();
        let mut out = Vec::new();
        if let Some(all) = &state.contributions {
            for (slot, owners) in all.iter().enumerate() {
                out.extend(owners.iter().map(|&(player, count)| (slot, player, count)));
            }
        }
        out
    }
}

impl SharedItems {
    /// Complete a transfer into a validated slot under the same lock used to debit its owner.
    pub fn deposit(&mut self, slot: usize, stack: ItemStack, player: Option<u128>) {
        self.replace(slot, stack, player);
        self.version += 1;
    }

    // Removing part of a merged stack takes the last contribution first. Replacement
    // consumes all prior claims; an explicit plugin write can never create a claim.
    pub(super) fn replace(&mut self, slot: usize, stack: ItemStack, player: Option<u128>) {
        let old = &self.items[slot];
        if let Some(all) = &mut self.contributions {
            let owners = &mut all[slot];
            let base = if old.same_item_same_components(&stack) {
                old.count
            } else {
                owners.clear();
                0
            };
            let delta = stack.count.max(0).saturating_sub(base.max(0));
            if delta > 0
                && let Some(id) = player
            {
                if let Some((_, count)) = owners.last_mut().filter(|(who, _)| *who == id) {
                    *count += delta;
                } else {
                    owners.push((id, delta));
                }
            } else if delta < 0 {
                let mut left = -delta;
                while left > 0
                    && let Some((_, count)) = owners.last_mut()
                {
                    let taken = left.min(*count);
                    *count -= taken;
                    left -= taken;
                    if *count == 0 {
                        owners.pop();
                    }
                }
            }
        }
        self.items[slot] = stack;
    }

    pub(super) fn commit(
        &mut self,
        level: &Level,
        slots: &[ItemStack],
        player: Option<u128>,
        swap: Option<usize>,
    ) {
        let mut changed = false;
        for (i, stack) in slots.iter().enumerate() {
            if swap == Some(i) {
                self.items[i] = ItemStack::EMPTY;
                if let Some(all) = &mut self.contributions {
                    all[i].clear();
                }
            }
            if self.items[i] != *stack {
                self.replace(i, stack.clone(), player);
                changed = true;
            }
        }
        if changed && let Some(hooks) = level.hooks() {
            hooks.shared_inventory_changed();
        }
        self.version += u64::from(changed);
    }
}

impl ContainerMenu {
    /// Install independent, initially empty storage for a block session. The caller
    /// keeps the handles with the Java inventory for as long as it can be reopened.
    pub fn attach_storage(
        &mut self,
        session: u64,
        first: Arc<SharedContainer>,
        second: Option<Arc<SharedContainer>>,
    ) -> bool {
        if self.session != session
            || session == 0
            || self.reachable
            || self.fallback.is_some()
            || self.opened_on[0].is_none()
            || self.opened_on[1].is_some() != second.is_some()
            || second
                .as_ref()
                .is_some_and(|s| s.size() != 27 || Arc::ptr_eq(s, &first))
            || first.size()
                != if second.is_some() {
                    27
                } else {
                    self.kind.container_slots()
                }
        {
            return false;
        }
        self.fallback = Some(Box::new(Fallback {
            stores: [Some(first), second],
            versions: [0; 2],
            defer_signal: false,
            signal: false,
        }));
        true
    }
}

pub(super) fn permitted(menu: &ContainerMenu) -> bool {
    !menu.reachable
        && menu.session != 0
        && (menu.fallback.is_some() || menu.kind == MenuKind::Beacon)
}

pub(super) fn versions(menu: &ContainerMenu) -> [u64; 2] {
    menu.fallback.as_ref().map_or([0; 2], |f| f.versions)
}

pub(super) fn independent(menu: &ContainerMenu, i: usize) -> bool {
    menu.fallback
        .as_ref()
        .is_some_and(|f| f.versions[usize::from(i >= 27)] != 0)
}

pub(super) fn original(menu: &ContainerMenu, level: &Level, i: usize) -> bool {
    if !permitted(menu) || menu.kind == MenuKind::Beacon {
        return true;
    }
    match menu.storage {
        Storage::Block(p) => level.block_entity_identity(p) == menu.opened_on[0],
        Storage::Double(a, b) => can_stop(menu, level, if i < 27 { a } else { b }),
        _ => true,
    }
}

pub(super) fn can_stop(menu: &ContainerMenu, level: &Level, pos: BlockPos) -> bool {
    let half = usize::from(matches!(menu.storage,Storage::Double(_,b) if pos==b));
    menu.session == 0 || level.block_entity_identity(pos) == menu.opened_on[half]
}

pub(super) fn changed(menu: &ContainerMenu, level: &Level) -> bool {
    if !permitted(menu) {
        return false;
    }
    match menu.storage {
        Storage::Block(p) => !can_stop(menu, level, p),
        Storage::Double(a, b) => [a, b]
            .into_iter()
            .enumerate()
            .any(|(i, p)| versions(menu)[i] == 0 && !can_stop(menu, level, p)),
        _ => false,
    }
}

pub(super) fn refresh(menu: &mut ContainerMenu, level: &Level) {
    if menu.storage == Storage::Local
        && menu.kind == MenuKind::Anvil
        && !menu.reachable
        && menu.session != 0
        && !crate::menu::workstation::is_anvil_block(level.game_data(), level.block(menu.pos))
    {
        // The inputs are already session-local. A later anvil must not inherit wear.
        menu.block = hybrid_data::block::ids::AIR;
    }
    if !permitted(menu) {
        return;
    }
    match menu.storage {
        Storage::Block(p) if !can_stop(menu, level, p) => {
            menu.storage = Storage::Local;
            menu.opened_on = [None; 2];
            menu.state.reset_quickcraft();
            menu.state.forget_remote();
            menu.plugin = true;
            menu.shared = menu.fallback.take().and_then(|mut f| f.stores[0].take());
            menu.shared_version = 0;
            menu.data.resize(menu.kind.data_count(), 0);
            menu.crafter_grid.clear();
            menu.preview = ItemStack::EMPTY;
        }
        Storage::Double(a, b) => {
            let Some(f) = &mut menu.fallback else {
                return;
            };
            for (i, p) in [a, b].into_iter().enumerate() {
                if f.versions[i] == 0 && level.block_entity_identity(p) == menu.opened_on[i] {
                    continue;
                }
                let Some(store) = &f.stores[i] else {
                    continue;
                };
                let state = store.lock();
                if f.versions[i] == 0 {
                    menu.state.reset_quickcraft();
                    menu.state.forget_remote();
                }
                if state.version != f.versions[i] {
                    menu.local.resize(54, ItemStack::EMPTY);
                    menu.local[i * 27..i * 27 + 27].clone_from_slice(&state.items);
                    f.versions[i] = state.version;
                }
            }
        }
        _ => {}
    }
}

// Both halves may have been opened in a different order by another viewer.
pub(super) fn with_halves<R>(
    view: &mut ContainerView<'_>,
    action: bool,
    f: impl FnOnce(&mut ContainerView<'_>) -> (R, Option<usize>),
) -> R {
    let Some(binding) = view.menu.fallback.as_ref().filter(|b| b.versions != [0; 2]) else {
        return f(view).0;
    };
    let mut stores: Vec<_> = binding
        .stores
        .iter()
        .enumerate()
        .filter(|(i, _)| binding.versions[*i] != 0)
        .filter_map(|(i, s)| s.clone().map(|s| (i, s)))
        .collect();
    stores.sort_unstable_by_key(|(_, s)| Arc::as_ptr(s));
    let mut locked: Vec<_> = stores.iter().map(|(i, s)| (*i, s.lock())).collect();
    for (i, items) in &locked {
        if let Some(b) = &mut view.menu.fallback
            && b.versions[*i] != items.version
        {
            view.menu.local[*i * 27..*i * 27 + 27].clone_from_slice(&items.items);
            b.versions[*i] = items.version;
        }
    }
    if let Some(fallback) = &mut view.menu.fallback {
        fallback.defer_signal = true;
    }
    let (result, swap) = f(view);
    for (i, items) in &mut locked {
        items.commit(
            view.level,
            &view.menu.local[*i * 27..*i * 27 + 27],
            action.then_some(view.menu.player),
            swap.and_then(|slot| slot.checked_sub(*i * 27)),
        );
        if let Some(b) = &mut view.menu.fallback {
            b.versions[*i] = items.version;
        }
    }
    drop(locked);
    if let Some(fallback) = &mut view.menu.fallback {
        fallback.defer_signal = false;
        if std::mem::take(&mut fallback.signal)
            && let Storage::Double(a, b) = view.menu.storage
        {
            for pos in [a, b] {
                if can_stop(view.menu, view.level, pos) {
                    super::blocks::set_changed(view.level, pos);
                }
            }
        }
    }
    result
}

impl crate::inventory::PlayerInventory {
    /// Settle a deposit as one transfer, including for creative players with no room.
    pub fn restore_deposit(&mut self, mut stack: ItemStack) -> bool {
        if stack.is_empty() || self.room_for(&stack) < stack.count {
            return false;
        }
        self.add(None, &mut stack, false)
    }
}
