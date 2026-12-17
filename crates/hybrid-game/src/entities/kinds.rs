//! The kind data and side state of the entities ([`KindData`]).

use hybrid_world::entity::EntityId;

use hybrid_data::entity::{EntityTypeId, ids};

use super::is_mob_kind;
use crate::mob::boss::special::is_special_kind;

pub use crate::state::entities::kinds::KindData;

/// Calls `$m!` with every kind store as `Variant => field`, in the order kinds are matched
/// ([`KindStore::of`]).
macro_rules! kind_stores {
    ($m:ident) => {
        $m!(
            Players => players,
            Items => items,
            FallingBlocks => falling_blocks,
            Arrows => arrows,
            Mobs => mobs,
            Missiles => missiles,
            Clouds => clouds,
            Specials => specials,
            Tnts => primed_tnts,
            Orbs => experience_orbs,
            Boats => boats,
            Knots => knots,
            Minecarts => minecarts,
            Bolts => bolts,
            Decor => decor
        )
    };
}

/// The kind stores: one per group of kinds with own data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KindStore {
    Players,
    Items,
    FallingBlocks,
    Arrows,
    Mobs,
    Missiles,
    Clouds,
    Specials,
    Tnts,
    Orbs,
    Boats,
    Knots,
    Minecarts,
    Bolts,
    Decor,
}

impl KindStore {
    /// The kind store of `kind`; `None` for kinds without own data.
    pub(crate) fn of(kind: EntityTypeId) -> Option<KindStore> {
        Some(if kind == ids::PLAYER {
            KindStore::Players
        } else if kind == ids::ITEM {
            KindStore::Items
        } else if kind == ids::FALLING_BLOCK {
            KindStore::FallingBlocks
        } else if crate::mob::projectile::is_arrow_kind(kind) {
            KindStore::Arrows
        } else if is_mob_kind(kind) {
            KindStore::Mobs
        } else if crate::mob::missile::is_missile_kind(kind) {
            KindStore::Missiles
        } else if kind == ids::AREA_EFFECT_CLOUD {
            KindStore::Clouds
        } else if is_special_kind(kind) {
            KindStore::Specials
        } else if kind == ids::TNT {
            KindStore::Tnts
        } else if kind == ids::EXPERIENCE_ORB {
            KindStore::Orbs
        } else if crate::vehicle::BoatKind::of(kind).is_some() {
            KindStore::Boats
        } else if kind == ids::LEASH_KNOT {
            KindStore::Knots
        } else if crate::minecart::MinecartKind::of(kind).is_some() {
            KindStore::Minecarts
        } else if kind == ids::LIGHTNING_BOLT {
            KindStore::Bolts
        } else if crate::decoration::is_decor_kind(kind) {
            KindStore::Decor
        } else {
            return None;
        })
    }
}

impl KindData {
    /// Removes a kind store row; returns the entity that moved into it.
    pub(super) fn remove_kind_row(&mut self, kind: EntityTypeId, row: u32) -> Option<EntityId> {
        let store = KindStore::of(kind)?;
        macro_rules! remove {
            ($($v:ident => $f:ident),*) => {
                match store {
                    $(KindStore::$v => self.$f.swap_remove(row).and_then(|(_, moved)| moved),)*
                }
            };
        }
        kind_stores!(remove)
    }

    /// Drops the side state of a removed entity.
    pub(super) fn forget(&mut self, id: EntityId) {
        if !self.portals.is_empty() {
            self.portals.remove(&id);
        }
        if !self.max_damage_cooldown.is_empty() {
            self.max_damage_cooldown.remove(&id);
        }
        if !self.equipment_seen.is_empty() {
            self.equipment_seen.remove(&id);
        }
        if !self.registered_attributes.is_empty() {
            self.registered_attributes.remove(&id);
        }
        self.forget_player(id);
        if !self.combat.is_empty() {
            self.combat.remove(&id);
        }
        if !self.pathing.is_empty() {
            self.pathing.remove(&id);
        }
    }

    /// Drops the side state a removed player has.
    pub(super) fn forget_player(&mut self, id: EntityId) {
        self.tags.remove(&id);
        self.persistent.remove(&id);
        if !self.foreign.is_empty() {
            self.foreign.remove(&id);
        }
        if !self.paper.is_empty() {
            self.paper.remove(&id);
        }
        if !self.spawn_info.is_empty() {
            self.spawn_info.remove(&id);
        }
        if !self.orb_info.is_empty() {
            self.orb_info.remove(&id);
        }
        self.extras.remove(&id);
        if !self.stuck_arrows.is_empty() {
            self.stuck_arrows.remove(&id);
        }
    }
}
