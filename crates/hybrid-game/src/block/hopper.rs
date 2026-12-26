//! Hoppers (`HopperBlock`, `HopperBlockEntity`).
//!
//! A hopper is enabled while it receives no signal. Its block entity ticks every tick: the
//! transfer cooldown counts down and, once it is over, the hopper tries to push one item out and
//! pull one in, waiting 8 ticks after a transfer. Container entities (minecarts, chest boats)
//! count as containers where no block container is.

use crate::hooks::EventKind;
use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_block::StateExt;
use hybrid_data::block::property::{ENABLED, FACING};
use hybrid_data::block::{BlockId, BlockState, ids};

use super::container::ContainerRef;
use super::{BlockBehaviour, dispenser};
use crate::inventory_events;
use crate::item::{self, ItemStack};
use crate::state::level::Level;
use crate::state::level::block_entity::BlockEntity;
use crate::update;

mod asking;
#[cfg(test)]
mod asking_tests;
#[cfg(test)]
mod plugin_write_tests;
mod sleep;

pub use crate::state::block::hopper::Hopper;

impl Default for Hopper {
    fn default() -> Self {
        Hopper {
            items: std::array::from_fn(|_| crate::item::ItemStack::EMPTY),
            custom_name: None,
            cooldown_time: -1,
            ticked_game_time: 0,
            loot_table: None,
            loot_seed: 0,
            lock: None,
            sleep: sleep::Sleep::default(),
        }
    }
}

/// Fills the hopper behaviours of `block`.
pub(super) fn fill(block: BlockId, b: &mut BlockBehaviour) {
    if block == ids::HOPPER {
        b.on_place = Some(on_place);
        b.neighbor_changed = Some(neighbor_changed);
        b.affect_neighbors_after_removal = Some(dispenser::container_removed);
        b.analog_output = Some(dispenser::container_signal);
        b.entity_inside = Some(entity_inside);
    }
}

/// `HopperBlockEntity.entityInside`: an item entity in the suck box is taken during its own
/// tick (`tryMoveItems` with `addItem(hopper, itemEntity)`), also below a full block.
fn entity_inside(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    entity: hybrid_world::entity::EntityId,
) {
    if level
        .entities
        .item(entity)
        .is_none_or(|d| d.stack.is_empty())
    {
        return;
    }
    let Some(aabb) = level.entities.store.get(entity).map(|e| e.aabb()) else {
        return;
    };
    let (x, y, z) = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
    let suck_box = Aabb::new(x, y + 11.0 / 16.0, z, x + 1.0, y + 2.0, z + 1.0);
    if !aabb.intersects(&suck_box) {
        return;
    }
    let Some(BlockEntity::Hopper(hopper)) = level.block_entity(pos) else {
        return;
    };
    if hopper.cooldown_time > 0 || !state.flag(ENABLED) {
        return;
    }
    let mut attempt = asking::Attempt::begin(level, pos);
    let changed = transfer_with(level, pos, state, &mut attempt, |level, _| {
        add_item_entity(level, ContainerRef::Block(pos), entity)
    });
    attempt.end(level, pos);
    if changed {
        let speed = level.settings.hopper_transfer_cooldown;
        if let Some(BlockEntity::Hopper(hopper)) = level.block_entity_mut(pos) {
            hopper.cooldown_time = speed;
        }
        level.update_neighbour_for_output_signal(pos, state.block());
    }
}

/// `HopperBlock.onPlace`.
fn on_place(level: &mut Level, state: BlockState, pos: BlockPos, old: BlockState, _moved: bool) {
    if old.block() != state.block() {
        check_powered_state(level, pos, state);
    }
}

/// `HopperBlock.neighborChanged`.
fn neighbor_changed(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    _source: BlockId,
    _moved: bool,
) {
    check_powered_state(level, pos, state);
}

/// `HopperBlock.checkPoweredState`: enabled without a signal.
fn check_powered_state(level: &mut Level, pos: BlockPos, state: BlockState) {
    let should_be_on = !level.has_neighbor_signal(pos);
    if should_be_on != state.flag(ENABLED) {
        level.set_block(pos, state.set(ENABLED, should_be_on), update::CLIENTS);
    }
}

