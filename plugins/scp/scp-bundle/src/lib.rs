//! Unified `hybrid-plugin` entrypoint wiring all `scp-*` subsystems to live server events,
//! commands, 20 TPS scheduler ticks, world/entity/player mutations, and `scp:*` channels.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use hybrid_plugin::abi::events::interact;
use hybrid_plugin::abi::game_mode;
use hybrid_plugin::abi::network::{packet_id, packet_state};
use hybrid_plugin::prelude::*;
use hybrid_plugin::{Concurrent, ConcurrentPlugin, Damage, Invocation, network, scheduler};
use scp_admin::{
    AuditLogger, exec_facility_blackout, exec_forceclass_cmd, exec_round_cmd, exec_warhead_cmd,
    parse_role_name, parse_scp_kind_role, parse_zone_name, perms as admin_perms,
    register_permissions,
};
use scp_comms::can_hear_by_role;
use scp_core::{
    ConfigurationGateway, GameEffect, HandshakeAction, HandshakeConfig, HybridConfigurationGateway,
    RoundConfig, SCP_CORE_SERVICE, SERVICE_NAME, SERVICE_VERSION, ScpGameWorld,
};
use scp_entities::{HybridWorldLos, Scp096Phase};
use scp_items::{Scp018Orb, build_item_stack, use_item};
use scp_protocol::{
    CommsMsg, EntityMsg, FacilityMsg, ItemsMsg, RoleId, RoundPhase, ScpItemKind, ScpPacket,
    channels,
};
use scp_roles::{are_hostile, profile_for};

struct RuntimeState {
    world: Mutex<ScpGameWorld>,
    audit: Mutex<AuditLogger>,
    gateway: HybridConfigurationGateway,
    god_players: Mutex<BTreeSet<Uuid>>,
    noclip_players: Mutex<BTreeSet<Uuid>>,
    build_rooms_on_enable: bool,
    tick_task: Mutex<Option<scheduler::TaskId>>,
}

impl std::fmt::Debug for RuntimeState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RuntimeState")
            .field("build_rooms_on_enable", &self.build_rooms_on_enable)
            .finish_non_exhaustive()
    }
}

impl RuntimeState {
    fn lock_world(&self) -> std::sync::MutexGuard<'_, ScpGameWorld> {
        self.world.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_audit(&self) -> std::sync::MutexGuard<'_, AuditLogger> {
        self.audit.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Unified SCP gameplay plugin.
#[derive(Debug)]
pub struct ScpBundlePlugin {
    rt: Arc<RuntimeState>,
}

impl ConcurrentPlugin for ScpBundlePlugin {
    fn load(load: &mut Load<Self, Concurrent>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let round_cfg = parse_round_config(&config);
        let hs_cfg = parse_handshake_config(&config);
        let build_rooms_on_enable = config.bool_or("facility.build_rooms_on_enable", true);

        let audit_path = hybrid_plugin::data_dir().ok().and_then(|d| {
            d.parent()
                .and_then(|p| p.parent())
                .map(AuditLogger::default_server_path)
        });

        let rt = Arc::new(RuntimeState {
            world: Mutex::new(ScpGameWorld::new(WorldHandle::NONE, round_cfg, hs_cfg)),
            audit: Mutex::new(AuditLogger::new(audit_path)),
            gateway: HybridConfigurationGateway,
            god_players: Mutex::new(BTreeSet::new()),
            noclip_players: Mutex::new(BTreeSet::new()),
            build_rooms_on_enable,
            tick_task: Mutex::new(None),
        });

        hybrid_plugin::provide_service(SERVICE_NAME, SERVICE_VERSION, &SCP_CORE_SERVICE)?;
        for ch in channels::ALL {
            load.channel(ch)?;
        }
        register_permissions(load)?;

        register_config_packet_tap(&rt)?;
        register_event_handlers(load, &rt)?;
        register_admin_commands(load, &rt)?;

        Ok(Self { rt })
    }

    fn enable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        let worlds = World::all()?;
        let Some(main_world) = worlds.into_iter().next() else {
            hybrid_plugin::warn!("scp-bundle: no world loaded yet during enable");
            return Ok(());
        };
        let handle = main_world.0;
        {
            let mut w = self.rt.lock_world();
            w.world_handle = handle;
        }

        if self.rt.build_rooms_on_enable {
            let rt_build = Arc::clone(&self.rt);
            scheduler::run_on(Owner::World(handle), 1, move |ctx| {
                let world_mut = ctx.world(handle);
                let facility = {
                    let w = rt_build.lock_world();
                    w.facility.clone()
                };
                if let Err(e) = facility.build_rooms_into_world(&world_mut) {
                    hybrid_plugin::warn!("scp-bundle: failed to build facility rooms: {e}");
                }
                Ok(())
            })?;
        }

        let rt_tick = Arc::clone(&self.rt);
        let task_id = scheduler::every(Owner::World(handle), 2, 1, move |ctx| {
            let world_mut = ctx.world(handle);
            let los = HybridWorldLos::new(&world_mut);
            let (effects, seq_world) = {
                let mut w = rt_tick.lock_world();
                let eff = w.tick(&los);
                let seq = w.alloc_seq();
                (eff, seq)
            };
            apply_effects(&rt_tick, Some(ctx), handle, effects, seq_world);
            Ok(())
        })?;

        *self
            .rt
            .tick_task
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(task_id);
        hybrid_plugin::info!("SCP: Am I Alive? gameplay suite enabled on primary world");
        Ok(())
    }

    fn disable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        if let Some(task) = self
            .rt
            .tick_task
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = task.cancel();
        }
        let _ = hybrid_plugin::withdraw_service(SERVICE_NAME);
        Ok(())
    }
}

