//! Core SCP round state machine, rate-limit coalescing, win conditions, mid-round disconnect
//! handling, deterministic `RoundEnding -> Lobby` reset, and `scp:handshake/v1` gatekeeper.

pub mod handshake;
pub mod service;

use std::collections::BTreeMap;

use hybrid_plugin::{BlockPos, Location, Uuid, Vec3, WorldHandle};
use scp_comms::CommsManager;
use scp_entities::{
    ActorSnapshot, LosChecker, PocketExitOutcome, ScpEntitiesWorld, ViewerBlinkState, dist_sq,
};
use scp_facility::FacilityState;
use scp_items::{PlayerItemEffects, Scp018Orb};
use scp_protocol::{
    CommsMsg, HudMsg, RoleId, RoleMsg, RoundPhase, ScpItemKind, ScpPacket, ScreenEffectKind, ZoneId,
};
use scp_roles::{
    KeycardTier, PlayerRoleState, RespawnTeam, assign_initial_roles, assign_respawn_wave,
    count_survivors, escape_conversion, profile_for, uuid_eq,
};

pub use handshake::{
    ConfigurationGateway, HandshakeAction, HandshakeConfig, HandshakeManager, HandshakeStatus,
    HybridConfigurationGateway, PeerHandshake,
};
pub use service::{SCP_CORE_SERVICE, SERVICE_NAME, SERVICE_VERSION, ScpCoreService};

/// Round winner category announced on `ActiveRound -> RoundEnding`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundWinner {
    Foundation,
    ChaosAndClassD,
    ScpAnomalies,
    Stalemate,
}

/// Rate-limit coalescer ensuring `scp:*` packets stay within `hybrid-net` `Bucket::Payload` limits.
#[derive(Clone, Debug, Default)]
pub struct RateCoalescer {
    hud: BTreeMap<u128, u64>,
    entity: BTreeMap<u128, u64>,
    round_state: u64,
    client_look: BTreeMap<u128, u64>,
}

impl RateCoalescer {
    /// `scp:hud/v1` <= 5 Hz (at least 4 ticks between updates per player).
    pub fn allow_hud(&mut self, player: Uuid, tick: u64) -> bool {
        let key = player.to_u128();
        let last = self.hud.get(&key).copied().unwrap_or(0);
        if tick.saturating_sub(last) >= 4 || tick == 0 {
            self.hud.insert(key, tick);
            true
        } else {
            false
        }
    }

    /// `scp:entity/v1` <= 10 Hz (at least 2 ticks between entity state broadcasts).
    pub fn allow_entity_state(&mut self, entity: Uuid, tick: u64) -> bool {
        let key = entity.to_u128();
        let last = self.entity.get(&key).copied().unwrap_or(0);
        if tick.saturating_sub(last) >= 2 || tick == 0 {
            self.entity.insert(key, tick);
            true
        } else {
            false
        }
    }

    /// `scp:role/v1` `RoundState` <= 1 Hz (20 ticks).
    pub fn allow_round_state(&mut self, tick: u64) -> bool {
        if tick.saturating_sub(self.round_state) >= 20 {
            self.round_state = tick;
            true
        } else {
            false
        }
    }

    /// Serverbound `LookAtReport` <= 5 Hz (4 ticks).
    pub fn accept_client_look_at(&mut self, player: Uuid, tick: u64) -> bool {
        let key = player.to_u128();
        let last = self.client_look.get(&key).copied().unwrap_or(0);
        if tick.saturating_sub(last) >= 4 {
            self.client_look.insert(key, tick);
            true
        } else {
            false
        }
    }

    pub fn remove_player(&mut self, player: Uuid) {
        let key = player.to_u128();
        self.hud.remove(&key);
        self.client_look.remove(&key);
    }

    pub fn reset(&mut self) {
        self.hud.clear();
        self.entity.clear();
        self.client_look.clear();
        self.round_state = 0;
    }
}

/// Dropped item tracked in the facility so `RoundEnding -> Lobby` cleans up every drop.
#[derive(Clone, Debug)]
pub struct DroppedScpItem {
    pub id: u64,
    pub item_kind: ScpItemKind,
    pub keycard_tier: KeycardTier,
    pub pos: Vec3,
    pub entity_uuid: Option<Uuid>,
}

