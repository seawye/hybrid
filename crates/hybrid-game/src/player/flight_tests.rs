//! Flight changes in real packet callbacks, including mode changes ending where they began.
use super::{GameData, GameMode, PlayContext, PlayerInventory, TestLevel, Vec3, actor};
use crate::hooks::{Event, EventKind, GameHooks, LentConnection, LentPlay};
use crate::player::chat::ChatSettings;
use crate::player::connection::{ChatContext, Connection, PlayerState};
use crate::player::movement::MoveContext;
use crate::player::{Body, NoSink};
use hybrid_protocol::packets::play::serverbound::{
    MoveFlags, MovePlayerRot, PlayerAbilitiesServerbound,
};
use hybrid_protocol::sets::ServerboundPlay;
use hybrid_protocol::{Decode, Packet, Reader, packets::play::clientbound::PlayerAbilities};
use hybrid_protocol::{Inbound, inbound_queue};
use std::sync::Arc;

fn packet(hooks: &dyn GameHooks, packet: ServerboundPlay, flying: bool) -> (bool, bool, bool) {
    let settings = ChatSettings::default();
    let (tx, inbound) = inbound_queue(8);
    let mut conn = Connection::new(
        Arc::new(NoSink),
        inbound,
        Vec3::ZERO,
        true,
        true,
        &settings,
        Arc::default(),
    );
    conn.movement.mark_client_loaded();
    assert!(tx.try_send(Inbound { seq: 0, packet }));
    let mut state = PlayerState {
        body: Body {
            pos: Vec3::ZERO,
            velocity: Vec3::ZERO,
            y_rot: 0.0,
            x_rot: 0.0,
            on_ground: true,
            horizontal_collision: false,
            fall_flying: false,
        },
        shift_key_down: false,
        sprinting: false,
        client: None,
        respawn: false,
        flying,
    };
    let rules = <hybrid_config::WorldRules as hybrid_config::RuleSet>::for_profile(
        hybrid_config::Profile::Vanilla,
    )
    .movement;
    let mut world = crate::level::tests::flat_level();
    let mode = GameMode::Survival;
    let id = crate::block::spawner_tests::add_player(&mut world, Vec3::ZERO, mode);
    let mut level = TestLevel {
        world: Some(Box::new(world)),
        ..TestLevel::default()
    };
    let mut survival = crate::survival::Survival::default();
    survival.abilities.mayfly = true;
    survival.flying = flying;
    let mut actor = actor(None, mode);
    actor.entity = Some(id);
    actor.abilities = survival.abilities;
    let mut play = PlayContext {
        hooks,
        survival: Some(&mut survival),
        recipe_book: None,
        level: &mut level,
        inventory: &mut PlayerInventory::default(),
        actor,
        data: &GameData::default(),
        spawn_protected: &|_| false,
        drops: &mut Vec::new(),
        swings: &mut Vec::new(),
        stats: None,
        advancements: None,
        connection: Some(LentConnection::new(&conn, flying)),
        moved: Vec::new(),
    };
    let chat = ChatContext {
        uuid: 1,
        name: "Pilot",
        settings: &settings,
    };
    conn.handle_packets(&mut state, MoveContext::new(&rules), chat, &mut play, 8);
    (state.flying, play.actor.abilities.mayfly, survival.flying)
}

#[test]
fn flight_survival_after_spectator_in_same_callback() {
    struct Modes(super::Sink);
    impl GameHooks for Modes {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::PlayerMove
        }
        fn event_play(&self, play: &mut dyn LentPlay, _: &mut Event) {
            assert!(play.set_game_mode(GameMode::Spectator, &self.0, &mut || {}));
            assert!(play.set_game_mode(GameMode::Survival, &self.0, &mut || {}));
        }
    }
    let turn = ServerboundPlay::MovePlayerRot(MovePlayerRot {
        y_rot: 45.0,
        x_rot: 0.0,
        flags: MoveFlags {
            on_ground: true,
            horizontal_collision: false,
        },
    });
    let modes = Modes(super::Sink::default());
    assert_eq!(packet(&modes, turn, true), (false, false, false));
    let flags: Vec<_> = modes
        .0
        .0
        .lock()
        .unwrap()
        .iter()
        .filter_map(|body| {
            let mut reader = Reader::new(body);
            (reader.varint().ok()? == PlayerAbilities::ID)
                .then(|| PlayerAbilities::decode(&mut reader).unwrap().flags)
        })
        .collect();
    assert_eq!(flags, [7, 7, 0, 0]);
}

#[test]
fn flight_toggle_updates_survival_and_packet_state_together() {
    let toggle = ServerboundPlay::PlayerAbilities(PlayerAbilitiesServerbound { flags: 2 });
    assert_eq!(
        packet(&crate::hooks::NoHooks, toggle, false),
        (true, true, true)
    );
}

#[test]
fn flight_toggle_cannot_restore_permission_revoked_in_callback() {
    struct Revoke(bool);
    impl GameHooks for Revoke {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::PlayerToggleFlight
        }
        fn event_play(&self, play: &mut dyn LentPlay, event: &mut Event) {
            assert!(play.set_flight(false, false));
            event.cancelled = self.0;
        }
    }
    for cancelled in [true, false] {
        let toggle = ServerboundPlay::PlayerAbilities(PlayerAbilitiesServerbound { flags: 2 });
        assert_eq!(
            packet(&Revoke(cancelled), toggle, false),
            (false, false, false)
        );
    }
}