fn parse_round_config(cfg: &hybrid_plugin::Config) -> RoundConfig {
    let min_players =
        usize::try_from(cfg.int("round.min_players").unwrap_or(2).max(1)).unwrap_or(2);
    let lobby_secs =
        u32::try_from(cfg.int("round.lobby_countdown_secs").unwrap_or(15).max(1)).unwrap_or(15);
    let max_secs =
        u32::try_from(cfg.int("round.max_round_secs").unwrap_or(900).max(30)).unwrap_or(900);
    let ending_secs =
        u32::try_from(cfg.int("round.ending_secs").unwrap_or(12).max(2)).unwrap_or(12);
    let wave_secs =
        u32::try_from(cfg.int("round.respawn_wave_secs").unwrap_or(120).max(10)).unwrap_or(120);
    RoundConfig {
        min_players,
        lobby_countdown_ticks: lobby_secs.saturating_mul(20),
        max_round_ticks: max_secs.saturating_mul(20),
        ending_duration_ticks: ending_secs.saturating_mul(20),
        respawn_wave_interval_ticks: wave_secs.saturating_mul(20),
    }
}

fn parse_handshake_config(cfg: &hybrid_plugin::Config) -> HandshakeConfig {
    let timeout_secs =
        u64::try_from(cfg.int("handshake.timeout_secs").unwrap_or(5).max(1)).unwrap_or(5);
    HandshakeConfig {
        enforce_scp_client: cfg.bool_or("handshake.enforce_scp_client", true),
        allow_play_handshake_fallback: cfg
            .bool_or("handshake.allow_play_handshake_fallback", false),
        timeout_ticks: timeout_secs.saturating_mul(20),
        ..HandshakeConfig::default()
    }
}

fn register_config_packet_tap(rt: &Arc<RuntimeState>) -> Result<()> {
    let rt_cfg = Arc::clone(rt);
    let custom_payload_id = network::packet_id(
        packet_state::CONFIGURATION,
        false,
        "minecraft:custom_payload",
    )
    .unwrap_or(2);
    network::listen(false, packet_state::CONFIGURATION, packet_id::ANY).handle(move |packet| {
        if packet.id() != custom_payload_id {
            return Ok(());
        }
        let body = packet.body();
        if let Some((channel, payload)) = parse_custom_payload_body(body)
            && channel == channels::HANDSHAKE
        {
            let conn = packet.connection();
            let actions = {
                let mut w = rt_cfg.lock_world();
                if !w.handshake.by_connection.contains_key(&conn) {
                    let tick = w.global_tick;
                    let init_actions = w.handshake.begin_configuration(conn, tick);
                    let _ = rt_cfg.gateway.hold_configuration(conn);
                    dispatch_handshake_actions(&rt_cfg.gateway, &init_actions);
                }
                w.handshake.handle_client_hello(conn, None, payload, false)
            };
            dispatch_handshake_actions(&rt_cfg.gateway, &actions);
            packet.cancel();
        }
        Ok(())
    })?;
    Ok(())
}

/// Parses `[VarInt packet_id][VarInt str_len][utf8 channel][payload...]` from raw `custom_payload`.
fn parse_custom_payload_body(body: &[u8]) -> Option<(&str, &[u8])> {
    let (_, rest) = read_varint(body)?;
    let (ch_len, rest) = read_varint(rest)?;
    let ch_len = usize::try_from(ch_len).ok()?;
    let ch_bytes = rest.get(..ch_len)?;
    let channel = std::str::from_utf8(ch_bytes).ok()?;
    let payload = rest.get(ch_len..)?;
    Some((channel, payload))
}

fn read_varint(buf: &[u8]) -> Option<(u32, &[u8])> {
    let mut val = 0u32;
    for (idx, &b) in buf.iter().take(5).enumerate() {
        val |= u32::from(b & 0x7F) << (idx * 7);
        if (b & 0x80) == 0 {
            return Some((val, &buf[idx + 1..]));
        }
    }
    None
}

fn dispatch_handshake_actions(gw: &dyn ConfigurationGateway, actions: &[HandshakeAction]) {
    for action in actions {
        match action {
            HandshakeAction::SendConfigPacket(conn, bytes) => {
                let _ = gw.send_configuration_packet(*conn, bytes);
            }
            HandshakeAction::ReleaseConfigHold(conn) => {
                let _ = gw.release_configuration(*conn);
            }
            HandshakeAction::DisconnectConfig(conn, reason) => {
                let _ = gw.disconnect_configuration(*conn, reason);
            }
            HandshakeAction::SendPlayPacket(uuid, bytes) => {
                let _ = Player::new(*uuid).plugin_message(channels::HANDSHAKE, bytes);
            }
            HandshakeAction::DisconnectPlay(uuid, reason) => {
                let _ = Player::new(*uuid).kick(Text::plain(reason));
            }
        }
    }
}

