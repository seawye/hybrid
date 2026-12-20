//! The scoreboard on the server (Vanilla's `ServerScoreboard`): its changes as packets to all
//! players, the entire scoreboard for a joining player (`PlayerList.updateEntireScoreboard`),
//! the built-in criteria of players and their display names with the team's format.
//!
//! Changes are recorded by the [`Scoreboard`] on any world thread and flushed in order: at the
//! end of every world tick and right after team commands. An objective reaches the clients only
//! while it is in a display slot (`startTrackingObjective`/`stopTrackingObjective`); the
//! [`ScoreboardSync`] keeps the slots as the clients see them. Like Vanilla, where a player
//! joins the player list only after `updateEntireScoreboard`, changes go to the players that
//! got the entire scoreboard.

use std::collections::BTreeSet;
use std::sync::Arc;

use hybrid_game::entities::Entities;
use hybrid_game::player::{PacketSink, team_display_name};
use hybrid_game::scoreboard::{
    CriteriaKind, DISPLAY_SLOTS, Objective, Score, ScoreEvent, Scoreboard, Visibility,
};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{
    ObjectiveAction, ObjectiveParameters, ResetScore, SetDisplayObjective, SetObjective,
    SetPlayerTeam, SetScore, TeamAction,
};
use hybrid_protocol::text::Component;
use hybrid_world::entity::EntityId;

use crate::Parts;
use crate::teams::{add_packet, parameters};

/// What the clients know of the scoreboard: the tracked objectives and the display slots as
/// last sent (`ServerScoreboard.trackedObjectives`).
#[derive(Debug, Default)]
pub struct ScoreboardSync {
    tracked: BTreeSet<String>,
    display: [Option<String>; DISPLAY_SLOTS],
    /// The players that got the entire scoreboard.
    pub receivers: BTreeSet<u128>,
}

pub type Packets = Vec<Arc<SharedPacket>>;

fn objective_parameters(o: &Objective) -> Box<ObjectiveParameters> {
    Box::new(ObjectiveParameters {
        display_name: o.display_name.clone(),
        render_type: match o.render_type {
            hybrid_game::scoreboard::RenderType::Integer => 0,
            hybrid_game::scoreboard::RenderType::Hearts => 1,
        },
        number_format: o.number_format.clone(),
    })
}

fn score_packet(holder: &str, objective: &str, score: &Score) -> Arc<SharedPacket> {
    SharedPacket::of(&SetScore {
        owner: holder.to_owned(),
        objective: objective.to_owned(),
        score: score.value,
        display: score.display.clone(),
        number_format: score.number_format.clone(),
    })
}

fn display_packet(slot: usize, objective: Option<&str>) -> Arc<SharedPacket> {
    SharedPacket::of(&SetDisplayObjective {
        slot: i32::try_from(slot).unwrap_or(0),
        objective: objective.unwrap_or_default().to_owned(),
    })
}

impl ScoreboardSync {
    fn slots_of<'a>(&'a self, name: &'a str) -> impl Iterator<Item = usize> + 'a {
        self.display
            .iter()
            .enumerate()
            .filter(move |(_, o)| o.as_deref() == Some(name))
            .map(|(slot, _)| slot)
    }

    /// `getStartTrackingPackets`: the objective, its display slots and its scores.
    fn start_packets(&self, board: &Scoreboard, name: &str, out: &mut Packets) -> bool {
        let Some(objective) = board.objective(name) else {
            return false;
        };
        out.push(SharedPacket::of(&SetObjective {
            name: name.to_owned(),
            action: ObjectiveAction::Add(objective_parameters(objective)),
        }));
        for slot in self.slots_of(name) {
            out.push(display_packet(slot, Some(name)));
        }
        for (holder, score) in board.scores_in(name) {
            out.push(score_packet(holder, name, score));
        }
        true
    }

    /// `stopTrackingObjective` with `getStopTrackingPackets`.
    fn stop(&mut self, name: &str, out: &mut Packets) {
        if !self.tracked.remove(name) {
            return;
        }
        out.push(SharedPacket::of(&SetObjective {
            name: name.to_owned(),
            action: ObjectiveAction::Remove,
        }));
        for slot in self.slots_of(name) {
            out.push(display_packet(slot, Some(name)));
        }
    }

