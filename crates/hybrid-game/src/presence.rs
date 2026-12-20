//! Players of other worlds as a world sees them (`ServerLevel.getPlayerInAnyDimension`): where
//! a projectile's owner is after it went through a portal.
//!
//! Each world publishes its players at the end of its tick; a reader sees what was published
//! in the ticks before its own, so every world reads the same values whatever order (or
//! threads) the worlds tick in, as Vanilla's levels see the players after the previous
//! connection tick.

use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use hybrid_base::Vec3;
use hybrid_protocol::packets::play::serverbound::Hand;

pub use crate::state::presence::{
    Elsewhere, PLAYER_PROPS, PlayerValues, PlayersElsewhere, Presence, RemotePlayer, life,
};

impl Presence {
    /// The respawns of this login: the player object an attached rocket follows across worlds.
    pub fn lives(&self) -> u32 {
        self.lives.load(Ordering::Acquire)
    }

    /// The player respawned (`PlayerList.respawn`): a new player object.
    pub fn respawned(&self) {
        self.lives.fetch_add(1, Ordering::AcqRel);
    }

    /// The connection's live item use hand, independent of tick-end positions.
    pub fn item_use_hand(&self) -> Option<Hand> {
        match self.item_use.load(Ordering::Acquire) {
            1 => Some(Hand::MainHand),
            3 => Some(Hand::OffHand),
            _ => None,
        }
    }

    /// The connection's default visibility, also while the player changes worlds.
    pub fn hidden_by_default(&self) -> bool {
        self.hidden.load(Ordering::Acquire)
    }

    /// Publishes an owner change to the entity flag immediately for command completions.
    pub fn set_hidden_by_default(&self, hidden: bool) {
        self.hidden.store(hidden, Ordering::Release);
    }

    /// The player as it is at the end of server tick `tick`.
    pub fn publish(&self, tick: u64, player: RemotePlayer) {
        self.positions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .publish(tick, player);
    }

    /// What the plugin bridge read of the player as its world ended server tick `tick`.
    pub fn publish_values(&self, tick: u64, values: PlayerValues) {
        self.values
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .publish(tick, values);
    }

    /// The values published before server tick `tick` ([`Presence::read`]).
    pub fn read_values(&self, tick: u64) -> Option<PlayerValues> {
        self.values
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .read(tick)
    }

    /// The player as its world published it last.
    pub fn latest(&self) -> Option<RemotePlayer> {
        self.positions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .now
    }

    /// Where the player's feet were as its world published it last ([`Presence::latest`]).
    pub fn latest_pos(&self) -> Option<Vec3> {
        self.positions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .now
            .as_ref()
            .map(|p| p.pos)
    }

    /// The player as published before server tick `tick`.
    pub fn read(&self, tick: u64) -> Option<RemotePlayer> {
        self.positions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .read(tick)
    }
}

impl std::fmt::Debug for Elsewhere {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() {
            "Elsewhere"
        } else {
            "Nowhere"
        })
    }
}

impl Elsewhere {
    /// The player `uuid` online in another world.
    pub fn find(&self, uuid: u128) -> Option<RemotePlayer> {
        self.0.as_ref()?.find(uuid)
    }

    /// [`PlayersElsewhere::values`].
    pub fn values(&self, uuid: u128) -> Option<PlayerValues> {
        self.0.as_ref()?.values(uuid)
    }

    /// The name of the player `uuid` online in another world.
    pub fn name(&self, uuid: u128) -> Option<String> {
        self.0.as_ref()?.name(uuid)
    }

    /// `getEntityInAnyDimension` of a projectile's owner `uuid` that is not in this world: a
    /// player online in another world, the player object it is now.
    pub fn cause(&self, uuid: Option<u128>) -> Option<crate::state::damage::RemoteCause> {
        let uuid = uuid?;
        self.find(uuid).map(|r| crate::state::damage::RemoteCause {
            uuid,
            world: r.world,
            life: r.life(),
        })
    }

    /// [`PlayersElsewhere::set_tick`].
    pub fn set_tick(&self, tick: u64) {
        if let Some(e) = &self.0 {
            e.set_tick(tick);
        }
    }
}

/// Publishes where every player of world `world` is at the end of server tick `tick`.
pub fn publish(entities: &crate::state::Entities, world: u16, tick: u64) {
    for (id, p) in entities.all_players() {
        let Some(e) = entities.store.get(id) else {
            continue;
        };
        let pos = e.pos();
        let rot = e.rot();
        let eye = crate::player::player_eye_height(entities, id);
        let fall_flying = e
            .flags()
            .contains(hybrid_world::entity::EntityFlags::FALL_FLYING);
        let rocket_hand = if fall_flying {
            crate::firework::hand_angle(entities, id)
        } else {
            Vec3::ZERO
        };
        p.connection.presence.publish(
            tick,
            RemotePlayer {
                eye: Vec3::new(pos.x, pos.y + eye, pos.z),
                pos,
                rot: (rot.y_rot, rot.x_rot),
                alive: !p.survival.is_dead_or_dying(),
                spectator: p.game_mode == hybrid_config::GameMode::Spectator,
                world,
                velocity: e.velocity(),
                fall_flying,
                rocket_hand,
                network_id: e.network_id().0,
                lives: p.connection.presence.lives(),
            },
        );
    }
}

/// The players of a world and where their feet are, as [`publish`] publishes them.
pub fn positions(entities: &crate::state::Entities) -> impl Iterator<Item = (u128, Vec3)> + '_ {
    entities
        .all_players()
        .filter_map(|(id, _)| entities.store.get(id).map(|e| (e.uuid(), e.pos())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reader in tick 5 sees what was published in tick 4, whether the owner's world
    /// already ticked 5 or not.
    #[test]
    fn readers_see_the_tick_before() {
        let p = Presence::default();
        let at = |x: f64| RemotePlayer {
            eye: Vec3::new(x, 0.0, 0.0),
            pos: Vec3::new(x, 0.0, 0.0),
            rot: (0.0, 0.0),
            alive: true,
            spectator: false,
            world: 0,
            velocity: Vec3::ZERO,
            fall_flying: false,
            rocket_hand: Vec3::ZERO,
            network_id: 0,
            lives: 0,
        };
        p.publish(4, at(4.0));
        assert_eq!(p.read(5), Some(at(4.0)));
        p.publish(5, at(5.0));
        assert_eq!(p.read(5), Some(at(4.0)));
        assert_eq!(p.read(6), Some(at(5.0)));
        assert_eq!(p.latest(), Some(at(5.0)));
    }
}
