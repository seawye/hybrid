//! Incoming Bedrock datagrams and their packet dispatch.

use super::{JavaState, Link, Phase, Session, container, dialog, trade};
use crate::batch;
use crate::login;
use crate::packets::{self as bp, id, input, status};
use crate::version::Version;
use hybrid_platform::time::{Duration, Instant};
use hybrid_protocol::packets::play::serverbound as psb;
use std::net::SocketAddr;

/// Plain bytes a client may send before its login beyond the largest batch (the network
/// settings request and the handshake).
const PRE_LOGIN_EXTRA: usize = 64 << 10;
/// Shortest time between two whole-inventory resends.
const RESYNC_INTERVAL: Duration = Duration::from_millis(50);

impl Session {
    pub(crate) fn datagram(&mut self, from: SocketAddr, data: &[u8], now: Instant) {
        if self.closing.is_some() || self.done {
            return;
        }
        let received = match &mut self.link {
            Link::Rak(rak) => rak
                .receive(data, now)
                .map_err(|e| format!("RakNet error: {e}")),
            Link::Net(net) => net.receive(from, data, now),
        };
        let received = match received {
            Ok(r) => r,
            Err(e) => {
                self.close_silently(&e);
                return;
            }
        };
        if matches!(self.link, Link::Net(_))
            && received.connected
            && let Some(place) = self.shared.pending.admit(from.ip())
        {
            // The client of a LAN discovery offer is there: it waits with the others now.
            self.pending = Some(place);
        }
        if !received.game.is_empty() && !self.plays_from(from) {
            return;
        }
        for game in received.game {
            let mut packets = std::mem::take(&mut self.scratch);
            packets.clear();
            let budget = self.inflate_budget(now);
            match self.codec.decode(game, &mut packets, budget) {
                Ok(size) => self.inflated.1 = self.inflated.1.saturating_add(size),
                Err(e) => {
                    self.kick(&format!("Bad packet: {e}"));
                    return;
                }
            }
            for packet in packets.drain(..) {
                if !self.count_packet(now) {
                    self.kick("Too many packets");
                    return;
                }
                let Ok((pid, body)) = batch::split_packet(&packet) else {
                    self.kick("Bad packet header");
                    return;
                };
                self.received_ids.push(pid);
                // The login carries the player's identity tokens: only its id goes to the dump.
                let dumped = if pid == id::LOGIN { &[][..] } else { body };
                self.dump_packet(crate::dump::SERVERBOUND, pid, dumped);
                if let Err(e) = self.bedrock_packet(pid, body) {
                    self.kick(&format!("Bad packet {pid}: {e}"));
                    return;
                }
                if self.closing.is_some() || self.done {
                    return;
                }
            }
            self.scratch = packets;
        }
        self.resync_inventory(now);
        // After the packets that came with it (the client's last complaint among them).
        if received.disconnected {
            self.close_silently("the client disconnected");
        }
    }

    /// Takes the player's address from the datagrams that carry its login: not from the signaling
    /// connection (which a proxy can make for it) nor from the first packets of the connection
    /// (any address can send them). `false` if the address changed after the login packet.
    pub(super) fn plays_from(&mut self, from: SocketAddr) -> bool {
        if from == self.peer || matches!(self.link, Link::Rak(_)) {
            return true;
        }
        match self.phase {
            Phase::NetworkSettings | Phase::Login => {
                let before = self.shown();
                self.peer = from;
                log::debug!(
                    "Bedrock NetherNet peer {before} plays from {}",
                    self.shown()
                );
                true
            }
            Phase::Handshake | Phase::Packs => {
                self.kick("Login failed: the address changed during the login");
                false
            }
            Phase::Joining | Phase::Playing => true,
        }
    }

    /// Plain bytes the client may still send: [`BedrockConfig::max_batch_size`] per second,
    /// before the login is done once for the whole login (a pre-login flood of small batches
    /// that inflate to the limit is cut off at once).
    ///
    /// [`BedrockConfig::max_batch_size`]: crate::BedrockConfig::max_batch_size
    fn inflate_budget(&mut self, now: Instant) -> usize {
        let config = &self.shared.config;
        let pre_login = matches!(
            self.phase,
            Phase::NetworkSettings | Phase::Login | Phase::Handshake
        );
        if !pre_login && now.saturating_duration_since(self.inflated.0) >= Duration::from_secs(1) {
            self.inflated = (now, 0);
        }
        let allowance = if pre_login {
            config.max_batch_size.saturating_add(PRE_LOGIN_EXTRA)
        } else {
            config.max_batch_size
        };
        allowance.saturating_sub(self.inflated.1)
    }

    /// Sends the whole inventory after refused item stack requests, at most once per
    /// [`RESYNC_INTERVAL`] (the next tick sends one that had to wait).
    pub(super) fn resync_inventory(&mut self, now: Instant) {
        if !self.inventory_resync
            || self.backlogged()
            || self
                .last_resync
                .is_some_and(|t| now.saturating_duration_since(t) < RESYNC_INTERVAL)
        {
            return;
        }
        self.inventory_resync = false;
        self.last_resync = Some(now);
        self.send_inventory();
    }