    /// `ServerScoreboard.setDisplayObjective`.
    fn set_display(
        &mut self,
        board: &Scoreboard,
        slot: u8,
        objective: Option<String>,
        out: &mut Packets,
    ) {
        let slot = usize::from(slot);
        let Some(entry) = self.display.get_mut(slot) else {
            return;
        };
        let old = std::mem::replace(entry, objective.clone());
        if let Some(old) = old
            && objective.as_ref() != Some(&old)
        {
            if self.slots_of(&old).next().is_some() {
                out.push(display_packet(slot, objective.as_deref()));
            } else {
                self.stop(&old, out);
            }
        }
        if let Some(name) = objective {
            if self.tracked.contains(&name) {
                out.push(display_packet(slot, Some(&name)));
            } else if self.start_packets(board, &name, out) {
                self.tracked.insert(name);
            }
        }
    }

    /// `updateEntireScoreboard`'s packets: all teams and the tracked objectives with their
    /// slots and scores.
    pub fn entire(&self, board: &Scoreboard) -> Packets {
        let mut packets: Packets = board
            .teams()
            .map(|t| SharedPacket::of(&add_packet(t)))
            .collect();
        let mut sent = BTreeSet::new();
        for name in self.display.iter().flatten() {
            if self.tracked.contains(name) && sent.insert(name.as_str()) {
                self.start_packets(board, name, &mut packets);
            }
        }
        packets
    }

    /// What takes the scoreboard from a client again (a player switched to another one): the
    /// tracked objectives and all teams removed.
    pub fn removal(&self, board: &Scoreboard) -> Packets {
        let objectives = self.tracked.iter().map(|name| {
            SharedPacket::of(&SetObjective {
                name: name.clone(),
                action: ObjectiveAction::Remove,
            })
        });
        let teams = board.teams().map(|t| {
            SharedPacket::of(&SetPlayerTeam {
                name: t.name.clone(),
                action: TeamAction::Remove,
            })
        });
        objectives.chain(teams).collect()
    }

    /// The packets of the recorded changes, in order (the `ServerScoreboard` callbacks).
    pub fn packets(&mut self, board: &Scoreboard, events: Vec<ScoreEvent>) -> Packets {
        let mut out = Vec::new();
        for event in events {
            match event {
                ScoreEvent::ObjectiveAdded(_) => {}
                ScoreEvent::ObjectiveChanged(o) => {
                    if self.tracked.contains(&o.name) {
                        out.push(SharedPacket::of(&SetObjective {
                            action: ObjectiveAction::Change(objective_parameters(&o)),
                            name: o.name.clone(),
                        }));
                    }
                }
                ScoreEvent::ObjectiveRemoved(o) => self.stop(&o.name, &mut out),
                ScoreEvent::ScoreChanged {
                    holder,
                    objective,
                    score,
                } => {
                    if self.tracked.contains(&objective) {
                        out.push(score_packet(&holder, &objective, &score));
                    }
                }
                ScoreEvent::ScoreRemoved { holder, objective } => {
                    if self.tracked.contains(&objective) {
                        out.push(SharedPacket::of(&ResetScore {
                            owner: holder,
                            objective: Some(objective),
                        }));
                    }
                }
                ScoreEvent::HolderRemoved(holder) => {
                    if !self.tracked.is_empty() {
                        out.push(SharedPacket::of(&ResetScore {
                            owner: holder,
                            objective: None,
                        }));
                    }
                }
                ScoreEvent::DisplaySlot { slot, objective } => {
                    self.set_display(board, slot, objective, &mut out);
                }
                ScoreEvent::TeamAdded(team) => out.push(SharedPacket::of(&add_packet(&team))),
                ScoreEvent::TeamChanged(team) => {
                    out.push(SharedPacket::of(&SetPlayerTeam {
                        action: TeamAction::Change(parameters(&team)),
                        name: team.name.clone(),
                    }));
                }
                ScoreEvent::TeamRemoved(name) => out.push(SharedPacket::of(&SetPlayerTeam {
                    name,
                    action: TeamAction::Remove,
                })),
                ScoreEvent::TeamJoined { team, holder } => {
                    out.push(SharedPacket::of(&SetPlayerTeam {
                        name: team,
                        action: TeamAction::Join(vec![holder]),
                    }));
                }
                ScoreEvent::TeamLeft { team, holder } => {
                    out.push(SharedPacket::of(&SetPlayerTeam {
                        name: team,
                        action: TeamAction::Leave(vec![holder]),
                    }));
                }
            }
        }
        out
    }
}

