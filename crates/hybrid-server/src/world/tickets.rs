//! The players' chunk tickets: one load and one simulation ticket per view centre, and
//! `performance.chunks.player-max-load-rate` (Paper's per-player chunk load rate): a moving
//! player's tickets follow it only as fast as the chunks entering its view fit into the rate.

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_config::WorldRules;
use hybrid_world::chunks::{Chunks, MAX_FOCUS, TicketId};
use hybrid_world::entity::EntityId;

/// One player's step of [`super::ServerWorld::update_player_tickets`]: its load and simulation
/// tickets at its view centre, moved to `to` (`ChunkMap.move`); `None` leaves them where they
/// are, unless the player has none yet.
pub(super) fn place_player_tickets(
    chunks: &mut Chunks,
    centers: &mut FxHashMap<ChunkPos, (u32, TicketId, TicketId)>,
    player_tickets: &mut FxHashMap<EntityId, ChunkPos>,
    id: EntityId,
    player: &hybrid_game::player::PlayerData,
    spectators_generate_chunks: bool,
    to: Option<ChunkPos>,
) {
    // `ChunkMap.removeEntity` → `updatePlayerStatus(false)`: a dead player removed at the end
    // of `tickDeath` holds no tickets until it respawns.
    if player.survival.removed
        || !spectators_generate_chunks && player.game_mode == hybrid_config::GameMode::Spectator
    {
        if let Some(old) = player_tickets.remove(&id) {
            chunks.remove_spawn_player(old);
            release_center(chunks, centers, old);
        }
        return;
    }
    let old = player_tickets.get(&id).copied();
    let center = match (to, old) {
        (Some(center), _) => center,
        (None, None) => player.chunk_view.center,
        (None, Some(_)) => return,
    };
    if old == Some(center) {
        return;
    }
    player_tickets.insert(id, center);
    // `ChunkMap.move`: `removePlayer` at the old chunk, then `addPlayer` at the new one.
    if let Some(old) = old {
        chunks.remove_spawn_player(old);
    }
    chunks.add_spawn_player(center);
    let alone = old.and_then(|old| {
        centers
            .get(&old)
            .is_some_and(|entry| entry.0 == 1)
            .then_some(old)
    });
    if let Some(entry) = centers.get_mut(&center) {
        entry.0 += 1;
    } else if let Some(old) = alone {
        // The only player at its old centre: move those tickets, touching only the chunks
        // whose level changes.
        if let Some(entry) = centers.remove(&old) {
            chunks.move_ticket(entry.1, center);
            chunks.move_simulation_ticket(entry.2, center);
            centers.insert(center, entry);
        }
        return;
    } else {
        let ticket = chunks.add_player_ticket(center);
        let sim = chunks.add_simulation_ticket(center, chunks.player_simulation_level());
        centers.insert(center, (1, ticket, sim));
    }
    // The new tickets first, then the old ones: chunks in both views stay loaded.
    if let Some(old) = old {
        release_center(chunks, centers, old);
    }
}

/// Drops one player from the tickets at `pos`; the last one removes them.
pub(super) fn release_center(
    chunks: &mut Chunks,
    centers: &mut FxHashMap<ChunkPos, (u32, TicketId, TicketId)>,
    pos: ChunkPos,
) {
    if let Some(entry) = centers.get_mut(&pos) {
        entry.0 = entry.0.saturating_sub(1);
        if entry.0 == 0 {
            let (_, ticket, sim) = *entry;
            centers.remove(&pos);
            chunks.remove_ticket(ticket);
            chunks.remove_simulation_ticket(sim);
        }
    }
}

/// Chunks per second a player may load under overload when no
/// `performance.chunks.player-max-load-rate` is set, before the regulator's divisor: Paper's
/// default `player-max-chunk-load-rate`.
pub(crate) const OVERLOAD_LOAD_RATE: f32 = 100.0;

/// The load budgets of the players of one world.
#[derive(Debug, Default)]
pub(super) struct LoadRates {
    /// Chunks the player may load now (at most one second of the rate; below zero while it
    /// pays off a move larger than the rate) and whether its
    /// tickets wait behind its view centre.
    budgets: FxHashMap<EntityId, (f32, bool)>,
    /// Chunks per second; `None` = off.
    rate: Option<f32>,
    /// The limit of the rules, before the overload regulator's divisor.
    limit: Option<f32>,
    /// The overload regulator's divisor of the limit (0 counts as 1).
    divisor: u16,
}

impl LoadRates {
    /// With the limit of `performance.chunks.player-max-load-rate`.
    pub(super) fn new(rules: &WorldRules) -> LoadRates {
        let mut rates = LoadRates::default();
        rates.set_rules(rules);
        rates
    }

    /// Takes the limit of `performance.chunks.player-max-load-rate`.
    pub(super) fn set_rules(&mut self, rules: &WorldRules) {
        self.limit = rules.chunks.max_load_rate.get().map(f32::from);
        self.update_rate();
    }

    /// Takes the overload regulator's divisor of the limit.
    pub(super) fn set_divisor(&mut self, divisor: u16) {
        self.divisor = divisor;
        self.update_rate();
    }

    fn update_rate(&mut self) {
        let divisor = f32::from(self.divisor.max(1));
        // Under overload an unlimited world gets a limit, lifted again with the overload.
        let limit = self
            .limit
            .or_else(|| (self.divisor > 1).then_some(OVERLOAD_LOAD_RATE));
        self.rate = limit.map(|limit| limit / divisor);
        if self.rate.is_none() {
            // A player can stop sending moves while its tickets are catching up.
            // Keep just those moves until the next ticket update.
            self.budgets.retain(|_, (_, pending)| *pending);
        }
    }

