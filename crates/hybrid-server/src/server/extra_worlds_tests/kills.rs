use super::*;
use hybrid_plugin_host::GlobalWorlds as _;

/// A player's kill of a mob outside the tick (a plugin's `damage(amount, source)`) awards
/// `MOB_KILLS` and `ENTITY_KILLED` once inside the call: neither again with the world's next
/// ticks, nor missing.
#[test]
fn a_kill_outside_the_tick_awards_the_killer_once_at_once() {
    use hybrid_game::stats::{Stat, StatType};

    let (dir, mut server) = start("kill-stats", "");
    let uuid = 0x7711;
    let _inbound = server.join_unread("Killer", uuid, None, 2);
    server.step_until_held(WorldId(0), uuid);
    let killed = Stat::of(StatType::Killed, hybrid_data::entity::ids::ZOMBIE.0);
    let mob_kills = Stat::by_criteria_name("minecraft.custom:minecraft.mob_kills").unwrap();
    let stats = |server: &mut Server| {
        let mut worlds = lent::LentWorlds::new(server);
        worlds.lend();
        let entities = worlds.world(0).unwrap().entities();
        let id = entities.player_by_uuid(uuid).unwrap();
        let s = &entities.player(id).unwrap().stats;
        (s.get(killed), s.get(mob_kills))
    };
    server.run_console_command("execute at Killer run summon minecraft:zombie ~ ~ ~ {NoAI:1b}");
    assert_eq!(stats(&mut server), (0, 0));
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let world = worlds.world(0).unwrap();
        let dimension = world.dimension().to_owned();
        let (level, frame) = world.level_and_frame();
        let player = level.entities.player_by_uuid(uuid).unwrap();
        let zombie = level
            .entities
            .store
            .ids()
            .find(|&id| level.entities.mob(id).is_some())
            .unwrap();
        let kind = frame.global.world.level.damage_types.generic;
        let source = hybrid_game::survival::DamageSource {
            cause: Some(player),
            direct: Some(player),
            ..hybrid_game::survival::DamageSource::of(kind)
        };
        assert!(hybrid_command_exec::hurt_any(
            level, &**frame, &dimension, zombie, source, 1.0e9
        ));
        assert!(level.entities.mob(zombie).is_some_and(|m| m.dead));
    }
    assert_eq!(stats(&mut server), (1, 1));
    for _ in 0..3 {
        server.step_once();
    }
    assert_eq!(stats(&mut server), (1, 1));
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A player killed by a player outside the tick: the victim's `ENTITY_KILLED_BY`, its
/// `deathCount` and the killer's `PLAYER_KILLS` and `playerKillCount` once inside the call, no `ENTITY_KILLED` of a player
/// (`ServerPlayer.die` calls no `killedEntity`); the delivery and the next ticks add nothing.
#[test]
fn a_player_kill_outside_the_tick_awards_both_once_at_once() {
    use hybrid_game::stats::{Stat, StatType};

    let (dir, mut server) = start("pvp-stats", "");
    let (killer_uuid, victim_uuid) = (0x7712, 0x7713);
    let _killer_inbound = server.join_unread("Killer", killer_uuid, None, 2);
    server.step_until_held(WorldId(0), killer_uuid);
    let _victim_inbound = server.join_unread("Victim", victim_uuid, None, 2);
    server.step_until_held(WorldId(0), victim_uuid);
    let player = hybrid_data::entity::ids::PLAYER.0;
    let killed = Stat::of(StatType::Killed, player);
    let killed_by = Stat::of(StatType::KilledBy, player);
    let player_kills = Stat::by_criteria_name("minecraft.custom:minecraft.player_kills").unwrap();
    let stats = |server: &mut Server| {
        let mut worlds = lent::LentWorlds::new(server);
        worlds.lend();
        let entities = worlds.world(0).unwrap().entities();
        let of = |uuid| {
            &entities
                .player(entities.player_by_uuid(uuid).unwrap())
                .unwrap()
                .stats
        };
        let (k, v) = (of(killer_uuid), of(victim_uuid));
        (k.get(player_kills), k.get(killed), v.get(killed_by))
    };
    assert_eq!(stats(&mut server), (0, 0, 0));
    server.run_console_command("scoreboard objectives add deaths deathCount");
    server.run_console_command("scoreboard objectives add kills playerKillCount");
    let scores = |server: &mut Server| {
        let board = server.global.systems.game.scoreboard();
        let score = |holder, objective| board.score(holder, objective).map(|s| s.value);
        (score("Victim", "deaths"), score("Killer", "kills"))
    };
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let world = worlds.world(0).unwrap();
        let dimension = world.dimension().to_owned();
        let (level, frame) = world.level_and_frame();
        let killer = level.entities.player_by_uuid(killer_uuid).unwrap();
        let victim = level.entities.player_by_uuid(victim_uuid).unwrap();
        // A player is invulnerable until its client loaded the world.
        level
            .entities
            .player_mut(victim)
            .unwrap()
            .connection
            .movement
            .mark_client_loaded();
        let kind = frame.global.world.level.damage_types.generic_kill;
        let source = hybrid_game::survival::DamageSource {
            cause: Some(killer),
            direct: Some(killer),
            ..hybrid_game::survival::DamageSource::of(kind)
        };
        assert!(hybrid_command_exec::hurt_any(
            level, &**frame, &dimension, victim, source, 1.0e9
        ));
    }
    assert_eq!(stats(&mut server), (1, 0, 1));
    // `ServerPlayer.die` counts the death and the kill inside the call, once.
    assert_eq!(scores(&mut server), (Some(1), Some(1)));
    for _ in 0..3 {
        server.step_once();
    }
    assert_eq!(stats(&mut server), (1, 0, 1));
    assert_eq!(scores(&mut server), (Some(1), Some(1)));
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// An RCON command's answer.
fn rcon(server: &mut Server, line: &str) -> String {
    let out = Arc::new(Mutex::new(None));
    let sink = Arc::clone(&out);
    server.run_remote_command(
        line.to_owned(),
        crate::commands::RconOutput::new("127.0.0.1:25575".to_owned(), 0),
        Box::new(move |text| *sink.lock().unwrap() = Some(text)),
    );
    let text = out.lock().unwrap().take();
    text.unwrap_or_else(|| panic!("`{line}` answered at once"))
}