/// The scoreboard changes since the last flush to all players, each packet encoded once. The
/// sync lock keeps flushes of different worlds in order.
pub fn flush(global: &Parts<'_>) {
    let mut sync = global.systems.game.scoreboard_sync();
    let packets = {
        let mut board = global.systems.game.scoreboard();
        let events = board.take_events();
        if events.is_empty() {
            return;
        }
        sync.packets(&board, events)
    };
    global
        .roster
        .players
        .broadcast_all_to(&packets, |p| sync.receivers.contains(&p.0));
}

/// `PlayerList.updateEntireScoreboard`: the pending changes go out first, then the joining
/// player gets all teams and the tracked objectives with their slots and scores.
pub fn send_all(global: &Parts<'_>, sink: &dyn PacketSink, uuid: u128) {
    let mut sync = global.systems.game.scoreboard_sync();
    let (pending, packets) = {
        let mut board = global.systems.game.scoreboard();
        let events = board.take_events();
        let pending = sync.packets(&board, events);
        (pending, sync.entire(&board))
    };
    global
        .roster
        .players
        .broadcast_all_to(&pending, |p| sync.receivers.contains(&p.0));
    for packet in &packets {
        sink.send_shared(packet);
    }
    sync.receivers.insert(uuid);
}

/// Takes the main scoreboard from a player that sees a plugin's board from now on: the pending
/// changes go out first, then the player's client forgets the scoreboard and gets no more of
/// its changes.
pub fn take_from(global: &Parts<'_>, sink: &dyn PacketSink, uuid: u128) {
    let mut sync = global.systems.game.scoreboard_sync();
    let (pending, packets) = {
        let mut board = global.systems.game.scoreboard();
        let events = board.take_events();
        let pending = sync.packets(&board, events);
        (pending, sync.removal(&board))
    };
    global
        .roster
        .players
        .broadcast_all_to(&pending, |p| sync.receivers.contains(&p.0));
    if sync.receivers.remove(&uuid) {
        for packet in &packets {
            sink.send_shared(packet);
        }
    }
}

/// A player left the player list: no more scoreboard changes for it.
pub fn left(global: &Parts<'_>, uuid: u128) {
    global
        .systems
        .game
        .scoreboard_sync()
        .receivers
        .remove(&uuid);
}

/// `Player.getDisplayName` of an online player: its name in its team's format.
pub fn display_name(global: &Parts<'_>, name: &str, uuid: u128) -> Component {
    team_display_name(global.systems.game.scoreboard().team_of(name), name, uuid)
}

/// `Entity.getTeam` of a score holder (a player's name, another entity's UUID string).
pub fn entity_team(
    global: &Parts<'_>,
    holder: &str,
) -> Option<hybrid_game::scoreboard::TeamFacts> {
    let board = global.systems.game.scoreboard();
    if !board.has_team_members() {
        return None;
    }
    board
        .team_of(holder)
        .map(hybrid_game::scoreboard::Team::facts)
}

/// This tick's team collision rules for `pushEntities` (one scoreboard lock per world tick).
pub fn team_push(global: &Parts<'_>) -> Option<hybrid_game::scoreboard::TeamPush> {
    global.systems.game.scoreboard().team_push()
}

