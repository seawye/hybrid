//! `scp:handshake/v1` state machine, feature bitmask validation, and Configuration gateway adapter.

use std::collections::BTreeMap;

use hybrid_plugin::{Result, Text, Uuid, network};
use scp_protocol::{HandshakeMsg, ScpPacket, WireError, channels, features};

/// Configuration-phase connection actions isolated behind a trait so M1a hooks
/// (`ConfigPluginMessage` + `disconnect_connection`) plug in cleanly on merge.
pub trait ConfigurationGateway: Send + Sync {
    fn hold_configuration(&self, connection: u64) -> Result<()>;
    fn release_configuration(&self, connection: u64) -> Result<()>;
    fn send_configuration_packet(&self, connection: u64, payload: &[u8]) -> Result<()>;
    fn disconnect_configuration(&self, connection: u64, reason: &str) -> Result<()>;
}

/// Default `hybrid-plugin` implementation using `hybrid_plugin::network` M1a Configuration APIs.
#[derive(Clone, Copy, Debug, Default)]
pub struct HybridConfigurationGateway;

impl ConfigurationGateway for HybridConfigurationGateway {
    fn hold_configuration(&self, connection: u64) -> Result<()> {
        network::hold_configuration(connection)
    }

    fn release_configuration(&self, connection: u64) -> Result<()> {
        network::release_configuration(connection)
    }

    fn send_configuration_packet(&self, connection: u64, payload: &[u8]) -> Result<()> {
        network::send_config_plugin_message(connection, channels::HANDSHAKE, payload)
    }

    fn disconnect_configuration(&self, connection: u64, reason: &str) -> Result<()> {
        network::disconnect_connection(connection, Text::plain(reason))
    }
}

/// Server handshake configuration.
#[derive(Clone, Debug)]
pub struct HandshakeConfig {
    pub protocol_major: u16,
    pub protocol_minor: u16,
    pub min_client_minor: u16,
    pub server_version: String,
    pub required_features: u64,
    pub optional_features: u64,
    pub asset_manifest_sha256: [u8; 32],
    pub enforce_scp_client: bool,
    pub allow_play_handshake_fallback: bool,
    pub timeout_ticks: u64,
    pub server_tick_rate: u16,
}

impl Default for HandshakeConfig {
    fn default() -> Self {
        Self {
            protocol_major: 1,
            protocol_minor: 0,
            min_client_minor: 0,
            server_version: "0.1.0-scp.1".to_owned(),
            required_features: features::ALL_BASELINE,
            optional_features: 0,
            asset_manifest_sha256: [0u8; 32],
            enforce_scp_client: true,
            allow_play_handshake_fallback: false,
            timeout_ticks: 100, // 5.0 seconds at 20 TPS
            server_tick_rate: 20,
        }
    }
}

/// Handshake negotiation state for a connected peer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandshakeStatus {
    /// Waiting for `ClientHello` in Configuration.
    AwaitingConfigHello,
    /// Successfully negotiated SCP capabilities.
    Negotiated,
    /// Entered Play without Configuration hello because `allow_play_handshake_fallback == true`.
    PendingLimbo,
    /// Non-SCP vanilla client allowed when `enforce_scp_client == false`.
    VanillaFallback,
    /// Rejected due to version/feature mismatch or timeout.
    Rejected,
}

/// Tracked peer handshake session.
#[derive(Clone, Debug)]
pub struct PeerHandshake {
    pub connection_id: u64,
    pub player_uuid: Option<Uuid>,
    pub status: HandshakeStatus,
    pub negotiated_features: u64,
    pub session_id: u64,
    pub started_tick: u64,
    pub play_hello_sent: bool,
    pub reject_reason: Option<String>,
}

/// Side-effect returned by handshake state transitions.
#[derive(Clone, Debug)]
pub enum HandshakeAction {
    SendConfigPacket(u64, Vec<u8>),
    SendPlayPacket(Uuid, Vec<u8>),
    ReleaseConfigHold(u64),
    DisconnectConfig(u64, String),
    DisconnectPlay(Uuid, String),
}

