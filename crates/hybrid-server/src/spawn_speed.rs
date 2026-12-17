//! `performance.spawning.fast-player-speed`: players moving faster than the limit do not make
//! the chunks around them spawn mobs naturally.

use hybrid_base::Vec3;
use hybrid_base::hash::FxHashMap;
use hybrid_config::{GameMode, WorldRules};
use hybrid_game::entities::Entities;
use hybrid_world::entity::EntityId;

/// A horizontal move of more blocks in one tick is a teleport, not movement.
const TELEPORT: f64 = 8.0;
/// Ticks the speed is averaged over (exponentially).
const WINDOW: f64 = 20.0;
/// Ticks a player stays fast after its speed fell below the limit: a flyer that waits for
/// chunks or turns keeps counting as fast.
const HOLD: u64 = 200;

/// The smoothed horizontal speed of the players of one world.
#[derive(Debug, Default)]
pub(crate) struct PlayerSpeeds {
    /// Position of the last tick, blocks per tick, the tick of the last update and the tick
    /// until which the player counts as fast.
    speeds: FxHashMap<EntityId, (Vec3, f64, u64, u64)>,
    now: u64,
    /// Blocks per second; `None` = off.
    limit: Option<u16>,
}

impl PlayerSpeeds {
    /// With the limit of `performance.spawning.fast-player-speed`.
    pub(crate) fn new(rules: &WorldRules) -> PlayerSpeeds {
        PlayerSpeeds {
            limit: rules.spawning.fast_player_speed.get(),
            ..PlayerSpeeds::default()
        }
    }

    /// Takes this tick's positions of `players` and drops those faster than the limit; without
    /// a limit keeps every player and forgets the speeds.
    pub(crate) fn retain_slow(&mut self, players: &mut Vec<(EntityId, Vec3)>) {
        let Some(limit) = self.limit else {
            self.speeds.clear();
            return;
        };
        self.now += 1;
        let now = self.now;
        let limit = f64::from(limit) / 20.0;
        let speeds = &mut self.speeds;
        players.retain(|&(id, pos)| {
            let entry = speeds.entry(id).or_insert((pos, 0.0, now, 0));
            let moved = (pos.x - entry.0.x).hypot(pos.z - entry.0.z);
            let moved = if moved > TELEPORT { entry.1 } else { moved };
            entry.1 += (moved - entry.1) / WINDOW;
            entry.0 = pos;
            entry.2 = now;
            if entry.1 > limit {
                entry.3 = now + HOLD;
            }
            now >= entry.3
        });
        speeds.retain(|_, v| v.2 == now);
    }
}

/// The players of a world that count for spawning and activation: no spectators, none that
/// `tickDeath` removed.
pub(crate) fn live_players(ents: &Entities) -> impl Iterator<Item = (EntityId, Vec3)> + '_ {
    ents.all_players()
        .filter(|(id, p)| {
            p.game_mode != GameMode::Spectator && !p.survival.removed && ents.affects_spawning(*id)
        })
        .filter_map(|(id, _)| ents.store.get(id).map(|e| (id, e.pos())))
}