/// Swaps the server's scoreboard with `board`: a headless caller (the parity harness) keeps
/// one scoreboard per level and lends it to the server while its commands run.
pub fn swap_scoreboard(
    systems: &crate::Systems,
    board: &mut hybrid_game::scoreboard::Scoreboard,
) {
    std::mem::swap(&mut *systems.game.scoreboard(), board);
}

/// `ServerPlayer.doTick`'s `updateScoreForCriteria`: the changed built-in criteria (health,
/// food, air, armour, experience, level) of this world's players.
pub fn update_criteria(
    game_data: Option<&hybrid_gamedata::GameData>,
    global: &Parts<'_>,
    entities: &mut Entities,
) {
    let mut changed = Vec::new();
    for (id, data) in entities.all_players_mut() {
        let fresh = (data.equipment_changed() || data.survival.equipment_dirty)
            .then(|| hybrid_game::effect::player_equipment_modifiers(game_data, data));
        let criteria = data.survival.changed_criteria(fresh.as_ref());
        if !criteria.is_empty() {
            changed.push((id, criteria));
        }
    }
    apply_criteria(global, entities, changed);
}

/// The experience part of [`update_criteria`] and `set_experience` for the players that took
/// experience orbs: `touch` runs before both in `doTick`, here in the connection tick after
/// the players' ticks.
pub fn update_experience_criteria(
    global: &Parts<'_>,
    entities: &mut Entities,
    players: &[EntityId],
) {
    let mut changed = Vec::new();
    for &id in players {
        let Some(data) = entities.player_mut(id) else {
            continue;
        };
        let mut criteria = Vec::new();
        data.survival.changed_experience_criteria(&mut criteria);
        data.survival.sync_experience(data.connection.sink.as_ref());
        if !criteria.is_empty() {
            changed.push((id, criteria));
        }
    }
    apply_criteria(global, entities, changed);
}

/// Sets the changed built-in criteria of players on their objectives.
fn apply_criteria(
    global: &Parts<'_>,
    entities: &Entities,
    changed: Vec<(EntityId, Vec<(CriteriaKind, i32)>)>,
) {
    if changed.is_empty() {
        return;
    }
    let mut board = global.systems.game.scoreboard();
    for (id, criteria) in changed {
        let (Some(entity), Some(player)) = (entities.store.get(id), entities.player(id)) else {
            continue;
        };
        let name = player.profile.name.as_str();
        let display = team_display_name(board.team_of(name), name, entity.uuid());
        for (kind, value) in criteria {
            board.for_criteria(&kind, name, Some(&display), |_| value);
        }
    }
}

/// The score holder name of an entity: the player name or the UUID.
fn holder_name(entities: &Entities, id: EntityId) -> Option<(String, u128, bool)> {
    let e = entities.store.get(id)?;
    let uuid = e.uuid();
    match entities.player(id) {
        Some(p) => Some((p.profile.name.clone(), uuid, true)),
        None => Some((
            hybrid_protocol::types::Uuid(uuid).to_string(),
            uuid,
            false,
        )),
    }
}

/// A custom statistic by its name (`minecraft:mob_kills`).
fn custom_stat(name: &str) -> Option<hybrid_game::stats::Stat> {
    hybrid_game::stats::Stat::by_criteria_name(&format!(
        "minecraft.custom:{}",
        name.replace(':', ".")
    ))
}

