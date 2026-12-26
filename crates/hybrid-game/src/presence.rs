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
    Elsewhere, PLAYER_PROPS, PlayerValues, PlayersElsewhere, Presence, RemotePlayer, Told, life,
};

pub use hybrid_world::tracking::may_see;

/// The most entities one player is told to see otherwise than by their default.
const MAX_TOLD: usize = 65_536;

/// What the `votes` of plugins come to: hidden while one of them hides.
fn visible<'a>(votes: impl IntoIterator<Item = &'a (Option<u32>, bool)>) -> Option<bool> {
    votes.into_iter().map(|v| v.1).reduce(|a, b| a && b)
}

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

    /// Whether plugins told this player to see something otherwise than by its default; false
    /// for nearly every player, and then nobody asks [`Presence::told`].
    #[inline]
    pub fn has_told(&self) -> bool {
        self.has_told.load(Ordering::Acquire)
    }

    /// What plugins told this player about the entity or player `uuid`: to see it (true), not
    /// to see it (false), or nothing (its default counts; [`may_see`]). One plugin that hides it
    /// outweighs all that show it.
    #[inline]
    pub fn told(&self, uuid: u128) -> Option<bool> {
        if !self.has_told() {
            return None;
        }
        let told = self.told.read().unwrap_or_else(PoisonError::into_inner);
        told.get(&uuid).map(|t| t.visible)
    }

    /// [`Presence::told`] without what `plugin` told.
    pub fn told_by_others(&self, uuid: u128, plugin: Option<u32>) -> Option<bool> {
        if !self.has_told() {
            return None;
        }
        let told = self.told.read().unwrap_or_else(PoisonError::into_inner);
        visible(told.get(&uuid)?.votes.iter().filter(|v| v.0 != plugin))
    }

    /// The vote of `plugin` (its number, `None` for the server itself): this player sees the
    /// entity or player `uuid` or not, `None` to take the vote back. `false` when it was told
    /// about too many already.
    pub fn tell(&self, uuid: u128, plugin: Option<u32>, vote: Option<bool>) -> bool {
        if vote.is_none() && !self.has_told() {
            return true;
        }
        let mut told = self.told.write().unwrap_or_else(PoisonError::into_inner);
        if vote.is_some() && told.len() >= MAX_TOLD && !told.contains_key(&uuid) {
            return false;
        }
        let mut votes = told.remove(&uuid).map_or_else(Vec::new, |t| t.votes);
        votes.retain(|v| v.0 != plugin);
        votes.extend(vote.map(|visible| (plugin, visible)));
        if let Some(visible) = visible(&votes) {
            told.insert(uuid, Told { visible, votes });
        }
        self.has_told.store(!told.is_empty(), Ordering::Release);
        true
    }

    /// The default visibility of the entity or player `uuid` changed, by `plugin`: what that
    /// plugin told goes, as Bukkit's `resetAndHideEntity` and `resetAndShowEntity` forget it, and
    /// so does every vote to see it. The other plugins' votes to hide it stay.
    pub fn default_changed(&self, uuid: u128, plugin: Option<u32>) {
        if !self.has_told() {
            return;
        }
        let mut told = self.told.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(t) = told.get_mut(&uuid) {
            t.votes.retain(|v| v.0 != plugin && !v.1);
            t.visible = false;
            if t.votes.is_empty() {
                told.remove(&uuid);
            }
        }
        self.has_told.store(!told.is_empty(), Ordering::Release);
    }

    /// Forgets what every plugin told this player about the entity or player `uuid`.
    pub fn forget_told(&self, uuid: u128) {
        if !self.has_told() {
            return;
        }
        let mut told = self.told.write().unwrap_or_else(PoisonError::into_inner);
        told.remove(&uuid);
        self.has_told.store(!told.is_empty(), Ordering::Release);
    }

    /// Takes back every vote of `plugin`; what this player was told otherwise before, with what
    /// it was told.
    pub fn withdraw(&self, plugin: u32) -> Vec<(u128, bool)> {
        if !self.has_told() {
            return Vec::new();
        }
        let mut changed = Vec::new();
        let mut told = self.told.write().unwrap_or_else(PoisonError::into_inner);
        told.retain(|&uuid, t| {
            t.votes.retain(|v| v.0 != Some(plugin));
            let left = visible(&t.votes);
            if left != Some(t.visible) {
                changed.push((uuid, t.visible));
            }
            t.visible = left.unwrap_or(t.visible);
            left.is_some()
        });
        self.has_told.store(!told.is_empty(), Ordering::Release);
        changed
    }

    /// Everything plugins told this player ([`Presence::told`]).
    pub fn all_told(&self) -> Vec<(u128, bool)> {
        if !self.has_told() {
            return Vec::new();
        }
        let told = self.told.read().unwrap_or_else(PoisonError::into_inner);
        told.iter().map(|(&uuid, t)| (uuid, t.visible)).collect()
    }

    /// Whether the player travels between worlds (out of one, not yet in another): what it
    /// published last is all there is of it ([`Self::read_values`]).
    pub fn in_transit(&self) -> bool {
        self.transit.load(Ordering::Acquire)
    }

    /// The player left its world to travel (`true`) or landed in one (`false`).
    pub fn set_transit(&self, transit: bool) {
        self.transit.store(transit, Ordering::Release);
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

    /// What the plugin bridge read of the player as it entered its world, before its world
    /// ends a tick with it: a joining player's callbacks (its command tree's permission checks)
    /// read it from the world's own thread, which cannot lend the world then.
    pub fn publish_joined_values(&self, values: PlayerValues) {
        self.values
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .set_now(values);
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
    pub fn values(&self, uuid: u128) -> Option<(PlayerValues, bool)> {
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

    /// Hidden while one plugin hides, whatever the others say; the votes of a plugin go together.
    #[test]
    fn one_plugin_that_hides_outweighs_the_others() {
        let (p, a, b) = (Presence::default(), Some(0), Some(1));
        assert!(p.tell(7, a, Some(false)) && p.tell(7, b, Some(false)));
        assert!(p.tell(7, b, None));
        assert_eq!(p.told(7), Some(false), "a still hides");
        assert_eq!(
            (p.told_by_others(7, a), p.told_by_others(7, b)),
            (None, Some(false))
        );
        assert!(p.tell(7, b, Some(true)) && p.tell(8, b, Some(true)));
        assert_eq!(p.told(7), Some(false));
        assert_eq!(p.withdraw(0), [(7, false)]);
        assert_eq!(p.told(7), Some(true));
        assert_eq!(p.withdraw(1).len(), 2);
        assert!(!p.has_told());
    }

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

    /// A joining player's values are there for its join's callbacks before its world ends a
    /// tick with it; the end of that tick publishes over them as usual.
    #[test]
    fn joined_values_are_read_before_the_first_tick_ends() {
        let p = Presence::default();
        let values = |health: f64| PlayerValues {
            world: 0,
            generation: 1,
            pos: Vec3::ZERO,
            rot: (0.0, 0.0),
            velocity: Vec3::ZERO,
            props: [health; PLAYER_PROPS],
        };
        assert_eq!(p.read_values(u64::MAX), None);
        p.publish_joined_values(values(20.0));
        assert_eq!(p.read_values(u64::MAX), Some(values(20.0)));
        p.publish_values(7, values(19.0));
        assert_eq!(p.read_values(7), Some(values(20.0)));
        assert_eq!(p.read_values(8), Some(values(19.0)));
    }
}
