//! Blocks the Bedrock client predicted broken (the Java client's `BlockStatePredictionHandler`).
//!
//! Bedrock removes a block it breaks at once. A Java client sets a denied break back when the
//! server acknowledges the dig (`block_changed_ack`), from its own world, because Vanilla does
//! not send the block for every denial (spawn protection, a stop of a dig it never started).
//! The frontend keeps no world: it sets back the block the client reported breaking, or the
//! block and block actor it last sent at that position, whichever it knows better. A break the
//! server finishes later (a stop before 70 % of the dig: it digs on, `hasDelayedDestroy`) waits
//! for that block update instead, until a deadline.

use rustc_hash::FxHashMap;

use super::Session;
use crate::chunk::Actor;
use crate::packets::{self as bp, id};

/// Most predicted blocks waiting for their acknowledgement.
const PENDING_MAX: usize = 64;

/// Most block actors kept (the memory forgets all when full, like the piston memory).
const ACTORS_MAX: usize = 4096;

#[derive(Debug, Default)]
pub(super) struct Predictions {
    /// Blocks predicted broken: position -> sequence of the dig and the Bedrock block the client
    /// reported breaking there.
    pending: FxHashMap<[i32; 3], (i32, Option<u32>)>,
    /// The block of the client's last break (`use_item` action 2): position and runtime id.
    reported: Option<([i32; 3], u32)>,
    /// Block actors sent: position -> Java state and `block_actor_data` body.
    actors: FxHashMap<[i32; 3], (u32, Vec<u8>)>,
    /// Breaks the server finishes later: position -> the tick (`Mining::clock`) by which its
    /// block update is due.
    late: FxHashMap<[i32; 3], i32>,
    /// Acknowledged late breaks waiting for their block update: position -> deadline and the
    /// block the client reported.
    waiting: FxHashMap<[i32; 3], (i32, Option<u32>)>,
}

impl Predictions {
    /// Forgets everything (another world).
    pub(super) fn clear(&mut self) {
        self.pending.clear();
        self.reported = None;
        self.actors.clear();
        self.late.clear();
        self.waiting.clear();
    }

    /// The client reports breaking `block` (a Bedrock runtime id) at `pos`.
    pub(super) fn reported(&mut self, pos: [i32; 3], block: u32) {
        self.reported = Some((pos, block));
        if let Some((_, b)) = self.pending.get_mut(&pos) {
            *b = Some(block);
        }
    }

    /// The dig with `sequence` makes the client break the block at `pos`.
    pub(super) fn predicted(&mut self, pos: [i32; 3], sequence: i32) {
        if self.pending.len() >= PENDING_MAX && !self.pending.contains_key(&pos) {
            return;
        }
        let block = self.reported.filter(|&(p, _)| p == pos).map(|(_, b)| b);
        let entry = self.pending.entry(pos).or_insert((sequence, block));
        *entry = (sequence, block.or(entry.1));
    }

    /// The server finishes the predicted break at `pos` by tick `deadline`.
    pub(super) fn late(&mut self, pos: [i32; 3], deadline: i32) {
        if self.pending.contains_key(&pos) {
            self.late.insert(pos, deadline);
        }
    }

    /// The server sent the block at `pos`: no prediction there needs setting back.
    pub(super) fn block_sent(&mut self, pos: [i32; 3]) {
        self.pending.remove(&pos);
        self.late.remove(&pos);
        self.waiting.remove(&pos);
    }

    /// Remembers a block actor sent to the client.
    pub(super) fn remember_actor(&mut self, actor: Actor) {
        if self.actors.len() >= ACTORS_MAX && !self.actors.contains_key(&actor.pos) {
            self.actors.clear();
        }
        self.actors.insert(actor.pos, (actor.state, actor.body));
    }

    /// The block actor last sent at `pos` if the block there is still `state`; a stale one is
    /// forgotten.
    pub(super) fn actor(&mut self, pos: [i32; 3], state: u32) -> Option<&[u8]> {
        if self.actors.get(&pos).is_some_and(|(s, _)| *s != state) {
            self.actors.remove(&pos);
        }
        self.actors.get(&pos).map(|(_, body)| body.as_slice())
    }

    /// The predictions acknowledged up to `sequence` at tick `now`, with what is known of their
    /// blocks: the Java state of a remembered block actor, else the runtime id the client
    /// reported. Late breaks wait for their block update.
    fn acknowledged(&mut self, sequence: i32, now: i32) -> Vec<([i32; 3], Known)> {
        let mut done = Vec::new();
        let (late, waiting) = (&mut self.late, &mut self.waiting);
        self.pending.retain(|&pos, &mut (s, block)| {
            if s > sequence {
                return true;
            }
            match late.remove(&pos) {
                Some(deadline) if deadline.wrapping_sub(now) > 0 && waiting.len() < PENDING_MAX => {
                    waiting.insert(pos, (deadline, block));
                }
                _ => done.push((pos, block)),
            }
            false
        });
        self.known(done)
    }

