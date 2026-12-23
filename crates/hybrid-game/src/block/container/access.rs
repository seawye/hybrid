//! Uniform slot access to every kind of block container (`ContainerRef`).

use crate::actions::{Game, MenuActions};

use super::{Kind, composter_level, double_chest_partner, items, items_mut, kind_of, set_changed};
use crate::item::ItemStack;
use crate::state::level::Level;
use crate::state::level::block_entity::BlockEntity;
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_data::block::property::CHEST_TYPE;
use hybrid_data::block::values::ChestType;

pub use crate::state::block::container::access::ContainerRef;

impl ContainerRef {
    /// `getBlockContainer`: the container of the block at `pos` (a chest with its other
    /// half, ignoring whether it is blocked).
    pub fn at(level: &Level, pos: BlockPos) -> Option<ContainerRef> {
        let state = level.block(pos);
        items(level, pos)?;
        if matches!(
            kind_of(state.block()),
            Some(Kind::Chest | Kind::TrappedChest)
        ) && let Some(other) = double_chest_partner(level, state, pos)
        {
            return Some(if state.get(CHEST_TYPE) == Some(ChestType::Right) {
                ContainerRef::Double(pos, other)
            } else {
                ContainerRef::Double(other, pos)
            });
        }
        Some(ContainerRef::Block(pos))
    }

    /// `HopperBlockEntity.getBlockContainer`: a composter's container (`WorldlyContainerHolder`)
    /// or [`ContainerRef::at`].
    pub fn at_block(level: &Level, pos: BlockPos) -> Option<ContainerRef> {
        let state = level.block(pos);
        if state.block() == hybrid_data::block::ids::COMPOSTER {
            return Some(ContainerRef::Composter(pos, state));
        }
        ContainerRef::at(level, pos)
    }

    /// `HopperBlockEntity.getContainerAt(level, x, y, z)`: the block container at the point,
    /// else a random container entity within half a block of it.
    pub fn at_point(level: &mut Level, point: Vec3) -> Option<ContainerRef> {
        let pos = BlockPos::containing(point.x, point.y, point.z);
        if let Some(c) = ContainerRef::at_block(level, pos) {
            return Some(c);
        }
        let area = hybrid_base::Aabb::new(
            point.x - 0.5,
            point.y - 0.5,
            point.z - 0.5,
            point.x + 0.5,
            point.y + 0.5,
            point.z + 0.5,
        );
        let mut found = Vec::new();
        let ents = &level.entities;
        ents.store.for_each_in(&area, false, |id| {
            if ents.container_items(id).is_some() {
                found.push(id);
            }
        });
        if found.is_empty() {
            return None;
        }
        let n = i32::try_from(found.len()).unwrap_or(i32::MAX);
        let i = usize::try_from(level.random().next_int_bounded(n)).unwrap_or(0);
        found.get(i).copied().map(ContainerRef::Entity)
    }

    /// Whether the container this reference was made for is still there: its block entity
    /// (both chest halves, still paired), its entity, or the composter in the same state. A
    /// hopper move re-checks it after plugins wrote the world during its event.
    pub fn is_present(self, level: &Level) -> bool {
        match self {
            ContainerRef::Block(p) => items(level, p).is_some(),
            ContainerRef::Double(a, _) => ContainerRef::at(level, a) == Some(self),
            ContainerRef::Entity(id) => level.entities.container_items(id).is_some(),
            ContainerRef::Composter(p, state) => level.block(p) == state,
        }
    }

    fn locate(self, level: &Level, slot: usize) -> Option<(BlockPos, usize)> {
        match self {
            ContainerRef::Entity(_) | ContainerRef::Composter(..) => None,
            ContainerRef::Block(p) => Some((p, slot)),
            ContainerRef::Double(a, b) => {
                let first = items(level, a).map_or(0, <[ItemStack]>::len);
                if slot < first {
                    Some((a, slot))
                } else {
                    Some((b, slot - first))
                }
            }
        }
    }

