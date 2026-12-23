//! Server ticks of typical scenes, ticked by the scenario server (`vanilla` profile, compute
//! jobs inline, the real server's level tick): one iteration is one tick (`world.step()`), for
//! the toggle scenes a `fill` that switches the sources plus one tick.
//!
//! - `tick/mobs_mixed_1000`: zombies, villagers, cows, sheep, bats and cod at night (mob AI,
//!   pathfinding, movement and collision).
//! - `tick/cramming_<kinds>_<cramming>_<profile>`: 1 000 pigs, zombies or a mix of zombies,
//!   cows, pigs and chickens crammed into a 1 × 2 pit at night, with the `max_entity_cramming`
//!   rule 0 (the crowd stays) or 24 (the crowd dies down to 24): `pushEntities`, collisions,
//!   cramming.
//! - `tick/enchanted_combat`: 200 husks without AI and 8 players in armour with Protection,
//!   Thorns and Soul Speed; every tick a tenth of them is hurt by a player with a Breach mace
//!   (requirements of the damage and tick effects of enchantments).
//! - `tick/items_500`: 500 dropped items that fall and lie on the ground (item physics).
//! - `tick/animals_200` and `tick/animals_200_players_8`: wandering animals alone and with
//!   eight players watching them; the difference is the players' share, mostly the entity
//!   tracker (movement packets for every watcher).
//! - `tick/hoppers_busy`: 256 rings of 4 hoppers passing items around; `tick/hoppers_idle`: a
//!   storage hall of 4 096 hoppers where nothing moves.
//! - `tick/redstone_dust_toggle`: 32 lines of 15 redstone dust switched on or off every tick
//!   (block updates and power propagation).
//! - `tick/repeaters_toggle`: 32 lines of 15 repeaters fed a pulse every other tick (scheduled
//!   ticks).
//! - `tick/random_ticks_farm`: 96 × 96 wheat on farmland at the default random tick speed.
//!
//! Needs the Vanilla data pack (`$HYBRID_CACHE`, default `<workspace>/target/vanilla-cache`).
//! Under `cargo xtask callgrind -p hybrid-test --bench tick -- <filter>` the cost per tick
//! is the difference of a `MICROBENCH_SMOKE_ITERS=N` and a `MICROBENCH_SMOKE_ITERS=2N` run.

use hybrid_base::BlockPos;
use hybrid_test::scenario::Scenario;
use hybrid_test::world::{Execution, ScenarioWorld, parse_state};
use microbench::{Bench, bench_group, bench_main};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// The floor of the flat world: the first free block row.
const Y: i32 = -60;

/// A scenario world of `size` × `size` blocks with `extra` scenario keys, set up by `commands`.
fn world(
    name: &str,
    size: i32,
    extra: &serde_json::Value,
    commands: &[String],
) -> Box<dyn ScenarioWorld> {
    let mut text = serde_json::json!({
        "description": name,
        "dimensions": true,
        "region": [[0, -64, 0], [size, -50, size]],
        "ticks": 1,
    });
    if let (Some(text), Some(extra)) = (text.as_object_mut(), extra.as_object()) {
        text.extend(extra.clone());
    }
    let scenario = Scenario::parse(name, &text.to_string()).unwrap();
    let mut world = hybrid_test::server_world::factory(&scenario.world, Execution::Serial);
    for line in commands {
        world.command(line).unwrap();
    }
    world.settle_light();
    world.add_entities(&scenario.entities, 0).unwrap();
    world.settle_light();
    world
}

/// Ticks of `world`, one per iteration.
fn ticks(c: &mut Bench, name: &str, setup: impl FnOnce() -> Box<dyn ScenarioWorld>) {
    c.bench_function(name, |b| {
        let mut world = setup();
        b.iter(|| tick(world.as_mut()));
    });
}

/// One tick; its own function so callgrind can collect only the ticks.
#[inline(never)]
fn tick(world: &mut dyn ScenarioWorld) {
    world.step();
}

/// The side of the smallest square with `count` places.
fn side(count: usize) -> usize {
    let side = count.isqrt();
    if side * side < count { side + 1 } else { side }
}

/// `count` mobs of `kinds` in a square 3 blocks apart; fish in a pool under their place.
fn mobs(kinds: &[&str], count: usize, players: usize) -> (Vec<serde_json::Value>, i32) {
    let side = side(count);
    let mut entities = Vec::new();
    for i in 0..count {
        let kind = kinds[i % kinds.len()];
        let (x, z) = (
            i32::try_from(i % side).unwrap() * 3,
            i32::try_from(i / side).unwrap() * 3,
        );
        let y = if kind == "cod" { Y - 2 } else { Y };
        entities.push(serde_json::json!({
            "name": format!("m{i}"),
            "type": format!("minecraft:{kind}"),
            "pos": [f64::from(x) + 1.5, f64::from(y), f64::from(z) + 1.5],
            "seed": i,
            "finalize": false,
        }));
    }
    let size = i32::try_from(side).unwrap() * 3;
    for i in 0..players {
        let at = f64::from(size) * (f64::from(u32::try_from(i).unwrap()) + 0.5)
            / f64::from(u32::try_from(players).unwrap());
        entities.push(serde_json::json!({
            "name": format!("p{i}"),
            "type": "minecraft:player",
            "pos": [at, f64::from(Y), at],
        }));
    }
    (entities, size)
}

