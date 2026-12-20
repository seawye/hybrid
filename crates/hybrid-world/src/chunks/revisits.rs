//! How long plugins' chunk requests (a plugin's pregeneration) keep the chunks they released:
//! as long as the requests take to come back to them, measured. A chunk leaves the loaded levels
//! when the last request near it ends; while a request near it follows soon, holding it saves
//! loading it again, but a hold of the whole unload delay keeps chunks the requests come back to
//! only much later, if at all: the faster the generation, the more of them (a Chunky run at
//! 900 chunks a second held ~45 % more chunks than at 600). The times until the requests come
//! back fall into groups (Chunky's next region, its next row of regions); the hold covers the
//! first group.

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;

/// Returns after fewer ticks are the levels settling within a request's end, which every hold
/// covers; they do not count.
const MIN_GAP: u64 = 4;

/// Returns counted at least before a hold is measured.
const MIN_RETURNS: u64 = 64;

/// The first group ends where doubling the hold would cover fewer than this share more returns.
const NEXT_SHARE: f64 = 0.1;

/// How much longer than the end of the first group a chunk is held.
const MARGIN: f64 = 1.5;

/// Ticks between two measurements; each also weighs the older returns down by [`FADE`].
const PERIOD: u64 = 20;

/// The weight a measurement leaves the returns counted before (halved every ~11 periods).
const FADE: f64 = 15.0 / 16.0;

/// The returns of chunks released while plugins' chunk requests are open and no player ticket
/// is in the world, and the hold measured from them.
#[derive(Debug, Default)]
pub(super) struct Revisits {
    /// The tick each chunk left the loaded levels, up to the unload delay ago.
    left: FxHashMap<ChunkPos, u64>,
    /// Returns by ticks since leaving, from [`MIN_GAP`] up to the unload delay.
    returns: Vec<f64>,
    /// The measured hold; `None` until enough returns were counted.
    hold: Option<u64>,
    next: u64,
    /// The last tick the measurement goes on without open requests: one unload delay after
    /// they were last open (Chunky's requests run dry between its batches); 0 while none were.
    until: u64,
}

impl Revisits {
    /// The measured hold in ticks.
    pub(super) fn hold(&self) -> Option<u64> {
        self.hold
    }

    /// Whether returns are counted at `tick`: plugins' chunk requests were open up to one
    /// unload delay ago.
    pub(super) fn active(&self, tick: u64) -> bool {
        tick <= self.until
    }

    /// Runs every tick with whether plugins' chunk requests are open; `delay` is the unload
    /// delay. Everything is forgotten one unload delay after they were last open.
    pub(super) fn requests(&mut self, open: bool, tick: u64, delay: u64) {
        if open {
            self.until = tick + delay;
        } else if self.until == 0 {
            return;
        } else if tick > self.until {
            *self = Self::default();
            return;
        }
        self.tick(tick, delay);
    }

    /// Notes a chunk's level change from `old` to `new` at `tick`: leaving or coming back to
    /// the loaded levels (up to `max_level`).
    pub(super) fn level_changed(
        &mut self,
        pos: ChunkPos,
        old: u8,
        new: u8,
        max_level: u8,
        tick: u64,
    ) {
        if old <= max_level && new > max_level {
            self.left.insert(pos, tick);
        } else if old > max_level
            && new <= max_level
            && let Some(left) = self.left.remove(&pos)
        {
            let gap = tick - left;
            if let Some(count) = usize::try_from(gap)
                .ok()
                .and_then(|gap| self.returns.get_mut(gap))
                .filter(|_| gap >= MIN_GAP)
            {
                *count += 1.0;
            }
        }
    }

    /// Measures the hold every [`PERIOD`] ticks; `delay` is the unload delay.
    fn tick(&mut self, tick: u64, delay: u64) {
        if tick < self.next {
            return;
        }
        self.next = tick + PERIOD;
        let len = usize::try_from(delay)
            .unwrap_or(usize::MAX)
            .saturating_add(1);
        if self.returns.len() != len {
            self.returns = vec![0.0; len];
            self.hold = None;
        }
        self.left.retain(|_, left| tick - *left <= delay);
        self.hold = first_group(&self.returns).map(|end| {
            #[allow(
                clippy::cast_precision_loss,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "holds stay below the unload delay"
            )]
            let hold = (end as f64 * MARGIN).ceil() as u64;
            hold.clamp(1, delay)
        });
        for count in &mut self.returns {
            *count *= FADE;
        }
    }
}

/// The end (in ticks since leaving) of the first group of `returns`: the first `h` where the
/// returns up to `h` are at least [`MIN_RETURNS`] and those after `h` up to `2h` fewer than
/// [`NEXT_SHARE`] of them; `None` without one.
fn first_group(returns: &[f64]) -> Option<usize> {
    #[allow(clippy::cast_precision_loss, reason = "a small constant")]
    let min = MIN_RETURNS as f64;
    let mut sums = Vec::with_capacity(returns.len() + 1);
    let mut sum = 0.0;
    sums.push(sum);
    for &count in returns {
        sum += count;
        sums.push(sum);
    }
    // `sums[i]`: the returns after fewer than `i` ticks.
    let upto = |h: usize| sums[(h + 1).min(returns.len())];
    let first = usize::try_from(MIN_GAP).unwrap_or(0);
    (first..returns.len()).find(|&h| {
        let covered = upto(h);
        covered >= min && upto(2 * h) - covered < NEXT_SHARE * covered
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counted(gaps: &[(usize, u32)], len: usize) -> Vec<f64> {
        let mut returns = vec![0.0; len];
        for &(gap, n) in gaps {
            returns[gap] += f64::from(n);
        }
        returns
    }

    /// Returns are measured from leaving the loaded levels to coming back (settling levels do
    /// not count); of two groups of returns (the next region, the next row of regions) the hold
    /// covers the first, one group alone is covered, too few returns measure nothing; requests
    /// running dry between batches do not end the measurement.
    #[test]
    fn the_hold_covers_the_first_group_of_returns() {
        let two = counted(
            &[
                (8, 300),
                (12, 500),
                (16, 200),
                (50, 100),
                (70, 300),
                (95, 300),
            ],
            101,
        );
        assert_eq!(first_group(&two), Some(16));
        let one = counted(&[(30, 100), (40, 100), (60, 100)], 101);
        assert_eq!(first_group(&one), Some(60));
        let few = counted(&[(10, 20)], 101);
        assert_eq!(first_group(&few), None);

        let mut revisits = Revisits::default();
        revisits.requests(true, 0, 100);
        for i in 0..80 {
            let pos = ChunkPos::new(i, 0);
            revisits.level_changed(pos, 33, 45, 44, 10);
            revisits.level_changed(pos, 45, 40, 44, 30);
            let settling = ChunkPos::new(i, 1);
            revisits.level_changed(settling, 33, 45, 44, 10);
            revisits.level_changed(settling, 45, 33, 44, 11);
        }
        // The requests ran dry for a moment: the measurement goes on until one unload delay
        // after they were last open.
        revisits.requests(false, 20, 100);
        assert!(revisits.active(20));
        assert_eq!(revisits.hold(), Some(30));
        revisits.requests(false, 101, 100);
        assert_eq!(revisits.hold(), None);
        assert!(!revisits.active(101));
    }
}
