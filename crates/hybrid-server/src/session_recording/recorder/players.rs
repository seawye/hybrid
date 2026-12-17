//! What the worlds record of their players while they tick: joins, packets, dimension changes
//! and leaves.

use std::fmt::Write as _;

use hybrid_game::entities::Entities;
use hybrid_game::player::PlayerData;
use hybrid_protocol::sets::ServerboundPlay;
use hybrid_world::entity::EntityId;

use super::super::{
    ENTITY_TARGET, LEFT_OUT, Untracked, counts, is_bedrock, json_f64, kept_command, player_fields,
    root, untracked_effect, uuid_reference,
};
use super::{Recorded, Recorder, Session};
use crate::world::WorldId;

/// Why a player arrived, as a `dimension` entry's `cause` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cause {
    /// Through a nether or end portal (also riding through one).
    Portal,
    /// A respawn after death or after the end credits.
    Respawn,
    /// To where its ender pearl landed.
    EnderPearl,
    /// A teleport (`/tp`, `/teleport`, a plugin).
    Teleport,
}

impl Cause {
    fn name(self) -> &'static str {
        match self {
            Cause::Portal => "portal",
            Cause::Respawn => "respawn",
            Cause::EnderPearl => "ender_pearl",
            Cause::Teleport => "teleport",
        }
    }
}

impl Recorder {
    /// Before the packets of `world` (of `dimension`): the players that joined, arrived or
    /// left since its last tick.
    pub(crate) fn begin_tick(
        &self,
        world: WorldId,
        dimension: &str,
        entities: &mut Entities,
        global: &crate::global::Global,
    ) {
        if !self.is_on() {
            return;
        }
        let mut state = self.state();
        let Some(session) = &mut state.session else {
            return;
        };
        session.leaves(world, entities, global);
        let (store, kinds) = entities.split_kinds();
        for (id, player) in kinds.players.iter_mut() {
            let Some(entity) = store.get(id) else {
                continue;
            };
            let uuid = entity.uuid();
            if let Some(i) = session.players.iter().position(|p| p.uuid == uuid) {
                if session.players[i].world != Some(world) || session.players[i].entity != id {
                    // Placed back, respawned in its world or arrived without its cause.
                    let (pos, rot) = (entity.pos(), entity.rot());
                    session.arrive(i, world, id, entity.network_id().0);
                    session.dimension_change(i, dimension, Cause::Portal, pos, rot);
                }
                continue;
            }
            let anonymous = format!("p{}", session.joins);
            session.joins += 1;
            let bedrock = is_bedrock(uuid, player);
            // Operators are exempt from spawn protection (`isUnderSpawnProtection`).
            let op = global.roster.access.op_level(uuid).is_some();
            let line = format!(
                "{{\"tick\":{},\"join\":\"{anonymous}\",{},\"op\":{op}}}",
                session.tick,
                player_fields(entity.pos(), entity.rot(), player, bedrock, dimension)
            );
            session.write(&line);
            if bedrock {
                session.bedrock.push(anonymous.clone());
            }
            if op {
                session.operators.push(anonymous.clone());
            }
            session.players.push(Recorded {
                uuid,
                name: anonymous.clone(),
                world: Some(world),
                entity: id,
                network_id: entity.network_id().0,
                dimension: dimension.to_owned(),
                counts: counts(player),
            });
            player.connection.recorded = Some(Box::new(hybrid_game::player::RecordedPlay {
                name: anonymous,
                ..Default::default()
            }));
        }
    }

    /// After the packets of `world`: the players that left it, and how many of its players
    /// keep a session running.
    pub(crate) fn end_tick(
        &self,
        world: WorldId,
        entities: &Entities,
        global: &crate::global::Global,
    ) {
        if !self.is_on() {
            return;
        }
        let present = entities.all_players().filter(|(_, p)| counts(p)).count();
        let mut state = self.state();
        match state.present.iter_mut().find(|(w, _)| *w == world) {
            Some(entry) => entry.1 = present,
            None => state.present.push((world, present)),
        }
        if let Some(session) = &mut state.session {
            session.leaves(world, entities, global);
        }
    }

