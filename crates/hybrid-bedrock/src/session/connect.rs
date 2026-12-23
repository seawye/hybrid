//! Login, the Java connection and the player input.

use super::{EYE, JavaState, Link, Phase, Session, vehicle};
use crate::budget::Budget;
use crate::login::{self, field};
use crate::packets::{self as bp, id, input, status};
use crate::skin::Skin;
use hybrid_platform::time::{Duration, Instant};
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
/// Every other Bedrock player gets a player's skin at each of its joins. Skins up to this many
/// image bytes (128 x 128, all classic ones) always go out ...
const SMALL_SKIN: usize = 128 * 128 * 4;
/// ... of larger ones a player brings this many bytes per [`JOIN_WINDOW`] ...
const LARGE_SKINS_PER_PLAYER: usize = 512 * 512 * 4;
/// ... and all players together this many at once and per second.
const LARGE_SKINS: (usize, usize) = (32 << 20, 128 << 10);

/// Recent logins of a player.
#[derive(Debug)]
pub(crate) struct Joins {
    start: Instant,
    count: u8,
    /// Bytes of large skins brought.
    skins: usize,
}

/// The large skins all players may bring ([`Shared::skin_bytes`]).
///
/// [`Shared::skin_bytes`]: super::Shared::skin_bytes
pub(crate) fn skin_budget() -> Budget {
    Budget::new(LARGE_SKINS, hybrid_platform::time::now())
}