/// `LivingEntity.die` of a player or mob: the player's death message by the team's
/// `deathMessageVisibility` and death count, and the kill credit's `awardKillScore`
/// (`ServerPlayer.awardKillScore`: kill counts, the kill statistic, `handleTeamKill`).
/// `log_system` logs a system message like `MinecraftServer.sendSystemMessage`.
/// Returns the killer's `ENTITY_KILLED` statistic of the victim's type, which Vanilla awards
/// after `awardKillScore` (`Player.killedEntity`), for [`award_killed`].
#[must_use = "the killer's ENTITY_KILLED statistic is awarded by the caller"]
pub fn died(
    global: &Parts<'_>,
    log_system: &dyn Fn(&Component),
    entities: &mut Entities,
    victim: EntityId,
    removed_victim: Option<(u128, hybrid_data::entity::EntityTypeId)>,
    (killer, killer_kind): (
        Option<EntityId>,
        Option<hybrid_data::entity::EntityTypeId>,
    ),
    message: Option<&Component>,
) -> Option<KilledStat> {
    let (name, uuid, victim_player, victim_kind) = if let Some((uuid, kind)) = removed_victim {
        (
            hybrid_protocol::types::Uuid(uuid).to_string(),
            uuid,
            false,
            Some(kind),
        )
    } else {
        let (name, uuid, player) = holder_name(entities, victim)?;
        (
            name,
            uuid,
            player,
            entities.store.get(victim).map(|e| e.kind()),
        )
    };
    let team = global.systems.game.scoreboard().team_of(&name).cloned();
    if victim_player && let Some(message) = message {
        broadcast_death(global, log_system, &name, team.as_ref(), message);
    }
    let increment = |v: i32| v.wrapping_add(1);
    let display = team_display_name(team.as_ref(), &name, uuid);
    if victim_player {
        global.systems.game.scoreboard().for_criteria(
            &CriteriaKind::DeathCount,
            &name,
            Some(&display),
            increment,
        );
    }
    let killer = killer.filter(|k| *k != victim);
    if victim_player {
        killed_by(entities, victim, killer, killer_kind);
    }
    let victim = KillVictim {
        name: &name,
        uuid,
        kind: victim_kind,
        player: victim_player,
        team: team.as_ref(),
    };
    award_kill(global, entities, killer?, &victim)
}

/// `ServerPlayer.die`: the death message of the player `victim` to the others, by its team's
/// `deathMessageVisibility`.
pub fn death_message(
    global: &Parts<'_>,
    log_system: &dyn Fn(&Component),
    entities: &Entities,
    victim: EntityId,
    message: &Component,
) {
    if let Some((name, _, true)) = holder_name(entities, victim) {
        let team = global.systems.game.scoreboard().team_of(&name).cloned();
        broadcast_death(global, log_system, &name, team.as_ref(), message);
    }
}

/// [`death_message`] of the player `name` in `team`.
fn broadcast_death(
    global: &Parts<'_>,
    log_system: &dyn Fn(&Component),
    name: &str,
    team: Option<&hybrid_game::scoreboard::Team>,
    message: &Component,
) {
    // `broadcastSystemMessage` logs the message (`MinecraftServer.sendSystemMessage`).
    let broadcast = || {
        log_system(message);
        global
            .roster
            .players
            .broadcast_system(message.clone(), false, None);
    };
    match team {
        None => broadcast(),
        Some(t) => match t.death_message_visibility {
            Visibility::Always => broadcast(),
            Visibility::Never => {}
            // `broadcastSystemToTeam`: the other members.
            Visibility::HideForOtherTeams => {
                global
                    .roster
                    .players
                    .broadcast_system_to(message.clone(), |p| {
                        p != name && t.players.iter().any(|m| m == p)
                    });
            }
            // `broadcastSystemToAllExceptTeam`.
            Visibility::HideForOwnTeam => global
                .roster
                .players
                .broadcast_system_to(message.clone(), |p| !t.players.iter().any(|m| m == p)),
        },
    }
}

/// `ServerPlayer.die`: `ENTITY_KILLED_BY` of the killer's type (also of a killer in another
/// world, given by its type only).
fn killed_by(
    entities: &mut Entities,
    victim: EntityId,
    killer: Option<EntityId>,
    killer_kind: Option<hybrid_data::entity::EntityTypeId>,
) {
    let kind = match killer {
        Some(k) => killer_kind.or_else(|| entities.store.get(k).map(|e| e.kind())),
        None => killer_kind,
    };
    if let Some(kind) = kind
        && let Some(p) = entities.player_mut(victim)
    {
        p.stats.award(
            hybrid_game::stats::Stat::of(hybrid_game::stats::StatType::KilledBy, kind.0),
            1,
        );
    }
}