    fn count_packet(&mut self, now: Instant) -> bool {
        if now.saturating_duration_since(self.window.0) >= Duration::from_secs(1) {
            self.window = (now, 0);
        }
        self.window.1 = self.window.1.saturating_add(1);
        self.window.1 <= self.shared.config.max_packets_per_second
    }

    fn bedrock_packet(&mut self, pid: u32, body: &[u8]) -> crate::io::Result<()> {
        match (self.phase, pid) {
            (_, id::DISCONNECT | id::PACKET_VIOLATION_WARNING) => self.client_complaint(pid, body),
            (Phase::NetworkSettings, id::REQUEST_NETWORK_SETTINGS) => {
                self.request_network_settings(body)?;
            }
            (Phase::Login, id::LOGIN) => {
                let mut r = crate::io::Reader::new(body);
                let _protocol = r.be_i32()?;
                let request = r.bytes("login request", self.shared.config.max_batch_size)?;
                self.login(request);
            }
            (Phase::Handshake, id::CLIENT_TO_SERVER_HANDSHAKE) => {
                self.client_to_server_handshake();
            }
            (Phase::Packs, id::RESOURCE_PACK_CLIENT_RESPONSE) => {
                match bp::read_pack_response(body)? {
                    0 => self.kick("Resource packs refused"),
                    1 | 2 => self.send(id::RESOURCE_PACK_STACK, &bp::resource_pack_stack()),
                    3 => self.connect_java(),
                    _ => {}
                }
            }
            (Phase::Joining | Phase::Playing, id::REQUEST_CHUNK_RADIUS) => {
                let requested = bp::read_chunk_radius(body)?;
                let radius = requested.clamp(2, i32::from(self.shared.config.max_view_distance));
                self.chunk_radius = radius;
                let effective = self.effective_radius();
                self.send(
                    id::CHUNK_RADIUS_UPDATED,
                    &bp::chunk_radius_updated(effective),
                );
                if self.java == JavaState::Play {
                    let info = self.client_info();
                    self.java_send(&psb::ClientInformation(info));
                }
                self.publish_chunks();
            }
            (Phase::Playing, id::SET_LOCAL_PLAYER_AS_INITIALIZED) => {
                self.java_send(&psb::PlayerLoaded);
            }
            (Phase::Playing, id::PLAYER_AUTH_INPUT) => self.player_auth_input(body)?,
            (Phase::Playing, id::ANIMATE) => {
                if body.first() == Some(&bp::animate::SWING_ARM) {
                    self.swing_pending = true;
                }
            }
            (Phase::Playing, id::ITEM_STACK_REQUEST) => self.stack_requests(body)?,
            (Phase::Playing, id::INVENTORY_TRANSACTION) => {
                let t = bp::read_inventory_transaction(body, self.version)?;
                self.transaction(t);
            }
            (Phase::Playing, id::MOB_EQUIPMENT) => {
                let (hotbar, window) = bp::read_mob_equipment(body)?;
                if window == 0 {
                    self.select_hotbar(hotbar);
                }
            }
            (Phase::Playing, id::INTERACT) => self.interact(body)?,
            (Phase::Playing, id::CONTAINER_CLOSE) => self.container_close(body)?,
            (Phase::Playing, id::PLAYER_ACTION) => self.player_action(body)?,
            (Phase::Playing, id::RESPAWN) => self.bedrock_respawn(body)?,
            (Phase::Playing, id::BLOCK_PICK_REQUEST) => self.pick_block(body)?,
            (Phase::Playing, id::MAP_INFO_REQUEST) => self.map_info_request(body)?,
            (Phase::Playing, id::BOOK_EDIT) => {
                self.book_edit(body, hybrid_platform::time::now())?;
            }
            (Phase::Playing, id::BLOCK_ACTOR_DATA) => self.sign_edited(body)?,
            (Phase::Playing, id::LECTERN_UPDATE) => self.lectern_update(body)?,
            (Phase::Playing, id::SHOW_CREDITS) => self.credits_done(body)?,
            (Phase::Playing, id::POSITION_TRACKING_DB_REQUEST) => self.tracking_request(body)?,
            (Phase::Playing, id::PLAYER_TOGGLE_CRAFTER_SLOT_REQUEST) => {
                self.toggle_crafter_slot(body)?;
            }
            (Phase::Playing, id::MODAL_FORM_RESPONSE) => {
                let (form, data) = bp::read_modal_form_response(body)?;
                if form == trade::TRADE_FORM {
                    self.trade_answer(data.as_deref());
                } else if form == dialog::DIALOG_FORM {
                    self.dialog_answer(data.as_deref());
                } else if form == container::MENU_FORM {
                    self.menu_form_answer(data.as_deref());
                } else {
                    self.shared.forms.answer(self.uuid, form, data.as_deref());
                }
            }
            (Phase::Playing, id::TEXT) => self.text_packet(body)?,
            (Phase::Playing, id::COMMAND_REQUEST) => {
                let line = bp::read_command(body)?;
                let command: String = line
                    .strip_prefix('/')
                    .unwrap_or(&line)
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect();
                if !command.is_empty() {
                    self.java_send(&psb::ChatCommand { command });
                }
            }
            (Phase::NetworkSettings | Phase::Login | Phase::Handshake, _) => {
                self.kick(&format!("Unexpected packet {pid} during login"));
            }
            // Everything else (emotes, ...) is not translated.
            _ => {}
        }
        Ok(())
    }