    /// `getContainerSize`.
    pub fn size(self, level: &Level) -> usize {
        match self {
            ContainerRef::Entity(id) => level
                .entities
                .container_items(id)
                .map_or(0, <[ItemStack]>::len),
            ContainerRef::Block(p) => items(level, p).map_or(0, <[ItemStack]>::len),
            ContainerRef::Double(a, b) => {
                items(level, a).map_or(0, <[ItemStack]>::len)
                    + items(level, b).map_or(0, <[ItemStack]>::len)
            }
            ContainerRef::Composter(_, state) => usize::from(composter_level(state) != 7),
        }
    }

    /// `getItem(slot)`.
    pub fn get(self, level: &Level, slot: usize) -> ItemStack {
        if let ContainerRef::Entity(id) = self {
            return level
                .entities
                .container_items(id)
                .and_then(|items| items.get(slot).cloned())
                .unwrap_or_default();
        }
        if let ContainerRef::Composter(pos, state) = self {
            // The output holds its bone meal until it empties the composter.
            return if slot == 0 && composter_level(state) == 8 && level.block(pos) == state {
                ItemStack::new(hybrid_data::item::ids::BONE_MEAL.0, 1)
            } else {
                ItemStack::EMPTY
            };
        }
        self.locate(level, slot)
            .and_then(|(p, i)| items(level, p)?.get(i).cloned())
            .unwrap_or_default()
    }

    /// The stack of a slot for in-place changes.
    pub fn get_mut(self, level: &mut Level, slot: usize) -> Option<&mut ItemStack> {
        if let ContainerRef::Entity(id) = self {
            return level.entities.container_items_mut(id)?.get_mut(slot);
        }
        let (p, i) = self.locate(level, slot)?;
        items_mut(level, p)?.get_mut(i)
    }

    /// `setItem(slot, stack)` (a furnace's input restarts its cooking).
    pub fn set(self, level: &mut Level, slot: usize, stack: ItemStack) {
        let level_data = level.game_data_arc().cloned();
        if let ContainerRef::Entity(id) = self {
            if let Some(target) = level
                .entities
                .container_items_mut(id)
                .and_then(|items| items.get_mut(slot))
            {
                *target = stack;
            }
            return;
        }
        if let ContainerRef::Composter(pos, state) = self {
            if composter_level(state) < 7 {
                super::super::composter::hopper_insert(level, pos, state, &stack);
            }
            return;
        }
        let Some((p, i)) = self.locate(level, slot) else {
            return;
        };
        if let Some(BlockEntity::Furnace(f)) = level.block_entity_mut(p) {
            f.set_item(level_data.as_deref(), i, stack);
        } else if let Some(BlockEntity::ChiseledBookshelf(_)) = level.block_entity(p) {
            super::super::bookshelf::set_item(level, p, i, stack);
        } else if let Some(BlockEntity::Crafter(c)) = level.block_entity_mut(p) {
            c.set_item(i, stack);
        } else if let Some(BlockEntity::Jukebox(_)) = level.block_entity(p) {
            // `JukeboxBlockEntity.setTheItem`: the disc plays.
            super::super::jukebox::set_the_item(level, p, stack);
        } else if let Some(target) = items_mut(level, p).and_then(|items| items.get_mut(i)) {
            *target = stack;
        }
    }

    /// `removeItem(slot, 1)`: one item of a slot (a bookshelf updates its state).
    pub fn remove_one(self, level: &mut Level, slot: usize) {
        if let ContainerRef::Composter(..) = self {
            // `SimpleContainer.removeItem` → `OutputContainer.setChanged`.
            self.set_changed(level);
            return;
        }
        if let ContainerRef::Entity(_) = self {
            // `ContainerEntity.removeChestVehicleItem`: chest minecarts and boats, hopper
            // minecarts.
            if let Some(s) = self.get_mut(level, slot) {
                s.shrink(1);
            }
            return;
        }
        let Some((p, i)) = self.locate(level, slot) else {
            return;
        };
        if let Some(BlockEntity::ChiseledBookshelf(_)) = level.block_entity(p) {
            super::super::bookshelf::remove_item(level, p, i);
        } else if let Some(BlockEntity::Jukebox(_)) = level.block_entity(p) {
            // `JukeboxBlockEntity.splitTheItem`: the whole disc leaves, the song stops.
            super::super::jukebox::set_the_item(level, p, ItemStack::EMPTY);
        } else if let Some(s) = items_mut(level, p).and_then(|items| items.get_mut(i)) {
            s.shrink(1);
        }
    }

