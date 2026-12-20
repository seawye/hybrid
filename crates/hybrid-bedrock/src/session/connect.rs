//! Login, the Java connection and the player input.

use super::{EYE, JavaState, Link, Phase, Session, vehicle};
use crate::login::{self, field};
use crate::packets::{self as bp, id, input, status};
use crate::skin::Skin;
use hybrid_platform::time::Duration;
use hybrid_protocol::packets::common::ClientInfo;
use hybrid_protocol::packets::handshake::{Intent, Intention};
use hybrid_protocol::packets::login::Hello;
use hybrid_protocol::packets::play::serverbound as psb;
use hybrid_protocol::types::{GameProfile, Uuid};
use std::sync::Arc;

/// Logins of one player per [`JOIN_WINDOW`] at most.
const JOINS_PER_WINDOW: u8 = 5;
const JOIN_WINDOW: Duration = Duration::from_secs(60);
/// Players whose recent logins are counted before old windows are pruned.
const MAX_JOINS_TRACKED: usize = 4096;

impl Session {
    pub(super) fn login(&mut self, request: &[u8]) {
        let online = self.shared.config.online_mode;
        let verified = match login::verify(request, &self.shared.keys, online, login::now_secs()) {
            Ok(v) => v,
            Err(e) => {
                log::info!("Bedrock login from {} refused: {e}", self.shown());
                self.kick(&format!("Login failed: {e}"));
                return;
            }
        };
        let (uuid, name) = login::java_profile(&verified.identity, &self.shared.config.name_prefix);
        if !self.join_allowed(uuid) {
            log::info!(
                "Bedrock login from {} refused: {name} reconnects too often",
                self.peer
            );
            self.kick("Login failed: reconnecting too often, wait a minute");
            return;
        }
        let key = name.to_ascii_lowercase();
        if !self.shared.names.claim(&key, uuid) {
            log::info!(
                "Bedrock login from {} refused: {name} is online as another player",
                self.shown()
            );
            self.kick("Login failed: this name is already in use");
            return;
        }
        self.claimed_name = Some(key);
        self.uuid = uuid;
        self.name = name;
        self.xuid.clone_from(&verified.identity.xuid);
        if let Some(lang) = field(&verified.client_data, "LanguageCode").as_str() {
            self.language = lang.to_ascii_lowercase().chars().take(16).collect();
        }
        if let Some(skin) = Skin::from_client_data(&verified.client_data) {
            self.skin = Arc::new(skin);
        }
        self.game_version = field(&verified.client_data, "GameVersion")
            .as_str()
            .unwrap_or("?")
            .chars()
            .take(32)
            .collect();
        self.server_address = field(&verified.client_data, "ServerAddress")
            .as_str()
            .and_then(server_address);
        let text = |key: &str| -> String {
            field(&verified.client_data, key)
                .as_str()
                .unwrap_or_default()
                .chars()
                .filter(|c| !c.is_control())
                .take(64)
                .collect()
        };
        let number = |key: &str| {
            field(&verified.client_data, key)
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .unwrap_or(0)
        };
        self.facts = Arc::new(crate::forms::BedrockPlayer {
            xuid: self.xuid.clone(),
            gamertag: verified.identity.gamertag.chars().take(64).collect(),
            java_name: self.name.clone(),
            version: self.game_version.clone(),
            language: text("LanguageCode"),
            device_os: number("DeviceOS"),
            ui_profile: number("UIProfile"),
            input_mode: number("CurrentInputMode"),
            device_model: text("DeviceModel"),
        });
        if self.dump.is_some() {
            let info = crate::skin::describe_client_data(&verified.client_data, self.version);
            self.dump_packet(crate::dump::INFO, 0, info.as_bytes());
        }
        if let Link::Net(net) = &self.link {
            // NetherNet: DTLS encrypts, and the login must be the one of the connection's key.
            if net
                .client_key
                .is_some_and(|k| k != verified.identity.client_key)
            {
                log::info!(
                    "Bedrock login from {} refused: the login key is not the connection's key",
                    self.shown()
                );
                self.kick("Login failed: identity mismatch");
                return;
            }
            self.phase = Phase::Handshake;
            self.log_login(&verified.identity.gamertag);
            self.client_to_server_handshake();
            return;
        }
        let handshake = login::handshake(&verified.identity.client_key);
        self.send(
            id::SERVER_TO_CLIENT_HANDSHAKE,
            &bp::server_to_client_handshake(&handshake.jwt),
        );
        self.flush_batch();
        self.codec.enable_encryption(handshake.key);
        self.phase = Phase::Handshake;
        self.log_login(&verified.identity.gamertag);
    }