impl PartialEq for HandshakeAction {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::SendConfigPacket(a1, a2), Self::SendConfigPacket(b1, b2)) => {
                a1 == b1 && a2 == b2
            }
            (Self::SendPlayPacket(a1, a2), Self::SendPlayPacket(b1, b2)) => {
                a1.to_u128() == b1.to_u128() && a2 == b2
            }
            (Self::ReleaseConfigHold(a), Self::ReleaseConfigHold(b)) => a == b,
            (Self::DisconnectConfig(a1, a2), Self::DisconnectConfig(b1, b2)) => {
                a1 == b1 && a2 == b2
            }
            (Self::DisconnectPlay(a1, a2), Self::DisconnectPlay(b1, b2)) => {
                a1.to_u128() == b1.to_u128() && a2 == b2
            }
            _ => false,
        }
    }
}

/// Manages `scp:handshake/v1` across Configuration and optional Play limbo fallback.
#[derive(Debug)]
pub struct HandshakeManager {
    pub config: HandshakeConfig,
    pub by_connection: BTreeMap<u64, PeerHandshake>,
    pub uuid_to_connection: BTreeMap<u128, u64>,
    next_session_id: u64,
    next_seq: u32,
}

impl Default for HandshakeManager {
    fn default() -> Self {
        Self::new(HandshakeConfig::default())
    }
}

impl HandshakeManager {
    pub fn new(config: HandshakeConfig) -> Self {
        Self {
            config,
            by_connection: BTreeMap::new(),
            uuid_to_connection: BTreeMap::new(),
            next_session_id: 1,
            next_seq: 1,
        }
    }

    fn alloc_seq(&mut self) -> u32 {
        let s = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        s
    }

    pub fn build_server_hello(&mut self) -> std::result::Result<Vec<u8>, WireError> {
        let seq = self.alloc_seq();
        ScpPacket::Handshake(HandshakeMsg::ServerHello {
            protocol_major: self.config.protocol_major,
            protocol_minor: self.config.protocol_minor,
            min_client_minor: self.config.min_client_minor,
            server_version: self.config.server_version.clone(),
            required_features: self.config.required_features,
            optional_features: self.config.optional_features,
            asset_manifest_sha256: self.config.asset_manifest_sha256,
            enforce_scp_client: self.config.enforce_scp_client,
            allow_play_handshake_fallback: self.config.allow_play_handshake_fallback,
        })
        .encode(seq)
    }

    /// Starts Configuration handshake for `connection_id`, optionally binding an authenticated `player_uuid`.
    pub fn begin_configuration_with_player(
        &mut self,
        connection_id: u64,
        player_uuid: Option<Uuid>,
        tick: u64,
    ) -> Vec<HandshakeAction> {
        let bound_uuid = player_uuid.filter(|u| !u.is_nil());
        if let Some(uuid) = bound_uuid
            && let Some(old_conn) = self
                .uuid_to_connection
                .insert(uuid.to_u128(), connection_id)
            && old_conn != connection_id
        {
            self.by_connection.remove(&old_conn);
        }
        self.by_connection.insert(
            connection_id,
            PeerHandshake {
                connection_id,
                player_uuid: bound_uuid,
                status: HandshakeStatus::AwaitingConfigHello,
                negotiated_features: 0,
                session_id: 0,
                started_tick: tick,
                play_hello_sent: false,
                reject_reason: None,
            },
        );
        match self.build_server_hello() {
            Ok(bytes) => vec![HandshakeAction::SendConfigPacket(connection_id, bytes)],
            Err(_) => Vec::new(),
        }
    }

    /// Starts Configuration handshake for `connection_id`.
    pub fn begin_configuration(&mut self, connection_id: u64, tick: u64) -> Vec<HandshakeAction> {
        self.begin_configuration_with_player(connection_id, None, tick)
    }

