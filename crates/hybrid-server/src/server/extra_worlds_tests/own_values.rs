//! `worlds.separate-values`: game rules, weather, clocks and difficulty per world.

use super::travel::on;
use super::*;
use hybrid_data::item::ids::OAK_LOG;
use hybrid_data::names::world_clock::OVERWORLD;
use hybrid_game::item::ItemStack;
use hybrid_game::survival::{Clock, Difficulty, Rule};

const UUID: u128 = 0x2065;
const NETHER: WorldId = WorldId(1);
const SEPARATE: &str = "[worlds]\nseparate-values = true\n";

fn console(server: &mut Server, lines: &[&str]) {
    for line in lines {
        server.handle().console((*line).to_owned());
    }
    server.step_once();
}

fn keeps(server: &Server, world: WorldId) -> bool {
    let values = server.global.world.values(world);
    values.rules.bool(Rule::KEEP_INVENTORY)
}

fn day_time(server: &Server, world: WorldId) -> i64 {
    server.global.world.values(world).clocks().overworld_ticks()
}

/// A command changes the world it runs in, the change lasts over a restart, and each world's
/// clock runs by its own rule.
#[test]
fn commands_change_the_world_they_run_in() {
    let (dir, mut server) = start("own-values", SEPARATE);
    // The tests run without Vanilla's data pack, which has the clock (`time` needs it there).
    for world in [WorldId(0), NETHER] {
        let mut clocks = server.global.world.values(world).clocks();
        clocks.clocks.push(Clock::new(OVERWORLD.to_owned()));
    }
    console(
        &mut server,
        &[
            "gamerule keep_inventory true",
            "execute in minecraft:the_nether run gamerule advance_time false",
            "execute in minecraft:the_nether run difficulty hard",
            "weather rain 1000",
        ],
    );
    let check = |server: &Server| {
        let main = server.global.world.values(WorldId(0));
        let nether = server.global.world.values(NETHER);
        assert!(keeps(server, WorldId(0)) && !keeps(server, NETHER));
        assert!(main.weather().raining && !nether.weather().raining);
        assert_eq!(main.difficulty(), Difficulty::Easy);
        assert_eq!(nether.difficulty(), Difficulty::Hard);
    };
    check(&server);
    let before = [WorldId(0), NETHER].map(|w| day_time(&server, w));
    server.step_once();
    let after = [WorldId(0), NETHER].map(|w| day_time(&server, w));
    assert_eq!(after, [before[0] + 1, before[1]]);
    on(&mut server, NETHER, |w| {
        assert_eq!(w.level().settings.difficulty, Difficulty::Hard);
    });
    server.shutdown();
    let server = start_in(&dir, SEPARATE);
    check(&server);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// All worlds share the main world's values by default, and an extra world that has weather
/// does not make the shared weather run faster.
#[test]
fn shared_values_reach_every_world_and_weather_keeps_its_pace() {
    let (dir, mut server) = start(
        "shared-values",
        "[extra-worlds.lobby]\ngenerator = \"void\"\n",
    );
    console(
        &mut server,
        &[
            "execute in minecraft:the_nether run gamerule keep_inventory true",
            "weather rain 1000",
        ],
    );
    assert!(keeps(&server, WorldId(0)) && keeps(&server, NETHER));
    let lobby = server.global.world.dimensions.world("minecraft:lobby");
    assert!(lobby.is_some_and(|w| server.global.world.dimensions.can_have_weather(w)));
    let rain_time = |server: &Server| server.global.world.level.values().weather().rain_time;
    let before = rain_time(&server);
    for _ in 0..5 {
        server.step_once();
    }
    assert_eq!(rain_time(&server), before - 5);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// What the player has, alive or dead, and the logs that lie in the Nether.
fn logs(server: &mut Server, world: WorldId) -> (i32, i32) {
    let held = on(server, world, |w| {
        let entities = w.entities();
        let id = entities.player_by_uuid(UUID).unwrap();
        let items = &entities.player(id).unwrap().inventory.items;
        items
            .iter()
            .filter(|s| s.item == OAK_LOG.0)
            .map(|s| s.count)
            .sum()
    });
    let lying = on(server, NETHER, |w| {
        let entities = w.entities();
        let items = entities.store.ids().filter_map(|id| entities.item(id));
        items
            .filter(|i| i.stack.item == OAK_LOG.0)
            .map(|i| i.stack.count)
            .sum()
    });
    (held, lying)
}

fn step_until(server: &mut Server, what: &str, mut done: impl FnMut(&mut Server) -> bool) {
    let deadline = Instant::now() + WAIT;
    while !done(server) {
        assert!(Instant::now() < deadline, "{what}");
        server.step_once();
    }
}

/// The world of a death alone decides whether the player keeps its things: the respawn in the
/// overworld, whose rule says the opposite, neither takes nor doubles them, also when the
/// server restarts in between and the rule of the Nether is another one by then.
#[test]
fn the_world_of_the_death_decides_about_the_inventory() {
    for (keep, restart) in [(true, false), (false, false), (true, true), (false, true)] {
        let case = format!("keep {keep}, restart {restart}");
        let (dir, mut server) = start(&format!("own-keep-{keep}-{restart}"), SEPARATE);
        console(
            &mut server,
            &[
                &format!("gamerule keep_inventory {}", !keep),
                &format!("execute in minecraft:the_nether run gamerule keep_inventory {keep}"),
            ],
        );
        let at = ("minecraft:the_nether", [0.5, 100.0, 0.5], [0.0, 0.0]);
        let mut inbound = server.join_new_at("Mortal", UUID, None, 2, at);
        step_until(&mut server, "joins", |s| s.holds_player(NETHER, UUID));
        on(&mut server, NETHER, |w| {
            let entities = w.entities_mut();
            let id = entities.player_by_uuid(UUID).unwrap();
            let player = entities.player_mut(id).unwrap();
            player.inventory.items[0] = ItemStack::new(OAK_LOG.0, 5);
            player.survival.xp.level = 7;
            player.connection.movement.mark_client_loaded();
        });
        console(&mut server, &["kill Mortal"]);
        server.step_once();
        let lying = if keep { 0 } else { 5 };
        assert_eq!(logs(&mut server, NETHER).1, lying, "{case}");
        if restart {
            // The rule changes while the player is dead: the death has decided already.
            console(
                &mut server,
                &[&format!(
                    "execute in minecraft:the_nether run gamerule keep_inventory {}",
                    !keep
                )],
            );
            let disk = PlayerDataStore::files(server.global.world.level.data.dir());
            server.shutdown();
            drop(inbound);
            server = start_in(&dir, SEPARATE);
            let saved = disk.load(UUID).unwrap().unwrap();
            inbound = server.join_saved("Mortal", UUID, None, 2, Some(saved), None);
            step_until(&mut server, "rejoins", |s| s.holds_player(NETHER, UUID));
            // What the death dropped comes back with its chunk.
            step_until(&mut server, "drops load", |s| logs(s, NETHER).1 == lying);
        }
        on(&mut server, NETHER, |w| {
            let id = w.entities().player_by_uuid(UUID).unwrap();
            assert!(w.entities().player(id).unwrap().survival.is_dead_or_dying());
            w.players.request_respawn(id, true);
        });
        step_until(&mut server, "respawns", |s| {
            s.holds_player(WorldId(0), UUID)
        });
        let expected = if keep { (5, 0) } else { (0, 5) };
        assert_eq!(logs(&mut server, WorldId(0)), expected, "{case}");
        let level = on(&mut server, WorldId(0), |w| {
            let id = w.entities().player_by_uuid(UUID).unwrap();
            w.entities().player(id).unwrap().survival.xp.level
        });
        assert_eq!(level, if keep { 7 } else { 0 }, "{case}");
        server.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }
}
