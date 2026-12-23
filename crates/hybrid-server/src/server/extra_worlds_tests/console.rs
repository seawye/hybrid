use super::*;

/// Vanilla runs console input after the levels ticked (`tickConnection`): the tick ends with the
/// rain time `weather rain` gave, the weather cycle counts it down only from the next tick on.
#[test]
fn console_commands_run_after_the_worlds_ticked() {
    let (dir, mut server) = start("console-after-worlds", "");
    server.step_once();
    server.handle().console("weather rain 100".to_owned());
    server.step_once();
    let rain_time = |server: &Server| server.global.world.level.values().weather().rain_time;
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
                let time = world.level.map_or(-1, hybrid_game::level::Level::game_time);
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
            _: &hybrid_game::hooks::DamageReductions,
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

/// A second hit within the cool-down that is no stronger does nothing: plugins hear of the first
/// and of a stronger one only (Paper's `EntityDamageEvent` comes after `hurtServer`'s check).
#[test]
fn a_hit_within_the_cooldown_fires_no_damage_event() {
    use hybrid_game::hooks::{DamageWorld, EventKind, GameHooks};

    #[derive(Default)]
    struct Listener(Mutex<Vec<f32>>);

    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntityDamage
        }

        fn entity_damage(
            &self,
            _: DamageWorld<'_>,
            _: u128,
            _: &str,
            _: &str,
            amount: f32,
            _: &hybrid_game::hooks::DamageReductions,
            _: Option<u128>,
            _: Option<u128>,
        ) -> Option<f32> {
            self.0.lock().unwrap().push(amount);
            Some(amount)
        }
    }

    let (dir, mut server) = start("damage-cooldown", "");
    let uuid = 0x1235;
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
    for amount in [2, 2, 1, 3] {
        server
            .handle()
            .console(format!("damage Traveller {amount}"));
    }
    server.step_once();
    server.step_once();
    assert_eq!(*listener.0.lock().unwrap(), [2.0, 3.0]);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A console command's world while its `ServerCommandEvent` fires: the event's plugin calls on