fn register_event_handlers(
    load: &mut Load<ScpBundlePlugin, Concurrent>,
    rt: &Arc<RuntimeState>,
) -> Result<()> {
    let rt_join = Arc::clone(rt);
    load.on::<event::PlayerJoin>().handle(move |_, ctx, e| {
        let uuid = e.player();
        let name = e.name().to_owned();
        let _ = Player::new(uuid).announce_channels(channels::ALL);
        let pos = ctx.entity(uuid).location().map_or(
            Vec3 {
                x: 0.0,
                y: 80.0,
                z: 0.0,
            },
            |l| l.pos,
        );
        let (actions, round_pkt, seq, world_handle) = {
            let mut w = rt_join.lock_world();
            w.register_player(uuid, name, pos);
            let tick = w.global_tick;
            let actions = w.handshake.on_player_join(uuid, None, tick);
            let pkt = w.build_round_state_packet();
            let seq = w.alloc_seq();
            (actions, pkt, seq, w.world_handle)
        };
        dispatch_handshake_actions(&rt_join.gateway, &actions);
        apply_effects(
            &rt_join,
            Some(ctx),
            world_handle,
            vec![GameEffect::SendPacket {
                to: uuid,
                packet: round_pkt,
            }],
            seq,
        );
        Ok(())
    })?;

    let rt_leave = Arc::clone(rt);
    load.on::<event::PlayerLeave>().handle(move |_, ctx, e| {
        let uuid = e.player();
        let (effects, seq, handle) = {
            let mut w = rt_leave.lock_world();
            let eff = w.on_player_leave(uuid);
            let seq = w.alloc_seq();
            (eff, seq, w.world_handle)
        };
        apply_effects(&rt_leave, Some(ctx), handle, effects, seq);
        Ok(())
    })?;

    let rt_move = Arc::clone(rt);
    load.on::<event::PlayerMove>().handle(move |_, _ctx, e| {
        let uuid = e.player();
        let to = e.to();
        let mut w = rt_move.lock_world();
        if w.handshake.status_of_player(uuid) == scp_core::HandshakeStatus::PendingLimbo {
            e.cancel();
            return Ok(());
        }
        if let Some(rec) = w.players.get_mut(&uuid) {
            if rec.role_state.role == RoleId::Scp173
                && w.entities.scp173.as_ref().is_some_and(|s| s.observed)
            {
                e.cancel();
                return Ok(());
            }
            if rec.role_state.role == RoleId::Scp096
                && w.entities
                    .scp096
                    .as_ref()
                    .is_some_and(|s| matches!(s.phase, Scp096Phase::Windup | Scp096Phase::CalmDown))
            {
                e.cancel();
                return Ok(());
            }
            let moved_dist_sq = scp_entities::dist_sq(rec.pos, to.pos);
            let sprinting = rec.role_state.sprinting;
            rec.pos = to.pos;
            rec.yaw = to.yaw;
            rec.pitch = to.pitch;
            if moved_dist_sq > 0.02
                && rec.role_state.role != RoleId::Spectator
                && !rec.role_state.role.is_scp()
                && let Some(s939) = &mut w.entities.scp939
            {
                s939.record_sound(to.pos, if sprinting { 1.1 } else { 0.45 }, 1);
            }
        }
        Ok(())
    })?;

    let rt_sprint = Arc::clone(rt);
    load.on::<event::PlayerToggleSprint>()
        .handle(move |_, _ctx, e| {
            let mut w = rt_sprint.lock_world();
            if let Some(rec) = w.players.get_mut(&e.player()) {
                rec.role_state.sprinting = e.on() && rec.role_state.stamina > 0.0;
            }
            Ok(())
        })?;

    let rt_chat = Arc::clone(rt);
    load.on::<event::PlayerChat>().handle(move |_, _ctx, e| {
        let sender = e.player();
        let (phase, sender_role, roles) = {
            let w = rt_chat.lock_world();
            let s_role = w
                .players
                .get(&sender)
                .map_or(RoleId::Spectator, |p| p.role_state.role);
            let map: std::collections::BTreeMap<Uuid, RoleId> = w
                .players
                .iter()
                .map(|(&id, p)| (id, p.role_state.role))
                .collect();
            (w.phase, s_role, map)
        };
        let recipients: Vec<Uuid> = e.recipients().to_vec();
        let receives = e.receives();
        for (idx, recv_uuid) in recipients.iter().enumerate() {
            if let Some(slot) = receives.get_mut(idx) {
                let r_role = roles.get(recv_uuid).copied().unwrap_or(RoleId::Spectator);
                if !can_hear_by_role(phase, sender_role, r_role) {
                    *slot = 0;
                }
            }
        }
        Ok(())
    })?;

    let rt_msg = Arc::clone(rt);
    load.on::<event::PlayerPluginMessage>()
        .handle(move |_, ctx, e| {
            handle_play_plugin_message(&rt_msg, ctx, e.player(), e.channel(), e.data());
            Ok(())
        })?;

    let rt_dmg = Arc::clone(rt);
    load.on::<event::EntityDamage>().handle(move |_, _ctx, e| {
        let victim = e.entity();
        let attacker = e.attacker();
        if rt_dmg
            .god_players
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&victim)
        {
            e.cancel();
            return Ok(());
        }
        let w = rt_dmg.lock_world();
        if w.handshake.status_of_player(victim) == scp_core::HandshakeStatus::PendingLimbo {
            e.cancel();
            return Ok(());
        }
        if attacker != Uuid::NIL
            && let (Some(att), Some(vic)) = (w.players.get(&attacker), w.players.get(&victim))
            && !are_hostile(
                profile_for(att.role_state.role).faction,
                profile_for(vic.role_state.role).faction,
            )
        {
            e.cancel();
        }
        Ok(())
    })?;

    let rt_death = Arc::clone(rt);
    load.on::<event::PlayerDeath>().handle(move |_, ctx, e| {
        let victim = e.player();
        let (effects, seq, handle) = {
            let mut w = rt_death.lock_world();
            let eff = w.on_player_death(victim);
            let seq = w.alloc_seq();
            (eff, seq, w.world_handle)
        };
        apply_effects(&rt_death, Some(ctx), handle, effects, seq);
        Ok(())
    })?;

    let rt_interact = Arc::clone(rt);
    load.on::<event::PlayerInteract>()
        .handle(move |_, ctx, e| {
            let player = e.player();
            if e.action() == interact::USE_ON_BLOCK {
                let pos = e.pos();
                let door_hit = {
                    let mut w = rt_interact.lock_world();
                    if w.facility.doors.contains_key(&(pos.x, pos.y, pos.z)) {
                        let eff = w.handle_door_interact(player, pos);
                        let seq = w.alloc_seq();
                        Some((eff, seq, w.world_handle))
                    } else {
                        None
                    }
                };
                if let Some((effects, seq, handle)) = door_hit {
                    apply_effects(&rt_interact, Some(ctx), handle, effects, seq);
                    return Ok(());
                }
            }
            if matches!(e.action(), interact::USE_ITEM | interact::USE_ON_BLOCK) {
                let scp_ability_effects = {
                    let mut w = rt_interact.lock_world();
                    let role = w
                        .players
                        .get(&player)
                        .map_or(RoleId::Spectator, |p| p.role_state.role);
                    let pos = w.players.get(&player).map(|p| p.pos).unwrap_or(Vec3 {
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    });
                    let mut eff = Vec::new();
                    match role {
                        RoleId::Scp173 => {
                            if let Some(s173) = &mut w.entities.scp173
                                && s173.try_tantrum().is_ok()
                            {
                                eff.push(GameEffect::SendPacket {
                                    to: player,
                                    packet: ScpPacket::Hud(scp_protocol::HudMsg::AlertBanner {
                                        severity: 0,
                                        duration_ms: 1500,
                                        title: "TANTRUM".to_owned(),
                                        subtitle: "Hazard pool deployed.".to_owned(),
                                    }),
                                });
                            }
                        }
                        RoleId::Scp049 => {
                            if let Some(corpse) = w
                                .entities
                                .corpses
                                .iter()
                                .find(|c| {
                                    !c.resurrected && scp_entities::dist_sq(c.pos, pos) <= 3.5 * 3.5
                                })
                                .cloned()
                                && let Some(s049) = &mut w.entities.scp049
                                && s049.start_resurrection(&corpse).is_ok()
                            {
                                eff.push(GameEffect::SendPacket {
                                    to: player,
                                    packet: ScpPacket::Hud(scp_protocol::HudMsg::AlertBanner {
                                        severity: 1,
                                        duration_ms: 4000,
                                        title: "RESURRECTING".to_owned(),
                                        subtitle: "Hold still for 4 seconds...".to_owned(),
                                    }),
                                });
                            }
                        }
                        RoleId::Scp106 => {
                            if let Some(s106) = &mut w.entities.scp106 {
                                if s106.submerged {
                                    s106.emerge(pos);
                                } else {
                                    let _ = s106.start_stalk();
                                }
                            }
                        }
                        RoleId::Scp939 => {
                            if let Some(s939) = &mut w.entities.scp939
                                && s939.try_mimicry()
                            {
                                eff.push(GameEffect::BroadcastPacket(ScpPacket::Entity(
                                    EntityMsg::AcousticBlip {
                                        x: pos.x,
                                        y: pos.y,
                                        z: pos.z,
                                        intensity: 1.5,
                                        kind: 3,
                                    },
                                )));
                            }
                        }
                        _ => {}
                    }
                    if eff.is_empty() {
                        None
                    } else {
                        let seq = w.alloc_seq();
                        Some((eff, seq, w.world_handle))
                    }
                };
                if let Some((effects, seq, handle)) = scp_ability_effects {
                    apply_effects(&rt_interact, Some(ctx), handle, effects, seq);
                    return Ok(());
                }
            }
            if matches!(e.action(), interact::USE_ITEM | interact::USE_ON_BLOCK)
                && !e.item().is_empty()
                && let Ok(stack) = e.item().to_owned()
                && let Ok(Some((_, bytes))) = stack.data("scp:item_kind")
                && let Some(&raw_kind) = bytes.first()
                && let Ok(item_kind) = ScpItemKind::from_u8(raw_kind)
            {
                let (effects, seq, handle) = {
                    let mut w = rt_interact.lock_world();
                    let eff = apply_item_use(&mut w, player, item_kind, None);
                    let seq = w.alloc_seq();
                    (eff, seq, w.world_handle)
                };
                if !effects.is_empty() {
                    apply_effects(&rt_interact, Some(ctx), handle, effects, seq);
                }
            }
            Ok(())
        })?;

    let rt_attack = Arc::clone(rt);
    load.on::<event::PlayerAttackEntity>()
        .handle(move |_, ctx, e| {
            let attacker = e.player();
            let victim = e.entity();
            let (effects, seq, handle, cancel) = {
                let mut w = rt_attack.lock_world();
                let att_role = w
                    .players
                    .get(&attacker)
                    .map_or(RoleId::Spectator, |p| p.role_state.role);
                let vic_pos = w.players.get(&victim).map(|p| p.pos);
                let vic_is_human = w.players.get(&victim).is_some_and(|p| {
                    p.role_state.role != RoleId::Spectator && !p.role_state.role.is_scp()
                });
                let mut eff = Vec::new();
                let mut cancel = false;
                if vic_is_human && let Some(vpos) = vic_pos {
                    match att_role {
                        RoleId::Scp173 => {
                            if w.entities.scp173.as_ref().is_some_and(|s| s.observed) {
                                cancel = true;
                            } else {
                                eff.push(GameEffect::KillPlayer {
                                    victim,
                                    killer: Some(attacker),
                                    reason: "Neck snapped by SCP-173".to_owned(),
                                });
                            }
                        }
                        RoleId::Scp049 => {
                            if let Some(s049) = &mut w.entities.scp049
                                && s049.try_touch_attack(vpos)
                            {
                                eff.push(GameEffect::KillPlayer {
                                    victim,
                                    killer: Some(attacker),
                                    reason: "Cardiac arrest by SCP-049".to_owned(),
                                });
                            }
                        }
                        RoleId::Scp106 => {
                            let pd_center = w.entities.pocket_dimension.center;
                            let world_handle = w.world_handle;
                            if let Some(s106) = &mut w.entities.scp106
                                && let Ok(dmg) = s106.try_corrode_capture(
                                    victim,
                                    vpos,
                                    &mut w.entities.pocket_dimension,
                                )
                            {
                                eff.push(GameEffect::DamagePlayer {
                                    victim,
                                    amount: dmg,
                                    reason: "SCP-106 corrosion".to_owned(),
                                });
                                eff.push(GameEffect::Teleport {
                                    player: victim,
                                    to: Location {
                                        world: world_handle,
                                        pos: pd_center,
                                        yaw: 0.0,
                                        pitch: 0.0,
                                    },
                                });
                            }
                        }
                        RoleId::Scp939 => {
                            if let Some(s939) = &mut w.entities.scp939
                                && let Some(dmg) = s939.try_lunge_bite(vpos)
                            {
                                eff.push(GameEffect::DamagePlayer {
                                    victim,
                                    amount: dmg,
                                    reason: "SCP-939 bite".to_owned(),
                                });
                            }
                        }
                        _ => {}
                    }
                }
                let seq = w.alloc_seq();
                (eff, seq, w.world_handle, cancel)
            };
            if cancel {
                e.cancel();
            }
            if !effects.is_empty() {
                apply_effects(&rt_attack, Some(ctx), handle, effects, seq);
            }
            Ok(())
        })?;

    let rt_break = Arc::clone(rt);
    load.on::<event::BlockBreak>().handle(move |_, _ctx, e| {
        let w = rt_break.lock_world();
        if w.phase == RoundPhase::ActiveRound {
            e.cancel();
        }
        Ok(())
    })?;

    Ok(())
}