/// 1 000 mobs of `kinds` in a closed 1 × 2 × 3 stone pit at x 8, z 8 and 9.
fn cramming(kinds: &[&str], cramming: u32, profile: &str) -> Box<dyn ScenarioWorld> {
    let entities: Vec<serde_json::Value> = (0..1000_u32)
        .map(|i| {
            let kind = kinds[i as usize % kinds.len()];
            // Inside the pit even for the widest (0.9) of them.
            let (x, z) = (
                8.46 + f64::from(i % 9) * 0.01,
                8.46 + f64::from(i % 37) * 0.03,
            );
            serde_json::json!({
                "name": format!("m{i}"),
                "type": format!("minecraft:{kind}"),
                "pos": [x, f64::from(Y), z],
                "seed": i,
                "finalize": false,
            })
        })
        .collect();
    let commands = vec![
        format!("fill 7 {Y} 7 9 {} 10 minecraft:stone", Y + 3),
        format!("fill 8 {Y} 8 8 {} 9 minecraft:air", Y + 2),
    ];
    let extra = serde_json::json!({
        "time": 18000,
        "difficulty": "normal",
        "profile": profile,
        "rules": {"max_entity_cramming": cramming.to_string()},
        "entities": entities,
    });
    world("cramming", 16, &extra, &commands)
}

fn cramming_scenes(c: &mut Bench) {
    const MIXED: [&str; 4] = ["zombie", "cow", "pig", "chicken"];
    let cases: [(&str, &[&str]); 3] = [
        ("pigs", &["pig"]),
        ("zombies", &["zombie"]),
        ("mixed", &MIXED),
    ];
    for profile in ["vanilla", "balanced", "performance"] {
        for (name, kinds) in cases {
            for rule in [0, 24] {
                ticks(c, &format!("tick/cramming_{name}_{rule}_{profile}"), || {
                    cramming(kinds, rule, profile)
                });
            }
        }
    }
}

fn markers() -> Vec<String> {
    (0..1024)
        .map(|i| {
            format!(
                r#"summon minecraft:marker {} {Y} {} {{Tags:["plant"]}}"#,
                i % 32,
                i / 32
            )
        })
        .collect()
}

const FUNCTIONS: [(&str, &str); 3] = [
    (
        "nearby",
        "execute at @e[tag=plant] if entity @e[tag=plant,distance=..3]",
    ),
    (
        "scores",
        "execute as @e[tag=plant] at @s run function bench:check",
    ),
    ("lines", "execute as @e[tag=plant] run function bench:read"),
];