/// the server thread, which owns every world for the command, reach it at once instead of
/// being refused as a world in use (Paper's listeners read the players of every world).
#[test]
fn a_console_commands_world_answers_the_plugin_calls_of_its_event() {
    use hybrid_command_exec::WorldPorts;
    use hybrid_handover::Refused;
    use hybrid_plugin_host::Handover;

    let (dir, mut server) = start("console-event-world", "");
    server.step_once();
    let services = server.services();
    let global = server.global.clone();
    // The world's plugin slot, which only exists with plugins: its hooks own it.
    let _hooks = crate::plugins::world_hooks(&global, WorldId(0));
    let Worlds::Sequential(worlds) = &mut server.worlds else {
        unreachable!("sequential test server")
    };
    let owned = crate::plugins::own_worlds(&global, worlds.iter().flatten());
    let overworld = worlds[0].as_mut().expect("the overworld is loaded");
    assert_eq!(
        services.with_world(0, false, &mut |_, _| {}),
        Err(Refused::Reentrant),
        "the command has the world"
    );
    let mut answered = None;
    overworld.idle(&mut |_| {
        answered = Some(services.with_world(0, true, &mut |_, whole| assert!(whole)));
    });
    assert_eq!(answered, Some(Ok(())));
    drop(owned);
    server.step_once();
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// #473: RCON gets the output of commands that find a player in another dimension or run
/// there (`execute in`, `execute as ... at @s`), in both tick modes: like Vanilla, console
/// input runs between the ticks with every level at hand.
#[test]
fn rcon_sees_commands_in_other_dimensions() {
    for (name, toml) in [
        ("rcon-sequential", ""),
        (
            "rcon-parallel",
            "[performance.tick]\nparallel-dimensions = true\n",
        ),
    ] {
        let (dir, mut server) = start(name, toml);
        let rcon = |server: &mut Server, line: &str| {
            let out = Arc::new(Mutex::new(None));
            let sink = Arc::clone(&out);
            server.run_remote_command(
                line.to_owned(),
                crate::commands::RconOutput::new("127.0.0.1:25575".to_owned(), 0),
                Box::new(move |text| *sink.lock().unwrap() = Some(text)),
            );
            let text = out.lock().unwrap().take();
            text.unwrap_or_else(|| panic!("{name}: `{line}` answered at once"))
        };
        let uuid = 0x4730;
        let _inbound = server.join_unread("Traveller", uuid, None, 2);
        for _ in 0..3 {
            server.step_once();
        }
        let tp = rcon(
            &mut server,
            "execute in minecraft:the_nether run tp Traveller 0 100 0",
        );
        assert!(tp.contains("commands.teleport.success"), "{name}: {tp}");
        let nether = WorldId(1);
        let deadline = Instant::now() + WAIT;
        let mut got = String::new();
        while Instant::now() < deadline {
            server.step_once();
            got = rcon(&mut server, "data get entity Traveller Pos");
            if server.world_of(uuid) == Some(nether) && got.contains("commands.data.entity.query") {
                break;
            }
        }
        assert!(got.contains("commands.data.entity.query"), "{name}: {got}");
        let found = rcon(
            &mut server,
            "execute in minecraft:the_nether if entity @a[name=Traveller,distance=0..]",
        );
        assert!(
            found.contains("commands.execute.conditional.pass"),
            "{name}: {found}"
        );
        let missing = rcon(
            &mut server,
            "execute in minecraft:overworld if entity @a[name=Traveller,distance=0..]",
        );
        assert!(
            missing.contains("commands.execute.conditional.fail"),
            "{name}: {missing}"
        );
        let at = rcon(
            &mut server,
            "execute as Traveller at @s run data get entity @s Pos",
        );
        assert!(at.contains("commands.data.entity.query"), "{name}: {at}");
        let dimension = rcon(
            &mut server,
            "execute if data entity Traveller {Dimension:\"minecraft:the_nether\"}",
        );
        assert!(
            dimension.contains("commands.execute.conditional.pass"),
            "{name}: {dimension}"
        );
        server.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }
}

/// `hybrid.commands` 1.9: a plugin's line for a remote console and its own text join that
/// client's answer. A plugin built before 1.9 sends the shorter sender record, whose line runs
/// as the console whatever comes after the record.
#[test]
fn plugin_commands_answer_the_remote_console() {
    use crate::plugins::PluginWorld;
    use hybrid_abi::commands::{Sender, sender};
    use hybrid_plugin_host::GlobalWorlds;
    use hybrid_plugin_host::api::{CommandsGlobal, CommandsWrite};

    let (dir, mut server) = start("plugin-answers", "");
    let answers = Arc::clone(&server.global.systems.answers);
    let output = || {
        let address = "127.0.0.1:25575".to_owned();
        let out = Arc::new(crate::commands::RconOutput::new(address, answers.new_id()));
        answers.start(&out);
        out
    };
    let (out, other) = (output(), output());
    let services = server.services();
    let frame = server.frame.clone();
    let mut worlds = lent::LentWorlds::new(&mut server);
    worlds.lend();
    let mut world = PluginWorld(worlds.world(0).unwrap(), &*frame);
    let mut from = Sender {
        size: std::mem::offset_of!(Sender, answer).try_into().unwrap(),
        kind: sender::CONSOLE,
        entity: Uuid::from_u128(0),
        world: hybrid_abi::WorldHandle::NONE,
        pos: hybrid_abi::Vec3 {
            x: 0.,
            y: 0.,
            z: 0.,
        },
        answer: out.id(),
    };
    let line = "time query gametime";
    let ran = world.run(from.world, &from, line).unwrap();
    assert_eq!((ran.successes, out.text()), (1, String::new()));
    from.size = hybrid_abi::size_of::<Sender>();
    let ran = world.run(from.world, &from, line).unwrap();
    assert_eq!(ran.successes, 1);
    assert!(out.text().contains("commands.time.query"), "{}", out.text());
    let caller = Caller::server();
    services.answer(&caller, out.id(), "Done\n").unwrap();
    assert!(out.text().ends_with("Done\n"), "{}", out.text());
    answers.finish(&out);
    assert!(services.answer(&caller, out.id(), "late\n").is_err());
    assert_eq!(other.text(), "");
    drop(worlds);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