fn handle_play_plugin_message(
    rt: &Arc<RuntimeState>,
    ctx: &Ctx<'_>,
    player: Uuid,
    channel: &str,
    data: &[u8],
) {
    if !channels::ALL.contains(&channel) {
        return;
    }
    let Ok((_, packet)) = ScpPacket::decode_serverbound(channel, data) else {
        return;
    };

    let mut pending_effects = Vec::new();
    let mut seq = 0u32;
    let mut handle = WorldHandle::NONE;

    match packet {
        ScpPacket::Handshake(_) => {
            let actions = {
                let mut w = rt.lock_world();
                let conn = w
                    .handshake
                    .uuid_to_connection
                    .get(&player)
                    .copied()
                    .unwrap_or(1);
                w.handshake
                    .handle_client_hello(conn, Some(player), data, true)
            };
            dispatch_handshake_actions(&rt.gateway, &actions);
            return;
        }
        ScpPacket::Entity(EntityMsg::BlinkReport { blinking, .. }) => {
            let mut w = rt.lock_world();
            let tick = w.global_tick;
            if let Some(b) = w.entities.viewer_blinks.get_mut(&player) {
                b.apply_client_report(tick, blinking);
            }
            return;
        }
        ScpPacket::Entity(EntityMsg::LookAtReport { .. }) => {
            let mut w = rt.lock_world();
            let tick = w.global_tick;
            let _ = w.coalescer.accept_client_look_at(player, tick);
            return;
        }
        ScpPacket::Facility(FacilityMsg::DoorInteract { x, y, z, .. }) => {
            let mut w = rt.lock_world();
            pending_effects = w.handle_door_interact(player, BlockPos { x, y, z });
            seq = w.alloc_seq();
            handle = w.world_handle;
        }
        ScpPacket::Facility(FacilityMsg::IntercomAction { active }) => {
            let mut w = rt.lock_world();
            pending_effects = w.handle_intercom_action(player, active);
            seq = w.alloc_seq();
            handle = w.world_handle;
        }
        ScpPacket::Facility(FacilityMsg::WarheadSwitch { action }) => {
            let mut w = rt.lock_world();
            if w.facility.warhead.handle_action(action).is_ok() {
                let msg = w.facility.warhead.to_wire();
                pending_effects.push(GameEffect::BroadcastPacket(ScpPacket::Facility(msg)));
            }
            seq = w.alloc_seq();
            handle = w.world_handle;
        }
        ScpPacket::Comms(CommsMsg::RadioControl {
            power,
            channel,
            ptt_mode,
        }) => {
            let mut w = rt.lock_world();
            pending_effects = w.handle_radio_control(player, power, channel, ptt_mode);
            seq = w.alloc_seq();
            handle = w.world_handle;
        }
        ScpPacket::Items(ItemsMsg::UseScpItem {
            item_kind,
            target_entity,
            ..
        }) => {
            let mut w = rt.lock_world();
            handle = w.world_handle;
            pending_effects = apply_item_use(&mut w, player, item_kind, target_entity);
            seq = w.alloc_seq();
        }
        _ => return,
    }

    if !pending_effects.is_empty() {
        apply_effects(rt, Some(ctx), handle, pending_effects, seq);
    }
}