/// `HopperBlockEntity.pushItemsTick`. A sleeping hopper ([`sleep`]) only counts down: its
/// attempt would move nothing.
pub fn push_items_tick(level: &mut Level, pos: BlockPos, state: BlockState) {
    let game_time = level.game_time();
    let (move_item_speed, check_cooldown) = (
        level.settings.hopper_transfer_cooldown,
        level.settings.hopper_check_cooldown,
    );
    // The hopper's own timing: no change other block entities read.
    let Some(BlockEntity::Hopper(hopper)) = level.block_entities.get_mut_unchanged(pos) else {
        return;
    };
    hopper.cooldown_time -= 1;
    hopper.ticked_game_time = game_time;
    if hopper.cooldown_time > 0 {
        return;
    }
    hopper.cooldown_time = 0;
    let sleeping = hopper.sleep.is_asleep();
    // `tryMoveItems`.
    if state.flag(ENABLED)
        && !(sleeping && sleep::asleep(level, pos, state))
        && try_move(level, pos, state)
    {
        if let Some(BlockEntity::Hopper(hopper)) = level.block_entity_mut(pos) {
            hopper.cooldown_time = move_item_speed;
        }
        // `setChanged`: comparators re-read the hopper.
        level.update_neighbour_for_output_signal(pos, state.block());
    } else if check_cooldown > 1
        && let Some(BlockEntity::Hopper(hopper)) = level.block_entities.get_mut_unchanged(pos)
    {
        // `performance.hoppers.check-cooldown`: an idle hopper looks again later.
        hopper.cooldown_time = check_cooldown;
    }
}

/// The attempt of an awake hopper: whether an item moved. One that moved and changed nothing
/// falls asleep.
fn try_move(level: &mut Level, pos: BlockPos, state: BlockState) -> bool {
    let mark = sleep::Mark::before(level);
    let mut attempt = asking::Attempt::begin(level, pos);
    let moved = transfer_with(level, pos, state, &mut attempt, |level, attempt| {
        suck_in_items(level, pos, attempt)
    });
    attempt.end(level, pos);
    if !moved {
        mark.moved_nothing(level, pos, state, attempt.moves);
    }
    moved
}

/// `ejectItems` and `suckInItems` of `tryMoveItems`: whether an item moved.
pub fn transfer(level: &mut Level, pos: BlockPos, state: BlockState) -> bool {
    let mut attempt = asking::Attempt::begin(level, pos);
    let moved = transfer_with(level, pos, state, &mut attempt, |level, attempt| {
        suck_in_items(level, pos, attempt)
    });
    attempt.end(level, pos);
    moved
}

/// `tryMoveItems` with its `suckInItems` supplier `suck`: whether an item moved.
fn transfer_with(
    level: &mut Level,
    pos: BlockPos,
    state: BlockState,
    attempt: &mut asking::Attempt,
    suck: impl FnOnce(&mut Level, &mut asking::Attempt) -> bool,
) -> bool {
    let mut changed = false;
    // `isEmpty` unpacks the hopper's loot table.
    if !super::chest_loot::unpack_when_ready(level, pos) {
        return false;
    }
    let empty = hopper_items(level, pos).is_none_or(|items| items.iter().all(ItemStack::is_empty));
    if !empty {
        changed = eject_items(level, pos, state, attempt);
    }
    let full = hopper_items(level, pos).is_none_or(|items| {
        items
            .iter()
            .all(|s| !s.is_empty() && s.count == item::max_stack_size(s))
    });
    if !full {
        changed |= suck(level, attempt);
    }
    changed
}

fn hopper_items(level: &Level, pos: BlockPos) -> Option<&[ItemStack]> {
    match level.block_entity(pos)? {
        BlockEntity::Hopper(h) => Some(&h.items),
        _ => None,
    }
}