/// Per-player server gameplay record.
#[derive(Clone, Debug)]
pub struct ScpPlayerRecord {
    pub uuid: Uuid,
    pub name: String,
    pub role_state: PlayerRoleState,
    pub effects: PlayerItemEffects,
    pub keycard_tier: KeycardTier,
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

/// Side-effects emitted by `ScpGameWorld` for the `scp-bundle` host adapter to execute.
#[derive(Clone, Debug)]
pub enum GameEffect {
    SendPacket {
        to: Uuid,
        packet: ScpPacket,
    },
    BroadcastPacket(ScpPacket),
    BroadcastChat(String),
    AssignRole {
        player: Uuid,
        role: RoleId,
        spawn: Location,
    },
    Teleport {
        player: Uuid,
        to: Location,
    },
    KillPlayer {
        victim: Uuid,
        killer: Option<Uuid>,
        reason: String,
    },
    DamagePlayer {
        victim: Uuid,
        amount: f32,
        reason: String,
    },
    SyncDoorsToWorld,
    CleanupDroppedEntities(Vec<Uuid>),
    ReleaseConfigHold(u64),
    DisconnectConfig {
        connection: u64,
        reason: String,
    },
    KickPlayer {
        player: Uuid,
        reason: String,
    },
}

/// Round & gameplay configuration.
#[derive(Clone, Debug)]
pub struct RoundConfig {
    pub min_players: usize,
    pub lobby_countdown_ticks: u32,
    pub max_round_ticks: u32,
    pub ending_duration_ticks: u32,
    pub respawn_wave_interval_ticks: u32,
}

impl Default for RoundConfig {
    fn default() -> Self {
        Self {
            min_players: 2,
            lobby_countdown_ticks: 15 * 20,
            max_round_ticks: 15 * 60 * 20,
            ending_duration_ticks: 12 * 20,
            respawn_wave_interval_ticks: 120 * 20,
        }
    }
}

/// Complete authoritative SCP game world state.
#[derive(Debug)]
pub struct ScpGameWorld {
    pub round_config: RoundConfig,
    pub phase: RoundPhase,
    pub global_tick: u64,
    pub phase_ticks: u32,
    pub lobby_countdown_ticks: u32,
    pub respawn_countdown_ticks: u32,
    pub next_respawn_team: RespawnTeam,
    pub round_seed: u64,
    pub world_handle: WorldHandle,
    pub players: BTreeMap<u128, ScpPlayerRecord>,
    pub facility: FacilityState,
    pub entities: ScpEntitiesWorld,
    pub comms: CommsManager,
    pub dropped_items: Vec<DroppedScpItem>,
    pub scp018_orbs: Vec<Scp018Orb>,
    pub handshake: HandshakeManager,
    pub coalescer: RateCoalescer,
    next_seq: u32,
    next_drop_id: u64,
}

impl Default for ScpGameWorld {
    fn default() -> Self {
        Self::new(
            WorldHandle::NONE,
            RoundConfig::default(),
            HandshakeConfig::default(),
        )
    }
}

impl ScpGameWorld {
    pub fn new(
        world_handle: WorldHandle,
        round_config: RoundConfig,
        handshake_config: HandshakeConfig,
    ) -> Self {
        let lobby_cd = round_config.lobby_countdown_ticks;
        let respawn_cd = round_config.respawn_wave_interval_ticks;
        Self {
            round_config,
            phase: RoundPhase::Lobby,
            global_tick: 0,
            phase_ticks: 0,
            lobby_countdown_ticks: lobby_cd,
            respawn_countdown_ticks: respawn_cd,
            next_respawn_team: RespawnTeam::Mtf,
            round_seed: 0x5343_505F_524E_4431,
            world_handle,
            players: BTreeMap::new(),
            facility: FacilityState::generate_default(),
            entities: ScpEntitiesWorld::default(),
            comms: CommsManager::default(),
            dropped_items: Vec::new(),
            scp018_orbs: Vec::new(),
            handshake: HandshakeManager::new(handshake_config),
            coalescer: RateCoalescer::default(),
            next_seq: 1,
            next_drop_id: 1,
        }
    }

    pub fn alloc_seq(&mut self) -> u32 {
        let s = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        s
    }

    pub fn register_player(&mut self, uuid: Uuid, name: String, pos: Vec3) {
        let key = uuid.to_u128();
        self.players.insert(
            key,
            ScpPlayerRecord {
                uuid,
                name,
                role_state: PlayerRoleState::from_role(uuid, RoleId::Spectator),
                effects: PlayerItemEffects::new(),
                keycard_tier: KeycardTier::None,
                pos,
                yaw: 0.0,
                pitch: 0.0,
            },
        );
        self.comms.ensure_player(uuid, false);
        self.entities
            .viewer_blinks
            .insert(key, ViewerBlinkState::default());
    }

    /// Handles mid-round disconnect / last-player leaving cleanly.
    pub fn on_player_leave(&mut self, uuid: Uuid) -> Vec<GameEffect> {
        let mut effects = Vec::new();
        let key = uuid.to_u128();
        self.players.remove(&key);
        self.comms.remove_player(uuid);
        self.coalescer.remove_player(uuid);
        self.handshake.remove_player(uuid);
        self.entities.despawn_scp(uuid);
        self.entities.viewer_blinks.remove(&key);
        self.entities.pocket_dimension.captives.remove(&key);
        if let Some(s096) = &mut self.entities.scp096 {
            s096.targets.remove(&key);
        }
        if let Some((speaker, _)) = &self.facility.intercom.active_speaker
            && uuid_eq(*speaker, uuid)
        {
            self.facility.intercom.stop();
        }

        if self.phase == RoundPhase::ActiveRound {
            if let Some(winner) = self.evaluate_win_condition() {
                effects.extend(self.end_round(winner));
            } else if self.players.len() < self.round_config.min_players {
                effects.extend(self.end_round(RoundWinner::Stalemate));
            }
        }
        effects
    }

    /// Starts an active round immediately (used by lobby countdown or `/round start`).
    pub fn start_round(&mut self) -> Vec<GameEffect> {
        let mut effects = Vec::new();
        if self.players.is_empty() {
            return effects;
        }
        self.round_seed = self.round_seed.wrapping_add(self.global_tick.max(1));
        self.facility.reset_for_new_round();
        self.entities.reset_for_new_round(self.round_seed);
        self.comms.reset_for_new_round();
        self.scp018_orbs.clear();
        self.dropped_items.clear();

        let uuids: Vec<Uuid> = self.players.values().map(|p| p.uuid).collect();
        let assigned = assign_initial_roles(&uuids, self.round_seed);

        self.phase = RoundPhase::ActiveRound;
        self.phase_ticks = 0;
        self.respawn_countdown_ticks = self.round_config.respawn_wave_interval_ticks;
        self.next_respawn_team = RespawnTeam::Mtf;

        effects.push(GameEffect::SyncDoorsToWorld);

        for (uuid, role) in assigned {
            effects.extend(self.apply_role(uuid, role));
        }
        effects.push(GameEffect::BroadcastPacket(ScpPacket::Hud(
            HudMsg::AlertBanner {
                severity: 1,
                duration_ms: 4000,
                title: "BREACH DETECTED".to_owned(),
                subtitle: "All personnel follow containment protocols.".to_owned(),
            },
        )));
        effects.push(GameEffect::BroadcastPacket(self.build_round_state_packet()));
        effects
    }