    /// `removeItem(slot, 1)` of a plain container block entity (`BaseContainerBlockEntity
    /// .removeItem`: chests, barrels, hoppers, dispensers, furnaces, brewing stands,
    /// crafters; a composter's output): one item leaves and the block entity holding the slot
    /// `setChanged`s at once, so comparators see the smaller count. `false` (nothing happened)
    /// for other containers.
    pub fn remove_one_notifying(self, level: &mut Level, slot: usize) -> bool {
        if let ContainerRef::Composter(..) = self {
            // `SimpleContainer.removeItem` → `OutputContainer.setChanged`: the composter is
            // empty at once, also when the item then finds no room (the bone meal is lost).
            self.set_changed(level);
            return true;
        }
        let Some((p, i)) = self.locate(level, slot) else {
            return false;
        };
        if !matches!(
            level.block_entity(p),
            Some(
                BlockEntity::Container(_)
                    | BlockEntity::Hopper(_)
                    | BlockEntity::Furnace(_)
                    | BlockEntity::BrewingStand(_)
                    | BlockEntity::Crafter(_)
            )
        ) {
            return false;
        }
        let Some(s) = items_mut(level, p).and_then(|items| items.get_mut(i)) else {
            return false;
        };
        s.shrink(1);
        set_changed(level, p);
        true
    }

    /// `JukeboxBlockEntity.canTakeItem(into, …)`: a jukebox only gives its disc to a
    /// container with an empty slot.
    pub fn takes_only_into_empty(self, level: &Level) -> bool {
        matches!(self, ContainerRef::Block(p) if matches!(level.block_entity(p), Some(BlockEntity::Jukebox(_))))
    }

    /// `setChanged`.
    pub fn set_changed(self, level: &mut Level) {
        match self {
            // `ShelfBlockEntity.setChanged`: a block update and `block_activate`.
            ContainerRef::Block(p)
                if matches!(level.block_entity(p), Some(BlockEntity::Shelf(_))) =>
            {
                super::super::shelf::set_changed(
                    level,
                    p,
                    Some(crate::game_events::events().block_activate),
                );
            }
            ContainerRef::Block(p) => set_changed(level, p),
            ContainerRef::Double(a, b) => {
                set_changed(level, a);
                set_changed(level, b);
            }
            ContainerRef::Entity(_) => {}
            // `OutputContainer.setChanged` empties the composter (again); the input turned its
            // item into a layer when it was set.
            ContainerRef::Composter(pos, state) => {
                if composter_level(state) == 8 {
                    super::super::composter::empty(level, None, state, pos);
                }
            }
        }
    }

    /// `getItem(slot)` of a `RandomizableContainer` first rolls the loot table of the block
    /// entity holding the slot.
    pub fn unpack(self, level: &mut Level, slot: usize) {
        if let ContainerRef::Entity(id) = self {
            super::super::chest_loot::unpack_entity(level, id, None);
        } else if let Some((p, _)) = self.locate(level, slot) {
            super::super::chest_loot::unpack(level, p, None);
        }
    }

    /// [`ContainerRef::unpack`] for a hopper: `false` while the container's loot waits for a
    /// structure search and the hopper leaves it alone.
    pub fn unpack_when_ready(self, level: &mut Level, slot: usize) -> bool {
        if let Some((p, _)) = self.locate(level, slot) {
            return super::super::chest_loot::unpack_when_ready(level, p);
        }
        self.unpack(level, slot);
        true
    }

    /// `isEmpty` with the loot tables it rolls (a double chest's second half only if the
    /// first is empty).
    pub fn is_empty_unpacking(self, level: &mut Level) -> bool {
        match self {
            ContainerRef::Block(p) => {
                super::super::chest_loot::unpack_when_ready(level, p);
                ContainerRef::Block(p).is_empty(level)
            }
            ContainerRef::Double(a, b) => {
                super::super::chest_loot::unpack_when_ready(level, a);
                if !ContainerRef::Block(a).is_empty(level) {
                    return false;
                }
                super::super::chest_loot::unpack_when_ready(level, b);
                ContainerRef::Block(b).is_empty(level)
            }
            // `isChestVehicleEmpty` reads the stacks as they are.
            ContainerRef::Entity(_) | ContainerRef::Composter(..) => self.is_empty(level),
        }
    }

