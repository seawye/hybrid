//! The exposure cache of the explosions of one tick: many explosions at one spot (TNT cannons,
//! world eaters, tunnel bores) hit the same entity boxes, so an entity's exposure
//! (`getSeenPercent`) for a centre and box is computed once per tick and reused as long as no
//! block changed where its rays run. That is the box spanned by the centre and the entity box;
//! every block change stamps its chunk section, and an exposure computed before a stamp in its
//! box is computed again. Changes that do not go through [`Level::set_block`] (chunk loads,
//! batch writes) move the chunk table's read key and empty the cache. So the result is always
//! the one Vanilla computes.
//!
//! [`Level::set_block`]: crate::state::Level::set_block

#![allow(
    clippy::cast_possible_truncation,
    reason = "block coordinates of finite boxes: `as` saturates like Java's casts"
)]

use hybrid_base::{Aabb, Vec3};

/// Exposures one tick keeps at most (about 1 MiB).
const MAX_EXPOSURES: usize = 16_384;

/// Changed sections one tick tracks at most; past that the cache starts over.
const MAX_CHANGED_SECTIONS: usize = 4096;

pub(in crate::level) use crate::state::level::explosion::exposure::Exposures;

impl Exposures {
    /// The cached exposure of `bb` to `center`, if it is still exact: same tick, no block
    /// change the cache did not see (`key` is the chunk table's read key now) and no block
    /// change in the rays' box since it was computed.
    pub(in crate::level) fn get(
        &mut self,
        time: i64,
        key: (u64, u64),
        center: Vec3,
        bb: &Aabb,
    ) -> Option<f32> {
        if self.time != time || self.key != key {
            self.clear(time, key);
            return None;
        }
        let &(seen, at) = self.seen.get(&key_of(center, bb))?;
        self.unchanged_since(at, center, bb).then_some(seen)
    }

    /// Stores the exposure of `bb` to `center`, computed under the read key `key` of
    /// [`Self::get`].
    pub(in crate::level) fn insert(&mut self, key: (u64, u64), center: Vec3, bb: &Aabb, seen: f32) {
        if self.seen.is_empty() {
            // The changes so far concern no exposure.
            self.changed.clear();
            self.key = key;
        }
        let entry = (seen, self.changes);
        let len = self.seen.len();
        match self.seen.entry(key_of(center, bb)) {
            std::collections::hash_map::Entry::Occupied(mut e) => {
                e.insert(entry);
            }
            std::collections::hash_map::Entry::Vacant(e) => {
                if len < MAX_EXPOSURES {
                    e.insert(entry);
                }
            }
        }
    }

    /// `LevelChunk.setBlockState` changed the block at `x, y, z`; `before` and `after` are the
    /// chunk table's read keys around the change. A change after one the cache did not see
    /// leaves the key stale, so the next [`Self::get`] empties the cache.
    #[inline]
    pub(in crate::level) fn block_changed(
        &mut self,
        before: (u64, u64),
        after: (u64, u64),
        (x, y, z): (i32, i32, i32),
    ) {
        if self.seen.is_empty() || self.key != before {
            return;
        }
        self.key = after;
        self.changes += 1;
        if self.changed.len() >= MAX_CHANGED_SECTIONS {
            let time = self.time;
            self.clear(time, after);
            return;
        }
        self.changed.insert([x >> 4, y >> 4, z >> 4], self.changes);
    }

    /// Starts over at `time` and `key`.
    fn clear(&mut self, time: i64, key: (u64, u64)) {
        self.seen.clear();
        self.changed.clear();
        self.changes = 0;
        self.time = time;
        self.key = key;
    }

    /// Whether no block changed after change `at` in the sections the rays from `bb` to
    /// `center` can cross (`BlockGetter.traverseBlocks` from points up to half a block past
    /// the box, stretched by 1e-7 at both ends).
    fn unchanged_since(&self, at: u32, center: Vec3, bb: &Aabb) -> bool {
        if self.changed.is_empty() {
            return true;
        }
        let axis = |c: f64, lo: f64, hi: f64| {
            let (lo, hi) = ((c.min(lo) - 1.0).floor(), (c.max(hi) + 1.0).floor());
            (lo.is_finite() && hi.is_finite()).then_some(((lo as i32) >> 4, (hi as i32) >> 4))
        };
        let (Some(x), Some(y), Some(z)) = (
            axis(center.x, bb.min_x, bb.max_x),
            axis(center.y, bb.min_y, bb.max_y),
            axis(center.z, bb.min_z, bb.max_z),
        ) else {
            return false;
        };
        let inside = |s: &[i32; 3]| {
            (x.0..=x.1).contains(&s[0])
                && (y.0..=y.1).contains(&s[1])
                && (z.0..=z.1).contains(&s[2])
        };
        let sections =
            (i64::from(x.1 - x.0) + 1) * (i64::from(y.1 - y.0) + 1) * (i64::from(z.1 - z.0) + 1);
        if sections > self.changed.len() as i64 {
            return self
                .changed
                .iter()
                .all(|(s, &stamp)| stamp <= at || !inside(s));
        }
        (x.0..=x.1).all(|sx| {
            (y.0..=y.1).all(|sy| {
                (z.0..=z.1).all(|sz| self.changed.get(&[sx, sy, sz]).is_none_or(|&s| s <= at))
            })
        })
    }
}

/// The cache key of a centre and box: their exact bits.
fn key_of(center: Vec3, bb: &Aabb) -> [u64; 9] {
    [
        center.x.to_bits(),
        center.y.to_bits(),
        center.z.to_bits(),
        bb.min_x.to_bits(),
        bb.min_y.to_bits(),
        bb.min_z.to_bits(),
        bb.max_x.to_bits(),
        bb.max_y.to_bits(),
        bb.max_z.to_bits(),
    ]
}