    /// Applies a role assignment to a player, updating stats, loadout metadata, and spawn location.
    pub fn apply_role(&mut self, uuid: Uuid, role: RoleId) -> Vec<GameEffect> {
        let mut effects = Vec::new();
        let spawn = self.facility.spawn_location_for(self.world_handle, role);
        let prof = profile_for(role);
        let max_keycard = prof
            .loadout
            .iter()
            .map(|e| e.keycard_tier)
            .max()
            .unwrap_or(KeycardTier::None);
        let has_radio = prof.loadout.iter().any(|e| e.item == ScpItemKind::Radio);

        if let Some(rec) = self.players.get_mut(&uuid.to_u128()) {
            rec.role_state = PlayerRoleState::from_role(uuid, role);
            rec.effects = PlayerItemEffects::new();
            for entry in prof.loadout {
                rec.effects.grant_item(entry.item, entry.count);
                rec.effects.init_weapon(entry.item);
            }
            rec.keycard_tier = max_keycard;
            rec.pos = spawn.pos;

            let wave_secs = u16::try_from(self.respawn_countdown_ticks.div_ceil(20)).unwrap_or(0);
            effects.push(GameEffect::SendPacket {
                to: uuid,
                packet: ScpPacket::Role(rec.role_state.to_role_assign(wave_secs)),
            });
        }
        self.comms.ensure_player(uuid, has_radio);
        self.entities.despawn_scp(uuid);
        self.entities
            .viewer_blinks
            .entry(uuid.to_u128())
            .or_default();
        if let Some(spawn_msg) = self.entities.spawn_scp(uuid, role, spawn.pos) {
            effects.push(GameEffect::BroadcastPacket(ScpPacket::Entity(spawn_msg)));
        }
        effects.push(GameEffect::AssignRole {
            player: uuid,
            role,
            spawn,
        });
        effects
    }

    /// Ends the active round and enters [`RoundPhase::RoundEnding`].
    pub fn end_round(&mut self, winner: RoundWinner) -> Vec<GameEffect> {
        self.phase = RoundPhase::RoundEnding;
        self.phase_ticks = 0;
        let (title, subtitle) = match winner {
            RoundWinner::Foundation => ("MTF / FOUNDATION VICTORY", "Threat neutralized."),
            RoundWinner::ChaosAndClassD => ("CHAOS / CLASS-D VICTORY", "Personnel escaped."),
            RoundWinner::ScpAnomalies => ("SCP VICTORY", "Site containment failed."),
            RoundWinner::Stalemate => ("ROUND ENDED", "Time expired or insufficient players."),
        };
        vec![
            GameEffect::BroadcastPacket(ScpPacket::Hud(HudMsg::AlertBanner {
                severity: 2,
                duration_ms: 6000,
                title: title.to_owned(),
                subtitle: subtitle.to_owned(),
            })),
            GameEffect::BroadcastPacket(self.build_round_state_packet()),
        ]
    }

    /// Deterministic `RoundEnding -> Lobby` cleanup: restores facility, despawns dropped items &
    /// `SCP-049-2` zombies, resets Pocket Dimension, and moves all players back to `Spectator`.
    pub fn reset_to_lobby(&mut self) -> Vec<GameEffect> {
        let mut effects = Vec::new();
        self.phase = RoundPhase::Lobby;
        self.phase_ticks = 0;
        self.lobby_countdown_ticks = self.round_config.lobby_countdown_ticks;

        let cleanup_uuids: Vec<Uuid> = self
            .dropped_items
            .iter()
            .filter_map(|d| d.entity_uuid)
            .chain(
                self.entities
                    .zombies_049_2
                    .iter()
                    .copied()
                    .map(Uuid::from_u128),
            )
            .collect();
        if !cleanup_uuids.is_empty() {
            effects.push(GameEffect::CleanupDroppedEntities(cleanup_uuids));
        }

        self.round_seed = self.round_seed.wrapping_add(1);
        self.facility.reset_for_new_round();
        self.entities.reset_for_new_round(self.round_seed);
        self.comms.reset_for_new_round();
        self.dropped_items.clear();
        self.scp018_orbs.clear();
        self.coalescer.reset();

        effects.push(GameEffect::SyncDoorsToWorld);

        let player_ids: Vec<Uuid> = self.players.values().map(|p| p.uuid).collect();
        for uuid in player_ids {
            effects.extend(self.apply_role(uuid, RoleId::Spectator));
        }
        effects.push(GameEffect::BroadcastPacket(self.build_round_state_packet()));
        effects
    }

    pub fn evaluate_win_condition(&self) -> Option<RoundWinner> {
        let counts = count_survivors(self.players.values().map(|p| &p.role_state));
        let [class_d, scientist, mtf, chaos, scp] = counts;
        let foundation_alive = scientist + mtf;
        let insurgency_alive = class_d + chaos;

        if scp == 0 && insurgency_alive == 0 && foundation_alive > 0 {
            return Some(RoundWinner::Foundation);
        }
        if scp == 0 && foundation_alive == 0 && insurgency_alive > 0 {
            return Some(RoundWinner::ChaosAndClassD);
        }
        if scp > 0 && foundation_alive == 0 && insurgency_alive == 0 {
            return Some(RoundWinner::ScpAnomalies);
        }
        if scp == 0 && foundation_alive == 0 && insurgency_alive == 0 {
            return Some(RoundWinner::Stalemate);
        }
        None
    }

    pub fn build_round_state_packet(&self) -> ScpPacket {
        let counts = count_survivors(self.players.values().map(|p| &p.role_state));
        let elapsed_secs = self.phase_ticks / 20;
        let remaining_secs = match self.phase {
            RoundPhase::Lobby => self.lobby_countdown_ticks.div_ceil(20),
            RoundPhase::ActiveRound => self
                .round_config
                .max_round_ticks
                .saturating_sub(self.phase_ticks)
                .div_ceil(20),
            RoundPhase::RoundEnding => self
                .round_config
                .ending_duration_ticks
                .saturating_sub(self.phase_ticks)
                .div_ceil(20),
        };
        ScpPacket::Role(RoleMsg::RoundState {
            phase: self.phase,
            elapsed_secs,
            remaining_secs,
            warhead_state: self.facility.warhead.status,
            survivors_by_faction: counts,
        })
    }