    /// Binds a joining player UUID to an existing or Play-fallback handshake session.
    pub fn on_player_join(
        &mut self,
        player_uuid: Uuid,
        connection_id: Option<u64>,
        tick: u64,
    ) -> Vec<HandshakeAction> {
        let conn = connection_id
            .or_else(|| self.uuid_to_connection.get(&player_uuid.to_u128()).copied())
            .unwrap_or_else(|| {
                u64::try_from(player_uuid.to_u128() & 0xFFFF_FFFF_FFFF_FFFF).unwrap_or(1)
            });
        self.uuid_to_connection.insert(player_uuid.to_u128(), conn);

        let entry = self
            .by_connection
            .entry(conn)
            .or_insert_with(|| PeerHandshake {
                connection_id: conn,
                player_uuid: Some(player_uuid),
                status: if self.config.allow_play_handshake_fallback {
                    HandshakeStatus::PendingLimbo
                } else if self.config.enforce_scp_client {
                    HandshakeStatus::Rejected
                } else {
                    HandshakeStatus::VanillaFallback
                },
                negotiated_features: 0,
                session_id: 0,
                started_tick: tick,
                play_hello_sent: false,
                reject_reason: None,
            });
        entry.player_uuid = Some(player_uuid);

        let mut actions = Vec::new();
        match entry.status {
            HandshakeStatus::Negotiated | HandshakeStatus::VanillaFallback => {}
            HandshakeStatus::AwaitingConfigHello => {
                if self.config.allow_play_handshake_fallback {
                    entry.status = HandshakeStatus::PendingLimbo;
                    entry.started_tick = tick;
                    entry.play_hello_sent = true;
                    if let Ok(hello) = self.build_server_hello() {
                        actions.push(HandshakeAction::SendPlayPacket(player_uuid, hello));
                    }
                } else if self.config.enforce_scp_client {
                    let reason = format!(
                        "SCP: Am I Alive? client v{}.{} required",
                        self.config.protocol_major, self.config.min_client_minor
                    );
                    actions.push(HandshakeAction::DisconnectPlay(player_uuid, reason));
                    self.remove_connection(conn);
                } else {
                    entry.status = HandshakeStatus::VanillaFallback;
                }
            }
            HandshakeStatus::PendingLimbo => {
                if !entry.play_hello_sent {
                    entry.play_hello_sent = true;
                    if let Ok(hello) = self.build_server_hello() {
                        actions.push(HandshakeAction::SendPlayPacket(player_uuid, hello));
                    }
                }
            }
            HandshakeStatus::Rejected => {
                let reason = entry
                    .reject_reason
                    .clone()
                    .unwrap_or_else(|| "SCP protocol handshake rejected".to_owned());
                actions.push(HandshakeAction::DisconnectPlay(player_uuid, reason));
                self.remove_connection(conn);
            }
        }
        actions
    }

    /// Processes a raw `scp:handshake/v1` `ClientHello` payload (in Configuration or Play).
    pub fn on_client_hello(
        &mut self,
        connection_id: u64,
        player_uuid: Option<Uuid>,
        payload: &[u8],
        in_play: bool,
    ) -> Vec<HandshakeAction> {
        let bound_uuid = player_uuid.filter(|u| !u.is_nil());
        let Ok((
            _,
            ScpPacket::Handshake(HandshakeMsg::ClientHello {
                protocol_major,
                protocol_minor,
                client_version: _,
                supported_features,
                asset_manifest_sha256: _,
            }),
        )) = ScpPacket::decode_serverbound(channels::HANDSHAKE, payload)
        else {
            return self.reject_peer(
                connection_id,
                bound_uuid,
                in_play,
                4000,
                "Malformed SCP ClientHello payload".to_owned(),
            );
        };

        if protocol_major != self.config.protocol_major
            || protocol_minor < self.config.min_client_minor
        {
            let reason = format!(
                "Incompatible SCP protocol: server {}.{}+ (min {}.{}), client {}.{}",
                self.config.protocol_major,
                self.config.protocol_minor,
                self.config.protocol_major,
                self.config.min_client_minor,
                protocol_major,
                protocol_minor
            );
            return self.reject_peer(connection_id, bound_uuid, in_play, 4001, reason);
        }

        let missing = self.config.required_features & !supported_features;
        if missing != 0 {
            let reason = format!("Missing required SCP client features bitmask: 0x{missing:X}");
            return self.reject_peer(connection_id, bound_uuid, in_play, 4002, reason);
        }

        let negotiated =
            (self.config.required_features | self.config.optional_features) & supported_features;
        let session_id = self.next_session_id;
        self.next_session_id = self.next_session_id.saturating_add(1);
        let seq = self.alloc_seq();

        if let Some(uuid) = bound_uuid {
            self.uuid_to_connection
                .insert(uuid.to_u128(), connection_id);
        }
        let peer = self
            .by_connection
            .entry(connection_id)
            .or_insert(PeerHandshake {
                connection_id,
                player_uuid: bound_uuid,
                status: HandshakeStatus::Negotiated,
                negotiated_features: negotiated,
                session_id,
                started_tick: 0,
                play_hello_sent: false,
                reject_reason: None,
            });
        peer.player_uuid = peer.player_uuid.or(bound_uuid);
        peer.status = HandshakeStatus::Negotiated;
        peer.negotiated_features = negotiated;
        peer.session_id = session_id;
        peer.reject_reason = None;

        let accept_bytes = ScpPacket::Handshake(HandshakeMsg::ServerAccept {
            negotiated_features: negotiated,
            session_id,
            server_tick_rate: self.config.server_tick_rate,
        })
        .encode(seq);

        let mut actions = Vec::new();
        if let Ok(bytes) = accept_bytes {
            if in_play {
                if let Some(uuid) = peer.player_uuid {
                    actions.push(HandshakeAction::SendPlayPacket(uuid, bytes));
                }
            } else {
                actions.push(HandshakeAction::SendConfigPacket(connection_id, bytes));
                actions.push(HandshakeAction::ReleaseConfigHold(connection_id));
            }
        }
        actions
    }

