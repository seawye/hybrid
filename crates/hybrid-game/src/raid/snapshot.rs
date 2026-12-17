//! The raids of a level as one of them sees them while it ticks (`getRaidAt` of
//! `validPlayer`): the ticking raid's center and activity are read as they are now.

use hybrid_base::BlockPos;
use hybrid_world::entity::EntityId;

use super::{Raids, VALID_RAID_RADIUS_SQR};
use crate::state::Level;

/// The raids of the level while one of them ticks: id, center and activity in list order.
pub(super) struct RaidSnapshot {
    /// The ticking raid.
    pub(super) id: i32,
    raids: Vec<(i32, BlockPos, bool)>,
}

impl RaidSnapshot {
    /// The raids of `raids` as the raid `id` ticks.
    pub(super) fn of(raids: &Raids, id: i32) -> RaidSnapshot {
        RaidSnapshot {
            id,
            raids: raids
                .raids
                .iter()
                .map(|(rid, r)| (*rid, r.center, r.is_active()))
                .collect(),
        }
    }

    /// `getRaidAt(pos)` with the ticking raid at `center`, active or not.
    fn raid_id_at(&self, pos: BlockPos, center: BlockPos, active: bool) -> Option<i32> {
        let mut best = None;
        let mut closest = f64::from(VALID_RAID_RADIUS_SQR);
        for &(rid, c, a) in &self.raids {
            let (c, a) = if rid == self.id {
                (center, active)
            } else {
                (c, a)
            };
            let d = c.dist_sqr(pos);
            if a && d < closest {
                best = Some(rid);
                closest = d;
            }
        }
        best
    }

    /// `validPlayer`: the living players whose closest raid is the ticking one, at `center`.
    pub(super) fn valid_players(
        &self,
        level: &Level,
        center: BlockPos,
        active: bool,
    ) -> Vec<EntityId> {
        level
            .entities
            .all_players()
            .filter(|(pid, p)| {
                !p.survival.is_dead_or_dying()
                    && level.entities.store.get(*pid).is_some_and(|e| {
                        let p = e.pos();
                        self.raid_id_at(BlockPos::containing(p.x, p.y, p.z), center, active)
                            == Some(self.id)
                    })
            })
            .map(|(pid, _)| pid)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `validPlayer` of a raid whose center moved this tick: the players near the new center
    /// belong to it, the raid closer to the old one keeps its own.
    #[test]
    fn raid_bar_players_follow_the_moved_center() {
        let snapshot = RaidSnapshot {
            id: 1,
            raids: vec![
                (1, BlockPos::new(0, 64, 0), true),
                (2, BlockPos::new(150, 64, 0), true),
            ],
        };
        let near_new = BlockPos::new(100, 64, 0);
        assert_eq!(
            snapshot.raid_id_at(near_new, BlockPos::new(0, 64, 0), true),
            Some(2)
        );
        assert_eq!(
            snapshot.raid_id_at(near_new, BlockPos::new(90, 64, 0), true),
            Some(1)
        );
        assert_eq!(
            snapshot.raid_id_at(BlockPos::new(0, 64, 0), BlockPos::new(0, 64, 0), false),
            None
        );
    }
}
