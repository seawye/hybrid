use super::*;
use scp_core::RoundWinner;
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

#[test]
fn unauthorized_use_scp_item_deals_zero_damage() {
    let mut world = ScpGameWorld::default();
    let origin = Vec3 {
        x: 10.0,
        y: 16.0,
        z: 10.0,
    };
    let spectator = Uuid::from_u128(1);
    let scp = Uuid::from_u128(2);
    let mtf = Uuid::from_u128(3);
    let scientist = Uuid::from_u128(4);
    let class_d = Uuid::from_u128(5);

    for (id, name, role) in [
        (spectator, "Spec", RoleId::Spectator),
        (scp, "Scp173", RoleId::Scp173),
        (mtf, "Mtf", RoleId::MtfCaptain),
        (scientist, "Sci", RoleId::Scientist),
        (class_d, "ClassD", RoleId::ClassD),
    ] {
        world.register_player(id, name.to_owned(), origin);
        let _ = world.apply_role(id, role);
        if let Some(rec) = world.players.get_mut(&id.to_u128()) {
            rec.pos = origin;
        }
    }
    world.phase = RoundPhase::ActiveRound;

    let clear = HeadlessLos { clear: true };
    let blocked = HeadlessLos { clear: false };
    let has_damage = |eff: &[GameEffect]| {
        eff.iter()
            .any(|e| matches!(e, GameEffect::DamagePlayer { .. }))
    };

    // 1. Spectator, SCP, and unowned weapons/Micro-HID deal 0 damage
    for (shooter, item, target) in [
        (spectator, ScpItemKind::E11Sr, scp),
        (scp, ScpItemKind::MicroHid, mtf),
        (mtf, ScpItemKind::MicroHid, scp),
        (mtf, ScpItemKind::Logicer, scp),
    ] {
        assert!(!has_damage(&apply_item_use(
            &mut world,
            Some(&clear),
            shooter,
            item,
            Some(target.to_u128().to_be_bytes()),
            false,
        )));
    }

    // 2. Friendly target, god target, out-of-range, and blocked LOS deal 0 damage
    let cases = [
        (scientist, false, origin, &clear),
        (scp, true, origin, &clear),
        (
            class_d,
            false,
            Vec3 {
                x: 300.0,
                y: 16.0,
                z: 10.0,
            },
            &clear,
        ),
        (class_d, false, origin, &blocked),
    ];
    for (target, is_god, target_pos, los) in cases {
        if let Some(rec) = world.players.get_mut(&target.to_u128()) {
            rec.pos = target_pos;
        }
        assert!(!has_damage(&apply_item_use(
            &mut world,
            Some(los),
            mtf,
            ScpItemKind::E11Sr,
            Some(target.to_u128().to_be_bytes()),
            is_god,
        )));
        if let Some(rec) = world.players.get_mut(&mtf.to_u128()) {
            rec.effects.tick(500);
        }
    }

    // 3. Authorized hostile target in range with clear LOS deals expected damage
    let ok_eff = apply_item_use(
        &mut world,
        Some(&clear),
        mtf,
        ScpItemKind::E11Sr,
        Some(class_d.to_u128().to_be_bytes()),
        false,
    );
    assert!(has_damage(&ok_eff));

    // 4. God player immunity in apply_effects(DamagePlayer)
    let rt = Arc::new(RuntimeState {
        world: Mutex::new(world),
        audit: Mutex::new(AuditLogger::new(None)),
        gateway: HybridConfigurationGateway,
        god_players: Mutex::new(BTreeSet::from([class_d.to_u128()])),
        noclip_players: Mutex::new(BTreeSet::new()),
        build_rooms_on_enable: false,
        tick_task: Mutex::new(None),
    });
    apply_effects(&rt, None, WorldHandle::NONE, ok_eff, 1);
    let w_guard = rt.lock_world();
    assert_eq!(
        w_guard
            .players
            .get(&class_d.to_u128())
            .map(|p| p.role_state.hp),
        Some(100.0)
    );
}

#[test]
fn voice_speak_uses_compute_voice_gain_for_spectator_isolation_and_range() {
    let mut world = ScpGameWorld::default();
    let near_a = Uuid::from_u128(10);
    let near_b = Uuid::from_u128(11);
    let spec = Uuid::from_u128(12);
    let p_a = Vec3 {
        x: 0.0,
        y: 16.0,
        z: 0.0,
    };
    let p_b = Vec3 {
        x: 6.0,
        y: 16.0,
        z: 0.0,
    };
    world.register_player(near_a, "A".to_owned(), p_a);
    world.register_player(near_b, "B".to_owned(), p_b);
    world.register_player(spec, "Spec".to_owned(), p_a);
    world.phase = RoundPhase::ActiveRound;
    let _ = world.apply_role(near_a, RoleId::ClassD);
    let _ = world.apply_role(near_b, RoleId::Scientist);
    let _ = world.apply_role(spec, RoleId::Spectator);
    for (id, pos) in [(near_a, p_a), (near_b, p_b), (spec, p_a)] {
        if let Some(rec) = world.players.get_mut(&id.to_u128()) {
            rec.pos = pos;
        }
    }

    // Living player near another living player is audible
    assert!(can_voice_speak(&mut world, near_a, false));
    // Spectator alone among living players cannot speak into living voice
    assert!(!can_voice_speak(&mut world, spec, false));
    // Out-of-range living players cannot hear each other without radio/intercom
    // (move both near_b and the nearby spectator out of proximity range).
    for id in [near_b, spec] {
        if let Some(rec) = world.players.get_mut(&id.to_u128()) {
            rec.pos.x = 200.0;
        }
    }
    assert!(!can_voice_speak(&mut world, near_a, false));
}
