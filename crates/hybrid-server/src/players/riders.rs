//! Encoding the tracker's messages for [`super::FanOut`]: framing with the packet listeners,
//! and the vehicle passengers of a passenger's spawn, which only go to viewers that know the
//! vehicle (`sendToTrackingPlayers` of the vehicle; a client warns about passengers of an
//! unknown entity).

use std::sync::Arc;

use hybrid_game::entities::Entities;
use hybrid_protocol::compress::Codec;
use hybrid_protocol::frame::encode_frame;
use hybrid_protocol::tap::{BatchMark, PacketTap, Stage, Verdict};
use hybrid_protocol::{SharedPacket, State};
use hybrid_world::entity::EntityId;
use hybrid_world::tracking::{EntityTracker, EntityUpdate, Message, TrackerOutput};

/// Frames packets into the arena once for all viewers, through the broadcast stage of the
/// packet listeners.
pub(super) struct Encoding<'a> {
    pub(super) tap: &'a PacketTap,
    pub(super) tapped: bool,
    /// Whether a writer has to look into the batches for packet types with a listener per
    /// receiver.
    pub(super) receivers: bool,
    pub(super) mark: BatchMark,
    pub(super) threshold: Option<usize>,
}

impl Encoding<'_> {
    /// Appends the frame of `packet` (or of what a listener put in its place) to `arena`.
    pub(super) fn frame(
        &mut self,
        packet: &Arc<SharedPacket>,
        codec: &mut Codec,
        arena: &mut Vec<u8>,
    ) {
        let replaced;
        let packet = if self.tapped {
            match self.tap.shared(State::Play, packet) {
                Verdict::Pass => packet,
                Verdict::Drop => return,
                Verdict::Replace(other) => {
                    replaced = other;
                    &replaced
                }
            }
        } else {
            packet
        };
        if self.receivers
            && self.mark != BatchMark::UNKNOWN
            && packet
                .id()
                .is_none_or(|id| self.tap.wants_at(Stage::Receiver, State::Play, id))
        {
            self.mark = BatchMark::UNKNOWN;
        }
        let before = arena.len();
        if encode_frame(packet.body(), self.threshold, codec, arena).is_err() {
            arena.truncate(before);
        }
    }
}

/// The spawns and removals of one tracker output by entity, collected at the first spawn of
/// a passenger: which viewers know a vehicle at a given message.
#[derive(Default)]
pub(super) struct KnownVehicles {
    /// (entity, message index, spawn): `false` is a removal.
    pairings: Option<Vec<(EntityId, usize, bool)>>,
}

impl KnownVehicles {
    /// For the spawn of a passenger at `index`, when some of its viewers do not know its
    /// vehicle there: the vehicle and the viewers that do, which get the vehicle's passengers
    /// apart from the spawn. `None`: every viewer knows it (the spawn carries them, like
    /// `sendPairingData`), or no passenger spawns here.
    pub(super) fn split(
        &mut self,
        entities: &Entities,
        updates: &TrackerOutput,
        tracker: &dyn EntityTracker,
        index: usize,
        message: &Message,
    ) -> Option<(EntityId, Vec<EntityId>)> {
        if !matches!(message.update, EntityUpdate::Spawn { .. }) {
            return None;
        }
        let vehicle = entities.vehicle_of(message.entity)?;
        let pairings = self.pairings.get_or_insert_with(|| {
            updates
                .messages()
                .iter()
                .enumerate()
                .filter_map(|(i, m)| match m.update {
                    EntityUpdate::Spawn { .. } => Some((m.entity, i, true)),
                    EntityUpdate::Remove => Some((m.entity, i, false)),
                    _ => None,
                })
                .collect()
        });
        let later = pairings
            .iter()
            .filter(|&&(e, i, _)| e == vehicle && i > index)
            .filter_map(|&(_, i, spawn)| {
                let m = updates.messages().get(i)?;
                Some((spawn, updates.viewers_of(m, tracker)))
            });
        knowing(
            updates.viewers_of(message, tracker),
            tracker.seen_by(vehicle),
            &later,
        )
        .map(|keep| (vehicle, keep))
    }
}

/// Of `viewers`, those that know a vehicle at a message: they see it at the end of the
/// update (`seen`) and do not get its spawn later in it, or they lose it later in it (they
/// had it). `later`: the vehicle's spawns (`true`) and removals after the message, with their
/// viewers. `None` when all of them know it.
fn knowing<'a, T: Copy + PartialEq + 'a>(
    viewers: &[T],
    seen: &[T],
    later: &(impl Iterator<Item = (bool, &'a [T])> + Clone),
) -> Option<Vec<T>> {
    let knows = |v: &T| {
        let mut later = later.clone();
        match later.find(|(_, to)| to.contains(v)) {
            // The first later pairing of this viewer: a spawn means it lacks the vehicle now,
            // a removal that it has it.
            Some((spawn, _)) => !spawn,
            None => seen.contains(v),
        }
    };
    if viewers.iter().all(knows) {
        return None;
    }
    Some(viewers.iter().copied().filter(knows).collect())
}

#[cfg(test)]
mod tests {
    use super::knowing;

    /// No entity packet about a vehicle reaches a client that does not track it: a passenger
    /// paired before its vehicle in the same update, or whose vehicle the viewer does not see,
    /// gets no passengers of the vehicle with its spawn.
    #[test]
    fn vehicle_passengers_only_reach_viewers_that_know_the_vehicle() {
        let none = std::iter::empty::<(bool, &[u32])>();
        // Every viewer already tracks the vehicle: the spawn carries its passengers.
        assert_eq!(knowing(&[1, 2], &[1, 2, 3], &none), None);
        // Viewer 2 does not see the vehicle at all.
        assert_eq!(knowing(&[1, 2], &[1], &none), Some(vec![1]));
        // The vehicle's spawn to 1 and 2 comes after the passenger's.
        let later: [(bool, &[u32]); 1] = [(true, &[1, 2])];
        assert_eq!(knowing(&[1, 2], &[1, 2], &later.into_iter()), Some(vec![]));
        // Viewer 1 loses the vehicle later in the update: it still has it now.
        let later: [(bool, &[u32]); 1] = [(false, &[1])];
        assert_eq!(knowing(&[1, 2], &[2], &later.into_iter()), None);
    }
}