/// `ejectItems`: one item of the first slot that fits goes into the container in front.
fn eject_items(
    level: &mut Level,
    pos: BlockPos,
    state: BlockState,
    attempt: &mut asking::Attempt,
) -> bool {
    let facing = state.get(FACING).unwrap_or(Direction::Down);
    let front = pos.relative(facing);
    let target = ContainerRef::at_point(level, center(front));
    let Some(target) = search_event(level, pos, front, true, target) else {
        return false;
    };
    let face = facing.opposite();
    // `isFullContainer`.
    let mut full = true;
    for slot in target.slots_for_face(level, face) {
        if !target.unpack_when_ready(level, slot) {
            return false;
        }
        let s = target.get(level, slot);
        if s.is_empty() || s.count < item::max_stack_size(&s) {
            full = false;
            break;
        }
    }
    if full {
        return false;
    }
    let source = ContainerRef::Block(pos);
    for slot in 0..5 {
        let stack = source.get(level, slot);
        if stack.is_empty() {
            continue;
        }
        let writes = level.plugin_writes();
        let asks = attempt.asks(level, target, &stack, Some(face));
        let moved = if asks {
            move_event_dir(level, source, target, &stack, None, true)
        } else {
            Some(stack.with_count(1))
        };
        let Some(moved) = moved else {
            wait_after_cancel(level, source);
            return false;
        };
        if !unchanged_by_plugins(level, writes, (source, slot, &stack), target) {
            return false;
        }
        // The item leaves the hopper first (`removeItem`: the hopper `setChanged`s), and
        // comes back when the target takes nothing.
        source.remove_one_notifying(level, slot);
        let count = moved.count;
        let rest = add_item(level, Some(source), target, moved, Some(face));
        if rest.count < count || rest.is_empty() {
            give_back(level, source, slot, &stack, &rest);
            target.set_changed(level);
            return true;
        }
        if let Some(s) = source.get_mut(level, slot) {
            *s = stack;
        }
        attempt.no_room |= asks;
    }
    false
}

/// A hopper whose move plugins cancelled tries again after the transfer cooldown, as on Paper
/// (a hopper minecart in the next tick).
fn wait_after_cancel(level: &mut Level, hopper: ContainerRef) {
    let wait = level.settings.hopper_transfer_cooldown;
    if let ContainerRef::Block(pos) = hopper
        && let Some(BlockEntity::Hopper(h)) = level.block_entities.get_mut_unchanged(pos)
    {
        h.cooldown_time = wait;
    }
}

/// After a move took one item of `stack` out of `slot` and placed something: a changed stack
/// ([`move_event`]) of the same item that fitted only in part leaves its `rest` in the slot.
/// The rest of another item goes nowhere (a slot never gains items it did not hold).
fn give_back(
    level: &mut Level,
    source: ContainerRef,
    slot: usize,
    stack: &ItemStack,
    rest: &ItemStack,
) {
    if rest.is_empty() || !rest.same_item_same_components(stack) {
        return;
    }
    let count = (stack.count - 1).saturating_add(rest.count);
    source.set(
        level,
        slot,
        stack.with_count(count.min(item::max_stack_size(stack))),
    );
}

/// Asks plugins about a hopper (or the hopper minecart `minecart`) moving one item of `stack`
/// from `from` into `to` (`INVENTORY_MOVE_ITEM`, Bukkit's `InventoryMoveItemEvent`): the stack
/// to put into `to`, which the handlers may change, or `None` when they cancelled the move.
/// Droppers ask it as well. The level is lent writable to the handlers: the caller checks
/// [`unchanged_by_plugins`] before it goes on.
pub(super) fn move_event(
    level: &mut Level,
    from: ContainerRef,
    to: ContainerRef,
    stack: &ItemStack,
    minecart: Option<hybrid_world::entity::EntityId>,
) -> Option<ItemStack> {
    move_event_dir(level, from, to, stack, minecart, true)
}