    /// The player `uuid` (now the entity `id` with `network_id`) was placed in `world` of
    /// `dimension` after travelling for `cause`.
    #[allow(clippy::too_many_arguments, reason = "the parts of the arrival")]
    pub(crate) fn arrived(
        &self,
        world: WorldId,
        dimension: &str,
        uuid: u128,
        id: EntityId,
        network_id: i32,
        cause: Cause,
        pos: hybrid_base::Vec3,
        rot: hybrid_world::entity::Rotation,
    ) {
        if !self.is_on() {
            return;
        }
        let mut state = self.state();
        let checkpoints = state.checkpoint_ticks != 0;
        let Some(session) = &mut state.session else {
            return;
        };
        if let Some(i) = session.players.iter().position(|p| p.uuid == uuid) {
            session.arrive(i, world, id, network_id);
            session.dimension_change(i, dimension, cause, pos, rot);
            // Compare through the respawn. Start the next segment with the actual
            // inventory, drops and spawn even if random mob attacks did not recur.
            if checkpoints && cause == Cause::Respawn {
                session.resume.get_or_insert(session.tick + 1);
            }
        }
    }

    /// Record the damage and final health of the tick, never as commands to replay.
    pub(crate) fn damage(&self, player: &mut PlayerData) {
        let Some(recorded) = player.connection.recorded.as_mut() else {
            return;
        };
        if recorded.damage.is_empty() {
            return;
        }
        let mut state = self.state();
        if let Some(session) = &mut state.session {
            let line = serde_json::json!({
                "tick": session.tick, "player": recorded.name, "damage": recorded.damage,
                "health": player.survival.health,
            });
            session.write(&line.to_string());
        }
        recorded.damage.clear();
    }

    /// The packets `player` (the entity `id`) handled this tick.
    pub(crate) fn packets(
        &self,
        id: EntityId,
        player: &mut PlayerData,
        entities: &Entities,
        global: &crate::global::Global,
    ) {
        if !self.is_on() || player.connection.recorded.is_none() {
            return;
        }
        let mut state = self.state();
        let Some(session) = &mut state.session else {
            // Nothing records them any more.
            player.connection.recorded = None;
            return;
        };
        let Some(recorded) = player.connection.recorded.as_mut() else {
            return;
        };
        let anonymous = &recorded.name;
        // What Bedrock players do does not make a session worth replaying against Java.
        let java = !session.bedrock.contains(anonymous);
        for packet in recorded.packets.drain(..) {
            let command = match &packet {
                ServerboundPlay::ChatCommand(p) => Some(p.command.as_str()),
                ServerboundPlay::ChatCommandSigned(p) => Some(p.command.as_str()),
                _ => None,
            };
            if let Some(command) = command {
                session.command(id, anonymous, command, java, entities, global);
                continue;
            }
            let name = packet.name();
            let name = name.strip_prefix("minecraft:").unwrap_or(name);
            if !LEFT_OUT.contains(&name) {
                session.packet(anonymous, name, &packet.encode_body(), java, entities);
            }
        }
    }
}

impl Session {
    /// The recorded player `i` is the entity `id` in `world` now.
    fn arrive(&mut self, i: usize, world: WorldId, id: EntityId, network: i32) {
        let p = &mut self.players[i];
        p.world = Some(world);
        p.entity = id;
        p.network_id = network;
    }