    /// Once per tick and player with tickets at `old`: where its tickets move now (`None`:
    /// they stay). `moved`: the server took a client move this tick (Vanilla moves the tickets
    /// to the view centre only then). With a limit, tickets behind the centre step one chunk
    /// towards it once the chunks entering the full area (`radius` around the tickets) fit into
    /// the budget, without waiting for the next client move; a first ticket and a jump beyond
    /// the area are not limited.
    pub(super) fn target(
        &mut self,
        id: EntityId,
        old: Option<ChunkPos>,
        center: ChunkPos,
        radius: i32,
        moved: bool,
    ) -> Option<ChunkPos> {
        let unlimited = moved.then_some(center);
        let Some(rate) = self.rate else {
            let pending = !self.budgets.is_empty() && self.budgets.remove(&id).is_some();
            return (moved || pending).then_some(center);
        };
        let entry = self.budgets.entry(id).or_insert((rate, false));
        entry.0 = (entry.0 + rate / 20.0).min(rate);
        let Some(old) = old else {
            entry.1 = false;
            return unlimited;
        };
        if old == center || !moved && !entry.1 {
            entry.1 = false;
            return unlimited;
        }
        let side = i64::from(radius.max(0)) * 2 + 1;
        let dx = i64::from(center.x) - i64::from(old.x);
        let dz = i64::from(center.z) - i64::from(old.z);
        if dx.abs() >= side || dz.abs() >= side {
            entry.1 = false;
            return Some(center);
        }
        // One chunk towards the centre: the chunks of the new square the old one did not hold.
        let sx = i32::from(center.x > old.x) - i32::from(center.x < old.x);
        let sz = i32::from(center.z > old.z) - i32::from(center.z < old.z);
        let entering = side * side - (side - i64::from(sx.abs())) * (side - i64::from(sz.abs()));
        #[allow(
            clippy::cast_precision_loss,
            reason = "at most 3 * (2 * 34 + 1) chunks, exact in f32"
        )]
        let cost = entering as f32;
        // A rate below one row of chunks steps once its budget is full and pays the rest off
        // later, so the long-run rate holds.
        if entry.0 < cost.min(rate) {
            entry.1 = true;
            return None;
        }
        entry.0 -= cost;
        let next = ChunkPos::new(old.x.saturating_add(sx), old.z.saturating_add(sz));
        entry.1 = next != center;
        Some(next)
    }

    /// Forgets the players that are gone.
    pub(super) fn retain(&mut self, alive: impl Fn(EntityId) -> bool) {
        if !self.budgets.is_empty() {
            self.budgets.retain(|&id, _| alive(id));
        }
    }
}

/// The `spectatorsGenerateChunks` rule (`ChunkMap.skipPlayer`).
pub(super) fn spectators_generate_chunks(level: &hybrid_game::level::Level) -> bool {
    level
        .values
        .rules
        .bool(hybrid_game::survival::Rule::SPECTATORS_GENERATE_CHUNKS)
}

impl super::ServerWorld {
    /// Vanilla handles the players' packets between ticks and runs the chunk system after them
    /// (`ServerChunkCache.move`, then `pollTask` → `runDistanceManagerUpdates`): a player that
    /// entered another chunk has its tickets there before the next tick, and the chunks that
    /// start ticking with them run their due ticks in it (#774). Throttled tickets follow in
    /// [`super::ServerWorld::update_player_tickets`].
    pub(super) fn move_tickets_after_packets(&mut self) {
        if self.load_rates.rate.is_some() {
            return;
        }
        let spectators_generate_chunks = spectators_generate_chunks(&self.level);
        let mut moved = false;
        for (id, player) in self.level.entities.all_players() {
            let center = player.chunk_view.center;
            let old = self.player_tickets.get(&id).copied();
            if !player.connection.movement.chunk_move || old.is_none_or(|old| old == center) {
                continue;
            }
            place_player_tickets(
                &mut self.level.chunks,
                &mut self.center_tickets,
                &mut self.player_tickets,
                id,
                player,
                spectators_generate_chunks,
                Some(center),
            );
            moved = true;
        }
        if moved {
            self.level.apply_tickets_between_ticks();
        }
    }
}

/// Where the moving players' views head ([`Chunks::set_focus`]); reused per tick.
#[derive(Debug, Default)]
pub(super) struct Focus(Vec<ChunkPos>);

impl Focus {
    /// Hands the focus points of this tick to the chunk system.
    pub(super) fn update(
        &mut self,
        chunks: &mut Chunks,
        entities: &hybrid_game::entities::Entities,
    ) {
        self.0.clear();
        self.0.extend(
            entities
                .all_players()
                .filter_map(|(_, player)| player.connection.chunks.focus())
                .take(MAX_FOCUS),
        );
        chunks.set_focus(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticket_regression_lifting_overload_finishes_only_deferred_moves() {
        let mut rates = LoadRates::default();
        rates.set_divisor(2);
        use hybrid_base::slot_map::{RawKey, SlotKey};
        let id = EntityId::from_raw(RawKey::from_bits(1 << 32 | 1).expect("live key"));
        let from = ChunkPos::new(0, 0);
        let to = ChunkPos::new(3, 0);
        let step = rates.target(id, Some(from), to, 16, true);
        assert_eq!(step, Some(ChunkPos::new(1, 0)));
        assert_eq!(rates.target(id, step, to, 16, false), None);
        rates.set_divisor(1);
        assert_eq!(rates.target(id, step, to, 16, false), Some(to));
        assert_eq!(rates.target(id, Some(to), from, 16, false), None);
    }
}
