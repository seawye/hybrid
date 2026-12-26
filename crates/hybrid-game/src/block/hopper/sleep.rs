//! Sleeping hoppers: a hopper whose last `tryMoveItems` moved nothing and changed nothing
//! skips the next attempts until something the attempt reads changes. The attempt is a
//! function of the hopper's own stacks and state, the blocks in front and above (with the
//! other halves of double chests there), their block entities, the entities where the hopper
//! looks for container entities and items, and the answers of plugins it asked; while
//! none of these changes, it would move nothing again. Every transfer still runs Vanilla's
//! code in the tick Vanilla runs it.

use crate::hooks::EventKind;
use hybrid_base::{Aabb, BlockPos, Direction};
use hybrid_data::block::BlockState;
use hybrid_data::block::property::FACING;

use crate::block::container::ContainerRef;
use crate::state::level::Level;
use crate::state::level::block_entity::BlockEntity;

pub use crate::state::block::hopper::sleep::Sleep;
use crate::state::block::hopper::sleep::Watched;

impl Default for Watched {
    fn default() -> Self {
        Watched {
            pos: BlockPos::default(),
            state: BlockState::AIR,
            block_entity: false,
            container: false,
        }
    }
}

impl Sleep {
    /// Whether the hopper sleeps.
    pub fn is_asleep(&self) -> bool {
        self.since.is_some()
    }
}

/// Runtime state, not data: hoppers compare equal whether they sleep or not.
impl PartialEq for Sleep {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Whether a hopper may sleep now after an attempt that came to no move of an item (or did:
/// `moves`): the rule is on and the attempt asked plugins nothing. They hear of every search, and
/// of a move they may refuse now and allow later. An item to pick up keeps the hopper awake by
/// itself ([`Sleep::holds`]).
fn allowed(level: &Level, moves: bool) -> bool {
    level.settings.hopper_sleep
        && !level.wants_hook(EventKind::HopperSearch)
        && !(moves && level.wants_hook(EventKind::InventoryMoveItem))
}

/// What an attempt starts from: whether it may put the hopper to sleep, and the change marks
/// it must leave as they are to do so.
pub(super) struct Mark(Option<(u64, (u64, u64))>);

impl Mark {
    /// Before an attempt.
    pub(super) fn before(level: &Level) -> Mark {
        Mark(allowed(level, false).then(|| marks(level)))
    }

    /// After an attempt that moved nothing: when it changed no block and no block entity
    /// either, the hopper at `pos` sleeps until something it read changes. `moves`: the attempt
    /// came to a move plugins are asked about.
    pub(super) fn moved_nothing(
        self,
        level: &mut Level,
        pos: BlockPos,
        state: BlockState,
        moves: bool,
    ) {
        if let Some(before) = self.0
            && before == marks(level)
            && allowed(level, moves)
        {
            let sleep = watch(level, pos, state, before.0);
            if let Some(BlockEntity::Hopper(h)) = level.block_entities.get_mut_unchanged(pos) {
                let asked_at = h.sleep.asked_at;
                h.sleep = Sleep {
                    moves,
                    asked_at,
                    ..sleep
                };
            }
        }
    }
}

/// The block entity change sequence and the chunks' read key (every block change).
fn marks(level: &Level) -> (u64, (u64, u64)) {
    (
        level.block_entities.change_seq(),
        level.chunks.view().read_key(),
    )
}

/// Whether the hopper at `pos` (with `state`) still sleeps: its attempt would move nothing.
/// A hopper that wakes forgets its sleep.
pub(super) fn asleep(level: &mut Level, pos: BlockPos, state: BlockState) -> bool {
    let Some(BlockEntity::Hopper(h)) = level.block_entity(pos) else {
        return false;
    };
    let Some(since) = h.sleep.since else {
        return false;
    };
    if allowed(level, h.sleep.moves) && h.sleep.holds(level, pos, state, since) {
        return true;
    }
    if let Some(BlockEntity::Hopper(h)) = level.block_entities.get_mut_unchanged(pos) {
        h.sleep.since = None;
    }
    false
}

/// The sleep of the hopper at `pos` after an attempt that read the world as it is now.
fn watch(level: &Level, pos: BlockPos, state: BlockState, since: u64) -> Sleep {
    let facing = state.get(FACING).unwrap_or(Direction::Down);
    let mut sleep = Sleep {
        since: Some(since),
        state: Some(state),
        ..Sleep::default()
    };
    for (at, front) in [
        (pos.relative(facing), true),
        (pos.relative(Direction::Up), false),
    ] {
        let container = ContainerRef::at_block(level, at);
        sleep.add(level, at);
        if let Some(ContainerRef::Double(a, b)) = container {
            sleep.add(level, if a == at { b } else { a });
        }
        if container.is_none() {
            if front {
                sleep.entities_front = true;
            } else {
                sleep.entities_above = true;
            }
        }
    }
    sleep
}

impl Sleep {
    fn add(&mut self, level: &Level, pos: BlockPos) {
        if let Some(w) = self.watched.get_mut(usize::from(self.len)) {
            *w = Watched {
                pos,
                state: level.block(pos),
                block_entity: level.block_entity(pos).is_some(),
                container: ContainerRef::at(level, pos).is_some(),
            };
            self.len += 1;
        }
    }

    /// Whether nothing the attempt read changed since `since`.
    fn holds(&self, level: &Level, pos: BlockPos, state: BlockState, since: u64) -> bool {
        let store = &level.block_entities;
        if self.state != Some(state) || store.changed(pos).is_none_or(|c| c > since) {
            return false;
        }
        let watched = self.watched.get(..usize::from(self.len)).unwrap_or(&[]);
        for w in watched {
            if level.block(w.pos) != w.state {
                return false;
            }
            match store.changed(w.pos) {
                Some(c) if !w.block_entity || (w.container && c > since) => return false,
                None if w.block_entity => return false,
                _ => {}
            }
        }
        let (x, y, z) = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
        if self.entities_above {
            // The suck box (`Block.column(16, 11, 32)`), which holds the container entity
            // search box of the block above.
            let suck = Aabb::new(x, y + 11.0 / 16.0, z, x + 1.0, y + 2.0, z + 1.0);
            if any_entity(level, &suck, true) {
                return false;
            }
        }
        if self.entities_front {
            let facing = state.get(FACING).unwrap_or(Direction::Down);
            let front = pos.relative(facing);
            let (x, y, z) = (f64::from(front.x), f64::from(front.y), f64::from(front.z));
            if any_entity(level, &Aabb::new(x, y, z, x + 1.0, y + 1.0, z + 1.0), false) {
                return false;
            }
        }
        true
    }
}

/// Whether the box of an entity the attempt reads intersects `aabb`: a container entity
/// (`EntitySelector.CONTAINER_ENTITY_SELECTOR`), and with `items` an item entity
/// (`getItemsAtAndAbove`). Other entities (a mob walking over the hopper) change nothing the
/// attempt reads.
fn any_entity(level: &Level, aabb: &Aabb, items: bool) -> bool {
    let ents = &level.entities;
    let mut any = false;
    ents.store.for_each_in(aabb, false, |id| {
        any = any || ents.container_items(id).is_some() || (items && ents.item(id).is_some());
    });
    any
}

#[cfg(test)]
mod tests;