fn apply_item_use(
    w: &mut ScpGameWorld,
    player: Uuid,
    item_kind: ScpItemKind,
    target_entity: Option<[u8; 16]>,
) -> Vec<GameEffect> {
    let mut effects = Vec::new();
    let shooter_pos = w.players.get(&player).map(|p| p.pos);
    let Some(rec) = w.players.get_mut(&player) else {
        return effects;
    };
    let Ok(out) = use_item(&mut rec.effects, item_kind, false) else {
        return effects;
    };
    if out.hp_delta != 0.0 {
        rec.role_state.hp = (rec.role_state.hp + out.hp_delta).clamp(0.0, rec.role_state.max_hp);
    }
    if out.stamina_delta > 0.0 {
        rec.role_state.stamina =
            (rec.role_state.stamina + out.stamina_delta).min(rec.role_state.stamina_max);
    }
    effects.push(GameEffect::SendPacket {
        to: player,
        packet: ScpPacket::Items(out.result_msg),
    });
    if out.spawn_scp018
        && let Some(origin) = shooter_pos
    {
        w.scp018_orbs.push(Scp018Orb {
            id: w.global_tick,
            owner: player,
            pos: [origin.x, origin.y + 1.4, origin.z],
            vel: [8.0, 2.0, 8.0],
            speed: 12.0,
            bounces: 0,
            ttl_ticks: 200,
        });
    }
    if let (Some(dmg), Some(target_bytes)) = (out.damage_hit, target_entity) {
        let target_uuid = Uuid::from_bytes(target_bytes);
        effects.push(GameEffect::DamagePlayer {
            victim: target_uuid,
            amount: dmg,
            reason: format!("{item_kind:?}"),
        });
        if matches!(
            item_kind,
            ScpItemKind::Com15
                | ScpItemKind::Fsp9
                | ScpItemKind::Crossvec
                | ScpItemKind::E11Sr
                | ScpItemKind::Logicer
        ) && let Some(s939) = &mut w.entities.scp939
            && let Some(pos) = shooter_pos
        {
            s939.record_sound(pos, 1.8, 2);
        }
    }
    effects
}