// The benchmark runner ships only the binary. Install the functions as a saved world's pack.
fn function_world() -> Box<dyn ScenarioWorld> {
    let dir = std::env::temp_dir().join(format!("hybrid-functions-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let pack = dir.join("datapacks/bench");
    let functions = pack.join("data/bench/function");
    std::fs::create_dir_all(&functions).unwrap();
    std::fs::write(
        pack.join("pack.mcmeta"),
        include_str!("../datapacks/bench/pack.mcmeta"),
    )
    .unwrap();
    for (case, body) in FUNCTIONS {
        std::fs::write(
            functions.join(format!("{case}.mcfunction")),
            format!("{body}\nreturn 1"),
        )
        .unwrap();
    }
    std::fs::write(
        functions.join("check.mcfunction"),
        include_str!("../datapacks/bench/data/bench/function/check.mcfunction"),
    )
    .unwrap();
    std::fs::write(
        functions.join("read.mcfunction"),
        include_str!("../datapacks/bench/data/bench/function/read.mcfunction"),
    )
    .unwrap();
    let mut world = world(
        "functions",
        32,
        &serde_json::json!({"world":{"level":dir}}),
        &markers(),
    );
    std::fs::remove_dir_all(dir).unwrap();
    world
        .command("scoreboard objectives add age dummy")
        .unwrap();
    let scores = world
        .command("scoreboard players set @e[tag=plant] age 1")
        .unwrap();
    assert!(scores.iter().any(|s| s == "result true 1024"), "{scores:?}");
    world
}

fn command_scenes(c: &mut Bench) {
    // All three functions only read the world. Start one server on the first selected case.
    let mut world = None;
    for (case, _) in FUNCTIONS {
        c.bench_function(format!("tick/datapack_{case}"), |b| {
            let world = world.get_or_insert_with(function_world);
            let command = format!("function bench:{case}");
            let output = world.command(&command).unwrap();
            assert!(output.iter().any(|s| s == "result true 1"), "{output:?}");
            b.iter(|| world.command(&command).unwrap());
        });
    }
}

fn mob_scenes(c: &mut Bench) {
    c.bench_function("tick/marker_selectors", |b| {
        let commands = markers();
        let mut world = world("markers", 32, &serde_json::json!({}), &commands);
        b.iter(|| {
            world
                .command("execute at @e[tag=plant] if entity @e[tag=seed,distance=..3]")
                .unwrap()
        });
    });
    ticks(c, "tick/mobs_mixed_1000", || {
        let kinds = ["zombie", "villager", "cow", "sheep", "bat", "cod"];
        let (entities, size) = mobs(&kinds, 1000, 0);
        let side = side(1000);
        let pools: Vec<String> = (0..1000)
            .filter(|i| kinds[i % kinds.len()] == "cod")
            .map(|i| {
                let (x, z) = ((i % side) * 3, (i / side) * 3);
                format!(
                    "fill {x} {} {z} {} {} {} minecraft:water",
                    Y - 3,
                    x + 2,
                    Y - 1,
                    z + 2
                )
            })
            .collect();
        let extra =
            serde_json::json!({"time": 18000, "difficulty": "normal", "entities": entities});
        world("mobs", size, &extra, &pools)
    });
    for players in [0, 8] {
        let name = if players == 0 {
            "tick/animals_200".to_owned()
        } else {
            format!("tick/animals_200_players_{players}")
        };
        ticks(c, &name, || {
            let (entities, size) = mobs(&["cow", "sheep", "pig", "chicken"], 200, players);
            let extra = serde_json::json!({"time": 6000, "entities": entities});
            world("animals", size, &extra, &[])
        });
    }
    ticks(c, "tick/items_500", || {
        let commands: Vec<String> = (0..500)
            .map(|i| {
                let (x, z) = (f64::from(i % 23) * 1.5 + 0.5, f64::from(i / 23) * 1.5 + 0.5);
                format!(
                    "summon minecraft:item {x} {} {z} {{Item:{{id:\"minecraft:cobblestone\",count:1}},\
                     PickupDelay:32767s,Age:-32768s}}",
                    Y + 4 + i % 5
                )
            })
            .collect();
        world("items", 36, &serde_json::json!({"time": 6000}), &commands)
    });
}

fn enchanted_scenes(c: &mut Bench) {
    c.bench_function("tick/enchanted_combat", |b| {
        let (mut entities, size) = mobs(&["husk"], 200, 8);
        entities.push(serde_json::json!({
            "name": "attacker",
            "type": "minecraft:player",
            "pos": [0.5, f64::from(Y), 0.5],
        }));
        let extra = serde_json::json!({"time": 18000, "difficulty": "normal", "entities": entities});
        let mut world = world("enchanted", size, &extra, &[]);
        let armour = |slot: &str, item: &str, more: &str| {
            format!(
                "item replace entity @e[tag=worn] armor.{slot} with minecraft:diamond_{item}\
                 [minecraft:enchantments={{\"minecraft:protection\":4,\"minecraft:thorns\":3{more}}}]"
            )
        };
        let mut commands = vec![
            "execute as @e[type=husk] run data merge entity @s {NoAI:1b}".to_owned(),
            "tag @e[type=husk] add worn".to_owned(),
            "tag @a[name=!attacker] add worn".to_owned(),
            "execute as @e[tag=worn] run attribute @s minecraft:max_health base set 1024".to_owned(),
            armour("head", "helmet", ""),
            armour("chest", "chestplate", ""),
            armour("legs", "leggings", ""),
            armour("feet", "boots", ",\"minecraft:soul_speed\":3"),
            "item replace entity attacker weapon.mainhand with \
             minecraft:mace[minecraft:enchantments={\"minecraft:breach\":4}]"
                .to_owned(),
        ];
        // The groups are hurt in turns, each after the ten ticks a victim is invulnerable.
        for group in 0..10 {
            commands.push(format!(
                "tag @e[tag=worn,tag=!grouped,limit=21,sort=arbitrary] add g{group}"
            ));
            commands.push(format!("tag @e[tag=g{group}] add grouped"));
        }
        for line in &commands {
            let output = world.command(line).unwrap();
            assert!(!output.iter().any(|s| s == "result false 0"), "{line}: {output:?}");
        }
        let mut tick_count = 0u32;
        b.iter(|| {
            tick_count = tick_count.wrapping_add(1);
            world
                .command(&format!(
                    "execute as @e[tag=g{}] run damage @s 0.01 minecraft:player_attack by attacker",
                    tick_count % 10
                ))
                .unwrap();
            tick(world.as_mut());
        });
    });
}

/// `count` stacks of 64 `item` in slots 0.. as block entity NBT.
fn items(item: &str, count: usize) -> String {
    let stacks: Vec<String> = (0..count)
        .map(|slot| format!("{{Slot:{slot}b,id:\"minecraft:{item}\",count:64}}"))
        .collect();
    format!("{{Items:[{}]}}", stacks.join(","))
}

fn hopper_scenes(c: &mut Bench) {
    ticks(c, "tick/hoppers_busy", || {
        let mut commands = Vec::new();
        for i in 0..16 {
            for j in 0..16 {
                let (x, z) = (1 + 3 * i, 1 + 3 * j);
                let full = items("cobblestone", 1);
                commands.push(format!(
                    "setblock {x} {Y} {z} minecraft:hopper[facing=east]{full}"
                ));
                commands.push(format!(
                    "setblock {} {Y} {z} minecraft:hopper[facing=south]",
                    x + 1
                ));
                commands.push(format!(
                    "setblock {} {Y} {} minecraft:hopper[facing=west]",
                    x + 1,
                    z + 1
                ));
                commands.push(format!(
                    "setblock {x} {Y} {} minecraft:hopper[facing=north]",
                    z + 1
                ));
            }
        }
        world("hoppers_busy", 49, &serde_json::json!({}), &commands)
    });
    ticks(c, "tick/hoppers_idle", || {
        let mut commands = Vec::new();
        for x in 0..64 {
            for z in 0..64 {
                if (x + z) % 2 == 0 {
                    commands.push(format!("setblock {x} {Y} {z} minecraft:barrel"));
                    commands.push(format!("setblock {x} {} {z} minecraft:hopper", Y + 1));
                    commands.push(format!("setblock {x} {} {z} minecraft:barrel", Y + 2));
                } else {
                    let barrel = items("stone", 27);
                    let hopper = items("stone", 5);
                    commands.push(format!("setblock {x} {Y} {z} minecraft:barrel{barrel}"));
                    commands.push(format!(
                        "setblock {x} {} {z} minecraft:hopper{hopper}",
                        Y + 1
                    ));
                }
            }
        }
        world("hoppers_idle", 64, &serde_json::json!({}), &commands)
    });
}

/// Lines along x from x = 1 to 15 at every other z, made of `block`, fed by sources at x = 0.
fn lines(block: &str) -> Vec<String> {
    (0..32)
        .map(|i| format!("fill 1 {Y} {} 15 {Y} {} {block}", 2 * i, 2 * i))
        .collect()
}

/// A tick after switching the 32 line sources at x = 0 on or off.
fn toggles(c: &mut Bench, name: &str, every: u32, block: &'static str) {
    c.bench_function(name, |b| {
        let mut world = world(name, 64, &serde_json::json!({}), &lines(block));
        let mut tick_count = 0u32;
        b.iter(|| {
            tick_count = tick_count.wrapping_add(1);
            if tick_count.is_multiple_of(every) {
                let source = if (tick_count / every).is_multiple_of(2) {
                    "minecraft:redstone_block"
                } else {
                    "minecraft:air"
                };
                world
                    .command(&format!("fill 0 {Y} 0 0 {Y} 62 {source}"))
                    .unwrap();
            }
            tick(world.as_mut());
        });
    });
}

fn block_scenes(c: &mut Bench) {
    toggles(c, "tick/redstone_dust_toggle", 1, "minecraft:redstone_wire");
    // A repeater takes its input from the side it faces: these pass the signal east.
    toggles(
        c,
        "tick/repeaters_toggle",
        2,
        "minecraft:repeater[facing=west]",
    );
    ticks(c, "tick/random_ticks_farm", || {
        let commands = vec![
            format!(
                "fill 0 {} 0 95 {} 95 minecraft:farmland[moisture=7]",
                Y - 1,
                Y - 1
            ),
            format!("fill 0 {Y} 0 95 {Y} 95 minecraft:wheat"),
        ];
        let extra = serde_json::json!({"time": 6000, "rules": {"random_tick_speed": "3"}});
        let world = world("farm", 96, &extra, &commands);
        let wheat = parse_state("minecraft:wheat").unwrap();
        assert_eq!(
            world.block(BlockPos::new(5, Y, 5)),
            wheat,
            "the farm is planted"
        );
        world
    });
}

bench_group!(
    benches,
    command_scenes,
    mob_scenes,
    cramming_scenes,
    enchanted_scenes,
    hopper_scenes,
    block_scenes
);
bench_main!(benches);