    /// Backwards-compatible alias for [`Self::on_client_hello`].
    pub fn handle_client_hello(
        &mut self,
        connection_id: u64,
        player_uuid: Option<Uuid>,
        payload: &[u8],
        in_play: bool,
    ) -> Vec<HandshakeAction> {
        self.on_client_hello(connection_id, player_uuid, payload, in_play)
    }

    fn reject_peer(
        &mut self,
        connection_id: u64,
        player_uuid: Option<Uuid>,
        in_play: bool,
        code: u16,
        reason: String,
    ) -> Vec<HandshakeAction> {
        let seq = self.alloc_seq();
        let mut actions = Vec::new();
        if let Ok(bytes) = ScpPacket::Handshake(HandshakeMsg::ProtocolReject {
            code,
            reason: reason.clone(),
        })
        .encode(seq)
        {
            if in_play {
                if let Some(uuid) = player_uuid {
                    actions.push(HandshakeAction::SendPlayPacket(uuid, bytes));
                }
            } else {
                actions.push(HandshakeAction::SendConfigPacket(connection_id, bytes));
            }
        }
        if in_play {
            if let Some(uuid) = player_uuid {
                actions.push(HandshakeAction::DisconnectPlay(uuid, reason));
            }
        } else {
            actions.push(HandshakeAction::DisconnectConfig(connection_id, reason));
        }
        self.remove_connection(connection_id);
        if let Some(uuid) = player_uuid {
            self.uuid_to_connection.remove(&uuid.to_u128());
        }
        actions
    }

    /// Evaluates handshake timeouts for peers stuck in `AwaitingConfigHello` or `PendingLimbo`.
    pub fn tick_timeouts(&mut self, current_tick: u64) -> Vec<HandshakeAction> {
        let mut actions = Vec::new();
        let timeout = self.config.timeout_ticks;
        let enforce = self.config.enforce_scp_client;
        let allow_fallback = self.config.allow_play_handshake_fallback;

        let expired: Vec<u64> = self
            .by_connection
            .iter()
            .filter(|(_, p)| {
                matches!(
                    p.status,
                    HandshakeStatus::AwaitingConfigHello | HandshakeStatus::PendingLimbo
                ) && current_tick.saturating_sub(p.started_tick) >= timeout
            })
            .map(|(&id, _)| id)
            .collect();

        for conn_id in expired {
            enum TimeoutOutcome {
                None,
                Evict,
            }
            let outcome = if let Some(peer) = self.by_connection.get_mut(&conn_id) {
                if peer.status == HandshakeStatus::AwaitingConfigHello && allow_fallback {
                    peer.status = HandshakeStatus::PendingLimbo;
                    peer.play_hello_sent = false;
                    peer.started_tick = current_tick;
                    actions.push(HandshakeAction::ReleaseConfigHold(conn_id));
                    TimeoutOutcome::None
                } else if !enforce {
                    let was_config = peer.status == HandshakeStatus::AwaitingConfigHello;
                    peer.status = HandshakeStatus::VanillaFallback;
                    if was_config {
                        actions.push(HandshakeAction::ReleaseConfigHold(conn_id));
                    }
                    TimeoutOutcome::None
                } else {
                    let reason = "Timed out waiting for SCP: Am I Alive? handshake".to_owned();
                    let was_play = peer.status == HandshakeStatus::PendingLimbo;
                    let uuid = peer.player_uuid;
                    if was_play {
                        if let Some(u) = uuid {
                            actions.push(HandshakeAction::DisconnectPlay(u, reason));
                        }
                    } else {
                        actions.push(HandshakeAction::DisconnectConfig(conn_id, reason));
                    }
                    TimeoutOutcome::Evict
                }
            } else {
                TimeoutOutcome::None
            };
            if matches!(outcome, TimeoutOutcome::Evict) {
                self.remove_connection(conn_id);
            }
        }
        actions
    }

