//! `AbstractArrow.playerTouch` of the arrows and tridents a player touches, with Bukkit's
//! `PlayerPickupArrowEvent` (`PLAYER_PICKUP_ARROW`).

use hybrid_base::Aabb;
use hybrid_world::entity::EntityId;

use crate::item::ItemStack;
use crate::mob::missile::MissileKind;
use crate::state::Level;

/// The arrows and tridents in `reach` that the player `id` takes; each taken one goes to
/// `taken` with the player (the caller sends `take` and removes it).
pub fn take(
    level: &mut Level,
    reach: &Aabb,
    player: &mut crate::state::PlayerData,
    id: EntityId,
    taken: &mut Vec<(EntityId, EntityId)>,
) {
    let mut projectiles = Vec::new();
    level
        .entities
        .store
        .for_each_non_player_in(reach, |e| projectiles.push(e));
    for p in projectiles {
        if cancelled(level, player, id, p) {
            continue;
        }
        if super::projectile::try_pickup(&mut level.entities, p, player, id) {
            taken.push((p, id));
        }
    }
}

/// The stack Paper's `playerTouch` offers in `PlayerPickupArrowEvent`: of a projectile that
/// anybody may pick up (`Pickup.ALLOWED`), in the ground (a trident also when returning) and
/// no longer shaking.
fn offered(level: &Level, p: EntityId) -> Option<ItemStack> {
    let ents = &level.entities;
    if let Some(a) = ents.arrow(p) {
        return (a.in_ground && a.shake <= 0 && a.pickup == 1).then(|| a.item.clone());
    }
    let d = ents.missile(p)?;
    let returning = d.ints[2] & super::fam::undead::trident::RETURNING != 0;
    (d.kind == MissileKind::Trident
        && !d.removed
        && d.pickup == 1
        && (d.in_ground || returning)
        && d.shake == 0)
        .then(|| d.item.clone())
}

/// Fires `PLAYER_PICKUP_ARROW` for a projectile the player has room for; whether a handler
/// cancelled it.
fn cancelled(level: &Level, player: &crate::state::PlayerData, id: EntityId, p: EntityId) -> bool {
    let kind = crate::hooks::EventKind::PlayerPickupArrow;
    let Some(hooks) = level.hooks_for(kind) else {
        return false;
    };
    let Some(item) = offered(level, p).filter(|i| !i.is_empty()) else {
        return false;
    };
    if player.inventory.room_for(&item) <= 0 {
        return false;
    }
    let store = &level.entities.store;
    let (Some(uuid), Some(arrow)) = (
        store.get(id).map(|e| e.uuid()),
        store.get(p).map(|e| e.uuid()),
    ) else {
        return false;
    };
    crate::gameplay_events::player_event(
        &*hooks,
        crate::hooks::HookWorld::of(level),
        kind,
        uuid,
        |e| {
            e.other = arrow;
            e.item = crate::hooks::item_snbt(&item);
        },
    )
    .is_some_and(|e| e.cancelled)
}