    /// Late breaks whose block update did not come by their deadline.
    fn overdue(&mut self, now: i32) -> Vec<([i32; 3], Known)> {
        let mut done = Vec::new();
        self.waiting.retain(|&pos, &mut (deadline, block)| {
            if deadline.wrapping_sub(now) > 0 {
                return true;
            }
            done.push((pos, block));
            false
        });
        self.known(done)
    }

    fn known(&self, done: Vec<([i32; 3], Option<u32>)>) -> Vec<([i32; 3], Known)> {
        done.into_iter()
            .filter_map(|(pos, block)| {
                let known = match (self.actors.get(&pos), block) {
                    (Some(&(state, _)), _) => Known::Java(state),
                    (None, Some(b)) => Known::Bedrock(b),
                    (None, None) => return None,
                };
                Some((pos, known))
            })
            .collect()
    }
}

/// What the frontend knows of a block it sets back.
#[derive(Debug, Clone, Copy)]
enum Known {
    Java(u32),
    Bedrock(u32),
}

impl Session {
    /// `block_changed_ack`: predicted breaks the server neither confirmed nor corrected (no
    /// block update since) did not happen; their blocks are set back.
    pub(super) fn predictions_ack(&mut self, sequence: i32) {
        let done = self.predictions.acknowledged(sequence, self.mining.clock);
        self.set_back(done);
    }

    /// Late breaks the server did not finish in time are set back.
    pub(super) fn predictions_overdue(&mut self) {
        let done = self.predictions.overdue(self.mining.clock);
        self.set_back(done);
    }

    fn set_back(&mut self, done: Vec<([i32; 3], Known)>) {
        for (pos, known) in done {
            match known {
                Known::Java(state) => self.block_update(pos, state),
                Known::Bedrock(block) => {
                    self.send(id::UPDATE_BLOCK, &bp::update_block(pos, block, 0));
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "tests build input by hand"
)]
mod tests {
    use super::*;

    #[test]
    fn only_unanswered_predictions_are_set_back() {
        let mut p = Predictions::default();
        p.reported([1, 2, 3], 77);
        p.predicted([1, 2, 3], 5);
        p.predicted([4, 5, 6], 6);
        p.predicted([7, 8, 9], 7);
        p.reported([7, 8, 9], 78);
        p.remember_actor(Actor {
            pos: [4, 5, 6],
            state: 300,
            body: vec![1],
        });
        // The server sent the block at [7, 8, 9]: nothing to set back there.
        p.block_sent([7, 8, 9]);
        let done = p.acknowledged(6, 0);
        assert_eq!(done.len(), 2);
        for (pos, known) in done {
            match (pos, known) {
                ([1, 2, 3], Known::Bedrock(77)) | ([4, 5, 6], Known::Java(300)) => {}
                other => panic!("unexpected {other:?}"),
            }
        }
        assert!(p.acknowledged(100, 0).is_empty());
        // A block actor of another block is stale.
        assert_eq!(p.actor([4, 5, 6], 300), Some([1].as_slice()));
        assert_eq!(p.actor([4, 5, 6], 301), None);
        assert_eq!(p.actor([4, 5, 6], 300), None);
    }

    #[test]
    fn late_breaks_wait_for_the_server() {
        let mut p = Predictions::default();
        p.reported([1, 2, 3], 77);
        p.predicted([1, 2, 3], 5);
        p.late([1, 2, 3], 30);
        p.reported([4, 5, 6], 78);
        p.predicted([4, 5, 6], 6);
        p.late([4, 5, 6], 30);
        // Acknowledged before the deadline: nothing set back yet.
        assert!(p.acknowledged(6, 10).is_empty());
        // The server broke one in time; the other is set back at its deadline.
        p.block_sent([4, 5, 6]);
        assert!(p.overdue(29).is_empty());
        let done = p.overdue(30);
        assert!(matches!(done.as_slice(), [([1, 2, 3], Known::Bedrock(77))]));
        assert!(p.overdue(100).is_empty());
        // Acknowledged after its deadline: set back at once.
        p.predicted([7, 8, 9], 7);
        p.reported([7, 8, 9], 79);
        p.late([7, 8, 9], 40);
        assert_eq!(p.acknowledged(7, 41).len(), 1);
    }
}