    pub fn status_of_player(&self, uuid: Uuid) -> HandshakeStatus {
        self.uuid_to_connection
            .get(&uuid.to_u128())
            .and_then(|c| self.by_connection.get(c))
            .map_or(HandshakeStatus::AwaitingConfigHello, |p| p.status)
    }

    pub fn should_send_scp_payloads(&self, uuid: Uuid) -> bool {
        self.status_of_player(uuid) == HandshakeStatus::Negotiated
    }

    pub fn remove_player(&mut self, uuid: Uuid) {
        if let Some(conn) = self.uuid_to_connection.remove(&uuid.to_u128()) {
            self.by_connection.remove(&conn);
        }
    }

    /// Evicts a peer by `connection_id` from both handshake tracking maps.
    pub fn remove_connection(&mut self, connection_id: u64) {
        if let Some(peer) = self.by_connection.remove(&connection_id)
            && let Some(uuid) = peer.player_uuid
        {
            let key = uuid.to_u128();
            if self.uuid_to_connection.get(&key).copied() == Some(connection_id) {
                self.uuid_to_connection.remove(&key);
            }
        }
        self.uuid_to_connection
            .retain(|_, &mut conn| conn != connection_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_rejected_timed_out_and_disconnected_peers() {
        let mut mgr = HandshakeManager::new(HandshakeConfig {
            enforce_scp_client: true,
            allow_play_handshake_fallback: false,
            timeout_ticks: 20,
            ..HandshakeConfig::default()
        });

        // 1. Rejected peer in Configuration is evicted from both maps
        let u1 = Uuid::from_u128(0x1001);
        let _ = mgr.begin_configuration_with_player(10, Some(u1), 0);
        let bad_hello = ScpPacket::Handshake(HandshakeMsg::ClientHello {
            protocol_major: 99,
            protocol_minor: 0,
            client_version: "bad".to_owned(),
            supported_features: features::ALL_BASELINE,
            asset_manifest_sha256: [0; 32],
        })
        .encode(1)
        .expect("encode");
        let rej = mgr.on_client_hello(10, Some(u1), &bad_hello, false);
        assert!(matches!(
            rej.last(),
            Some(HandshakeAction::DisconnectConfig(10, _))
        ));
        assert!(!mgr.by_connection.contains_key(&10));
        assert!(!mgr.uuid_to_connection.contains_key(&u1.to_u128()));
        assert!(!mgr.should_send_scp_payloads(u1));

        // 2. Timed-out peer is evicted from both maps
        let u2 = Uuid::from_u128(0x1002);
        let _ = mgr.begin_configuration_with_player(20, Some(u2), 5);
        let timeouts = mgr.tick_timeouts(25);
        assert!(matches!(
            timeouts.as_slice(),
            [HandshakeAction::DisconnectConfig(20, _)]
        ));
        assert!(!mgr.by_connection.contains_key(&20));
        assert!(!mgr.uuid_to_connection.contains_key(&u2.to_u128()));

        // 3. Config-disconnected peer removed explicitly via remove_connection
        let u3 = Uuid::from_u128(0x1003);
        let _ = mgr.begin_configuration_with_player(30, Some(u3), 5);
        mgr.remove_connection(30);
        assert!(!mgr.by_connection.contains_key(&30));
        assert!(!mgr.uuid_to_connection.contains_key(&u3.to_u128()));
    }
}