/// The kill part of [`died`] for the player `victim` killed by `killer` of this world, ahead
/// of its delivery: the victim's `ENTITY_KILLED_BY`, then the killer's `awardKillScore` (kill
/// counts, `PLAYER_KILLS`, `handleTeamKill`). The delivery's [`died`] then runs without the
/// killer.
pub fn player_killed(
    global: &Parts<'_>,
    entities: &mut Entities,
    victim: EntityId,
    killer: EntityId,
) {
    if killer == victim {
        return;
    }
    let Some((name, uuid, true)) = holder_name(entities, victim) else {
        return;
    };
    killed_by(entities, victim, Some(killer), None);
    let team = global.systems.game.scoreboard().team_of(&name).cloned();
    let victim = KillVictim {
        name: &name,
        uuid,
        kind: Some(hybrid_data::entity::ids::PLAYER),
        player: true,
        team: team.as_ref(),
    };
    // `ServerPlayer.die` calls no `killedEntity`: no `ENTITY_KILLED` of a player.
    let _ = award_kill(global, entities, killer, &victim);
}

/// The `ENTITY_KILLED` statistic [`died`] leaves to its caller: the killing player and the
/// statistic of the victim's type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KilledStat(pub EntityId, pub hybrid_game::stats::Stat);

/// `Player.killedEntity`: the killer's `ENTITY_KILLED` statistic [`died`] returned.
pub fn award_killed(entities: &mut Entities, KilledStat(killer, stat): KilledStat) {
    if let Some(p) = entities.player_mut(killer) {
        p.stats.award(stat, 1);
    }
}

/// The victim of [`award_kill`]: its score holder name, UUID, type, whether it is a player and
/// its team.
struct KillVictim<'a> {
    name: &'a str,
    uuid: u128,
    kind: Option<hybrid_data::entity::EntityTypeId>,
    player: bool,
    team: Option<&'a hybrid_game::scoreboard::Team>,
}

/// `ServerPlayer.awardKillScore` of the player `killer` of an entity in another world (its
/// score holder name, UUID and type): its kill counts, kill statistics and `handleTeamKill`.
pub fn award_remote_kill(
    global: &Parts<'_>,
    entities: &mut Entities,
    killer: EntityId,
    (victim_name, victim_uuid, victim_kind): (&str, u128, hybrid_data::entity::EntityTypeId),
) {
    let team = global
        .systems
        .game
        .scoreboard()
        .team_of(victim_name)
        .cloned();
    let victim = KillVictim {
        name: victim_name,
        uuid: victim_uuid,
        kind: Some(victim_kind),
        player: victim_kind == hybrid_data::entity::ids::PLAYER,
        team: team.as_ref(),
    };
    if let Some(killed) = award_kill(global, entities, killer, &victim) {
        award_killed(entities, killed);
    }
}

/// `awardKillScore` of `killer`: for a player its kill counts, `PLAYER_KILLS` or `MOB_KILLS`
/// and `handleTeamKill` (others keep no score); returns its `ENTITY_KILLED` statistic.
fn award_kill(
    global: &Parts<'_>,
    entities: &mut Entities,
    killer: EntityId,
    victim: &KillVictim,
) -> Option<KilledStat> {
    let increment = |v: i32| v.wrapping_add(1);
    let Some((killer, killer_uuid, true)) = holder_name(entities, killer) else {
        return None;
    };
    let killer_id = entities.all_players().map(|(id, _)| id).find(|&id| {
        entities
            .store
            .get(id)
            .is_some_and(|e| e.uuid() == killer_uuid)
    });
    if let Some(p) = killer_id.and_then(|id| entities.player_mut(id)) {
        let counter = if victim.player {
            "player_kills"
        } else {
            "mob_kills"
        };
        if let Some(stat) = custom_stat(counter) {
            p.stats.award(stat, 1);
        }
    }
    let mut board = global.systems.game.scoreboard();
    let killer_team = board.team_of(&killer).cloned();
    let killer_display = team_display_name(killer_team.as_ref(), &killer, killer_uuid);
    board.for_criteria(
        &CriteriaKind::TotalKillCount,
        &killer,
        Some(&killer_display),
        increment,
    );
    if victim.player {
        board.for_criteria(
            &CriteriaKind::PlayerKillCount,
            &killer,
            Some(&killer_display),
            increment,
        );
    }
    if let Some(color) = victim.team.and_then(|t| t.color) {
        let kind = CriteriaKind::TeamKill(color);
        board.for_criteria(&kind, &killer, Some(&killer_display), increment);
    }
    if let Some(color) = killer_team.and_then(|t| t.color) {
        let kind = CriteriaKind::KilledByTeam(color);
        let display = team_display_name(victim.team, victim.name, victim.uuid);
        board.for_criteria(&kind, victim.name, Some(&display), increment);
    }
    // `Player.killedEntity` runs in `LivingEntity.die`, which `ServerPlayer.die` replaces.
    if victim.player {
        return None;
    }
    let stat =
        hybrid_game::stats::Stat::of(hybrid_game::stats::StatType::Killed, victim.kind?.0);
    Some(KilledStat(killer_id?, stat))
}

