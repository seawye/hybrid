//! The operator tools' plugin events (events 1.9), fired on the global owner. Without
//! subscribers each costs one mask test.

use hybrid_abi::events::event as slot;
use hybrid_plugin_host::GameEvent;

use crate::global::Global;
use crate::world::WorldId;

/// Fires `ev`; whether a handler cancelled it.
fn fire(global: &Global, mut ev: GameEvent<'_>) -> bool {
    global.plugin.plugins.game_event(None, &mut ev);
    ev.cancelled
}

fn wants(global: &Global, kind: u32) -> bool {
    global.plugin.plugins.wants(kind)
}

/// `SERVER_RESTART_SCHEDULE` (may be cancelled; whether it may happen) or
/// `SERVER_RESTART_CANCEL`.
pub(crate) fn restart(global: &Global, schedule: bool, seconds: u64, reason: &str) -> bool {
    let kind = if schedule {
        slot::SERVER_RESTART_SCHEDULE
    } else {
        slot::SERVER_RESTART_CANCEL
    };
    !wants(global, kind)
        || !fire(
            global,
            GameEvent {
                kind,
                value: i64::try_from(seconds).unwrap_or(i64::MAX),
                text: reason,
                ..GameEvent::default()
            },
        )
        || !schedule
}

/// `SERVER_BACKUP_START`; whether the backup may start.
pub(crate) fn backup_start(global: &Global) -> bool {
    !wants(global, slot::SERVER_BACKUP_START)
        || !fire(
            global,
            GameEvent {
                kind: slot::SERVER_BACKUP_START,
                ..GameEvent::default()
            },
        )
}

/// `SERVER_BACKUP_FINISH` with the archive (`None`: it failed).
pub(crate) fn backup_finish(global: &Global, archive: Option<&str>) {
    if wants(global, slot::SERVER_BACKUP_FINISH) {
        fire(
            global,
            GameEvent {
                kind: slot::SERVER_BACKUP_FINISH,
                value: i64::from(archive.is_some()),
                text: archive.unwrap_or(""),
                ..GameEvent::default()
            },
        );
    }
}

/// What a pregeneration event tells.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pregen {
    pub(crate) world: WorldId,
    pub(crate) center: (i32, i32),
    pub(crate) radius: i32,
    pub(crate) chunks: u64,
}

/// `WORLD_PREGEN_START` (whether it may start) and `WORLD_PREGEN_FINISH` (`finished`: every
/// chunk done).
pub(crate) fn pregen(global: &Global, p: Pregen, finish: Option<bool>) -> bool {
    let kind = match finish {
        None => slot::WORLD_PREGEN_START,
        Some(_) => slot::WORLD_PREGEN_FINISH,
    };
    !wants(global, kind)
        || !fire(
            global,
            GameEvent {
                kind,
                world: u32::from(p.world.0),
                pos: [p.center.0, p.radius, p.center.1],
                value: i64::try_from(p.chunks).unwrap_or(i64::MAX),
                extra: i64::from(finish == Some(true)),
                ..GameEvent::default()
            },
        )
        || finish.is_some()
}