    /// `RequestNetworkSettings`: the client's protocol decides the version (or the kick).
    fn request_network_settings(&mut self, body: &[u8]) -> crate::io::Result<()> {
        let protocol = crate::io::Reader::new(body).be_i32()?;
        let accepted = self.shared.config.accepts(protocol);
        let Some(version) = Version::of(protocol).filter(|_| accepted) else {
            log::info!(
                "Bedrock client {} speaks unsupported protocol {protocol}",
                self.shown()
            );
            let (oldest, latest) = self.shared.config.accepted_range();
            let s = if protocol < oldest.protocol {
                status::FAILED_CLIENT
            } else {
                status::FAILED_SERVER
            };
            self.send(id::PLAY_STATUS, &bp::play_status(s));
            self.kick(&format!(
                "This server runs Bedrock {} to {}",
                oldest.name(),
                latest.last_release()
            ));
            return Ok(());
        };
        self.version = version;
        log::debug!("Bedrock client {} speaks protocol {protocol}", self.shown());
        let threshold = self.shared.config.compression_threshold;
        self.send(
            id::NETWORK_SETTINGS,
            &bp::network_settings(threshold, self.version),
        );
        self.flush_batch();
        self.codec.enable_compression();
        self.phase = Phase::Login;
        Ok(())
    }

    /// `PlayerAuthInput`: the movement and the actions that come with it.
    #[inline]
    fn player_auth_input(&mut self, body: &[u8]) -> crate::io::Result<()> {
        let input = bp::read_auth_input(body, self.version)?;
        let extra = bp::read_auth_input_extra(body, self.version)?;
        self.auth_input(&input, extra.vehicle_rotation);
        if let Some(t) = extra.item_interaction {
            self.transaction(t);
        }
        if !extra.block_actions.is_empty() {
            self.block_actions(&extra.block_actions);
        }
        self.mining_tick();
        if let Some(req) = extra.stack_request {
            let resp = self.stack_request(&req);
            self.send(
                id::ITEM_STACK_RESPONSE,
                &bp::item_stack_response(&[resp], self.version),
            );
        }
        self.flush_swing(input.has(input::MISSED_SWING));
        self.combat_tick();
        Ok(())
    }

    /// `Text`: a chat message (control characters dropped).
    fn text_packet(&mut self, body: &[u8]) -> crate::io::Result<()> {
        let message = bp::read_text_message(body)?;
        let message: String = message
            .chars()
            .filter(|c| !c.is_control())
            .take(256)
            .collect();
        if !message.is_empty() {
            self.java_send(&psb::Chat {
                message,
                timestamp: i64::try_from(login::now_secs())
                    .unwrap_or(0)
                    .saturating_mul(1000),
                salt: 0,
                signature: None,
                last_seen: hybrid_protocol::chat::LastSeenUpdate::default(),
            });
        }
        Ok(())
    }

    /// Logs why the client leaves or which packet it could not read (a few per session).
    fn client_complaint(&mut self, pid: u32, body: &[u8]) {
        if self.warnings_logged >= 8 {
            return;
        }
        self.warnings_logged = self.warnings_logged.saturating_add(1);
        let who = if self.name.is_empty() {
            self.shown().to_string()
        } else {
            self.name.clone()
        };
        let mut r = crate::io::Reader::new(body);
        if pid == id::DISCONNECT {
            let reason = r.vari32().unwrap_or(-1);
            let hidden = r.bool().unwrap_or(true);
            let message = if hidden {
                ""
            } else {
                r.string("message", 1024).unwrap_or_default()
            };
            log::info!(
                "Bedrock client {who} disconnects during {:?} (reason {reason}): {message:?}; last sent {}",
                self.phase,
                self.sent_ids
            );
        } else {
            let kind = r.vari32().unwrap_or(-1);
            let severity = r.vari32().unwrap_or(-1);
            let packet = r.vari32().unwrap_or(-1);
            let context = r.string("context", 1024).unwrap_or_default();
            self.warnings.warn(
                "A Bedrock client rejected packets",
                format_args!(
                    "Bedrock client {who} rejected packet {packet} (violation {kind}, severity {severity}): {context:?}; last sent {}",
                    self.sent_ids
                ),
            );
        }
    }
}