    /// A `dimension` entry for a change of dimension or a respawn in place.
    fn dimension_change(
        &mut self,
        i: usize,
        dimension: &str,
        cause: Cause,
        pos: hybrid_base::Vec3,
        rot: hybrid_world::entity::Rotation,
    ) {
        if cause != Cause::Respawn && self.players[i].dimension == dimension {
            return;
        }
        dimension.clone_into(&mut self.players[i].dimension);
        let line = format!(
            "{{\"tick\":{},\"dimension\":\"{dimension}\",\"player\":\"{}\",\"cause\":\"{}\",\
             \"pos\":[{},{},{}],\"rot\":[{},{}]}}",
            self.tick,
            self.players[i].name,
            cause.name(),
            json_f64(pos.x),
            json_f64(pos.y),
            json_f64(pos.z),
            json_f64(f64::from(rot.y_rot)),
            json_f64(f64::from(rot.x_rot)),
        );
        self.write(&line);
    }

    /// The recorded players of `world` that are no longer in it: travelling while they are
    /// still online, else a leave.
    fn leaves(&mut self, world: WorldId, entities: &Entities, global: &crate::global::Global) {
        let tick = self.tick;
        let mut gone = Vec::new();
        self.players.retain_mut(|p| {
            if p.world != Some(world) || entities.player(p.entity).is_some() {
                return true;
            }
            p.world = None;
            let online = global
                .roster
                .players
                .contains(crate::player_list::Uuid(p.uuid));
            if !online {
                gone.push(format!("{{\"tick\":{tick},\"leave\":\"{}\"}}", p.name));
            }
            online
        });
        for line in gone {
            self.write(&line);
        }
    }

    /// Leaves of the travelling players that went offline before they arrived (or left the
    /// server in this tick: the list drops them after their world removed them).
    pub(super) fn travellers_gone(&mut self, global: &crate::global::Global) {
        let tick = self.tick;
        let mut gone = Vec::new();
        self.players.retain(|p| {
            let here = p.world.is_some()
                || global
                    .roster
                    .players
                    .contains(crate::player_list::Uuid(p.uuid));
            if !here {
                gone.push(format!("{{\"tick\":{tick},\"leave\":\"{}\"}}", p.name));
            }
            here
        });
        for line in gone {
            self.write(&line);
        }
    }

    /// A command the recorded player `anonymous` (the entity `id`) ran.
    fn command(
        &mut self,
        id: EntityId,
        anonymous: &str,
        command: &str,
        java: bool,
        entities: &Entities,
        global: &crate::global::Global,
    ) {
        // Only what the player may run itself: a replay runs it at that level.
        let level = entities.store.get(id).map_or(0, |e| {
            crate::commands::permission_level(&global.parts(), e.uuid())
        });
        let permitted = level >= hybrid_command_exec::syntax::level::GAMEMASTERS;
        if !(permitted && kept_command(command)) {
            // A kept command below the game master level fails.
            if !kept_command(command) && untracked_effect(command) {
                self.untracked(
                    self.tick,
                    Untracked::Command,
                    &format!("command {}", root(command)),
                    Some(anonymous),
                );
            }
            return;
        }
        if let Some(command) = self.anonymous_command(command, global) {
            if java {
                self.activity.commands += 1;
            }
            let line = format!(
                "{{\"tick\":{},\"player\":\"{anonymous}\",\"command\":{}}}",
                self.tick,
                serde_json::Value::String(command)
            );
            self.write(&line);
        }
    }

    /// A packet `name` with `encoded` (its id and body) of the recorded player `anonymous`.
    fn packet(
        &mut self,
        anonymous: &str,
        name: &str,
        encoded: &[u8],
        java: bool,
        entities: &Entities,
    ) {
        let mut r = hybrid_protocol::codec::Reader::new(encoded);
        if r.varint().is_err() {
            return;
        }
        let mut body = r.take_rest().to_vec();
        if java {
            self.activity.count(name);
        }
        if java
            && matches!(
                name,
                "move_player_pos" | "move_player_pos_rot" | "move_vehicle"
            )
        {
            self.moved(anonymous, &body);
        }
        let mut target = None;
        if ENTITY_TARGET.contains(&name) {
            let mut r = hybrid_protocol::codec::Reader::new(&body);
            let Ok(network_id) = r.varint() else {
                return;
            };
            let rest = r.take_rest().to_vec();
            target = Some(self.reference_by_network_id(network_id, entities));
            body = std::iter::once(0).chain(rest).collect();
        } else if name == "spectator_action" {
            let Some(uuid) = body.get(..16).and_then(|b| <[u8; 16]>::try_from(b).ok()) else {
                return;
            };
            target = Some(self.reference_by_uuid(u128::from_be_bytes(uuid), entities));
            body = vec![0; 16];
        }
        let mut line = format!(
            "{{\"tick\":{},\"player\":\"{anonymous}\",\"packet\":\"{name}\",\"data\":\"",
            self.tick
        );
        for b in &body {
            let _ = write!(line, "{b:02x}");
        }
        line.push('"');
        if let Some(t) = target {
            let _ = write!(line, ",\"target\":\"{t}\"");
        }
        line.push('}');
        self.write(&line);
    }