impl Session {
    pub(super) fn login(&mut self, request: &[u8]) {
        let online = self.shared.config.online_mode;
        let now = login::now_secs();
        let (lan, unproven) = match &self.link {
            Link::Net(net) => (net.lan, net.client_key.is_none()),
            Link::Rak(_) => (false, false),
        };
        let mut verified = match login::verify(request, &self.shared.keys, online, now) {
            Ok(v) => v,
            // A LAN discovery join from a private address: an Xbox Live login is verified as
            // usual, one without is accepted under the offline name.
            Err(e) if online && lan => {
                match login::verify(request, &self.shared.keys, false, now) {
                    Ok(v) => {
                        log::info!(
                            "Bedrock LAN login from {} without a verified Xbox Live identity ({e}): \
                         accepted under its offline name",
                            self.shown()
                        );
                        v
                    }
                    Err(e) => {
                        log::info!("Bedrock login from {} refused: {e}", self.shown());
                        self.kick(&format!("Login failed: {e}"));
                        return;
                    }
                }
            }
            Err(e) => {
                log::info!("Bedrock login from {} refused: {e}", self.shown());
                self.kick(&format!("Login failed: {e}"));
                return;
            }
        };
        if unproven {
            // Only an offer with an identity ties an Xbox Live account to this connection: without
            // one the player joins under its offline name.
            verified.identity.authenticated = false;
            verified.identity.xuid.clear();
        }
        let (uuid, name) = login::java_profile(&verified.identity, &self.shared.config.name_prefix);
        verified.identity.keep_proven();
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
            joins.retain(|_, j| now.saturating_duration_since(j.start) < JOIN_WINDOW);
            if joins.len() >= MAX_JOINS_TRACKED && !joins.contains_key(&uuid) {
                return true;
            }
        }
        let fresh = || Joins {
            start: now,
            count: 0,
            skins: 0,
        };
        let entry = joins.entry(uuid).or_insert_with(fresh);
        if now.saturating_duration_since(entry.start) >= JOIN_WINDOW {
            *entry = fresh();
        }
        entry.count = entry.count.saturating_add(1);
        entry.count <= JOINS_PER_WINDOW
    }

    /// Whether the others get the skin the player brings now, or the default one of its UUID
    /// because it or all players brought too many large ones lately.
    fn skin_allowed(&self) -> bool {
        let bytes = self.skin.data.len();
        if bytes <= SMALL_SKIN {
            return true;
        }
        let own = self.shared.joins.lock().is_ok_and(|mut joins| {
            joins.get_mut(&self.uuid).is_none_or(|j| {
                j.skins = j.skins.saturating_add(bytes);
                j.skins <= LARGE_SKINS_PER_PLAYER
            })
        });
        own && self.shared.skin_bytes.lock().is_ok_and(|mut all| {
            all.refill(hybrid_platform::time::now());
            all.take(bytes)
        })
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
            match &self.link {
                Link::Net(net) if net.lan => " over NetherNet (LAN)",
                Link::Net(_) => " over NetherNet",
                Link::Rak(_) => "",
            },
            self.game_version,
            self.version.protocol
        );
    }

    pub(super) fn client_to_server_handshake(&mut self) {
        self.logged_in();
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
        if self.skin_allowed()
            && let Ok(mut skins) = self.shared.skins.lock()
        {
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
        let resume = std::mem::take(&mut w.sprint_stopped) && w.sprinting;
        // Sneaking on foot ends a sprint on Bedrock, also on its own server.
        let swimming = w.me.flags & crate::entity::shared::SWIMMING != 0;
        let sneaks = i.has(input::START_SNEAKING) && w.sprinting && !w.flying && !swimming;
        if i.has(input::STOP_SPRINTING) || sneaks {
            w.sprinting = false;
            commands.push(psb::PlayerAction::StopSprinting);
        } else if i.has(input::START_SPRINTING) || resume {
            w.sprinting = true;
            commands.push(psb::PlayerAction::StartSprinting);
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
    use super::super::skins::tests::session;
    use super::super::{Link, Phase, Session};
    use super::{login, server_address};
    use hybrid_protocol::types::Uuid;

    /// A session at the login whose offer named `client_key`; Xbox Live's keys are `keys`.
    fn at_login(client_key: Option<p384::PublicKey>, keys: &serde_json::Value) -> Session {
        let mut s = session();
        assert_eq!(s.shared.keys.set_from_jwks(keys), 1);
        assert!(s.shared.config.online_mode);
        let mut conn = crate::nethernet::tests::connection(client_key);
        conn.lan = true;
        s.link = Link::Net(Box::new(conn));
        s.phase = Phase::Login;
        s
    }

    #[test]
    fn an_account_needs_the_key_of_its_login() {
        let secret = <p384::SecretKey as p384::elliptic_curve::Generate>::generate();
        let (request, keys) = login::tests::online_request(&secret, "2535400000000001", "Tag");
        let mut named = at_login(Some(secret.public_key()), &keys);
        named.login(&request);
        assert_eq!(named.uuid, 2_535_400_000_000_001);
        assert!(named.closing.is_none());

        let mut unnamed = at_login(None, &keys);
        unnamed.login(&request);
        assert_eq!(unnamed.uuid, Uuid::offline(".Tag").0);
        assert_eq!(unnamed.xuid, "");
        assert!(unnamed.closing.is_none());
    }

    #[test]
    fn the_address_is_the_one_of_the_login() {
        let mut s = session();
        s.link = Link::Net(Box::new(crate::nethernet::tests::connection(None)));
        let [first, second] = ["203.0.113.1:1000", "203.0.113.2:1000"].map(|a| a.parse().unwrap());
        for phase in [Phase::NetworkSettings, Phase::Login] {
            for from in [first, second] {
                s.phase = phase;
                assert!(s.plays_from(from));
                assert_eq!(s.peer, from);
            }
        }
        // Playing, the connection may move; the login may not.
        s.phase = Phase::Playing;
        assert!(s.plays_from(first));
        assert_eq!(s.peer, second);
        s.phase = Phase::Packs;
        assert!(s.plays_from(second));
        assert!(!s.plays_from(first));
        assert!(s.closing.is_some());
    }

    #[test]
    fn large_skins_have_a_budget() {
        let mut s = session();
        assert!((0..9).all(|_| s.skin_allowed()), "small ones always go out");
        s.skin = std::sync::Arc::new(crate::skin::Skin {
            data: vec![0; 512 * 512 * 4],
            ..crate::skin::Skin::plain()
        });
        assert!(s.join_allowed(s.uuid));
        assert!(s.skin_allowed());
        assert!(!s.skin_allowed(), "once a minute");
        let mut others = 1;
        while others < 99 {
            s.uuid = 1000 + others;
            assert!(s.join_allowed(s.uuid));
            if !s.skin_allowed() {
                break;
            }
            others += 1;
        }
        assert_eq!(others, 32, "all players together");
    }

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
