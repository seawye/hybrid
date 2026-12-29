//! Unified `hybrid-plugin` entrypoint wiring all `scp-*` subsystems to live server events,
//! commands, 20 TPS scheduler ticks, world/entity/player mutations, and `scp:*` channels.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use hybrid_plugin::abi::events::interact;
use hybrid_plugin::abi::game_mode;
use hybrid_plugin::prelude::*;
use hybrid_plugin::{Concurrent, ConcurrentPlugin, Damage, Invocation, network, scheduler};
use scp_admin::{
    AuditLogger, exec_facility_blackout, exec_forceclass_cmd, exec_round_cmd, exec_warhead_cmd,
    parse_role_name, parse_scp_kind_role, parse_zone_name, perms as admin_perms,
    register_permissions,
};
use scp_comms::{can_hear_by_role, compute_voice_gain};
use scp_core::{
    ConfigurationGateway, GameEffect, HandshakeAction, HandshakeConfig, HybridConfigurationGateway,
    RoundConfig, SCP_CORE_SERVICE, SERVICE_NAME, SERVICE_VERSION, ScpGameWorld,
};
use scp_entities::{HybridWorldLos, LosChecker, Scp096Phase};
use scp_items::{Scp018Orb, build_item_stack, item_max_range, use_item};
use scp_protocol::{
    CommsMsg, EntityMsg, FacilityMsg, ItemsMsg, RoleId, RoundPhase, ScpItemKind, ScpPacket,
    channels,
};
use scp_roles::{are_hostile, profile_for, uuid_from_bytes};

struct RuntimeState {
    world: Mutex<ScpGameWorld>,
    audit: Mutex<AuditLogger>,
    gateway: HybridConfigurationGateway,
    god_players: Mutex<BTreeSet<u128>>,
    noclip_players: Mutex<BTreeSet<u128>>,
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
        let round_cfg = parse_round_config(config);
        let hs_cfg = parse_handshake_config(config);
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
        load.config_channel(channels::HANDSHAKE)?;
        register_permissions(load)?;