    /// Counts a login of `uuid`: at most [`JOINS_PER_WINDOW`] per [`JOIN_WINDOW`] (every join
    /// sends the player's skin, up to 1 MiB, to every Bedrock player).
    fn join_allowed(&self, uuid: u128) -> bool {
        let now = hybrid_platform::time::now();
        let Ok(mut joins) = self.shared.joins.lock() else {
            return true;
        };
        if joins.len() >= MAX_JOINS_TRACKED {
            joins.retain(|_, (start, _)| now.saturating_duration_since(*start) < JOIN_WINDOW);
            if joins.len() >= MAX_JOINS_TRACKED && !joins.contains_key(&uuid) {
                return true;
            }
        }
        let entry = joins.entry(uuid).or_insert((now, 0));
        if now.saturating_duration_since(entry.0) >= JOIN_WINDOW {
            *entry = (now, 0);
        }
        entry.1 = entry.1.saturating_add(1);
        entry.1 <= JOINS_PER_WINDOW
    }

    fn log_login(&self, gamertag: &str) {
        log::info!(
            "Bedrock player {gamertag} (XUID {}) logs in as {} ({}){}, Bedrock {} (protocol {})",
            if self.xuid.is_empty() {
                "none"
            } else {
                &self.xuid
            },
            self.name,
            Uuid(self.uuid),
            if matches!(self.link, Link::Net(_)) {
                " over NetherNet"
            } else {
                ""
            },
            self.game_version,
            self.version.protocol
        );
    }

    pub(super) fn client_to_server_handshake(&mut self) {
        self.send(id::PLAY_STATUS, &bp::play_status(status::LOGIN_SUCCESS));
        self.send(id::RESOURCE_PACKS_INFO, &bp::resource_packs_info());
        self.phase = Phase::Packs;
    }

    pub(super) fn client_info(&self) -> ClientInfo {
        ClientInfo {
            language: self.language.clone(),
            view_distance: i8::try_from(self.chunk_radius).unwrap_or(i8::MAX),
            ..ClientInfo::default()
        }
    }

    pub(super) fn connect_java(&mut self) {
        if self.java_tx.is_some() {
            return;
        }
        let profile = GameProfile {
            id: Uuid(self.uuid),
            name: self.name.clone(),
            properties: Vec::new(),
        };
        let conn = (self.shared.connector)(profile, self.peer);
        self.java_tx = Some(conn.to_server);
        self.java_rx = Some(conn.from_server);
        self.java = JavaState::Login;
        self.phase = Phase::Joining;
        if let Ok(mut skins) = self.shared.skins.lock() {
            skins.insert(self.uuid, Arc::clone(&self.skin));
        }
        if let Ok(mut forms) = self.shared.forms.sessions.lock() {
            forms.insert(self.uuid, self.events_tx.clone());
        }
        if let Ok(mut players) = self.shared.forms.players.lock() {
            players.insert(self.uuid, Arc::clone(&self.facts));
        }
        self.java_send(&Intention {
            protocol_version: hybrid_protocol::PROTOCOL_VERSION,
            host: "bedrock".into(),
            port: self.shared.config.bind.port(),
            intent: Intent::Login,
        });
        self.java_send(&Hello {
            name: self.name.clone(),
            profile_id: Uuid(self.uuid),
        });
    }

