//! The plugin events of raids (`RAID_TRIGGER`, `RAID_SPAWN_WAVE`, `RAID_FINISH`, `RAID_STOP`;
//! Bukkit's `Raid*Event`), fired only when a plugin listens.

use hybrid_base::BlockPos;
use hybrid_world::entity::EntityId;

use super::Raid;
use crate::hooks::EventKind;
use crate::output::Effect;
use crate::state::Entities;

/// Fires a raid event when a plugin listens: whether it goes on (not cancelled).
fn raid_event(
    ents: &Entities,
    kind: crate::hooks::EventKind,
    raid: i32,
    center: BlockPos,
    fill: impl FnOnce(&mut crate::hooks::Event),
) -> bool {
    let Some(hooks) = ents.hooks_for(kind) else {
        return true;
    };
    let mut ev = crate::hooks::Event {
        value: i64::from(raid),
        pos: center,
        ..crate::hooks::Event::new(kind)
    };
    fill(&mut ev);
    hooks.event(crate::hooks::HookWorld::entities(ents), &mut ev);
    !ev.cancelled
}

/// `RAID_TRIGGER` (Bukkit's `RaidTriggerEvent`) of `player`'s omen starting or growing the raid
/// `raid`: whether it goes on. Cancelled, the omen stays and a new raid is dropped again.
pub(super) fn trigger(ents: &Entities, raid: i32, center: BlockPos, player: EntityId) -> bool {
    raid_event(ents, EventKind::RaidTrigger, raid, center, |ev| {
        ev.player = ents.store.get(player).map_or(0, |e| e.uuid());
    })
}

impl Raid {
    /// `stop` with `RAID_STOP` (`reason` from `raid_stop_reason`).
    pub(super) fn stop_because(
        &mut self,
        ents: &Entities,
        raid: i32,
        reason: u32,
        out: &mut Vec<Effect>,
    ) {
        if !self.is_stopped() {
            raid_event(ents, EventKind::RaidStop, raid, self.center, |ev| {
                ev.cause = reason;
            });
        }
        self.stop(out);
    }

    /// `RAID_FINISH` (Bukkit's `RaidFinishEvent`) of a won raid with its heroes.
    pub(super) fn finish_event(&self, ents: &Entities, raid: i32) {
        if ents.hooks_for(EventKind::RaidFinish).is_none() {
            return;
        }
        let heroes = crate::hooks::ids_text(self.heroes.iter().copied());
        raid_event(ents, EventKind::RaidFinish, raid, self.center, |ev| {
            ev.text = heroes;
        });
    }

    /// `RAID_SPAWN_WAVE` (Bukkit's `RaidSpawnWaveEvent`) of the wave just spawned.
    pub(super) fn wave_event(&self, ents: &Entities, raid: i32, wave: i32) {
        if ents.hooks_for(EventKind::RaidSpawnWave).is_none() {
            return;
        }
        let uuid = |id: EntityId| ents.store.get(id).map_or(0, |e| e.uuid());
        let raiders: Vec<u128> = self
            .groups
            .iter()
            .filter(|g| g.0 == wave)
            .flat_map(|g| g.1.iter().map(|m| uuid(m.id)))
            .collect();
        let leader = self
            .leaders
            .iter()
            .find(|l| l.0 == wave)
            .map_or(0, |l| uuid(l.1));
        raid_event(ents, EventKind::RaidSpawnWave, raid, self.center, |ev| {
            ev.other = leader;
            ev.text = crate::hooks::ids_text(raiders.into_iter());
        });
    }
}
