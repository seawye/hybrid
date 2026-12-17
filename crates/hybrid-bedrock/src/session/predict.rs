//! Blocks the Bedrock client predicted broken (the Java client's `BlockStatePredictionHandler`).
//!
//! Bedrock removes a block it breaks at once. A Java client sets a denied break back when the
//! server acknowledges the dig (`block_changed_ack`), from its own world, because Vanilla does
//! not send the block for every denial (spawn protection, a stop of a dig it never started).
//! The frontend keeps no world: it sets back the block the client reported breaking, or the
//! block and block actor it last sent at that position, whichever it knows better.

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
}

impl Predictions {
    /// Forgets everything (another world).
    pub(super) fn clear(&mut self) {
        self.pending.clear();
        self.reported = None;
        self.actors.clear();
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

    /// The server sent the block at `pos`: no prediction there needs setting back.
    pub(super) fn block_sent(&mut self, pos: [i32; 3]) {
        self.pending.remove(&pos);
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

    /// The predictions acknowledged up to `sequence`, with what is known of their blocks: the
    /// Java state of a remembered block actor, else the runtime id the client reported.
    fn acknowledged(&mut self, sequence: i32) -> Vec<([i32; 3], Known)> {
        let mut done = Vec::new();
        self.pending.retain(|&pos, &mut (s, block)| {
            if s > sequence {
                return true;
            }
            done.push((pos, block));
            false
        });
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
        for (pos, known) in self.predictions.acknowledged(sequence) {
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
        let done = p.acknowledged(6);
        assert_eq!(done.len(), 2);
        for (pos, known) in done {
            match (pos, known) {
                ([1, 2, 3], Known::Bedrock(77)) | ([4, 5, 6], Known::Java(300)) => {}
                other => panic!("unexpected {other:?}"),
            }
        }
        assert!(p.acknowledged(100).is_empty());
        // A block actor of another block is stale.
        assert_eq!(p.actor([4, 5, 6], 300), Some([1].as_slice()));
        assert_eq!(p.actor([4, 5, 6], 301), None);
        assert_eq!(p.actor([4, 5, 6], 300), None);
    }
}
