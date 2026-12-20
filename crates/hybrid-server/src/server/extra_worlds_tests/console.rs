use super::*;

/// Vanilla runs console input after the levels ticked (`tickConnection`): the tick ends with the
/// rain time `weather rain` gave, the weather cycle counts it down only from the next tick on.
#[test]
fn console_commands_run_after_the_worlds_ticked() {
    let (dir, mut server) = start("console-after-worlds", "");
    server.step_once();
    server.handle().console("weather rain 100".to_owned());
    server.step_once();
    let rain_time = |server: &Server| server.global.world.level.weather().rain_time;
    assert_eq!(
        rain_time(&server),
        100,
        "the weather cycle counted down in the command's tick"
    );
    server.step_once();
    assert_eq!(rain_time(&server), 99);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// #517: a console command that came in while the server started runs in the first tick, like
/// Vanilla's console input in its first tick: `tick freeze` typed at once stops the game from the
/// second tick on (the first already runs; it decided so when it began).
#[test]
fn console_input_from_the_start_runs_in_the_first_tick() {
    let (dir, mut server) = start("startup-console", "");
    let time = server.global.world.level.game_time();
    server.handle().console("tick freeze".to_owned());
    server.take_startup_messages();
    server.tick_server();
    assert!(server.global.ticking.tick_rate().is_frozen());
    server.tick_server();
    assert_eq!(
        server.global.world.level.game_time(),
        time + 1,
        "only the first tick runs"
    );
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A console hit comes after the tracker: as on Paper, the player's `PlayerVelocityEvent` fires
/// where the next tick's tracker sends the motion (`ServerEntity.sendChanges`), not with the hit.
#[test]
fn console_hit_fires_player_velocity_at_the_next_tracker() {
    use hybrid_game::gameplay_actions::{action, kind_of};
    use hybrid_game::hooks::{DamageWorld, Event, EventKind, GameHooks, HookWorld};

    #[derive(Default)]
    struct Listener(Mutex<(Vec<i64>, Vec<i64>)>);

    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntityDamage || kind == kind_of(action::PLAYER_VELOCITY)
        }

        fn event(&self, world: HookWorld<'_>, event: &mut Event) {
            if event.kind == kind_of(action::PLAYER_VELOCITY)
                && event.flags >> 24 == action::PLAYER_VELOCITY
            {
                let time = world
                    .level
                    .map_or(-1, hybrid_game::level::Level::game_time);
                self.0.lock().unwrap().1.push(time);
            }
        }

        fn entity_damage(
            &self,
            world: DamageWorld<'_>,
            _: u128,
            _: &str,
            _: &str,
            amount: f32,
            _: f32,
            _: Option<u128>,
            _: Option<u128>,
        ) -> Option<f32> {
            let time = world
                .read()
                .level
                .map_or(-1, hybrid_game::level::Level::game_time);
            self.0.lock().unwrap().0.push(time);
            Some(amount)
        }
    }

    let (dir, mut server) = start("console-velocity", "");
    let uuid = 0x1234;
    let _inbound = server.join_unread("Traveller", uuid, None, 2);
    server.step_until_held(WorldId(0), uuid);
    let listener = Arc::new(Listener::default());
    {
        let Worlds::Sequential(worlds) = &mut server.worlds else {
            unreachable!("sequential test server")
        };
        let level = worlds[0].as_mut().unwrap().level_mut();
        level.set_hooks(listener.clone());
        let id = level.entities.player_by_uuid(uuid).unwrap();
        let player = level.entities.player_mut(id).unwrap();
        player.connection.movement.mark_client_loaded();
    }
    server.handle().console("damage Traveller 2".to_owned());
    server.step_once();
    server.step_once();
    let (hurts, velocities) = std::mem::take(&mut *listener.0.lock().unwrap());
    assert!(!hurts.is_empty(), "the console hit hurt the player");
    let next: Vec<i64> = hurts.iter().map(|t| t + 1).collect();
    assert_eq!(velocities, next, "hit ticks {hurts:?}");
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