fn register_admin_commands(
    load: &mut Load<ScpBundlePlugin, Concurrent>,
    rt: &Arc<RuntimeState>,
) -> Result<()> {
    let rt_round = Arc::clone(rt);
    load.command(Command::literal("round").requires(admin_perms::ROUND).then(
        Command::argument("action", ArgType::Word).executes(move |_, ctx, inv| {
            let sub = inv.string("action").unwrap_or_default();
            let actor = sender_name(inv);
            let (msg, effects, seq, handle) = {
                let mut w = rt_round.lock_world();
                let mut audit = rt_round.lock_audit();
                match exec_round_cmd(&mut w, &mut audit, &actor, sub) {
                    Ok((msg, eff)) => (msg, eff, w.alloc_seq(), w.world_handle),
                    Err(e) => return Err(Error::msg(e)),
                }
            };
            apply_effects(&rt_round, Some(ctx), handle, effects, seq);
            inv.reply(&Text::plain(msg))?;
            Ok(1)
        }),
    ))?;

    let rt_fc = Arc::clone(rt);
    load.command(
        Command::literal("forceclass")
            .requires(admin_perms::FORCECLASS)
            .then(Command::argument("target", ArgType::Player).then(
                Command::argument("role", ArgType::Word).executes(move |_, ctx, inv| {
                    let targets = inv.players("target");
                    let Some(&target) = targets.first() else {
                        return Err(Error::msg("player not found"));
                    };
                    let role_str = inv.string("role").unwrap_or_default();
                    let Some(role) = parse_role_name(role_str) else {
                        return Err(Error::msg("unknown role"));
                    };
                    let actor = sender_name(inv);
                    let (msg, effects, seq, handle) = {
                        let mut w = rt_fc.lock_world();
                        let mut audit = rt_fc.lock_audit();
                        match exec_forceclass_cmd(&mut w, &mut audit, &actor, target, role) {
                            Ok((msg, eff)) => (msg, eff, w.alloc_seq(), w.world_handle),
                            Err(e) => return Err(Error::msg(e)),
                        }
                    };
                    apply_effects(&rt_fc, Some(ctx), handle, effects, seq);
                    inv.reply(&Text::plain(msg))?;
                    Ok(1)
                }),
            )),
    )?;

    let rt_scp = Arc::clone(rt);
    load.command(Command::literal("scp").requires(admin_perms::SPAWN).then(
        Command::literal("spawn").then(Command::argument("kind", ArgType::Word).executes(
            move |_, ctx, inv| {
                let caller = inv.player()?;
                let kind_str = inv.string("kind").unwrap_or_default();
                let Some(role) = parse_scp_kind_role(kind_str) else {
                    return Err(Error::msg("unknown SCP kind (173,096,049,106,939,0492)"));
                };
                let actor = sender_name(inv);
                let (msg, effects, seq, handle) = {
                    let mut w = rt_scp.lock_world();
                    let mut audit = rt_scp.lock_audit();
                    match exec_forceclass_cmd(&mut w, &mut audit, &actor, caller.uuid(), role) {
                        Ok((msg, eff)) => (msg, eff, w.alloc_seq(), w.world_handle),
                        Err(e) => return Err(Error::msg(e)),
                    }
                };
                apply_effects(&rt_scp, Some(ctx), handle, effects, seq);
                inv.reply(&Text::plain(msg))?;
                Ok(1)
            },
        )),
    ))?;

    let rt_wh = Arc::clone(rt);
    load.command(
        Command::literal("warhead")
            .requires(admin_perms::NUKE)
            .then(
                Command::argument("action", ArgType::Word).executes(move |_, ctx, inv| {
                    let sub = inv.string("action").unwrap_or_default();
                    let actor = sender_name(inv);
                    let (msg, effects, seq, handle) = {
                        let mut w = rt_wh.lock_world();
                        let mut audit = rt_wh.lock_audit();
                        match exec_warhead_cmd(&mut w, &mut audit, &actor, sub) {
                            Ok((msg, eff)) => (msg, eff, w.alloc_seq(), w.world_handle),
                            Err(e) => return Err(Error::msg(e)),
                        }
                    };
                    apply_effects(&rt_wh, Some(ctx), handle, effects, seq);
                    inv.reply(&Text::plain(msg))?;
                    Ok(1)
                }),
            ),
    )?;

    let rt_fac = Arc::clone(rt);
    load.command(
        Command::literal("facility")
            .requires(admin_perms::FACILITY)
            .then(Command::literal("blackout").then(
                Command::argument("zone", ArgType::Word).executes(move |_, ctx, inv| {
                    let zone_str = inv.string("zone").unwrap_or_default();
                    let Some(zone) = parse_zone_name(zone_str) else {
                        return Err(Error::msg("unknown zone (lcz, hcz, ez, surface)"));
                    };
                    let actor = sender_name(inv);
                    let (msg, effects, seq, handle) = {
                        let mut w = rt_fac.lock_world();
                        let mut audit = rt_fac.lock_audit();
                        let (msg, eff) = exec_facility_blackout(&mut w, &mut audit, &actor, zone);
                        (msg, eff, w.alloc_seq(), w.world_handle)
                    };
                    apply_effects(&rt_fac, Some(ctx), handle, effects, seq);
                    inv.reply(&Text::plain(msg))?;
                    Ok(1)
                }),
            )),
    )?;

    let rt_adm = Arc::clone(rt);
    load.command(
        Command::literal("scpadmin")
            .requires(admin_perms::ADMIN_TOOLS)
            .then(
                Command::argument("mode", ArgType::Word).executes(move |_, ctx, inv| {
                    let player = inv.player()?;
                    let mode = inv.string("mode").unwrap_or_default().to_ascii_lowercase();
                    let actor = sender_name(inv);
                    let reply = match mode.as_str() {
                        "heal" => {
                            {
                                let mut w = rt_adm.lock_world();
                                if let Some(rec) = w.players.get_mut(&player.uuid()) {
                                    rec.role_state.hp = rec.role_state.max_hp;
                                }
                            }
                            let _ = ctx.entity(player.uuid()).set_health(20.0);
                            "Healed to maximum HP.".to_owned()
                        }
                        "god" => {
                            let mut set = rt_adm
                                .god_players
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner);
                            let on = if set.contains(&player.uuid()) {
                                set.remove(&player.uuid());
                                false
                            } else {
                                set.insert(player.uuid());
                                true
                            };
                            let _ = ctx.entity(player.uuid()).set_invulnerable(on);
                            format!("God mode {}.", if on { "enabled" } else { "disabled" })
                        }
                        "noclip" => {
                            let mut set = rt_adm
                                .noclip_players
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner);
                            let on = if set.contains(&player.uuid()) {
                                set.remove(&player.uuid());
                                false
                            } else {
                                set.insert(player.uuid());
                                true
                            };
                            let gm = if on {
                                game_mode::SPECTATOR
                            } else {
                                game_mode::ADVENTURE
                            };
                            let _ = ctx.player(player.uuid()).set_game_mode(i64::from(gm));
                            format!("Noclip {}.", if on { "enabled" } else { "disabled" })
                        }
                        _ => return Err(Error::msg("usage: /scpadmin <heal|noclip|god>")),
                    };
                    rt_adm
                        .lock_audit()
                        .record(&actor, "scpadmin", &mode, &reply);
                    inv.reply(&Text::plain(reply))?;
                    Ok(1)
                }),
            ),
    )?;

    Ok(())
}