    /// `isEmpty`.
    pub fn is_empty(self, level: &Level) -> bool {
        (0..self.size(level)).all(|i| self.get(level, i).is_empty())
    }

    /// The hopper at the position, if this is one.
    pub fn hopper(self) -> Option<BlockPos> {
        match self {
            ContainerRef::Block(p) => Some(p),
            ContainerRef::Double(..) | ContainerRef::Entity(_) | ContainerRef::Composter(..) => {
                None
            }
        }
    }

    /// `getSlotsForFace` (`WorldlyContainer`; all slots otherwise).
    pub fn slots_for_face(self, level: &Level, face: Direction) -> Vec<usize> {
        if let ContainerRef::Composter(_, state) = self {
            let open = match composter_level(state) {
                8 => Direction::Down,
                7 => return Vec::new(),
                _ => Direction::Up,
            };
            return if face == open { vec![0] } else { Vec::new() };
        }
        if let ContainerRef::Block(p) = self {
            match level.block_entity(p) {
                Some(BlockEntity::Furnace(_)) => {
                    return match face {
                        Direction::Up => vec![0],
                        Direction::Down => vec![2, 1],
                        _ => vec![1],
                    };
                }
                Some(BlockEntity::BrewingStand(_)) => {
                    return match face {
                        Direction::Up => vec![3],
                        Direction::Down => vec![0, 1, 2, 3],
                        _ => vec![0, 1, 2, 4],
                    };
                }
                _ => {}
            }
        }
        (0..self.size(level)).collect()
    }

    /// The block entity whose slot size a plugin may set (Paper's `maxStack`, not saved):
    /// chests, barrels, shulker boxes, dispensers and droppers; a double chest's first half,
    /// as Bukkit's `CompoundContainer` reads it.
    fn sized(self, level: &Level) -> Option<&crate::state::block::container::Container> {
        let (ContainerRef::Block(pos) | ContainerRef::Double(pos, _)) = self else {
            return None;
        };
        match level.block_entity(pos) {
            Some(BlockEntity::Container(c)) => Some(c),
            _ => None,
        }
    }

    /// Bukkit's `Inventory.getMaxStackSize` of a container block with that setting: what a
    /// plugin set, else 99. `None` for other holders (entities, hoppers, furnaces, ...).
    pub fn plugin_max_stack(self, level: &Level) -> Option<u32> {
        self.sized(level).map(|c| {
            c.max_stack
                .unwrap_or(crate::state::menu::CONTAINER_MAX.unsigned_abs())
        })
    }

    /// Bukkit's `Inventory.setMaxStackSize` (both halves of a double chest). Lowering it
    /// shortens no stack: only what is put in later is cut. `false` for holders without it.
    pub fn set_plugin_max_stack(self, level: &mut Level, max: u32) -> bool {
        if self.sized(level).is_none() {
            return false;
        }
        let halves = match self {
            ContainerRef::Double(a, b) => [Some(a), Some(b)],
            ContainerRef::Block(p) => [Some(p), None],
            _ => [None, None],
        };
        for pos in halves.into_iter().flatten() {
            if let Some(BlockEntity::Container(c)) = level.block_entity_mut(pos) {
                c.max_stack = Some(max);
            }
        }
        true
    }

    /// `Container.getMaxStackSize()` where a plugin set it: `None` otherwise.
    pub fn max_stack_override(self, level: &Level) -> Option<i32> {
        self.sized(level)
            .and_then(|c| c.max_stack)
            .map(|max| i32::try_from(max).unwrap_or(i32::MAX))
    }

