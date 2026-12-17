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

pub use crate::state::presence::{Elsewhere, PlayersElsewhere, Presence, RemotePlayer};

impl Presence {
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
        let mut s = self
            .positions
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if s.tick != tick {
            s.before = s.now;
            s.tick = tick;
        }
        s.now = Some(player);
    }

    /// The player as its world published it last.
    pub fn latest(&self) -> Option<RemotePlayer> {
        self.positions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .now
    }

    /// The player as published before server tick `tick`.
    pub fn read(&self, tick: u64) -> Option<RemotePlayer> {
        let s = self
            .positions
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if s.tick >= tick { s.before } else { s.now }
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
        p.connection.presence.publish(
            tick,
            RemotePlayer {
                eye: Vec3::new(pos.x, pos.y + eye, pos.z),
                pos,
                rot: (rot.y_rot, rot.x_rot),
                alive: !p.survival.is_dead_or_dying(),
                spectator: p.game_mode == hybrid_config::GameMode::Spectator,
                world,
            },
        );
    }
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
        };
        p.publish(4, at(4.0));
        assert_eq!(p.read(5), Some(at(4.0)));
        p.publish(5, at(5.0));
        assert_eq!(p.read(5), Some(at(4.0)));
        assert_eq!(p.read(6), Some(at(5.0)));
        assert_eq!(p.latest(), Some(at(5.0)));
    }
}