    /// A move of `player` (body starting with its position): a tick with movement when the
    /// position changed (the client also repeats an unchanged one).
    fn moved(&mut self, player: &str, body: &[u8]) {
        let mut pos = [0.0; 3];
        for (i, p) in pos.iter_mut().enumerate() {
            let Some(b) = body
                .get(i * 8..i * 8 + 8)
                .and_then(|b| <[u8; 8]>::try_from(b).ok())
            else {
                return;
            };
            *p = f64::from_be_bytes(b);
        }
        match self.positions.iter_mut().find(|p| p.0 == player) {
            Some((_, last)) => {
                let d = (0..3).map(|i| (pos[i] - last[i]).abs()).fold(0.0, f64::max);
                if d > 1.0e-3 {
                    *last = pos;
                    self.moved_tick = Some(self.tick);
                }
            }
            None => self.positions.push((player.to_owned(), pos)),
        }
    }

    /// `command` as a session keeps it ([`super::super::COMMANDS`], the names of online
    /// players anonymous: `none` for those not recorded), or `None`.
    fn anonymous_command(&self, command: &str, global: &crate::global::Global) -> Option<String> {
        let command = command.trim().trim_start_matches('/');
        if !kept_command(command) {
            return None;
        }
        let names: Vec<(String, String)> = global
            .roster
            .players
            .snapshot()
            .into_iter()
            .map(|p| {
                let anonymous = self
                    .players
                    .iter()
                    .find(|r| r.uuid == p.uuid.0)
                    .map_or_else(|| "none".to_owned(), |r| r.name.clone());
                (p.name, anonymous)
            })
            .collect();
        let mut out = String::with_capacity(command.len());
        let mut rest = command;
        while !rest.is_empty() {
            let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
            let start = rest.chars().next().is_some_and(is_name);
            let len = rest
                .find(|c: char| is_name(c) != start)
                .unwrap_or(rest.len());
            let (part, tail) = rest.split_at(len);
            match names
                .iter()
                .find(|n| start && n.0.eq_ignore_ascii_case(part))
            {
                Some((_, anonymous)) => out.push_str(anonymous),
                None => out.push_str(part),
            }
            rest = tail;
        }
        Some(out)
    }

    /// The stable reference of the entity with `network_id`.
    fn reference_by_network_id(&self, network_id: i32, entities: &Entities) -> String {
        if let Some(p) = self.players.iter().find(|p| p.network_id == network_id) {
            return p.name.clone();
        }
        entities
            .by_network_id(network_id)
            .and_then(|id| entities.store.get(id))
            .map_or_else(|| "none".to_owned(), |e| uuid_reference(e.uuid()))
    }

    /// The stable reference of the entity with `uuid`.
    fn reference_by_uuid(&self, uuid: u128, entities: &Entities) -> String {
        if let Some(p) = self.players.iter().find(|p| p.uuid == uuid) {
            return p.name.clone();
        }
        if entities.player_by_uuid(uuid).is_some() {
            // A player that is not recorded: no UUID of a player is written.
            return "none".to_owned();
        }
        uuid_reference(uuid)
    }
}
