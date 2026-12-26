//! When a hopper asks plugins about a move (`INVENTORY_MOVE_ITEM`). A move that finds no room
//! runs in every tick, as in Vanilla, but plugins hear of it only once per transfer cooldown, as
//! on Paper. A move that has room is always asked about.

use hybrid_base::{BlockPos, Direction};

use crate::block::container::ContainerRef;
use crate::hooks::EventKind;
use crate::item::{self, ItemStack};
use crate::state::level::Level;
use crate::state::level::block_entity::BlockEntity;

/// One `tryMoveItems` of a hopper, as plugins see it.
#[derive(Default)]
pub(super) struct Attempt {
    /// Plugins were asked less than a transfer cooldown ago about a move without room.
    quiet: bool,
    /// It came to a move plugins are asked about, whether one listens or not.
    pub(super) moves: bool,
    /// A move they were asked about found no room.
    pub(super) no_room: bool,
}

impl Attempt {
    /// Before an attempt of the hopper at `pos`.
    pub(super) fn begin(level: &Level, pos: BlockPos) -> Attempt {
        let asked = match level.block_entity(pos) {
            Some(BlockEntity::Hopper(h)) => h.sleep.asked_at,
            _ => None,
        };
        let wait = i64::from(level.settings.hopper_transfer_cooldown);
        Attempt {
            quiet: asked.is_some_and(|at| (0..wait).contains(&(level.game_time() - at))),
            ..Attempt::default()
        }
    }

    /// Whether plugins are asked about moving one item of `stack` into `into`.
    pub(super) fn asks(
        &mut self,
        level: &Level,
        into: ContainerRef,
        stack: &ItemStack,
        face: Option<Direction>,
    ) -> bool {
        self.moves = true;
        !self.quiet || has_room(level, into, stack, face)
    }

    /// After the attempt.
    pub(super) fn end(&self, level: &mut Level, pos: BlockPos) {
        if !self.no_room || !level.wants_hook(EventKind::InventoryMoveItem) {
            return;
        }
        let now = level.game_time();
        if let Some(BlockEntity::Hopper(h)) = level.block_entities.get_mut_unchanged(pos) {
            h.sleep.asked_at = Some(now);
        }
    }
}

/// Whether `addItem` would place an item of `stack` in `into`. Loot that is not rolled yet
/// counts as room.
fn has_room(level: &Level, into: ContainerRef, stack: &ItemStack, face: Option<Direction>) -> bool {
    let fits = |slot| {
        let held = into.get(level, slot);
        let limit = into
            .max_stack(level, slot)
            .min(item::max_stack_size(stack));
        limit > 0
            && (held.is_empty()
                || held.count < limit && held.same_item_same_components(stack))
            && into.can_place(level, slot, stack)
    };
    match face {
        Some(face) => into.slots_for_face(level, face).into_iter().any(fits),
        None => (0..into.size(level)).any(fits),
    }
}