    /// Advances the entire SCP world by 1 server tick (50ms / 20 TPS).
    pub fn tick(&mut self, los: &dyn LosChecker) -> Vec<GameEffect> {
        self.global_tick = self.global_tick.saturating_add(1);
        self.phase_ticks = self.phase_ticks.saturating_add(1);
        let mut effects = Vec::new();

        service::publish_snapshot(
            self.phase as u8,
            u32::try_from(self.players.len()).unwrap_or(u32::MAX),
            self.phase_ticks,
        );
        self.tick_handshake_timeouts(&mut effects);

        match self.phase {
            RoundPhase::Lobby => {
                if self.players.len() >= self.round_config.min_players {
                    self.lobby_countdown_ticks = self.lobby_countdown_ticks.saturating_sub(1);
                    if self.lobby_countdown_ticks == 0 {
                        effects.extend(self.start_round());
                    }
                } else {
                    self.lobby_countdown_ticks = self.round_config.lobby_countdown_ticks;
                }
                if self.coalescer.allow_round_state(self.global_tick) {
                    effects.push(GameEffect::BroadcastPacket(self.build_round_state_packet()));
                }
                return effects;
            }
            RoundPhase::RoundEnding => {
                if self.phase_ticks >= self.round_config.ending_duration_ticks {
                    effects.extend(self.reset_to_lobby());
                }
                return effects;
            }
            RoundPhase::ActiveRound => {}
        }

        let player_keys: Vec<u128> = self.players.keys().copied().collect();
        self.tick_players_and_blinks(&player_keys, &mut effects);
        self.tick_facility_subsystems(&mut effects);
        self.tick_escape_and_pocket(&mut effects);
        self.tick_scp_anomalies(los, &mut effects);
        self.tick_orbs_and_waves(&mut effects);
        self.emit_coalesced_hud(&player_keys, &mut effects);

        if self.coalescer.allow_round_state(self.global_tick) {
            effects.push(GameEffect::BroadcastPacket(self.build_round_state_packet()));
        }
        if let Some(winner) = self.evaluate_win_condition() {
            effects.extend(self.end_round(winner));
        } else if self.phase_ticks >= self.round_config.max_round_ticks {
            effects.extend(self.end_round(RoundWinner::Stalemate));
        }
        effects
    }

    fn tick_handshake_timeouts(&mut self, effects: &mut Vec<GameEffect>) {
        for action in self.handshake.tick_timeouts(self.global_tick) {
            match action {
                HandshakeAction::ReleaseConfigHold(conn) => {
                    effects.push(GameEffect::ReleaseConfigHold(conn));
                }
                HandshakeAction::DisconnectConfig(connection, reason) => {
                    effects.push(GameEffect::DisconnectConfig { connection, reason });
                }
                HandshakeAction::DisconnectPlay(player, reason) => {
                    effects.push(GameEffect::KickPlayer { player, reason });
                }
                HandshakeAction::SendPlayPacket(to, _) => {
                    if let Ok(hello_bytes) = self.handshake.build_server_hello()
                        && let Ok((_, pkt)) =
                            ScpPacket::decode(scp_protocol::channels::HANDSHAKE, &hello_bytes)
                    {
                        effects.push(GameEffect::SendPacket { to, packet: pkt });
                    }
                }
                HandshakeAction::SendConfigPacket(_, _) => {}
            }
        }
    }

    fn tick_players_and_blinks(&mut self, player_keys: &[u128], effects: &mut Vec<GameEffect>) {
        for &key in player_keys {
            if let Some(rec) = self.players.get_mut(&key) {
                rec.role_state.tick_stamina(0.05);
                let (hp_delta, _, _) = rec.effects.tick(50);
                if hp_delta != 0.0 {
                    rec.role_state.hp =
                        (rec.role_state.hp + hp_delta).clamp(0.0, rec.role_state.max_hp);
                    if rec.role_state.hp <= 0.0 {
                        effects.push(GameEffect::KillPlayer {
                            victim: rec.uuid,
                            killer: None,
                            reason: "SCP-207 cardiovascular exhaustion".to_owned(),
                        });
                    }
                }
            }
            if let Some(blink) = self.entities.viewer_blinks.get_mut(&key) {
                blink.tick(50);
            }
        }
    }

    fn tick_facility_subsystems(&mut self, effects: &mut Vec<GameEffect>) {
        if self.facility.warhead.tick() {
            effects.push(GameEffect::BroadcastPacket(ScpPacket::Facility(
                self.facility.warhead.to_wire(),
            )));
            for rec in self.players.values() {
                if rec.role_state.role != RoleId::Spectator
                    && self.facility.zone_at(rec.pos) != ZoneId::SurfaceZone
                {
                    effects.push(GameEffect::KillPlayer {
                        victim: rec.uuid,
                        killer: None,
                        reason: "Alpha Warhead detonation".to_owned(),
                    });
                }
            }
        }

        if self.facility.decontamination.tick() {
            for rec in self.players.values() {
                if rec.role_state.role != RoleId::Spectator
                    && self.facility.zone_at(rec.pos) == ZoneId::LightContainment
                {
                    effects.push(GameEffect::DamagePlayer {
                        victim: rec.uuid,
                        amount: 12.0,
                        reason: "LCZ Decontamination gas".to_owned(),
                    });
                }
            }
        }

        self.facility.intercom.tick();
        for elev in &mut self.facility.elevators {
            if elev.tick().is_some() {
                effects.push(GameEffect::BroadcastPacket(ScpPacket::Facility(
                    elev.to_wire(),
                )));
            }
        }

        let living_actors: Vec<(Uuid, Vec3)> = self
            .players
            .values()
            .filter(|p| p.role_state.role != RoleId::Spectator)
            .map(|p| (p.uuid, p.pos))
            .collect();
        let (shocked, tesla_updates) = self.facility.step_teslas(&living_actors);
        for victim in shocked {
            effects.push(GameEffect::DamagePlayer {
                victim,
                amount: 999.0,
                reason: "Tesla Gate electrocution".to_owned(),
            });
        }
        for msg in tesla_updates {
            effects.push(GameEffect::BroadcastPacket(ScpPacket::Facility(msg)));
        }
    }