fn move_event_dir(
    level: &mut Level,
    from: ContainerRef,
    to: ContainerRef,
    stack: &ItemStack,
    minecart: Option<hybrid_world::entity::EntityId>,
    pushes: bool,
) -> Option<ItemStack> {
    let one = stack.with_count(1);
    let Some(hooks) = level.hooks_for(EventKind::InventoryMoveItem) else {
        return Some(one);
    };
    let entity_of = |c: ContainerRef| match c {
        ContainerRef::Entity(id) => level.entities.store.get(id).map_or(0, |e| e.uuid()),
        ContainerRef::Block(_) | ContainerRef::Double(..) | ContainerRef::Composter(..) => 0,
    };
    let at = |c: ContainerRef| match c {
        ContainerRef::Block(p) | ContainerRef::Double(p, _) | ContainerRef::Composter(p, _) => {
            center(p)
        }
        ContainerRef::Entity(id) => level
            .entities
            .store
            .get(id)
            .map_or(Vec3::default(), |e| e.pos()),
    };
    let mut ev = crate::hooks::Event {
        from: crate::hooks::Place::at(at(from)),
        to: crate::hooks::Place::at(at(to)),
        entity: minecart
            .and_then(|id| level.entities.store.get(id))
            .map_or(0, |e| e.uuid()),
        source: entity_of(if pushes { to } else { from }),
        item: crate::hooks::item_snbt(&one),
        value: i64::from(pushes),
        ..crate::hooks::Event::new(EventKind::InventoryMoveItem)
    };
    hooks.event_level(&mut crate::hooks::LentLevel::of(level), &mut ev);
    if ev.cancelled {
        return None;
    }
    let changed = ev.item_out.as_deref().and_then(crate::hooks::parse_item);
    Some(changed.unwrap_or(one))
}

/// After [`move_event`]: whether the move may go on with what it read before the event.
/// When plugins wrote the world in it (`writes` was [`Level::plugin_writes`] before), both
/// containers must still be there and the source slot must still hold `stack` exactly (the
/// copy the move puts back when the target takes nothing); else the move does nothing this
/// time (the hopper tries again), never writing a stale copy back.
pub(super) fn unchanged_by_plugins(
    level: &Level,
    writes: u64,
    (from, slot, stack): (ContainerRef, usize, &ItemStack),
    to: ContainerRef,
) -> bool {
    writes == level.plugin_writes()
        || from.is_present(level) && to.is_present(level) && from.get(level, slot) == *stack
}

/// Bukkit's `HopperInventorySearchEvent` after the hopper in the block `hopper` looked for its
/// source (or `destination`) container at `search` and found `found`: the container to use,
/// as plugins redirect or clear it. `found` when no plugin listens.
fn search_event(
    level: &mut Level,
    hopper: BlockPos,
    search: BlockPos,
    destination: bool,
    found: Option<ContainerRef>,
) -> Option<ContainerRef> {
    let Some(hooks) = level.hooks_for(EventKind::HopperSearch) else {
        return found;
    };
    let world = crate::hooks::HookWorld::of(level);
    let (at, keep) = inventory_events::hopper_search(
        &*hooks,
        world,
        hopper,
        search,
        destination,
        found.is_some(),
    );
    if !keep {
        return None;
    }
    if at == search && found.is_some() {
        return found;
    }
    ContainerRef::at_point(level, center(at))
}

/// The center of a block (`getContainerAt(level, pos)` looks there).
fn center(pos: BlockPos) -> Vec3 {
    Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
    )
}

/// `suckInItems`: one item from the container above, or item entities above.
fn suck_in_items(level: &mut Level, pos: BlockPos, attempt: &mut asking::Attempt) -> bool {
    suck(level, ContainerRef::Block(pos), center(pos), true, attempt)
}

/// `HopperBlockEntity.suckInItems(level, hopper)` for a hopper minecart whose `getLevelX/Y/Z`
/// is `point`.
pub fn suck_into_entity(
    level: &mut Level,
    id: hybrid_world::entity::EntityId,
    point: Vec3,
) -> bool {
    // A hopper minecart asks plugins in every tick, as on Paper.
    let attempt = &mut asking::Attempt::default();
    suck(level, ContainerRef::Entity(id), point, false, attempt)
}

