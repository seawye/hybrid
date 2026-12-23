//! What a dying mob carries besides its equipment: the inventories of piglins and allays, the
//! chest of a mount. It joins the death's drops, so plugins see and change all of them, and
//! stays in the mob while they do.

use hybrid_data::names;
use hybrid_world::entity::EntityId;

use super::super::fam::{brainy, companion, mount};
use super::super::{Kind, equipment};
use crate::item::{EquipmentSlot, ItemStack};
use crate::state::context::Env;
use crate::state::{Entities, Level};

/// What [`add_drops`] put into the drops: [`clear`] takes it out of the mob.
#[derive(Clone, Copy, Default)]
pub(super) struct Dropped {
    contents: bool,
    hand: bool,
}

/// `Piglin.dropCustomDeathLoot` (only with `loot`, as `shouldDropLoot`) and the `dropEquipment`
/// of allays and horses: copies of what the mob carries join `drops`. The caller must
/// [`clear`] the mob before anything but the drops event can read it.
pub(super) fn add_drops(
    level: &Level,
    ents: &Entities,
    target: EntityId,
    loot: bool,
    drops: &mut Vec<ItemStack>,
) -> Dropped {
    let data = level.game_data();
    let Some(m) = ents.mob(target) else {
        return Dropped::default();
    };
    let before = drops.len();
    let mut dropped = Dropped {
        contents: true,
        hand: false,
    };
    match m.kind {
        Kind::Piglin if loot => drops.extend_from_slice(&brainy::state(m).inventory),
        Kind::Allay => {
            drops.extend_from_slice(super::super::inventory(m).unwrap_or_default());
            // The held item always drops, unless it vanishes.
            let held = m.equipment.get(EquipmentSlot::MainHand);
            if !held.is_empty() && !equipment::prevents_drop(data, held) {
                drops.push(held.clone());
                dropped.hand = true;
            }
        }
        kind if companion::is_horse(kind) => {
            let mount = companion::st(m);
            drops.extend(
                (mount.inventory.iter())
                    .filter(|s| !equipment::prevents_drop(data, s))
                    .cloned(),
            );
            if mount.chest {
                drops.push(equipment::stack(names::item::CHEST));
            }
        }
        _ => return Dropped::default(),
    }
    // `spawnAtLocation` leaves out empty and broken stacks.
    let mut i = 0;
    drops.retain(|s| {
        i += 1;
        i <= before || !s.is_empty() && !crate::item::is_broken(s)
    });
    dropped
}

/// The tasks after the death's event: the mob no longer has what it dropped, whatever a
/// handler put there meanwhile.
pub(super) fn clear(ents: &mut Entities, env: &mut Env<'_>, target: EntityId, dropped: Dropped) {
    let Some(m) = ents.mob_mut(target).filter(|_| dropped.contents) else {
        return;
    };
    match m.kind {
        Kind::Piglin => brainy::state_mut(m).inventory.fill(ItemStack::EMPTY),
        Kind::Allay => {
            *mount::allay::allay_mut(m).inventory = ItemStack::EMPTY;
            if dropped.hand {
                let (_, equipped) =
                    crate::equip::mob_swap_slot(m, EquipmentSlot::MainHand, ItemStack::EMPTY);
                equipped.emit_to(ents, env.out, target);
            }
        }
        _ => {
            let mount = companion::st_mut(m);
            mount.inventory.clear();
            mount.chest = false;
        }
    }
}