/// `Scoreboard.entityRemoved` of the entities destroyed since the last call (not players,
/// which keep theirs): their scores are reset and they leave their team.
pub fn entities_destroyed(
    global: &crate::Parts<'_>,
    entities: &mut hybrid_game::entities::Entities,
) {
    let destroyed = entities.take_destroyed();
    if destroyed.is_empty() {
        return;
    }
    let mut board = global.systems.game.scoreboard();
    for uuid in destroyed {
        let holder = hybrid_protocol::types::Uuid(uuid).to_string();
        board.reset_all(&holder);
        board.leave_team(&holder);
    }
}

/// `convertCommon`'s team: the converted mob (UUID `to`) joins the team of the mob it was
/// (`from`), which leaves it.
pub fn convert_team(global: &Parts<'_>, from: u128, to: u128, leave: bool) {
    let from = hybrid_protocol::types::Uuid(from).to_string();
    let Some(team) = entity_team(global, &from).map(|t| t.name) else {
        return;
    };
    let to = hybrid_protocol::types::Uuid(to).to_string();
    {
        let mut board = global.systems.game.scoreboard();
        board.join_team(&to, &team);
        if leave {
            board.leave_team(&from);
        }
    }
    flush(global);
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_game::scoreboard::RenderType;

    fn objective(name: &str) -> Objective {
        Objective {
            name: name.into(),
            criteria: CriteriaKind::Dummy,
            display_name: Component::text(name),
            render_type: RenderType::Integer,
            display_auto_update: false,
            number_format: None,
        }
    }

    fn ids(packets: &Packets) -> Vec<i32> {
        packets
            .iter()
            .map(|p| {
                hybrid_protocol::codec::Reader::new(p.body())
                    .varint()
                    .unwrap()
            })
            .collect()
    }

    #[test]
    fn objectives_are_sent_only_while_displayed() {
        use hybrid_protocol::Packet;
        let (add, score, display, reset) = (
            SetObjective::ID,
            SetScore::ID,
            SetDisplayObjective::ID,
            ResetScore::ID,
        );
        let mut board = Scoreboard::new();
        let mut sync = ScoreboardSync::default();
        board.add_objective(objective("a"));
        board.set_score("x", "a", 1, None);
        let events = board.take_events();
        assert!(sync.packets(&board, events).is_empty());
        board.set_display(1, Some("a"));
        let events = board.take_events();
        let p = sync.packets(&board, events);
        assert_eq!(ids(&p), [add, display, score]);
        board.set_display(0, Some("a"));
        board.set_score("x", "a", 2, None);
        board.reset_all("x");
        let events = board.take_events();
        let p = sync.packets(&board, events);
        // Each change goes out as it was (`onScoreChanged` sends at once): the score, then
        // its reset.
        assert_eq!(ids(&p), [display, score, reset]);
        board.remove_objective("a");
        let events = board.take_events();
        let p = sync.packets(&board, events);
        // The first slot is cleared while the objective is still shown in the other.
        assert_eq!(ids(&p), [display, add]);
        assert!(sync.tracked.is_empty());
    }
}