/// `suckInItems` of a hopper at `point` (`getLevelX/Y/Z`); `grid_aligned` for hopper blocks
/// (a full block above stops them).
fn suck(
    level: &mut Level,
    me: ContainerRef,
    point: Vec3,
    grid_aligned: bool,
    attempt: &mut asking::Attempt,
) -> bool {
    let above_point = Vec3::new(point.x, point.y + 1.0, point.z);
    let above = BlockPos::containing(above_point.x, above_point.y, above_point.z);
    let mut source = ContainerRef::at_point(level, above_point);
    if level.hooks_for(EventKind::HopperSearch).is_some() {
        let hopper = BlockPos::containing(point.x, point.y, point.z);
        source = search_event(level, hopper, above, false, source);
        // A handler may have removed the hopper, which then takes nothing.
        if !me.is_present(level) {
            return false;
        }
    }
    if let Some(source) = source {
        for slot in source.slots_for_face(level, Direction::Down) {
            if !source.unpack_when_ready(level, slot) {
                return false;
            }
            let stack = source.get(level, slot);
            if stack.is_empty() || !source.can_take(level, slot, &stack, Direction::Down) {
                continue;
            }
            if source.takes_only_into_empty(level)
                && !(0..me.size(level)).any(|i| me.get(level, i).is_empty())
            {
                continue;
            }
            let minecart = match me {
                ContainerRef::Entity(id) => Some(id),
                _ => None,
            };
            let writes = level.plugin_writes();
            let asks = attempt.asks(level, me, &stack, None);
            let moved = if asks {
                move_event_dir(level, source, me, &stack, minecart, false)
            } else {
                Some(stack.with_count(1))
            };
            let Some(moved) = moved else {
                wait_after_cancel(level, me);
                return false;
            };
            if !unchanged_by_plugins(level, writes, (source, slot, &stack), me) {
                return false;
            }
            let count = moved.count;
            // `tryTakeInItemFromSlot`: the item leaves the source first (its block entity
            // `setChanged`s), and comes back when the hopper takes nothing.
            if source.remove_one_notifying(level, slot) {
                let rest = add_item(level, Some(source), me, moved, None);
                if rest.count < count || rest.is_empty() {
                    give_back(level, source, slot, &stack, &rest);
                    source.set_changed(level);
                    return true;
                }
                if let Some(s) = source.get_mut(level, slot) {
                    *s = stack;
                }
                attempt.no_room |= asks;
                continue;
            }
            let rest = add_item(level, Some(source), me, moved, None);
            if rest.count < count || rest.is_empty() {
                source.remove_one(level, slot);
                give_back(level, source, slot, &stack, &rest);
                source.set_changed(level);
                return true;
            }
            attempt.no_room |= asks;
        }
        return false;
    }
    let state = level.block(above);
    let shape = state.collision_shape();
    let full = shape.len() == 1 && shape.first() == Some(&[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
    let blocked = grid_aligned && full && !(state.is(ids::BEEHIVE) || state.is(ids::BEE_NEST));
    if blocked {
        return false;
    }
    // `getItemsAtAndAbove`: the suck box (`Block.column(16, 11, 32)`) at the hopper.
    let (x, y, z) = (point.x - 0.5, point.y - 0.5, point.z - 0.5);
    let aabb = Aabb::new(x, y + 11.0 / 16.0, z, x + 1.0, y + 2.0, z + 1.0);
    let mut found = Vec::new();
    level
        .entities
        .store
        .for_each_in(&aabb, false, |id| found.push(id));
    for id in found {
        if add_item_entity(level, me, id) {
            return true;
        }
    }
    false
}

/// `addItem(container, itemEntity)`: whether all of the item entity's stack went in (it is
/// then removed); what does not fit stays.
pub fn add_item_entity(
    level: &mut Level,
    into: ContainerRef,
    id: hybrid_world::entity::EntityId,
) -> bool {
    let Some(stack) = level.entities.item(id).map(|d| d.stack.clone()) else {
        return false;
    };
    if stack.is_empty() || !pickup_allowed(level, into, id, &stack) {
        return false;
    }
    let count = stack.count;
    let rest = add_item(level, None, into, stack, None);
    if rest.is_empty() {
        if let Some(data) = level.entities.item_mut(id) {
            *data.stack = ItemStack::EMPTY;
        }
        level.despawn(id);
        return true;
    }
    if rest.count < count
        && let Some(data) = level.entities.item_mut(id)
    {
        *data.stack = rest;
        if let Some(mut entity) = level.entities.store.get_mut(id) {
            entity.mark_data_dirty();
        }
    }
    false
}

/// Whether plugins let the hopper or hopper minecart `into` pick up the item entity `id`
/// holding `stack` (Bukkit's `InventoryPickupItemEvent`). `true` when no plugin listens.
fn pickup_allowed(
    level: &Level,
    into: ContainerRef,
    id: hybrid_world::entity::EntityId,
    stack: &ItemStack,
) -> bool {
    let Some(hooks) = level.hooks_for(EventKind::InventoryPickupItem) else {
        return true;
    };
    let store = &level.entities.store;
    let (at, minecart) = match into {
        ContainerRef::Block(p) | ContainerRef::Double(p, _) | ContainerRef::Composter(p, _) => {
            (center(p), 0)
        }
        ContainerRef::Entity(m) => store
            .get(m)
            .map_or((Vec3::default(), 0), |e| (e.pos(), e.uuid())),
    };
    let item = store.get(id).map_or(0, |e| e.uuid());
    let world = crate::hooks::HookWorld::of(level);
    inventory_events::container_pickup(&*hooks, world, at, minecart, item, stack)
}

/// `HopperBlockEntity.addItem(from, container, stack, face)`: what does not fit.
pub fn add_item(
    level: &mut Level,
    from: Option<ContainerRef>,
    into: ContainerRef,
    mut stack: ItemStack,
    face: Option<Direction>,
) -> ItemStack {
    let slots = match face {
        Some(face) => into.slots_for_face(level, face),
        None => (0..into.size(level)).collect(),
    };
    for slot in slots {
        if stack.is_empty() {
            break;
        }
        stack = try_move_in_item(level, from, into, stack, slot);
    }
    stack
}

/// `tryMoveInItem`.
fn try_move_in_item(
    level: &mut Level,
    from: Option<ContainerRef>,
    into: ContainerRef,
    mut stack: ItemStack,
    slot: usize,
) -> ItemStack {
    if !into.unpack_when_ready(level, slot) || !into.can_place(level, slot, &stack) {
        return stack;
    }
    let current = into.get(level, slot);
    let was_empty = into.is_empty_unpacking(level);
    // The container can have a lower limit than the item, even below an existing count.
    // Leave all excess in the caller's stack, including on the first insert into a slot.
    let limit = into
        .max_stack(level, slot)
        .min(item::max_stack_size(&stack));
    if limit <= 0 {
        return stack;
    }
    if current.is_empty() {
        let placed = if stack.count <= limit {
            std::mem::take(&mut stack)
        } else {
            stack.split(limit)
        };
        into.set(level, slot, placed);
    } else {
        if current.count >= limit || !current.same_item_same_components(&stack) {
            return stack;
        }
        let Some(target) = into.get_mut(level, slot) else {
            return stack;
        };
        let n = stack.count.min(limit - current.count);
        target.grow(n);
        stack.shrink(n);
    }
    let move_item_speed = level.settings.hopper_transfer_cooldown;
    if was_empty
        && let Some(target) = into.hopper()
        && let Some(BlockEntity::Hopper(h)) = level.block_entity(target)
        && h.cooldown_time <= move_item_speed
    {
        let target_time = h.ticked_game_time;
        let skip = match from.and_then(ContainerRef::hopper) {
            Some(f) => match level.block_entity(f) {
                Some(BlockEntity::Hopper(src)) if target_time >= src.ticked_game_time => 1,
                _ => 0,
            },
            None => 0,
        };
        if let Some(BlockEntity::Hopper(h)) = level.block_entity_mut(target) {
            h.cooldown_time = move_item_speed - skip;
        }
    }
    into.set_changed(level);
    stack
}