    fn tick_escape_and_pocket(&mut self, effects: &mut Vec<GameEffect>) {
        let mut escaped = Vec::new();
        for rec in self.players.values() {
            if rec.role_state.role != RoleId::Spectator
                && self.facility.is_in_escape_zone(rec.pos)
                && let Some(new_role) =
                    escape_conversion(rec.role_state.role, rec.role_state.detained)
            {
                escaped.push((rec.uuid, new_role));
            }
        }
        for (uuid, new_role) in escaped {
            effects.extend(self.apply_role(uuid, new_role));
        }

        let mut pd_results = Vec::new();
        for rec in self.players.values() {
            if let Some(outcome) = self.entities.pocket_dimension.check_exit(rec.uuid, rec.pos) {
                pd_results.push((rec.uuid, outcome));
            }
        }
        for (uuid, outcome) in pd_results {
            match outcome {
                PocketExitOutcome::Escaped => {
                    let safe = self
                        .facility
                        .spawn_location_for(self.world_handle, RoleId::FacilityGuard);
                    effects.push(GameEffect::Teleport {
                        player: uuid,
                        to: safe,
                    });
                }
                PocketExitOutcome::Lethal => {
                    effects.push(GameEffect::KillPlayer {
                        victim: uuid,
                        killer: self.entities.scp106.as_ref().map(|s| s.entity_uuid),
                        reason: "Consumed by the Pocket Dimension".to_owned(),
                    });
                }
            }
        }
    }

    fn tick_scp_anomalies(&mut self, los: &dyn LosChecker, effects: &mut Vec<GameEffect>) {
        let snapshots: Vec<ActorSnapshot> = self
            .players
            .values()
            .map(|p| ActorSnapshot {
                uuid: p.uuid,
                role: p.role_state.role,
                pos: p.pos,
                eye_pos: Vec3 {
                    x: p.pos.x,
                    y: p.pos.y + 1.62,
                    z: p.pos.z,
                },
                yaw: p.yaw,
                pitch: p.pitch,
                alive: p.role_state.role != RoleId::Spectator,
                invisible: p.effects.scp268_invisible_ticks > 0,
            })
            .collect();

        if let Some(s173) = &mut self.entities.scp173 {
            if let Some(p) = self.players.get(&s173.entity_uuid.to_u128()) {
                s173.pos = p.pos;
                s173.yaw = p.yaw;
            }
            let scp_id = s173.entity_uuid;
            let (killed, _) = s173.tick(&snapshots, &self.entities.viewer_blinks, los);
            if let Some(victim) = killed {
                effects.push(GameEffect::KillPlayer {
                    victim,
                    killer: Some(scp_id),
                    reason: "Neck snapped by SCP-173".to_owned(),
                });
            }
            if self.coalescer.allow_entity_state(scp_id, self.global_tick) {
                effects.push(GameEffect::BroadcastPacket(ScpPacket::Entity(
                    s173.to_wire(),
                )));
            }
        }

        if let Some(s096) = &mut self.entities.scp096 {
            if let Some(p) = self.players.get(&s096.entity_uuid.to_u128()) {
                s096.pos = p.pos;
                s096.yaw = p.yaw;
            }
            let scp_id = s096.entity_uuid;
            let out = s096.tick(&snapshots, los, &mut self.facility);
            for target in out.newly_triggered_targets {
                effects.push(GameEffect::SendPacket {
                    to: target,
                    packet: ScpPacket::Hud(HudMsg::ScreenEffect {
                        kind: ScreenEffectKind::Scp096Panic,
                        intensity: 1.0,
                        duration_ms: 4500,
                    }),
                });
            }
            let has_broken_doors = !out.broken_doors.is_empty();
            for door_msg in out.broken_doors {
                effects.push(GameEffect::BroadcastPacket(ScpPacket::Facility(door_msg)));
            }
            if has_broken_doors {
                effects.push(GameEffect::SyncDoorsToWorld);
            }
            for victim in out.killed_targets {
                effects.push(GameEffect::KillPlayer {
                    victim,
                    killer: Some(scp_id),
                    reason: "Torn apart by SCP-096".to_owned(),
                });
            }
            if self.coalescer.allow_entity_state(scp_id, self.global_tick) {
                effects.push(GameEffect::BroadcastPacket(ScpPacket::Entity(
                    s096.to_wire(),
                )));
            }
        }

        let (revived_uuid, scp049_wire) = if let Some(s049) = &mut self.entities.scp049 {
            if let Some(p) = self.players.get(&s049.entity_uuid.to_u128()) {
                s049.pos = p.pos;
                s049.yaw = p.yaw;
            }
            let scp_id = s049.entity_uuid;
            let revived = s049.tick(&mut self.entities.corpses);
            let wire = self
                .coalescer
                .allow_entity_state(scp_id, self.global_tick)
                .then(|| s049.to_wire());
            (revived, wire)
        } else {
            (None, None)
        };
        if let Some(revived) = revived_uuid {
            effects.extend(self.apply_role(revived, RoleId::Scp0492));
        }
        if let Some(wire) = scp049_wire {
            effects.push(GameEffect::BroadcastPacket(ScpPacket::Entity(wire)));
        }

        if let Some(s106) = &mut self.entities.scp106 {
            if let Some(p) = self.players.get(&s106.entity_uuid.to_u128()) {
                s106.pos = p.pos;
                s106.yaw = p.yaw;
            }
            s106.tick();
            let scp_id = s106.entity_uuid;
            if self.coalescer.allow_entity_state(scp_id, self.global_tick) {
                effects.push(GameEffect::BroadcastPacket(ScpPacket::Entity(
                    s106.to_wire(),
                )));
            }
        }

        if let Some(s939) = &mut self.entities.scp939 {
            if let Some(p) = self.players.get(&s939.entity_uuid.to_u128()) {
                s939.pos = p.pos;
                s939.yaw = p.yaw;
            }
            let scp_id = s939.entity_uuid;
            for blip in s939.tick() {
                effects.push(GameEffect::SendPacket {
                    to: scp_id,
                    packet: ScpPacket::Entity(blip),
                });
            }
            if self.coalescer.allow_entity_state(scp_id, self.global_tick) {
                effects.push(GameEffect::BroadcastPacket(ScpPacket::Entity(
                    s939.to_wire(),
                )));
            }
        }
    }

