//! Kill credit of a player in another world: an `EntityReference` keeps the player that hurt a
//! player wherever it goes, so `getKillCredit` finds it there. The killer's `awardKillScore`
//! runs in its world, the victim's `ENTITY_KILLED_PLAYER` (with the killer's view) back in the
//! victim's.

use std::sync::Arc;

use hybrid_game::advancements::{RemoteAward, RemoteKill, TriggerKind};

use super::{ServerWorld, WorldId};
use crate::frame::Frame;
use crate::global::Global;
use crate::player_list::Uuid;

/// The worlds a kill follows a killer that changed worlds again before it arrived.
const HOPS: u8 = 2;

/// Sends `kills`, deaths in `world` whose kill credit is in another world, there.
pub(crate) fn send(kills: Vec<RemoteKill>, global: &Global, frame: &Arc<Frame>, world: WorldId) {
    if kills.is_empty() {
        return;
    }
    let Some(global) = global.arc() else {
        return;
    };
    for kill in kills {
        let target = WorldId(kill.world);
        forward(frame, &global, world, target, kill, HOPS);
    }
}

/// Sends `awards`, what the tick of `world` owes projectile owners in other worlds, there.
pub(crate) fn send_awards(
    awards: Vec<RemoteAward>,
    global: &Global,
    frame: &Arc<Frame>,
    world: WorldId,
) {
    if awards.is_empty() {
        return;
    }
    let Some(global) = global.arc() else {
        return;
    };
    for award in awards {
        match award {
            RemoteAward::Kill(kill) => {
                let target = WorldId(kill.world);
                forward(frame, &global, world, target, kill, HOPS);
            }
            RemoteAward::Trigger {
                player,
                world: target,
                kind,
                event,
            } => trigger(frame, &global, WorldId(target), (player, kind, event), HOPS),
            RemoteAward::Packet { player, packet } => {
                if let Some((sink, _)) = global.roster.players.connection(Uuid(player)) {
                    sink.send_shared(&packet);
                }
            }
        }
    }
}

/// `CriteriaTriggers.X.trigger` of the player `uuid` in `target`, its world.
fn trigger(
    frame: &Arc<Frame>,
    global: &Arc<Global>,
    target: WorldId,
    (uuid, kind, event): (u128, TriggerKind, Box<hybrid_game::advancements::Event>),
    hops: u8,
) {
    let (frame, global) = (Arc::clone(frame), Arc::clone(global));
    frame
        .clone()
        .run_in_world(target, move |w: &mut ServerWorld| {
            let entities = &mut w.level.entities;
            let Some(player) = crate::commands::find_uuid(entities, uuid) else {
                if hops > 0
                    && let Some(now) = global.roster.players.world_of(Uuid(uuid))
                    && now != w.id
                {
                    trigger(&frame, &global, now, (uuid, kind, event), hops - 1);
                }
                return;
            };
            if hybrid_game::advancements::listens(entities, player, kind)
                && let Some(p) = entities.player_mut(player)
            {
                p.advancements.trigger(*event);
            }
        });
}

/// Runs `kill` in `target`, the killer's world.
fn forward(
    frame: &Arc<Frame>,
    global: &Arc<Global>,
    victim_world: WorldId,
    target: WorldId,
    kill: RemoteKill,
    hops: u8,
) {
    let (frame, global) = (Arc::clone(frame), Arc::clone(global));
    frame
        .clone()
        .run_in_world(target, move |w: &mut ServerWorld| {
            credit(w, &global, &frame, victim_world, kill, hops);
        });
}

/// The killer's `awardKillScore` in its world `w`: its kill counts, statistics, team kills and
/// `PLAYER_KILLED_ENTITY`; the victim's `ENTITY_KILLED_PLAYER` goes back to its world.
fn credit(
    w: &mut ServerWorld,
    global: &Arc<Global>,
    frame: &Arc<Frame>,
    victim_world: WorldId,
    kill: RemoteKill,
    hops: u8,
) {
    let entities = &mut w.level.entities;
    let Some(killer) = crate::commands::find_uuid(entities, kill.killer) else {
        // It left this world since: it is followed while it is online.
        if hops > 0
            && let Some(now) = global.roster.players.world_of(Uuid(kill.killer))
            && now != w.id
        {
            forward(frame, global, victim_world, now, kill, hops - 1);
        }
        return;
    };
    hybrid_command_exec::scoreboard::award_remote_kill(
        &global.parts(),
        entities,
        killer,
        (&kill.victim_name, kill.victim, kill.victim_kind),
    );
    let level_data = w.level.game_data_arc().cloned();
    let entities = &mut w.level.entities;
    let Some(view) = hybrid_game::advancements::award_remote_kill(
        level_data.as_deref(),
        entities,
        killer,
        &kill,
    ) else {
        return;
    };
    let (victim, damage) = (kill.victim, kill.damage);
    frame.run_in_world(victim_world, move |w: &mut ServerWorld| {
        let entities = &mut w.level.entities;
        if let Some(id) = crate::commands::find_uuid(entities, victim) {
            hybrid_game::advancements::killed_by_remote(entities, id, view, damage);
        }
    });
}