        register_config_handshake_handlers(load, &rt)?;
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

fn parse_round_config(cfg: hybrid_plugin::Config) -> RoundConfig {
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

fn parse_handshake_config(cfg: hybrid_plugin::Config) -> HandshakeConfig {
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

fn register_config_handshake_handlers(
    load: &mut Load<ScpBundlePlugin, Concurrent>,
    rt: &Arc<RuntimeState>,
) -> Result<()> {
    let rt_start = Arc::clone(rt);
    load.on::<event::ConfigStart>().handle(move |_, _ctx, e| {
        let conn = e.connection();
        let player = e.player();
        let bound = (!player.is_nil()).then_some(player);
        let _ = network::hold_configuration(conn);
        let actions = {
            let mut w = rt_start.lock_world();
            let tick = w.global_tick;
            w.handshake
                .begin_configuration_with_player(conn, bound, tick)
        };
        dispatch_handshake_actions(&rt_start, &actions);
        Ok(())
    })?;

    let rt_msg = Arc::clone(rt);
    load.on::<event::ConfigPluginMessage>()
        .handle(move |_, _ctx, e| {
            if e.channel() != channels::HANDSHAKE {
                return Ok(());
            }
            let conn = e.connection();
            let player = e.player();
            let bound = (!player.is_nil()).then_some(player);
            let (init_actions, actions) = {
                let mut w = rt_msg.lock_world();
                let init = if w.handshake.by_connection.contains_key(&conn) {
                    Vec::new()
                } else {
                    let tick = w.global_tick;
                    w.handshake
                        .begin_configuration_with_player(conn, bound, tick)
                };
                let resp = w.handshake.on_client_hello(conn, bound, e.data(), false);
                (init, resp)
            };
            if !init_actions.is_empty() {
                let _ = network::hold_configuration(conn);
                dispatch_handshake_actions(&rt_msg, &init_actions);
            }
            dispatch_handshake_actions(&rt_msg, &actions);
            Ok(())
        })?;
    Ok(())
}

fn dispatch_handshake_actions(rt: &RuntimeState, actions: &[HandshakeAction]) {
    let gw = &rt.gateway;
    let mut evict_conns = Vec::new();
    for action in actions {
        match action {
            HandshakeAction::SendConfigPacket(conn, bytes) => {
                if gw.send_configuration_packet(*conn, bytes).is_err() {
                    evict_conns.push(*conn);
                }
            }
            HandshakeAction::ReleaseConfigHold(conn) => {
                if gw.release_configuration(*conn).is_err() {
                    evict_conns.push(*conn);
                }
            }
            HandshakeAction::DisconnectConfig(conn, reason) => {
                let _ = gw.disconnect_configuration(*conn, reason);
                evict_conns.push(*conn);
            }
            HandshakeAction::SendPlayPacket(uuid, bytes) => {
                let _ = Player::new(*uuid).plugin_message(channels::HANDSHAKE, bytes);
            }
            HandshakeAction::DisconnectPlay(uuid, reason) => {
                let _ = Player::new(*uuid).kick(Text::plain(reason));
            }
        }
    }
    if !evict_conns.is_empty() {
        let mut w = rt.lock_world();
        for conn in evict_conns {
            w.handshake.remove_connection(conn);
        }
    }
}

fn register_event_handlers(
    load: &mut Load<ScpBundlePlugin, Concurrent>,
    rt: &Arc<RuntimeState>,
) -> Result<()> {
    register_lifecycle_and_move_events(load, rt)?;
    register_comms_and_combat_events(load, rt)?;
    register_interaction_events(load, rt)?;
    Ok(())
}

fn register_lifecycle_and_move_events(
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
        dispatch_handshake_actions(&rt_join, &actions);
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
        let world = &mut *w;
        if let Some(rec) = world.players.get_mut(&uuid.to_u128()) {
            if rec.role_state.role == RoleId::Scp173
                && world.entities.scp173.as_ref().is_some_and(|s| s.observed)
            {
                e.cancel();
                return Ok(());
            }
            if rec.role_state.role == RoleId::Scp096
                && world
                    .entities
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
                && let Some(s939) = &mut world.entities.scp939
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
            if let Some(rec) = w.players.get_mut(&e.player().to_u128()) {
                rec.role_state.sprinting = e.on() && rec.role_state.stamina > 0.0;
            }
            Ok(())
        })?;
    Ok(())
}

fn register_comms_and_combat_events(
    load: &mut Load<ScpBundlePlugin, Concurrent>,
    rt: &Arc<RuntimeState>,
) -> Result<()> {
    let rt_chat = Arc::clone(rt);
    load.on::<event::PlayerChat>().handle(move |_, _ctx, e| {
        let sender = e.player();
        let (phase, sender_role, roles) = {
            let w = rt_chat.lock_world();
            let s_role = w
                .players
                .get(&sender.to_u128())
                .map_or(RoleId::Spectator, |p| p.role_state.role);
            let map: std::collections::BTreeMap<u128, RoleId> = w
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
                let r_role = roles
                    .get(&recv_uuid.to_u128())
                    .copied()
                    .unwrap_or(RoleId::Spectator);
                if !can_hear_by_role(phase, sender_role, r_role) {
                    *slot = 0;
                }
            }
        }
        Ok(())
    })?;

    let rt_voice = Arc::clone(rt);
    load.on::<event::VoiceSpeak>().handle(move |_, _ctx, e| {
        let speaker = e.player();
        let whispering = e.whispering();
        let allowed = {
            let mut w = rt_voice.lock_world();
            can_voice_speak(&mut w, speaker, whispering)
        };
        if !allowed {
            e.cancel();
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
            .contains(&victim.to_u128())
        {
            e.cancel();
            return Ok(());
        }
        let w = rt_dmg.lock_world();
        if w.handshake.status_of_player(victim) == scp_core::HandshakeStatus::PendingLimbo {
            e.cancel();
            return Ok(());
        }
        if !attacker.is_nil()
            && let (Some(att), Some(vic)) = (
                w.players.get(&attacker.to_u128()),
                w.players.get(&victim.to_u128()),
            )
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
    Ok(())
}

fn register_interaction_events(
    load: &mut Load<ScpBundlePlugin, Concurrent>,
    rt: &Arc<RuntimeState>,
) -> Result<()> {
    let rt_interact = Arc::clone(rt);
    load.on::<event::PlayerInteract>()
        .handle(move |_, ctx, e| {
            handle_player_interact(&rt_interact, ctx, e);
            Ok(())
        })?;

    let rt_attack = Arc::clone(rt);
    load.on::<event::PlayerAttackEntity>()
        .handle(move |_, ctx, e| {
            handle_player_attack_entity(&rt_attack, ctx, e);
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

fn handle_player_interact(
    rt: &Arc<RuntimeState>,
    ctx: &Ctx<'_>,
    e: &hybrid_plugin::event::InteractEvent<'_>,
) {
    let player = e.player();
    if e.action() == interact::USE_ON_BLOCK {
        let pos = e.pos();
        let door_hit = {
            let mut w = rt.lock_world();
            let door_pos = if w.facility.doors.contains_key(&(pos.x, pos.y, pos.z)) {
                Some(pos)
            } else {
                let lower = BlockPos {
                    x: pos.x,
                    y: pos.y - 1,
                    z: pos.z,
                };
                w.facility
                    .doors
                    .contains_key(&(lower.x, lower.y, lower.z))
                    .then_some(lower)
            };
            door_pos.map(|dp| {
                let eff = w.handle_door_interact(player, dp);
                let seq = w.alloc_seq();
                (eff, seq, w.world_handle)
            })
        };
        if let Some((effects, seq, handle)) = door_hit {
            apply_effects(rt, Some(ctx), handle, effects, seq);
            return;
        }
    }
    if matches!(e.action(), interact::USE_ITEM | interact::USE_ON_BLOCK) {
        let scp_ability_effects = {
            let mut w = rt.lock_world();
            try_trigger_scp_ability(&mut w, player)
        };
        if let Some((effects, seq, handle)) = scp_ability_effects {
            apply_effects(rt, Some(ctx), handle, effects, seq);
            return;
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
            let mut w = rt.lock_world();
            let eff = apply_item_use(&mut w, None, player, item_kind, None, false);
            let seq = w.alloc_seq();
            (eff, seq, w.world_handle)
        };
        if !effects.is_empty() {
            apply_effects(rt, Some(ctx), handle, effects, seq);
        }
    }
}

fn try_trigger_scp_ability(
    w: &mut ScpGameWorld,
    player: Uuid,
) -> Option<(Vec<GameEffect>, u32, WorldHandle)> {
    let rec = w.players.get(&player.to_u128())?;
    let role = rec.role_state.role;
    let pos = rec.pos;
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
                .find(|c| !c.resurrected && scp_entities::dist_sq(c.pos, pos) <= 3.5 * 3.5)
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
}

fn handle_player_attack_entity(
    rt: &Arc<RuntimeState>,
    ctx: &Ctx<'_>,
    e: &mut hybrid_plugin::event::InteractEntityEvent<'_>,
) {
    let attacker = e.player();
    let victim = e.entity();
    let (effects, seq, handle, cancel) = {
        let mut w = rt.lock_world();
        let att_role = w
            .players
            .get(&attacker.to_u128())
            .map_or(RoleId::Spectator, |p| p.role_state.role);
        let vic_pos = w.players.get(&victim.to_u128()).map(|p| p.pos);
        let vic_is_human = w
            .players
            .get(&victim.to_u128())
            .is_some_and(|p| p.role_state.role != RoleId::Spectator && !p.role_state.role.is_scp());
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
                    let world = &mut *w;
                    let pd_center = world.entities.pocket_dimension.center;
                    let world_handle = world.world_handle;
                    if let Some(s106) = &mut world.entities.scp106
                        && let Ok(dmg) = s106.try_corrode_capture(
                            victim,
                            vpos,
                            &mut world.entities.pocket_dimension,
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
        apply_effects(rt, Some(ctx), handle, effects, seq);
    }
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

    let (pending_effects, seq, handle) = match packet {
        ScpPacket::Handshake(_) => {
            let actions = {
                let mut w = rt.lock_world();
                let conn = w
                    .handshake
                    .uuid_to_connection
                    .get(&player.to_u128())
                    .copied()
                    .unwrap_or(1);
                w.handshake.on_client_hello(conn, Some(player), data, true)
            };
            dispatch_handshake_actions(rt, &actions);
            return;
        }
        ScpPacket::Entity(EntityMsg::BlinkReport { blinking, .. }) => {
            let mut w = rt.lock_world();
            let tick = w.global_tick;
            if let Some(b) = w.entities.viewer_blinks.get_mut(&player.to_u128()) {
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
            let eff = w.handle_door_interact(player, BlockPos { x, y, z });
            let seq = w.alloc_seq();
            (eff, seq, w.world_handle)
        }
        ScpPacket::Facility(FacilityMsg::IntercomAction { active }) => {
            let mut w = rt.lock_world();
            let eff = w.handle_intercom_action(player, active);
            let seq = w.alloc_seq();
            (eff, seq, w.world_handle)
        }
        ScpPacket::Facility(FacilityMsg::WarheadSwitch { action }) => {
            let mut w = rt.lock_world();
            let mut eff = Vec::new();
            if w.facility.warhead.handle_action(action).is_ok() {
                let msg = w.facility.warhead.to_wire();
                eff.push(GameEffect::BroadcastPacket(ScpPacket::Facility(msg)));
            }
            let seq = w.alloc_seq();
            (eff, seq, w.world_handle)
        }
        ScpPacket::Comms(CommsMsg::RadioControl {
            power,
            channel,
            ptt_mode,
        }) => {
            let mut w = rt.lock_world();
            let eff = w.handle_radio_control(player, power, channel, ptt_mode);
            let seq = w.alloc_seq();
            (eff, seq, w.world_handle)
        }
        ScpPacket::Items(ItemsMsg::UseScpItem {
            item_kind,
            target_entity,
            ..
        }) => {
            let target_is_god = target_entity.is_some_and(|bytes| {
                let target_id = uuid_from_bytes(bytes).to_u128();
                rt.god_players
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .contains(&target_id)
            });
            let handle = rt.lock_world().world_handle;
            let (eff, seq) = if handle.index == WorldHandle::NONE.index {
                let mut w = rt.lock_world();
                let eff = apply_item_use(
                    &mut w,
                    None,
                    player,
                    item_kind,
                    target_entity,
                    target_is_god,
                );
                let seq = w.alloc_seq();
                (eff, seq)
            } else {
                let world_mut = ctx.world(handle);
                let los = HybridWorldLos::new(&world_mut);
                let mut w = rt.lock_world();
                let eff = apply_item_use(
                    &mut w,
                    Some(&los),
                    player,
                    item_kind,
                    target_entity,
                    target_is_god,
                );
                let seq = w.alloc_seq();
                (eff, seq)
            };
            (eff, seq, handle)
        }
        _ => return,
    };

    if !pending_effects.is_empty() {
        apply_effects(rt, Some(ctx), handle, pending_effects, seq);
    }
}

fn can_voice_speak(w: &mut ScpGameWorld, speaker: Uuid, whispering: bool) -> bool {
    if w.handshake.status_of_player(speaker) == scp_core::HandshakeStatus::PendingLimbo {
        return false;
    }
    let s_key = speaker.to_u128();
    let Some(s_rec) = w.players.get(&s_key) else {
        return false;
    };
    let s_role = s_rec.role_state.role;
    let s_pos = s_rec.pos;
    let s_radio = w.comms.radios.get(&s_key);

    if s_role != RoleId::Spectator
        && !s_role.is_scp()
        && w.phase == RoundPhase::ActiveRound
        && let Some(s939) = &mut w.entities.scp939
    {
        s939.record_sound(s_pos, if whispering { 0.3 } else { 0.9 }, 1);
    }

    let max_whisper = scp_comms::PROXIMITY_VOICE_RADIUS * 0.5;
    w.players.iter().any(|(&r_key, r_rec)| {
        if r_key == s_key {
            return false;
        }
        let r_radio = w.comms.radios.get(&r_key);
        let gain = compute_voice_gain(
            w.phase,
            (speaker, s_role, s_pos),
            (r_rec.uuid, r_rec.role_state.role, r_rec.pos),
            s_radio,
            r_radio,
            &w.facility,
        );
        if gain <= 0.0 {
            return false;
        }
        if whispering && s_role != RoleId::Spectator {
            let via_intercom = w
                .facility
                .intercom
                .active_speaker
                .as_ref()
                .is_some_and(|(id, _)| scp_roles::uuid_eq(*id, speaker));
            let via_radio = s_radio.is_some_and(|sr| {
                sr.has_radio
                    && sr.powered
                    && sr.transmitting
                    && r_radio
                        .is_some_and(|rr| rr.has_radio && rr.powered && rr.channel == sr.channel)
            });
            return via_intercom
                || via_radio
                || scp_entities::dist_sq(s_pos, r_rec.pos) <= max_whisper * max_whisper;
        }
        true
    })
}

fn apply_item_use(
    w: &mut ScpGameWorld,
    los: Option<&dyn LosChecker>,
    player: Uuid,
    item_kind: ScpItemKind,
    target_entity: Option<[u8; 16]>,
    target_is_god: bool,
) -> Vec<GameEffect> {
    let mut effects = Vec::new();
    let key = player.to_u128();
    if w.handshake.status_of_player(player) == scp_core::HandshakeStatus::PendingLimbo {
        return effects;
    }
    let (shooter_role, shooter_pos) = {
        let Some(rec) = w.players.get(&key) else {
            return effects;
        };
        (rec.role_state.role, rec.pos)
    };
    if shooter_role == RoleId::Spectator || shooter_role.is_scp() {
        return effects;
    }
    let out = {
        let Some(rec) = w.players.get_mut(&key) else {
            return effects;
        };
        let Ok(out) = use_item(&mut rec.effects, item_kind, false) else {
            return effects;
        };
        if out.hp_delta != 0.0 {
            rec.role_state.hp =
                (rec.role_state.hp + out.hp_delta).clamp(0.0, rec.role_state.max_hp);
        }
        if out.stamina_delta > 0.0 {
            rec.role_state.stamina =
                (rec.role_state.stamina + out.stamina_delta).min(rec.role_state.stamina_max);
        }
        out
    };
    effects.push(GameEffect::SendPacket {
        to: player,
        packet: ScpPacket::Items(out.result_msg),
    });
    if out.spawn_scp018 {
        w.scp018_orbs.push(Scp018Orb {
            id: w.global_tick,
            owner: player,
            pos: [shooter_pos.x, shooter_pos.y + 1.4, shooter_pos.z],
            vel: [8.0, 2.0, 8.0],
            speed: 12.0,
            bounces: 0,
            ttl_ticks: 200,
        });
    }
    if matches!(
        item_kind,
        ScpItemKind::Com15
            | ScpItemKind::Fsp9
            | ScpItemKind::Crossvec
            | ScpItemKind::E11Sr
            | ScpItemKind::Logicer
    ) && let Some(s939) = &mut w.entities.scp939
    {
        s939.record_sound(shooter_pos, 1.8, 2);
    }
    if let (Some(dmg), Some(target_bytes)) = (out.damage_hit, target_entity) {
        let target_uuid = uuid_from_bytes(target_bytes);
        let target_key = target_uuid.to_u128();
        if target_key != key
            && !target_is_god
            && let Some(target_rec) = w.players.get(&target_key)
            && target_rec.role_state.role != RoleId::Spectator
            && are_hostile(
                profile_for(shooter_role).faction,
                profile_for(target_rec.role_state.role).faction,
            )
            && let Some(max_range) = item_max_range(item_kind)
            && scp_entities::dist_sq(shooter_pos, target_rec.pos) <= max_range * max_range
        {
            let shooter_eye = Vec3 {
                x: shooter_pos.x,
                y: shooter_pos.y + 1.62,
                z: shooter_pos.z,
            };
            let target_eye = Vec3 {
                x: target_rec.pos.x,
                y: target_rec.pos.y + 1.2,
                z: target_rec.pos.z,
            };
            let los_ok = los.is_none_or(|l| l.has_line_of_sight(shooter_eye, target_eye, player));
            if los_ok {
                effects.push(GameEffect::DamagePlayer {
                    victim: target_uuid,
                    amount: dmg,
                    reason: format!("{item_kind:?}"),
                });
            }
        }
    }
    effects
}

fn register_admin_commands(
    load: &mut Load<ScpBundlePlugin, Concurrent>,
    rt: &Arc<RuntimeState>,
) -> Result<()> {
    register_round_and_role_commands(load, rt)?;
    register_facility_and_admin_commands(load, rt)?;
    Ok(())
}

fn register_round_and_role_commands(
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
    Ok(())
}

fn register_facility_and_admin_commands(
    load: &mut Load<ScpBundlePlugin, Concurrent>,
    rt: &Arc<RuntimeState>,
) -> Result<()> {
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
                    let key = player.uuid().to_u128();
                    let mode = inv.string("mode").unwrap_or_default().to_ascii_lowercase();
                    let actor = sender_name(inv);
                    let reply = match mode.as_str() {
                        "heal" => {
                            {
                                let mut w = rt_adm.lock_world();
                                if let Some(rec) = w.players.get_mut(&key) {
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
                            let on = if set.contains(&key) {
                                set.remove(&key);
                                false
                            } else {
                                set.insert(key);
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
                            let on = if set.contains(&key) {
                                set.remove(&key);
                                false
                            } else {
                                set.insert(key);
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
    let negotiated_peers: BTreeSet<u128> = {
        let w = rt.lock_world();
        w.players
            .values()
            .filter(|p| w.handshake.should_send_scp_payloads(p.uuid))
            .map(|p| p.uuid.to_u128())
            .collect()
    };

    for eff in effects {
        match eff {
            GameEffect::SendPacket { to, packet } => {
                let is_hs = matches!(packet, ScpPacket::Handshake(_));
                if (is_hs || negotiated_peers.contains(&to.to_u128()))
                    && let Ok(bytes) = packet.encode(seq)
                {
                    let _ = Player::new(to).plugin_message(packet.channel(), &bytes);
                }
            }
            GameEffect::BroadcastPacket(packet) => {
                if let Ok(bytes) = packet.encode(seq) {
                    let ch = packet.channel();
                    for &to_id in &negotiated_peers {
                        let _ = Player::new(Uuid::from_u128(to_id)).plugin_message(ch, &bytes);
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
            } => apply_assign_role(ctx, player, role, &spawn),
            GameEffect::Teleport { player, to } => {
                let _ = Player::new(player).move_to(&to);
            }
            GameEffect::KillPlayer {
                victim,
                killer,
                reason,
            } => {
                if rt
                    .god_players
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .contains(&victim.to_u128())
                {
                    continue;
                }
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
                if rt
                    .god_players
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .contains(&victim.to_u128())
                {
                    continue;
                }
                let mut died = false;
                {
                    let mut w = rt.lock_world();
                    if let Some(rec) = w.players.get_mut(&victim.to_u128()) {
                        if rec.role_state.role == RoleId::Spectator {
                            continue;
                        }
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
                    && world_handle.index != WorldHandle::NONE.index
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
            GameEffect::ReleaseConfigHold(conn) => {
                if rt.gateway.release_configuration(conn).is_err() {
                    rt.lock_world().handshake.remove_connection(conn);
                }
            }
            GameEffect::DisconnectConfig { connection, reason } => {
                let _ = rt.gateway.disconnect_configuration(connection, &reason);
                rt.lock_world().handshake.remove_connection(connection);
            }
            GameEffect::KickPlayer { player, reason } => {
                let _ = Player::new(player).kick(Text::plain(reason));
            }
        }
    }
}

fn apply_assign_role(ctx: Option<&Ctx<'_>>, player: Uuid, role: RoleId, spawn: &Location) {
    let p = Player::new(player);
    let _ = p.move_to(spawn);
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

        let empty = ItemStack::from_handle(hybrid_plugin::abi::item_stack::EMPTY);
        for slot_idx in 0..9 {
            let _ = pm.entity().set_slot(&format!("hotbar.{slot_idx}"), &empty);
        }
        for (idx, entry) in prof.loadout.iter().take(9).enumerate() {
            if let Ok(stack) = build_item_stack(entry.item, entry.count, entry.keycard_tier) {
                let slot_name = format!("hotbar.{idx}");
                let _ = pm.entity().set_slot(&slot_name, &stack);
            }
        }
    }
}

hybrid_plugin::export_plugin!(concurrent ScpBundlePlugin);

#[cfg(test)]
mod tests;