    fn tick_orbs_and_waves(&mut self, effects: &mut Vec<GameEffect>) {
        let mut active_orbs = std::mem::take(&mut self.scp018_orbs);
        for orb in &mut active_orbs {
            let dmg = orb.step(0.05, 50.0);
            let orb_pos = Vec3 {
                x: orb.pos[0],
                y: orb.pos[1],
                z: orb.pos[2],
            };
            for rec in self.players.values() {
                if !uuid_eq(rec.uuid, orb.owner)
                    && rec.role_state.role != RoleId::Spectator
                    && dist_sq(rec.pos, orb_pos) <= 1.5 * 1.5
                {
                    effects.push(GameEffect::DamagePlayer {
                        victim: rec.uuid,
                        amount: dmg,
                        reason: "Struck by SCP-018".to_owned(),
                    });
                }
            }
        }
        active_orbs.retain(|o| o.ttl_ticks > 0);
        self.scp018_orbs = active_orbs;

        self.comms.tick();

        self.respawn_countdown_ticks = self.respawn_countdown_ticks.saturating_sub(1);
        if self.respawn_countdown_ticks == 0 {
            self.respawn_countdown_ticks = self.round_config.respawn_wave_interval_ticks;
            let spectators: Vec<Uuid> = self
                .players
                .values()
                .filter(|p| p.role_state.role == RoleId::Spectator)
                .map(|p| p.uuid)
                .collect();
            let team = self.next_respawn_team;
            self.next_respawn_team = match team {
                RespawnTeam::Mtf => RespawnTeam::Chaos,
                RespawnTeam::Chaos => RespawnTeam::Mtf,
            };
            for (uuid, role) in assign_respawn_wave(&spectators, team) {
                effects.extend(self.apply_role(uuid, role));
            }
        }
    }

    fn emit_coalesced_hud(&mut self, player_keys: &[u128], effects: &mut Vec<GameEffect>) {
        for &key in player_keys {
            if let Some(rec) = self.players.get(&key)
                && self.coalescer.allow_hud(rec.uuid, self.global_tick)
            {
                let blink_ms = self
                    .entities
                    .viewer_blinks
                    .get(&key)
                    .map_or(3800, ViewerBlinkState::remaining_until_blink_ms);
                effects.push(GameEffect::SendPacket {
                    to: rec.uuid,
                    packet: ScpPacket::Hud(HudMsg::HudState {
                        hp: rec.role_state.hp,
                        max_hp: rec.role_state.max_hp,
                        stamina: rec.role_state.stamina,
                        stamina_max: rec.role_state.stamina_max,
                        blink_ms,
                        blink_max_ms: 3800,
                        clearance_level: rec.keycard_tier as u8,
                        zone_id: self.facility.zone_at(rec.pos),
                        prompt_code: 0,
                        prompt_arg: 0,
                    }),
                });
            }
        }
    }

    /// Handles a player death cleanly (corpse creation, spectator conversion, win check).
    pub fn on_player_death(&mut self, victim: Uuid) -> Vec<GameEffect> {
        let mut effects = Vec::new();
        let key = victim.to_u128();
        self.entities.pocket_dimension.captives.remove(&key);
        if let Some(s096) = &mut self.entities.scp096 {
            s096.targets.remove(&key);
        }
        if let Some(rec) = self.players.get(&key) {
            let pos = rec.pos;
            if !rec.role_state.role.is_scp() && rec.role_state.role != RoleId::Spectator {
                self.entities.add_corpse(victim, pos);
            }
        }
        effects.extend(self.apply_role(victim, RoleId::Spectator));
        if self.phase == RoundPhase::ActiveRound
            && let Some(winner) = self.evaluate_win_condition()
        {
            effects.extend(self.end_round(winner));
        }
        effects
    }

    /// Handles a player door interact request from `scp:facility/v1`.
    pub fn handle_door_interact(&mut self, player: Uuid, pos: BlockPos) -> Vec<GameEffect> {
        let Some(rec) = self.players.get(&player.to_u128()) else {
            return Vec::new();
        };
        let is_106 = rec.role_state.role == RoleId::Scp106;
        let tier = rec.keycard_tier;
        match self.facility.interact_door(pos, tier, is_106) {
            Ok(msg) => vec![
                GameEffect::SyncDoorsToWorld,
                GameEffect::BroadcastPacket(ScpPacket::Facility(msg)),
            ],
            Err(why) => vec![GameEffect::SendPacket {
                to: player,
                packet: ScpPacket::Hud(HudMsg::AlertBanner {
                    severity: 1,
                    duration_ms: 1500,
                    title: "ACCESS DENIED".to_owned(),
                    subtitle: why.to_owned(),
                }),
            }],
        }
    }