fn world_named(server: &Server, name: &str) -> WorldId {
    let dimensions = &server.global.world.dimensions;
    (0..u16::try_from(dimensions.len()).unwrap())
        .map(WorldId)
        .find(|&w| dimensions.name(w) == Some(name))
        .unwrap()
}

/// `@e` skips entities that are not alive (`Entity::isAlive`): a mob killed the same tick and a
/// dead player in another world; `@a` still has the dead player.
#[test]
fn entity_selectors_skip_the_dying_in_every_world() {
    let (dir, mut server) = start("selector-dying", "");
    let uuid = 0x7715;
    let _inbound = server.join_unread("Victim", uuid, None, 2);
    server.step_until_held(WorldId(0), uuid);
    rcon(
        &mut server,
        "execute at Victim run summon minecraft:zombie ~ ~ ~ {NoAI:1b}",
    );
    rcon(&mut server, "kill @e[type=minecraft:zombie]");
    let zombie = rcon(&mut server, "execute if entity @e[type=minecraft:zombie]");
    assert!(
        zombie.contains("commands.execute.conditional.fail"),
        "{zombie}"
    );
    let nether = world_named(&server, "minecraft:the_nether");
    rcon(
        &mut server,
        "execute in minecraft:the_nether run tp Victim 0 100 0",
    );
    server.step_until_held(nether, uuid);
    // Dead (a harness player without a loaded client is invulnerable to `kill`).
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let entities = worlds.world(nether.index()).unwrap().entities_mut();
        let id = entities.player_by_uuid(uuid).unwrap();
        entities.player_mut(id).unwrap().survival.health = 0.0;
    }
    for _ in 0..2 {
        server.step_once();
    }
    let dead = rcon(&mut server, "execute if entity @e[type=minecraft:player]");
    assert!(dead.contains("commands.execute.conditional.fail"), "{dead}");
    let all = rcon(&mut server, "execute if entity @a");
    assert!(all.contains("commands.execute.conditional.pass"), "{all}");
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
