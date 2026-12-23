//! The burning fuse of a sulfur cube with TNT. Java sends its length once and the client counts
//! down (`SulfurCube.tickFuse`); the Bedrock client flashes and swells the cube by the fuse in
//! its entity data, which the server counts down.

use super::super::Session;
use crate::packets::{self as bp, id, meta};
use hybrid_platform::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(50);

/// A fuse that burns: the Java entity, the ticks left and when the next one is over.
#[derive(Debug)]
pub(in crate::session) struct Fuse {
    java: i32,
    left: i32,
    next: Instant,
}

/// Whether the cube looks different with `left` ticks than with one more: it flashes in turns of
/// 5 ticks and swells in the last 10.
fn changes_look(left: i32) -> bool {
    left <= 10 || left.rem_euclid(5) == 4
}

impl Session {
    /// Counts the fuse of a sulfur cube down from `ticks` (below 0: it was put out).
    pub(super) fn burn_fuse(&mut self, java: i32, ticks: i32) {
        self.fuses.retain(|f| f.java != java);
        if ticks > 0
            && let Some(next) = hybrid_platform::time::now().checked_add(TICK)
        {
            self.fuses.push(Fuse {
                java,
                left: ticks,
                next,
            });
        }
    }

    /// Counts the burning fuses down and sends those that change the look of their cube.
    pub(crate) fn tick_fuses(&mut self, now: Instant) {
        if self.fuses.is_empty() {
            return;
        }
        let Some(w) = &self.world else {
            return;
        };
        let mut shown = Vec::new();
        self.fuses.retain_mut(|f| {
            if !w.entities.contains_key(&f.java) {
                return false;
            }
            let mut changed = false;
            while f.left > 0 && f.next <= now {
                // `/tick freeze` stops the fuse, too.
                if !w.frozen {
                    f.left = f.left.saturating_sub(1);
                    changed |= changes_look(f.left);
                }
                let Some(next) = f.next.checked_add(TICK) else {
                    return false;
                };
                f.next = next;
            }
            if changed {
                shown.push((f.java, f.left));
            }
            f.left > 0
        });
        for (java, left) in shown {
            let m = bp::Metadata::default().int(meta::FUSE, left);
            let runtime = self.actor(java);
            self.send(id::SET_ACTOR_DATA, &bp::set_actor_data(runtime, &m));
        }
    }
}