    pub(super) fn auth_input(&mut self, i: &bp::AuthInput, vehicle_rotation: Option<[f32; 2]>) {
        self.draw_border();
        self.piston_tick();
        self.ask_suggestions();
        let Some(w) = &mut self.world else {
            return;
        };
        let eye = i.position.map(f64::from);
        let feet = [eye[0], eye[1] - EYE, eye[2]];
        if let Some((tid, target)) = w.pending_teleport {
            // Only a position at the target confirms: a looser match takes a client that has
            // not seen a small correction yet as arrived, and its next move fails again. Java
            // sends an unconfirmed teleport again after 20 ticks.
            let near = feet.iter().zip(target).all(|(a, b)| (a - b).abs() < 0.1);
            if !(i.has(input::HANDLED_TELEPORT) || near) {
                self.java_send(&psb::ClientTickEnd);
                return;
            }
            w.pending_teleport = None;
            let (yaw, pitch) = (w.yaw, w.pitch);
            self.java_send(&psb::AcceptTeleportation {
                id: tid,
                x: target[0],
                y: target[1],
                z: target[2],
                y_rot: yaw,
                x_rot: pitch,
            });
            let Some(w) = &mut self.world else {
                return;
            };
            w.pos = target;
        }
        let Some(from) = self.world.as_ref().map(|w| w.pos) else {
            return;
        };
        let mut feet = feet;
        if !self.riding()
            && let Some(stop) = self.border_stop(from, feet)
        {
            // The border stops the player: correct the client, send the server the stop.
            feet = stop;
            self.send_own_position(stop);
        }
        let Some(w) = &mut self.world else {
            return;
        };
        w.pos = feet;
        w.yaw = i.yaw;
        w.pitch = i.pitch;
        self.combat.motion = i.delta;
        self.combat.client_tick = i.tick;
        let Some(w) = &mut self.world else {
            return;
        };
        let on_ground = i.has(input::VERTICAL_COLLISION) && i.delta[1] <= 0.0;
        self.mining.on_ground = on_ground;
        let mut commands: Vec<psb::PlayerAction> = Vec::new();
        if i.has(input::START_SNEAKING) {
            w.sneaking = true;
        }
        if i.has(input::STOP_SNEAKING) {
            w.sneaking = false;
        }
        if i.has(input::START_SPRINTING) && !w.sprinting {
            w.sprinting = true;
            commands.push(psb::PlayerAction::StartSprinting);
        }
        if i.has(input::STOP_SPRINTING) && w.sprinting {
            w.sprinting = false;
            commands.push(psb::PlayerAction::StopSprinting);
        }
        let was_flying = w.flying;
        if i.has(input::START_FLYING) {
            w.flying = true;
        }
        if i.has(input::STOP_FLYING) {
            w.flying = false;
        }
        // Bedrock can start and stop gliding in one tick: only a start that stays counts.
        // Java stops gliding on its own.
        let glide = i.has(input::START_GLIDING) && !i.has(input::STOP_GLIDING);
        if glide {
            // Java does not glide while flying.
            w.flying = false;
            commands.push(psb::PlayerAction::StartFallFlying);
        }
        let flying = (w.flying != was_flying).then_some(w.flying);
        let sneak = if i.has(input::START_SNEAKING) {
            Some(true)
        } else if i.has(input::STOP_SNEAKING) {
            Some(false)
        } else {
            None
        };
        let jumping = i.has(input::JUMP_DOWN) || i.has(input::START_JUMPING);
        let entity_id = w.java_id;
        let flags = psb::MoveFlags {
            on_ground,
            horizontal_collision: i.has(input::HORIZONTAL_COLLISION),
        };
        let keys = vehicle::keys(i, jumping, w.sneaking, w.sprinting);
        if keys != w.input {
            w.input = keys;
            self.java_send(&psb::PlayerInput(keys));
        }
        if let Some(flying) = flying {
            self.java_send(&psb::PlayerAbilitiesServerbound {
                flags: if flying { 2 } else { 0 },
            });
        }
        if let Some(sneak) = sneak {
            self.shield_on_sneak(sneak);
        }
        for action in commands {
            self.java_send(&psb::PlayerCommand {
                entity_id,
                action,
                data: 0,
            });
        }
        if self.riding() {
            // A passenger only turns (like the Java client); the vehicle moves on its own.
            self.steer_vehicle(i, vehicle_rotation);
            self.java_send(&psb::MovePlayerRot {
                y_rot: i.yaw,
                x_rot: i.pitch,
                flags,
            });
        } else {
            self.java_send(&psb::MovePlayerPosRot {
                x: feet[0],
                y: feet[1],
                z: feet[2],
                y_rot: i.yaw,
                x_rot: i.pitch,
                flags,
            });
        }
        self.java_send(&psb::ClientTickEnd);
    }

    // ---- Java input ---------------------------------------------------------------------
}

/// `host:port` of the login data's `ServerAddress` (a host name, an IPv4 address or an IPv6
/// address in brackets); `None` when it is not one.
pub(super) fn server_address(text: &str) -> Option<(String, u16)> {
    let (host, port) = text.rsplit_once(':')?;
    let port = port.parse::<u16>().ok().filter(|p| *p != 0)?;
    let host = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    let valid = !host.is_empty()
        && host.len() <= 253
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':' | '_'));
    valid.then(|| (host.to_owned(), port))
}

#[cfg(test)]
mod tests {
    use super::server_address;

    #[test]
    fn server_address_of_the_login_data() {
        let host = |h: &str, p: u16| Some((h.to_owned(), p));
        assert_eq!(
            server_address("play.example.org:19132"),
            host("play.example.org", 19132)
        );
        assert_eq!(
            server_address("203.0.113.7:19133"),
            host("203.0.113.7", 19133)
        );
        assert_eq!(
            server_address("[2001:db8::1]:19132"),
            host("2001:db8::1", 19132)
        );
        assert_eq!(server_address("example.org"), None);
        assert_eq!(server_address("example.org:0"), None);
        assert_eq!(server_address(":19132"), None);
        assert_eq!(server_address("bad host:19132"), None);
    }
}
