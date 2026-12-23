//! Loading ahead of fast players in the circle shape (`performance.chunks.full-ring-shape =
//! "circle"`): Vanilla's square keeps two rings and the corners beyond the client view full,
//! so a player flying diagonally finds the chunks it comes to already loaded. The circle has
//! no such margin; instead a player that moved at least [`MIN_LEAD`] chunks within the last
//! two seconds along a steady direction gets a second load ticket of the client view's shape,
//! moved ahead along that way by about the same distance (at most [`MAX_LEAD`]). Chunks behind and beside the
//! player load no earlier than in the plain circle; only those it heads for do. The lead
//! ticket is an ordinary load ticket: chunks enter and leave it through the same paths as
//! those of the player's own ticket, and it never changes the simulation distance.
//!
//! A player whose tickets jumped (a teleport, a pearl, a respawn nearby) has its arrival
//! marked urgent ([`Chunks::set_urgent`], like a join) until the chunks within
//! [`ARRIVAL_RADIUS`] of it are full: in the circle the levels near the centre lie closer to
//! those of the other players' views than in the square, so the chunks right around an
//! arriving player would otherwise wait behind the rest of those views. Only the order of
//! the work changes.

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_world::chunks::{Chunks, TicketId};
use hybrid_world::entity::EntityId;

/// Ticks between two samples of a player's ticket centre.
const SAMPLE_TICKS: u64 = 10;
/// Samples kept: the way of the last `(SAMPLES - 1) * SAMPLE_TICKS` ticks (two seconds).
const SAMPLES: usize = 5;
/// Chunks a player must have moved within the samples to get a lead (16 blocks per second:
/// sprinting creative flight, elytra, fast boats on ice; not walking or riding).
const MIN_LEAD: i32 = 2;
/// The farthest the lead ticket goes ahead, in chunks.
const MAX_LEAD: i32 = 3;
/// The least cosine of the angle between the first and the second half of the way for a lead:
/// a player that turns (by more than about 45 degrees) gets none until it flies straight again,
/// so the lead does not load chunks in a direction the player leaves.
const MIN_STEADY: f64 = 0.7;
/// A step between two samples longer than this is a teleport, not a flight: the way starts
/// again.
const MAX_STEP: i32 = 6;
/// Chunks around an arriving player that go first until they are full.
pub(super) const ARRIVAL_RADIUS: u8 = 2;
/// The longest an arrival stays urgent, in ticks.
const ARRIVAL_TICKS: u64 = 200;

/// The lead tickets of one world's players.
#[derive(Debug, Default)]
pub(super) struct Leads(FxHashMap<EntityId, Lead>);

#[derive(Debug)]
struct Lead {
    /// The player's ticket centre at the last samples, oldest first.
    trail: Vec<ChunkPos>,
    /// Frozen worlds still update tickets but do not advance the sampling clock.
    sampled_at: Option<u64>,
    /// Where the lead ticket stands relative to the player's ticket centre.
    offset: Option<(i32, i32)>,
    /// The lead ticket and its centre.
    ticket: Option<(ChunkPos, TicketId)>,
    /// The player's ticket centre at the last update.
    last: ChunkPos,
    /// Where the player arrived after a jump and when, while that is urgent.
    arrival: Option<(ChunkPos, u64)>,
}

impl Leads {
    /// Once per tick after the players' tickets moved: samples every player's ticket centre,
    /// moves its lead ticket and follows its arrival. `centers`: the players with tickets and
    /// where they are. Returns whether the urgent arrivals changed.
    pub(super) fn update(
        &mut self,
        chunks: &mut Chunks,
        centers: &FxHashMap<EntityId, ChunkPos>,
        tick: u64,
    ) -> bool {
        let sample = tick.is_multiple_of(SAMPLE_TICKS);
        let mut changed = false;
        self.0.retain(|id, lead| {
            let keep = centers.contains_key(id);
            if !keep {
                changed |= lead.arrival.is_some();
                if let Some((_, ticket)) = lead.ticket.take() {
                    chunks.remove_ticket(ticket);
                }
            }
            keep
        });
        for (&id, &center) in centers {
            let lead = self.0.entry(id).or_insert_with(|| Lead {
                trail: Vec::with_capacity(SAMPLES),
                sampled_at: None,
                offset: None,
                ticket: None,
                last: center,
                arrival: None,
            });
            changed |= lead.follow(chunks, center, tick);
            if sample && lead.sampled_at != Some(tick) {
                lead.sampled_at = Some(tick);
                lead.sample(center);
            }
            let target = lead
                .offset
                .map(|(dx, dz)| ChunkPos::new(center.x + dx, center.z + dz));
            match (lead.ticket, target) {
                (Some((at, _)), Some(to)) if at == to => {}
                (Some((_, ticket)), Some(to)) => {
                    chunks.move_ticket(ticket, to);
                    lead.ticket = Some((to, ticket));
                }
                (None, Some(to)) => lead.ticket = Some((to, chunks.add_lead_ticket(to))),
                (Some((_, ticket)), None) => {
                    chunks.remove_ticket(ticket);
                    lead.ticket = None;
                }
                (None, None) => {}
            }
        }
        changed
    }

