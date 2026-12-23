use super::*;

#[test]
fn a_world_callback_in_sequential_mode_uses_a_waiting_world_at_once() {
    use crate::plugins::PluginWorld;
    use hybrid_abi::{BlockPos, blocks::set_mode};
    use hybrid_handover::Refused;
    use hybrid_plugin_host::Handover;
    use hybrid_plugin_host::api::{BlocksRead, BlocksWrite, ChunksWrite, Owned};

    let (dir, mut server) = start("idle-world", "[extra-worlds.arena]\ngenerator = \"void\"\n");
    server.step_once();
    let arena = server
        .global
        .world
        .dimensions
        .world("minecraft:arena")
        .expect("the arena is loaded");
    let services = server.services();
    let (global, frame) = (server.global.clone(), server.frame.clone());
    // The worlds' plugin slots, which only exist with plugins: their hooks own them.
    let _hooks: Vec<_> = (0..=arena.0)
        .map(|i| crate::plugins::world_hooks(&global, WorldId(i)))
        .collect();
    let pos = BlockPos { x: 3, y: 80, z: 5 };
    let stone = u32::from(hybrid_data::block::ids::STONE.default_state().0);
    let Worlds::Sequential(worlds) = &mut server.worlds else {
        unreachable!("sequential test server")
    };
    // As while the worlds tick: the server thread owns them all, so asking their owner (H)
    // is refused and only the direct way to a waiting world answers.
    let owned = crate::plugins::own_worlds(&global, worlds.iter().flatten());
    let mut read = None;
    {
        let (current, after) = worlds.split_first_mut().expect("the overworld");
        let current = current.as_mut().expect("the overworld is loaded");
        let others = crate::world::idle::IdleWorlds::new(&mut [], after);
        crate::world::idle::with_registered(&others, || {
            // The overworld's callback, its world held as the view of the step.
            let slot = crate::plugins::world_slot(&global, current.id()).expect("a slot");
            slot.handover
                .hold(&mut PluginWorld(current, &*frame), false, || {
                    let index = u32::from(arena.0);
                    services
                        .with_world(index, true, &mut |w, whole| {
                            assert!(whole, "a waiting world is whole");
                            let world = w.handle();
                            ChunksWrite::load(w, world, 0, 0).unwrap();
                            assert!(
                                BlocksWrite::set(w, world, pos, stone, set_mode::NO_PHYSICS)
                                    .unwrap()
                            );
                            // The world is the call's until it returns.
                            let again = services.with_world(index, false, &mut |_, _| {});
                            assert_eq!(again, Err(Refused::Reentrant));
                        })
                        .unwrap();
                    services
                        .with_world(index, false, &mut |w, _| {
                            read = Some(BlocksRead::get(w, w.handle(), pos).unwrap());
                        })
                        .unwrap();
                });
        });
    }
    drop(owned);
    assert_eq!(read, Some(stone));
    let w = worlds[arena.index()].as_mut().expect("the arena is loaded");
    let world = PluginWorld(w, &*frame);
    assert_eq!(BlocksRead::get(&world, world.handle(), pos).unwrap(), stone);
    server.step_once();
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A read from another thread into a world whose thread waits between ticks is served at
/// once: the slot wakes the owner with a world task (H), it does not wait for the next tick.
#[test]
fn a_read_of_a_world_waiting_between_ticks_is_served_within_a_millisecond() {
    use hybrid_plugin_host::Handover;

    let (dir, mut server) = start(
        "idle-thread",
        "[performance.tick]\nparallel-dimensions = true\n",
    );
    server.step_once();
    let services = server.services();
    let global = server.global.clone();
    let Worlds::Parallel(threads) = &server.worlds else {
        unreachable!("parallel test server")
    };
    // The worlds' plugin slots and their owners' wake-ups, which only exist with plugins.
    let mut hooks = Vec::new();
    for (index, thread) in threads.iter().enumerate() {
        let Some(thread) = thread else {
            continue;
        };
        let id = WorldId(u16::try_from(index).expect("a world index"));
        hooks.push(crate::plugins::world_hooks(&global, id));
        let tasks = thread.sender.clone();
        crate::plugins::wake_owner_with(&global, id, move |t| {
            drop(tasks.send(WorldMsg::Task(t)));
        });
    }
    let mut waits: Vec<Duration> = (0..21)
        .map(|_| {
            let at = Instant::now();
            services
                .with_world(1, false, &mut |w, _| {
                    assert_eq!(w.handle().index, 1);
                })
                .expect("the Nether is lent");
            let waited = at.elapsed();
            // Each read asks the owner anew.
            hybrid_handover::end_leases();
            waited
        })
        .collect();
    waits.sort();
    assert!(
        waits[waits.len() / 2] < Duration::from_millis(1),
        "{waits:?}"
    );
    drop(hooks);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A console command's events (`ServerCommandEvent`, `UnknownCommandEvent`) run before the
/// command takes the other worlds' levels: a plugin call from them reaches another world at
/// once, in both modes, and the command still gets every level afterwards.
#[test]
fn a_console_command_event_reaches_the_other_worlds_before_the_command_takes_them() {
    use hybrid_plugin_host::Handover;
    use std::sync::{Arc, Mutex};

    for parallel in [false, true] {
        let name = if parallel {
            "console-event-parallel"
        } else {
            "console-event-sequential"
        };
        let (dir, mut server) = start(
            name,
            &format!("[performance.tick]\nparallel-dimensions = {parallel}\n"),
        );
        server.step_once();
        let global = server.global.clone();
        // The worlds' plugin slots, which only exist with plugins: their hooks own them.
        let _hooks: Vec<_> = (0..3)
            .map(|i| crate::plugins::world_hooks(&global, WorldId(i)))
            .collect();
        let services = server.services();
        let seen = Arc::new(Mutex::new(None));
        let into = Arc::clone(&seen);
        server.run_on_overworld(move |_overworld, others| {
            // As a listener of the command's event: a call into the Nether.
            let event = services.with_world(1, true, &mut |w, whole| {
                assert!(whole && w.handle().index == 1);
            });
            let mut levels = 0;
            others.with_levels(&mut |l| {
                levels = (0..l.world_count())
                    .filter(|&i| l.level(i).is_some())
                    .count();
            });
            *into.lock().expect("seen") = Some((event, levels));
        });
        let seen = seen.lock().expect("seen").take();
        assert_eq!(seen, Some((Ok(()), 2)), "parallel dimensions: {parallel}");
        server.step_once();
        server.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }
}

/// A console `tp` fires the player's teleport event while the command runs, which borrows the
/// other worlds' levels only for each access: a listener reads another world at once, also
/// the world the player goes to (`execute in`, the event before the move, as on Paper).
#[test]
fn a_teleport_listener_of_a_console_command_reads_the_other_worlds() {
    use hybrid_game::hooks::{Event, EventKind, GameHooks, HookWorld};
    use hybrid_handover::Refused;
    use hybrid_plugin_host::Handover;
    use std::sync::{Arc, Mutex};

    struct Listener(crate::plugins::Services, Mutex<Vec<Result<u32, Refused>>>);

    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::PlayerTeleport
        }

        fn event(&self, _: HookWorld<'_>, event: &mut Event) {
            if event.kind != EventKind::PlayerTeleport {
                return;
            }
            // The Nether: the destination of the second command, another world for both.
            let mut index = None;
            let read = self
                .0
                .with_world(1, false, &mut |w, _| index = Some(w.handle().index));
            let read = read.and_then(|()| index.ok_or(Refused::Closed));
            self.1.lock().expect("reads").push(read);
        }
    }

    let (dir, mut server) = start("teleport-listener", "");
    let global = server.global.clone();
    // The worlds' plugin slots, which only exist with plugins: their hooks own them.
    let _hooks: Vec<_> = (0..3)
        .map(|i| crate::plugins::world_hooks(&global, WorldId(i)))
        .collect();
    let uuid = 0x1846;
    let _inbound = server.join_unread("Traveller", uuid, None, 2);
    server.step_until_held(WorldId(0), uuid);
    let listener = Arc::new(Listener(server.services(), Mutex::default()));
    {
        let Worlds::Sequential(worlds) = &mut server.worlds else {
            unreachable!("sequential test server")
        };
        let level = worlds[0].as_mut().expect("the overworld").level_mut();
        level.set_hooks(listener.clone());
    }
    for command in [
        "tp Traveller 2 100 2",
        "execute in minecraft:the_nether run tp Traveller 0 100 0",
    ] {
        server.handle().console(command.to_owned());
        server.step_once();
        server.step_once();
    }
    let reads = std::mem::take(&mut *listener.1.lock().expect("reads"));
    assert_eq!(reads, vec![Ok(1), Ok(1)]);
    assert_eq!(
        server
            .global
            .roster
            .players
            .world_of(crate::player_list::Uuid(uuid)),
        Some(WorldId(1)),
        "the player went to the Nether"
    );
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A plugin call into a level a command uses at that moment is refused as a call into the
/// thread's own world in use (`Reentrant`): the level is never lent twice. Once the command's
/// access ends, the same call reaches it.
#[test]
fn a_plugin_call_into_a_level_a_command_uses_is_refused() {
    use hybrid_handover::Refused;
    use hybrid_plugin_host::Handover;
    use std::sync::{Arc, Mutex};

    let (dir, mut server) = start("level-in-use", "");
    server.step_once();
    let global = server.global.clone();
    let _hooks: Vec<_> = (0..3)
        .map(|i| crate::plugins::world_hooks(&global, WorldId(i)))
        .collect();
    let services = server.services();
    let seen = Arc::new(Mutex::new(None));
    let into = Arc::clone(&seen);
    server.run_on_overworld(move |_overworld, others| {
        let mut calls = Vec::new();
        others.with_levels(&mut |levels| {
            let used = levels.level(1);
            assert!(used.is_some(), "the Nether is at hand");
            assert!(
                levels.level(1).is_none(),
                "a level in use is not lent again"
            );
            calls.push(services.with_world(1, false, &mut |_, _| {}));
            drop(used);
            calls.push(services.with_world(1, false, &mut |_, _| {}));
        });
        *into.lock().expect("seen") = Some(calls);
    });
    let seen = seen.lock().expect("seen").take();
    assert_eq!(seen, Some(vec![Err(Refused::Reentrant), Ok(())]));
    server.step_once();
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A plugin call of a player's event into another world fires events there: their plugin calls
/// reach the worlds beside it, too.
#[test]
fn a_world_lent_to_the_input_phase_leaves_the_others_in_reach() {
    use crate::server::lent::input::Others;
    use hybrid_handover::Refused;
    use hybrid_plugin_host::api::Subject;
    use hybrid_plugin_host::{Handover, PlayerWorlds};

    let (dir, mut server) = start("input-worlds", "");
    server.step_once();
    let global = server.global.clone();
    let _hooks: Vec<_> = (0..3)
        .map(|i| crate::plugins::world_hooks(&global, WorldId(i)))
        .collect();
    let services = server.services();
    let generation = global.world.dimensions.generation(WorldId(1));
    let nether = hybrid_abi::WorldHandle {
        index: 1,
        generation: generation.expect("the Nether is loaded"),
    };
    let Worlds::Sequential(worlds) = &mut server.worlds else {
        unreachable!("sequential test server")
    };
    let owned = crate::plugins::own_worlds(&global, worlds.iter().flatten());
    let mut calls = Vec::new();
    let mut others = Others {
        before: &mut [],
        after: worlds.get_mut(1..).expect("the other worlds"),
        global: &global,
    };
    others.visit(&Subject::World(nether), false, &mut |world, fires| {
        assert_eq!((world.handle().index, fires), (1, true));
        calls.push(services.with_world(1, false, &mut |_, _| {}));
        calls.push(services.with_world(2, true, &mut |w, _| {
            assert_eq!(w.handle().index, 2, "the End answers");
        }));
    });
    assert_eq!(calls, [Err(Refused::Reentrant), Ok(())]);
    drop(owned);
    server.step_once();
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// The level a command execution left for another world (`execute in`) answers the plugin
/// calls of the events its commands fire there, as Paper's listeners reach every world, unless
/// a command uses it at that moment.
#[test]
fn a_level_an_execution_left_answers_the_plugin_calls_of_its_events() {
    use hybrid_command_exec::CommandFrame;
    use hybrid_handover::Refused;
    use hybrid_plugin_host::Handover;
    use std::sync::{Arc, Mutex};

    let (dir, mut server) = start("level-left", "");
    server.step_once();
    let global = server.global.clone();
    let _hooks: Vec<_> = (0..3)
        .map(|i| crate::plugins::world_hooks(&global, WorldId(i)))
        .collect();
    let services = server.services();
    let frame = server.frame.clone();
    let seen = Arc::new(Mutex::new(None));
    let into = Arc::clone(&seen);
    server.run_on_overworld(move |overworld, _others| {
        let mut calls = vec![services.with_world(0, false, &mut |_, _| {})];
        let left = std::cell::RefCell::new(overworld.level_mut());
        frame.lend_left_level(WorldId(0), &left, &mut || {
            calls.push(services.with_world(0, false, &mut |w, _| {
                assert_eq!(w.handle().index, 0, "the overworld answers");
            }));
            let used = left.borrow_mut();
            calls.push(services.with_world(0, false, &mut |_, _| {}));
            drop(used);
        });
        *into.lock().expect("seen") = Some(calls);
    });
    let seen = seen.lock().expect("seen").take();
    assert_eq!(
        seen,
        Some(vec![
            Err(Refused::Reentrant),
            Ok(()),
            Err(Refused::Reentrant)
        ])
    );
    server.step_once();
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A world that loads a chunk inside its tick answers generator code (a structure event) from
/// another thread and on its own: blocks and entities of itself, and the worlds that wait for
/// their turn. On its own thread a call for the whole loading world is refused.
#[test]
fn a_loading_world_answers_generator_code() {
    use hybrid_abi::BlockPos;
    use hybrid_base::ChunkPos;
    use hybrid_handover::{Refused, as_generator, end_leases};
    use hybrid_plugin_host::Handover;
    use hybrid_plugin_host::api::{BlocksRead, EntitiesRead};
    use std::sync::Arc;

    /// The step of the loading world and a world that waits for its turn, whole.
    const CALLS: [(u32, bool); 2] = [(0, false), (1, true)];

    let (dir, mut server) = start("generator-reads", "");
    let uuid = 0x2124;
    let _inbound = server.join_unread("Reader", uuid, None, 2);
    server.step_until_held(WorldId(0), uuid);
    let global = server.global.clone();
    global
        .plugin
        .plugins
        .set_server(Arc::new(server.services()));
    // The worlds' plugin slots, which only exist with plugins: their hooks own them.
    let hooks: Vec<_> = (0..3)
        .map(|i| Arc::new(crate::plugins::world_hooks(&global, WorldId(i))))
        .collect();
    let services = server.services();
    let reads = |index: u32, whole: bool| {
        as_generator(|| {
            let mut player = None;
            let asked = services.with_world(index, whole, &mut |w, _| {
                assert_eq!(w.handle().index, index);
                let at = BlockPos { x: 0, y: 0, z: 0 };
                BlocksRead::get(w, w.handle(), at).expect("a block");
                player = Some(EntitiesRead::location(w, Uuid::from_u128(uuid)).is_ok());
            });
            end_leases();
            asked.map(|()| player)
        })
    };
    let answers = CALLS.map(|_| std::sync::OnceLock::new());
    let Worlds::Sequential(worlds) = &mut server.worlds else {
        unreachable!("sequential test server")
    };
    let owned = crate::plugins::own_worlds(&global, worlds.iter().flatten());
    let (current, after) = worlds.split_first_mut().expect("the overworld");
    let current = current.as_mut().expect("the overworld is loaded");
    let others = crate::world::idle::IdleWorlds::new(&mut [], after);
    crate::world::idle::with_registered(&others, || {
        std::thread::scope(|scope| {
            for (answer, (index, whole)) in answers.iter().zip(CALLS) {
                let reads = &reads;
                scope.spawn(move || answer.set(reads(index, whole)));
            }
            let level = current.level_mut();
            level.set_hooks(hooks[0].clone());
            // Each load takes a few turns; the calls may come at any of them.
            let mut far = 100;
            while far < 1000 && answers.iter().any(|answer| answer.get().is_none()) {
                level.load_chunk(ChunkPos::new(far, 0));
                far += 10;
            }
            if far >= 1000 {
                // Failed: the calls that still wait end, so the test does.
                for i in 0..2 {
                    if let Some(slot) = crate::plugins::world_slot(&global, WorldId(i)) {
                        slot.handover.close();
                    }
                }
            }
            let answers = answers.each_ref().map(std::sync::OnceLock::get);
            assert_eq!(answers, [Some(&Ok(Some(true))), Some(&Ok(Some(false)))]);
            // A chunk job the loading thread runs itself.
            let mut answers = Vec::new();
            hybrid_game::hooks::GameHooks::while_loading(&*hooks[0], level, &mut || {
                answers.extend(CALLS.map(|(index, whole)| reads(index, whole)));
                answers.push(reads(0, true));
            });
            assert_eq!(
                answers,
                [Ok(Some(true)), Ok(Some(false)), Err(Refused::Reentrant)]
            );
        });
    });
    drop(owned);
    server.step_once();
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_thread_waiting_for_a_world_that_goes_gets_no_world() {
    use hybrid_handover::Refused;

    let (_dir, mut server) = start("gone-world", "[extra-worlds.arena]\ngenerator = \"void\"\n");
    server.step_once();
    let global = server.global.clone();
    let hooks = crate::plugins::world_hooks(&global, WorldId(0));
    // The waiting thread keeps the slot alive while it waits, as every caller does.
    let slot = crate::plugins::world_slot(&global, WorldId(0)).expect("a slot");
    let answer = std::sync::OnceLock::new();
    std::thread::scope(|scope| {
        scope.spawn(|| answer.set(slot.handover.call(true, |_, _| ())));
        // Nobody serves the world meanwhile; it goes with its hooks.
        std::thread::sleep(std::time::Duration::from_millis(50));
        drop(hooks);
    });
    // The scope ended: the waiter did, too.
    assert_eq!(answer.get(), Some(&Err(Refused::Closed)));
}