    /// Handles a `scp:comms/v1` `RadioControl` message.
    pub fn handle_radio_control(
        &mut self,
        player: Uuid,
        power: bool,
        channel: scp_protocol::RadioChannel,
        ptt_mode: u8,
    ) -> Vec<GameEffect> {
        let key = player.to_u128();
        if let Some(radio) = self.comms.radios.get_mut(&key) {
            radio.apply_control(power, channel, ptt_mode);
            let names: BTreeMap<u128, String> = self
                .players
                .iter()
                .map(|(&k, v)| (k, v.name.clone()))
                .collect();
            let speakers = self.comms.active_speakers_on(channel, &names);
            if let Some(r) = self.comms.radios.get(&key) {
                return vec![GameEffect::SendPacket {
                    to: player,
                    packet: ScpPacket::Comms(r.to_wire(speakers)),
                }];
            }
        }
        Vec::new()
    }

    /// Handles `scp:facility/v1` `IntercomAction` request.
    pub fn handle_intercom_action(&mut self, player: Uuid, active: bool) -> Vec<GameEffect> {
        let Some(rec) = self.players.get(&player.to_u128()) else {
            return Vec::new();
        };
        if active {
            if self
                .facility
                .intercom
                .try_start(player, rec.name.clone())
                .is_ok()
            {
                return vec![GameEffect::BroadcastPacket(ScpPacket::Comms(
                    CommsMsg::IntercomBroadcast {
                        speaker_name: rec.name.clone(),
                        remaining_ms: self.facility.intercom.remaining_ms(),
                    },
                ))];
            }
        } else if let Some((speaker, _)) = &self.facility.intercom.active_speaker
            && uuid_eq(*speaker, player)
        {
            self.facility.intercom.stop();
            return vec![GameEffect::BroadcastPacket(ScpPacket::Comms(
                CommsMsg::IntercomBroadcast {
                    speaker_name: String::new(),
                    remaining_ms: 0,
                },
            ))];
        }
        Vec::new()
    }