    /// The centres of the arrivals that go first.
    pub(super) fn arrivals(&self) -> impl Iterator<Item = ChunkPos> + '_ {
        self.0.values().filter_map(|lead| lead.arrival.map(|a| a.0))
    }

    /// Removes every lead ticket (the shape changed or the circle is off); the next
    /// [`Leads::update`] places them again.
    pub(super) fn clear(&mut self, chunks: &mut Chunks) -> bool {
        let arrivals = self.arrivals().next().is_some();
        for (_, lead) in self.0.drain() {
            if let Some((_, ticket)) = lead.ticket {
                chunks.remove_ticket(ticket);
            }
        }
        arrivals
    }
}

impl Lead {
    /// Notes a jump of the ticket centre to `center` (the way starts again and the arrival
    /// goes first) and ends an arrival whose chunks are full, that the player left or that
    /// took too long. Returns whether the arrival changed.
    fn follow(&mut self, chunks: &Chunks, center: ChunkPos, tick: u64) -> bool {
        let last = std::mem::replace(&mut self.last, center);
        let mut changed = false;
        if last.x.abs_diff(center.x) > MAX_STEP.cast_unsigned()
            || last.z.abs_diff(center.z) > MAX_STEP.cast_unsigned()
        {
            self.trail.clear();
            self.offset = None;
            self.arrival = Some((center, tick));
            changed = true;
        }
        if let Some((at, since)) = self.arrival {
            let r = i32::from(ARRIVAL_RADIUS);
            let left = at.x.abs_diff(center.x) > r.cast_unsigned()
                || at.z.abs_diff(center.z) > r.cast_unsigned();
            let full = || {
                (-r..=r).all(|dz| {
                    (-r..=r).all(|dx| chunks.is_loaded_full(ChunkPos::new(at.x + dx, at.z + dz)))
                })
            };
            if left || tick.saturating_sub(since) > ARRIVAL_TICKS || full() {
                self.arrival = None;
                changed = true;
            }
        }
        changed
    }

    /// Takes the ticket centre of this sample and works out the lead from the way since the
    /// oldest sample.
    fn sample(&mut self, center: ChunkPos) {
        if self.trail.last().is_some_and(|last| {
            last.x.abs_diff(center.x) > MAX_STEP.cast_unsigned()
                || last.z.abs_diff(center.z) > MAX_STEP.cast_unsigned()
        }) {
            self.trail.clear();
        }
        if self.trail.len() == SAMPLES {
            self.trail.remove(0);
        }
        self.trail.push(center);
        self.offset = None;
        let (Some(first), true) = (self.trail.first(), self.trail.len() == SAMPLES) else {
            return;
        };
        let (dx, dz) = (center.x - first.x, center.z - first.z);
        let length = f64::from(dx).hypot(f64::from(dz));
        if length < f64::from(MIN_LEAD) {
            return;
        }
        let middle = self.trail.get(SAMPLES / 2).copied().unwrap_or(center);
        let (ax, az) = (f64::from(middle.x - first.x), f64::from(middle.z - first.z));
        let (bx, bz) = (
            f64::from(center.x - middle.x),
            f64::from(center.z - middle.z),
        );
        if ax * bx + az * bz < MIN_STEADY * ax.hypot(az) * bx.hypot(bz) {
            return;
        }
        let scale = length.min(f64::from(MAX_LEAD)) / length;
        #[allow(
            clippy::cast_possible_truncation,
            reason = "at most MAX_LEAD chunks after scaling"
        )]
        let offset = (
            (f64::from(dx) * scale).round() as i32,
            (f64::from(dz) * scale).round() as i32,
        );
        self.offset = (offset != (0, 0)).then_some(offset);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticket_regression_frozen_tick_does_not_age_the_lead() {
        let mut chunks = crate::anti_xray::tests::flat_chunks();
        let mut leads = Leads::default();
        use hybrid_base::slot_map::{RawKey, SlotKey};
        let id = EntityId::from_raw(RawKey::from_bits(1 << 32 | 1).expect("live key"));
        let mut centers = FxHashMap::default();
        for x in 0..=4 {
            centers.insert(id, ChunkPos::new(x, 0));
            leads.update(
                &mut chunks,
                &centers,
                u64::from(x.cast_unsigned()) * SAMPLE_TICKS,
            );
        }
        let ticket = leads.0[&id].ticket.expect("steady flight");
        for _ in 0..SAMPLES {
            leads.update(&mut chunks, &centers, 4 * SAMPLE_TICKS);
        }
        assert_eq!(leads.0[&id].ticket, Some(ticket));
        for tick in 5..=9 {
            leads.update(&mut chunks, &centers, tick * SAMPLE_TICKS);
        }
        assert!(leads.0[&id].ticket.is_none());
    }
}