fn sender_name(inv: &Invocation<'_>) -> String {
    inv.player()
        .ok()
        .and_then(|p| p.name().ok())
        .unwrap_or_else(|| "Console".to_owned())
}

fn apply_effects(
    rt: &Arc<RuntimeState>,
    ctx: Option<&Ctx<'_>>,
    world_handle: WorldHandle,
    effects: Vec<GameEffect>,
    seq: u32,
) {
    let negotiated_peers: Vec<Uuid> = {
        let w = rt.lock_world();
        w.players
            .keys()
            .copied()
            .filter(|id| w.handshake.should_send_scp_payloads(*id))
            .collect()
    };

    for eff in effects {
        match eff {
            GameEffect::SendPacket { to, packet } => {
                let is_hs = matches!(packet, ScpPacket::Handshake(_));
                if (is_hs || negotiated_peers.contains(&to))
                    && let Ok(bytes) = packet.encode(seq)
                {
                    let _ = Player::new(to).plugin_message(packet.channel(), &bytes);
                }
            }
            GameEffect::BroadcastPacket(packet) => {
                if let Ok(bytes) = packet.encode(seq) {
                    let ch = packet.channel();
                    for to in &negotiated_peers {
                        let _ = Player::new(*to).plugin_message(ch, &bytes);
                    }
                }
            }
            GameEffect::BroadcastChat(msg) => {
                let _ = hybrid_plugin::server::broadcast(Text::plain(msg));
            }
            GameEffect::AssignRole {
                player,
                role,
                spawn,
            } => {
                let p = Player::new(player);
                let _ = p.move_to(&spawn);
                let prof = profile_for(role);
                if let Some(c) = ctx {
                    let pm = c.player(player);
                    let gm = if role == RoleId::Spectator {
                        game_mode::SPECTATOR
                    } else {
                        game_mode::ADVENTURE
                    };
                    let _ = pm.set_game_mode(i64::from(gm));
                    let _ = pm.set_walk_speed(prof.walk_speed);
                    let _ = pm.entity().set_health(20.0);
                    let _ = pm.entity().set_invisible(false);

                    // Clear hotbar 0..9 before populating starter loadout
                    let empty = ItemStack::from_handle(hybrid_plugin::abi::item_stack::EMPTY);
                    for slot_idx in 0..9 {
                        let _ = pm.entity().set_slot(&format!("hotbar.{slot_idx}"), &empty);
                    }
                    for (idx, entry) in prof.loadout.iter().take(9).enumerate() {
                        if let Ok(stack) =
                            build_item_stack(entry.item, entry.count, entry.keycard_tier)
                        {
                            let slot_name = format!("hotbar.{idx}");
                            let _ = pm.entity().set_slot(&slot_name, &stack);
                        }
                    }
                }
            }
            GameEffect::Teleport { player, to } => {
                let _ = Player::new(player).move_to(&to);
            }
            GameEffect::KillPlayer {
                victim,
                killer,
                reason,
            } => {
                if let Some(c) = ctx {
                    let mut dmg = Damage::generic();
                    if let Some(k) = killer {
                        dmg = dmg.by(k);
                    }
                    let _ = c.entity(victim).damage(10_000.0, &dmg);
                    let _ = Player::new(victim).send(Text::plain(format!("You died: {reason}")));
                }
            }
            GameEffect::DamagePlayer {
                victim,
                amount,
                reason: _,
            } => {
                let mut died = false;
                {
                    let mut w = rt.lock_world();
                    if let Some(rec) = w.players.get_mut(&victim) {
                        rec.role_state.hp = (rec.role_state.hp - amount).max(0.0);
                        if rec.role_state.hp <= 0.0 {
                            died = true;
                        }
                    }
                }
                if let Some(c) = ctx {
                    let scaled = (amount / 5.0).max(1.0);
                    let _ = c.entity(victim).damage(scaled, &Damage::generic());
                }
                if died {
                    let (death_eff, dseq) = {
                        let mut w = rt.lock_world();
                        let eff = w.on_player_death(victim);
                        let s = w.alloc_seq();
                        (eff, s)
                    };
                    apply_effects(rt, ctx, world_handle, death_eff, dseq);
                }
            }
            GameEffect::SyncDoorsToWorld => {
                if let Some(c) = ctx
                    && world_handle != WorldHandle::NONE
                {
                    let w_mut = c.world(world_handle);
                    let facility = {
                        let w = rt.lock_world();
                        w.facility.clone()
                    };
                    let _ = facility.sync_doors_to_world(&w_mut);
                }
            }
            GameEffect::CleanupDroppedEntities(uuids) => {
                if let Some(c) = ctx {
                    for id in uuids {
                        let _ = c.entity(id).remove();
                    }
                }
            }
            GameEffect::KickPlayer { player, reason } => {
                let _ = Player::new(player).kick(Text::plain(reason));
            }
        }
    }
}