    /// Records a dropped item so `reset_to_lobby` will despawn it.
    pub fn record_dropped_item(
        &mut self,
        item_kind: ScpItemKind,
        keycard_tier: KeycardTier,
        pos: Vec3,
        entity_uuid: Option<Uuid>,
    ) {
        let id = self.next_drop_id;
        self.next_drop_id = self.next_drop_id.saturating_add(1);
        self.dropped_items.push(DroppedScpItem {
            id,
            item_kind,
            keycard_tier,
            pos,
            entity_uuid,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scp_protocol::{HandshakeMsg, features};

    struct ClearLos;
    impl LosChecker for ClearLos {
        fn has_line_of_sight(&self, _from: Vec3, _to: Vec3, _ignore: Uuid) -> bool {
            true
        }
    }

    #[test]
    fn handshake_negotiates_and_rejects_mismatches() {
        let mut mgr = HandshakeManager::default();
        let conn = 77u64;
        let _hello = mgr.begin_configuration(conn, 10);

        // Compatible ClientHello
        let client_hello = ScpPacket::Handshake(HandshakeMsg::ClientHello {
            protocol_major: 1,
            protocol_minor: 0,
            client_version: "0.1.0".to_owned(),
            supported_features: features::ALL_BASELINE,
            asset_manifest_sha256: [0; 32],
        })
        .encode(1)
        .expect("encode");

        let actions = mgr.handle_client_hello(conn, None, &client_hello, false);
        assert_eq!(actions.len(), 2);
        assert!(matches!(
            actions[0],
            HandshakeAction::SendConfigPacket(77, _)
        ));
        assert_eq!(actions[1], HandshakeAction::ReleaseConfigHold(77));
        assert_eq!(
            mgr.by_connection.get(&conn).expect("peer").status,
            HandshakeStatus::Negotiated
        );

        // Incompatible major version rejects cleanly
        let conn2 = 88u64;
        let _ = mgr.begin_configuration(conn2, 10);
        let bad_hello = ScpPacket::Handshake(HandshakeMsg::ClientHello {
            protocol_major: 2,
            protocol_minor: 0,
            client_version: "0.2.0".to_owned(),
            supported_features: features::ALL_BASELINE,
            asset_manifest_sha256: [0; 32],
        })
        .encode(1)
        .expect("encode");
        let reject_actions = mgr.on_client_hello(conn2, None, &bad_hello, false);
        assert!(matches!(
            reject_actions.last(),
            Some(HandshakeAction::DisconnectConfig(88, _))
        ));
    }

    #[test]
    fn play_handshake_fallback_and_config_uuid_binding() {
        // 1. ConfigStart binds player UUID so Play PlayerJoin recognizes Negotiated without conn_id.
        let mut mgr = HandshakeManager::default();
        let alice = Uuid::from_u128(0xA11CE);
        let conn = 777u64;
        let hello_actions = mgr.begin_configuration_with_player(conn, Some(alice), 0);
        assert!(matches!(
            hello_actions.as_slice(),
            [HandshakeAction::SendConfigPacket(777, _)]
        ));
        let client_hello = ScpPacket::Handshake(HandshakeMsg::ClientHello {
            protocol_major: 1,
            protocol_minor: 0,
            client_version: "0.1.0".to_owned(),
            supported_features: features::ALL_BASELINE,
            asset_manifest_sha256: [0; 32],
        })
        .encode(1)
        .expect("encode");
        let accept = mgr.on_client_hello(conn, Some(alice), &client_hello, false);
        assert_eq!(accept.len(), 2);
        assert_eq!(mgr.on_player_join(alice, None, 5), Vec::new());
        assert!(mgr.should_send_scp_payloads(alice));

        // 2. Play fallback works when allow_play_handshake_fallback == true.
        let mut fallback_mgr = HandshakeManager::new(HandshakeConfig {
            allow_play_handshake_fallback: true,
            timeout_ticks: 10,
            ..HandshakeConfig::default()
        });
        let bob = Uuid::from_u128(0xB0B);
        let _ = fallback_mgr.begin_configuration_with_player(55, Some(bob), 0);
        let released = fallback_mgr.tick_timeouts(10);
        assert_eq!(released, vec![HandshakeAction::ReleaseConfigHold(55)]);

        let join_actions = fallback_mgr.on_player_join(bob, None, 11);
        assert!(matches!(
            join_actions.as_slice(),
            [HandshakeAction::SendPlayPacket(u, _)] if uuid_eq(*u, bob)
        ));
        assert_eq!(
            fallback_mgr.status_of_player(bob),
            HandshakeStatus::PendingLimbo
        );

        let play_accept = fallback_mgr.on_client_hello(55, Some(bob), &client_hello, true);
        assert!(matches!(
            play_accept.as_slice(),
            [HandshakeAction::SendPlayPacket(u, _)] if uuid_eq(*u, bob)
        ));
        assert!(fallback_mgr.should_send_scp_payloads(bob));
    }

    #[test]
    fn round_lifecycle_disconnect_and_deterministic_cleanup() {
        let mut world = ScpGameWorld::default();
        let p1 = Uuid::from_u128(1);
        let p2 = Uuid::from_u128(2);
        let p3 = Uuid::from_u128(3);
        let origin = Vec3 {
            x: 0.0,
            y: 16.0,
            z: 0.0,
        };
        world.register_player(p1, "Alice".to_owned(), origin);
        world.register_player(p2, "Bob".to_owned(), origin);
        world.register_player(p3, "Carol".to_owned(), origin);

        let _ = world.start_round();
        assert_eq!(world.phase, RoundPhase::ActiveRound);

        // Simulate breakable door broken, dropped item, and zombie spawned
        let drop_id = Uuid::from_u128(999);
        world.record_dropped_item(
            ScpItemKind::Medkit,
            KeycardTier::None,
            origin,
            Some(drop_id),
        );
        let z_id = Uuid::from_u128(888);
        world.entities.zombies_049_2.insert(z_id.to_u128());

        // Disconnect all SCPs or drop below min_players
        let _ = world.on_player_leave(p1);
        let _ = world.on_player_leave(p2);
        assert_eq!(world.phase, RoundPhase::RoundEnding);

        // Advance to Lobby cleanup
        for _ in 0..world.round_config.ending_duration_ticks {
            let _ = world.tick(&ClearLos);
        }
        assert_eq!(world.phase, RoundPhase::Lobby);
        assert!(world.dropped_items.is_empty());
        assert!(world.entities.zombies_049_2.is_empty());
        assert!(world.facility.doors.values().all(|d| !d.destroyed));
    }

    #[test]
    fn rate_coalescer_limits_cadence() {
        let mut c = RateCoalescer::default();
        let p = Uuid::from_u128(5);
        assert!(c.allow_hud(p, 0));
        assert!(!c.allow_hud(p, 1));
        assert!(!c.allow_hud(p, 3));
        assert!(c.allow_hud(p, 4));
    }

    #[test]
    fn last_player_leave_awards_faction_win_before_min_players_stalemate() {
        let mut world = ScpGameWorld::new(
            WorldHandle::NONE,
            RoundConfig {
                min_players: 2,
                ..RoundConfig::default()
            },
            HandshakeConfig::default(),
        );
        let human = Uuid::from_u128(1);
        let scp = Uuid::from_u128(2);
        let origin = Vec3 {
            x: 0.0,
            y: 16.0,
            z: 0.0,
        };
        world.register_player(human, "Human".to_owned(), origin);
        world.register_player(scp, "Scp".to_owned(), origin);
        world.phase = RoundPhase::ActiveRound;
        let _ = world.apply_role(human, RoleId::MtfCaptain);
        let _ = world.apply_role(scp, RoleId::Scp173);

        // Last SCP disconnects leaving 1 human (< min_players): must award Foundation win, not Stalemate.
        let eff = world.on_player_leave(scp);
        assert_eq!(world.phase, RoundPhase::RoundEnding);
        assert!(eff.iter().any(|e| matches!(
            e,
            GameEffect::BroadcastPacket(ScpPacket::Hud(HudMsg::AlertBanner { title, .. }))
                if title == "MTF / FOUNDATION VICTORY"
        )));

        // Mirror case: last human leaves leaving 1 SCP -> must award SCP victory.
        let mut world2 = ScpGameWorld::new(
            WorldHandle::NONE,
            RoundConfig {
                min_players: 2,
                ..RoundConfig::default()
            },
            HandshakeConfig::default(),
        );
        world2.register_player(human, "Human".to_owned(), origin);
        world2.register_player(scp, "Scp".to_owned(), origin);
        world2.phase = RoundPhase::ActiveRound;
        let _ = world2.apply_role(human, RoleId::ClassD);
        let _ = world2.apply_role(scp, RoleId::Scp096);

        let eff2 = world2.on_player_leave(human);
        assert_eq!(world2.phase, RoundPhase::RoundEnding);
        assert!(eff2.iter().any(|e| matches!(
            e,
            GameEffect::BroadcastPacket(ScpPacket::Hud(HudMsg::AlertBanner { title, .. }))
                if title == "SCP VICTORY"
        )));
    }

    #[test]
    fn player_death_removes_victim_from_pocket_dimension_captives() {
        let mut world = ScpGameWorld::default();
        let victim = Uuid::from_u128(0xBEEF);
        let origin = Vec3 {
            x: 0.0,
            y: -40.0,
            z: 0.0,
        };
        world.register_player(victim, "Victim".to_owned(), origin);
        world.phase = RoundPhase::ActiveRound;
        let _ = world.apply_role(victim, RoleId::ClassD);
        world
            .entities
            .pocket_dimension
            .captives
            .insert(victim.to_u128(), 0);
        assert!(
            world
                .entities
                .pocket_dimension
                .captives
                .contains_key(&victim.to_u128())
        );

        let _ = world.on_player_death(victim);
        assert!(
            !world
                .entities
                .pocket_dimension
                .captives
                .contains_key(&victim.to_u128())
        );
    }
}