    /// `getMaxStackSize()`: what a plugin set, 1 for a jukebox and a chiseled bookshelf, else 99.
    pub(in crate::block) fn max_stack(self, level: &Level, slot: usize) -> i32 {
        if let Some(max) = self.max_stack_override(level) {
            return max;
        }
        match self
            .locate(level, slot)
            .and_then(|(p, _)| level.block_entity(p))
        {
            Some(BlockEntity::Jukebox(_) | BlockEntity::ChiseledBookshelf(_)) => 1,
            _ => 99,
        }
    }

    /// A plugin's write of the slots from `first` on (Bukkit's `Inventory.setItem` and
    /// `setContents`), as a hopper changes a container: `setItem` per slot (a randomizable
    /// container first rolls its loot table, the stack is cut to `getMaxStackSize`), then one
    /// `setChanged` for all of them (comparators read the container again; a double chest's
    /// halves both). The stacks are the plugin's copies and replace the old ones: no item
    /// moves from one slot or holder to another, so nothing can be copied or lost between
    /// two steps. `false` (nothing written) for slots beyond the container or a composter.
    pub fn set_slots(self, level: &mut Level, first: usize, stacks: Vec<ItemStack>) -> bool {
        let end = first.saturating_add(stacks.len());
        if matches!(self, ContainerRef::Composter(..)) || end > self.size(level) {
            return false;
        }
        for (slot, mut stack) in (first..end).zip(stacks) {
            self.unpack(level, slot);
            let max = crate::item::max_stack_size(&stack).min(self.max_stack(level, slot));
            if stack.count > max {
                stack.count = max;
            }
            self.set(level, slot, stack);
        }
        self.set_changed(level);
        true
    }

    /// `canPlaceItem` and `canPlaceItemThroughFace`.
    pub fn can_place(self, level: &Level, slot: usize, stack: &ItemStack) -> bool {
        if let ContainerRef::Entity(_) = self {
            return slot < self.size(level);
        }
        if let ContainerRef::Composter(_, state) = self {
            return composter_level(state) < 7
                && super::super::composter::compostable(level.game_data(), stack).is_some();
        }
        let Some((p, i)) = self.locate(level, slot) else {
            return false;
        };
        match level.block_entity(p) {
            Some(BlockEntity::Furnace(f)) => level
                .game_data()
                .is_some_and(|d| f.can_place_item(i, stack, &d.recipes)),
            Some(BlockEntity::BrewingStand(b)) => b.can_place_item(level.game_data(), i, stack),
            Some(BlockEntity::ChiseledBookshelf(b)) => {
                super::super::bookshelf::accepts(level.game_data(), stack)
                    && b.items.get(i).is_some_and(ItemStack::is_empty)
            }
            Some(BlockEntity::Crafter(c)) => c.can_place_item(i, stack),
            // `JukeboxBlockEntity.canPlaceItem`: a playable disc into the empty slot.
            Some(BlockEntity::Jukebox(j)) => {
                super::super::jukebox::is_playable(stack) && j.item.is_empty()
            }
            Some(BlockEntity::Container(_))
                if kind_of(level.block(p).block()) == Some(Kind::ShulkerBox) =>
            {
                !Game::is_shulker_box(stack)
            }
            _ => true,
        }
    }

    /// `canTakeItem` and `canTakeItemThroughFace`.
    pub fn can_take(self, level: &Level, slot: usize, stack: &ItemStack, face: Direction) -> bool {
        if let ContainerRef::Entity(_) = self {
            return slot < self.size(level);
        }
        if let ContainerRef::Composter(_, state) = self {
            return composter_level(state) == 8
                && face == Direction::Down
                && crate::item::item_id(stack) == hybrid_data::item::ids::BONE_MEAL;
        }
        let Some((p, i)) = self.locate(level, slot) else {
            return false;
        };
        match level.block_entity(p) {
            Some(BlockEntity::Furnace(_)) => {
                let id = crate::item::item_id(stack);
                face != Direction::Down
                    || i != 1
                    || id == hybrid_data::item::ids::WATER_BUCKET
                    || id == hybrid_data::item::ids::BUCKET
            }
            Some(BlockEntity::BrewingStand(_)) => {
                i != 3 || crate::item::item_id(stack) == hybrid_data::item::ids::GLASS_BOTTLE
            }
            _ => true,
        }
    }
}