hybrid_plugin::export_plugin!(concurrent ScpBundlePlugin);

#[cfg(test)]
mod integration_tests {
    use super::*;
    use scp_entities::LosChecker;
    use scp_protocol::{HandshakeMsg, WarheadAction, WarheadStatus, features};

    struct HeadlessLos {
        clear: bool,
    }

    impl LosChecker for HeadlessLos {
        fn has_line_of_sight(&self, _from: Vec3, _to: Vec3, _ignore: Uuid) -> bool {
            self.clear
        }
    }

    #[test]
    fn full_headless_round_and_cleanup_simulation() {
        let mut world = ScpGameWorld::new(
            WorldHandle::NONE,
            RoundConfig {
                min_players: 2,
                lobby_countdown_ticks: 10,
                max_round_ticks: 2000,
                ending_duration_ticks: 10,
                respawn_wave_interval_ticks: 200,
            },
            HandshakeConfig::default(),
        );

        let players: Vec<Uuid> = (1..=4).map(Uuid::from_u128).collect();
        for (i, &p) in players.iter().enumerate() {
            let conn = (i as u64) + 1;
            let _ = world.handshake.begin_configuration(conn, 0);
            let hello = ScpPacket::Handshake(HandshakeMsg::ClientHello {
                protocol_major: 1,
                protocol_minor: 0,
                client_version: "0.1.0-scp".to_owned(),
                supported_features: features::ALL_BASELINE,
                asset_manifest_sha256: [0; 32],
            })
            .encode(1)
            .expect("encode hello");
            let _ = world
                .handshake
                .handle_client_hello(conn, Some(p), &hello, false);
            world.register_player(
                p,
                format!("Agent-{i}"),
                Vec3 {
                    x: 0.0,
                    y: 80.0,
                    z: 0.0,
                },
            );
            assert!(world.handshake.should_send_scp_payloads(p));
        }

        // Advance Lobby countdown into ActiveRound
        for _ in 0..10 {
            let _ = world.tick(&HeadlessLos { clear: true });
        }
        assert_eq!(world.phase, RoundPhase::ActiveRound);

        // Trigger Alpha Warhead and detonate
        world
            .facility
            .warhead
            .handle_action(WarheadAction::Arm)
            .expect("arm");
        world.facility.warhead.default_countdown_ticks = 5;
        world
            .facility
            .warhead
            .handle_action(WarheadAction::StartDetonation)
            .expect("detonate");

        for _ in 0..5 {
            let _ = world.tick(&HeadlessLos { clear: true });
        }
        assert_eq!(world.facility.warhead.status, WarheadStatus::Detonated);

        // Drop players or kill remaining to trigger RoundEnding -> Lobby cleanup
        let _ = world.end_round(RoundWinner::Foundation);
        assert_eq!(world.phase, RoundPhase::RoundEnding);
        for _ in 0..10 {
            let _ = world.tick(&HeadlessLos { clear: true });
        }
        assert_eq!(world.phase, RoundPhase::Lobby);
        assert_eq!(world.facility.warhead.status, WarheadStatus::Idle);
    }
}
