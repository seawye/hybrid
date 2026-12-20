//! The world setups the scenarios build.

use super::OBSERVER;

fn platform(x: i32, y: i32, z: i32) -> String {
    format!(
        "fill {} {} {} {} {} {} minecraft:smooth_stone",
        x - 1,
        y - 1,
        z - 1,
        x + 64,
        y - 1,
        z + 64
    )
}

pub(super) fn no_setup(_: i32, _: i32, _: i32) -> Vec<String> {
    Vec::new()
}

pub(crate) fn redstone(x0: i32, y: i32, z0: i32) -> Vec<String> {
    let mut c = vec![platform(x0, y, z0)];
    let units: Vec<(i32, i32)> = (0..31)
        .flat_map(|row| (0..3).map(move |u| (x0 + 2 + 20 * u, z0 + 1 + 2 * row)))
        .collect();
    for &(x, z) in &units {
        c.push(format!(
            "fill {} {y} {z} {} {y} {z} minecraft:redstone_wire",
            x + 2,
            x + 16
        ));
        c.push(format!(
            "setblock {} {y} {z} minecraft:sticky_piston[facing=up]",
            x + 17
        ));
        c.push(format!("setblock {} {} {z} minecraft:stone", x + 17, y + 1));
    }
    // Two observers facing each other start clocking when the second one is placed.
    for &(x, z) in &units {
        c.push(format!(
            "setblock {x} {y} {z} minecraft:observer[facing=east]"
        ));
        c.push(format!(
            "setblock {} {y} {z} minecraft:observer[facing=west]",
            x + 1
        ));
    }
    c
}

fn pen(x: i32, y: i32, z: i32) -> Vec<String> {
    let wall = |a: (i32, i32), b: (i32, i32)| {
        format!(
            "fill {} {y} {} {} {} {} minecraft:glass",
            a.0,
            a.1,
            b.0,
            y + 1,
            b.1
        )
    };
    vec![
        platform(x, y, z),
        wall((x - 1, z - 1), (x + 64, z - 1)),
        wall((x - 1, z + 64), (x + 64, z + 64)),
        wall((x - 1, z), (x - 1, z + 63)),
        wall((x + 64, z), (x + 64, z + 63)),
    ]
}

pub(crate) fn mobs(x: i32, y: i32, z: i32) -> Vec<String> {
    let mut c = pen(x, y, z);
    for i in 0..500 {
        let cx = f64::from(x) + 2.0 + f64::from(i % 25) * 2.5;
        let cz = f64::from(z) + 2.0 + f64::from(i / 25) * 3.0;
        c.push(format!("summon minecraft:cow {cx} {y} {cz}"));
    }
    c
}

/// A walled 96 × 96 floor of `floor` blocks around the 64 × 64 build area (the observer hovers
/// over its middle), with walls of `wall` blocks `height` high.
fn hall(x: i32, y: i32, z: i32, floor: &str, wall: &str, height: i32) -> Vec<String> {
    let (x0, z0, x1, z1) = (x - 16, z - 16, x + 79, z + 79);
    let top = y + height - 1;
    vec![
        format!(
            "fill {x0} {} {z0} {x1} {} {z1} minecraft:{floor}",
            y - 1,
            y - 1
        ),
        format!("fill {x0} {y} {z0} {x1} {top} {z0} minecraft:{wall}"),
        format!("fill {x0} {y} {z1} {x1} {top} {z1} minecraft:{wall}"),
        format!("fill {x0} {y} {z0} {x0} {top} {z1} minecraft:{wall}"),
        format!("fill {x1} {y} {z0} {x1} {top} {z1} minecraft:{wall}"),
    ]
}

pub(super) fn farm(x: i32, y: i32, z: i32) -> Vec<String> {
    const KINDS: [&str; 4] = ["cow", "sheep", "pig", "chicken"];
    let mut c = hall(x, y, z, "grass_block", "glass", 2);
    for i in 0..4000 {
        let ax = f64::from(x) - 14.5 + f64::from(i % 64) * 1.45;
        let az = f64::from(z) - 14.5 + f64::from(i / 64) * 1.45;
        c.push(format!(
            "summon minecraft:{} {ax:.2} {y} {az:.2}",
            KINDS[(i % 4) as usize]
        ));
    }
    c
}

pub(super) fn monsters(x: i32, y: i32, z: i32) -> Vec<String> {
    // Of every 20 mobs: 8 zombies, 4 skeletons, 3 creepers, 3 spiders, 2 slimes.
    const KINDS: [&str; 20] = [
        "zombie", "skeleton", "zombie", "creeper", "zombie", "spider", "zombie", "skeleton",
        "slime", "zombie", "creeper", "zombie", "spider", "skeleton", "zombie", "creeper", "slime",
        "zombie", "spider", "skeleton",
    ];
    let mut c = vec!["difficulty normal".to_owned()];
    // A closed, dark hall: nothing burns in daylight and spiders stay inside.
    c.extend(hall(x, y, z, "stone", "stone", 3));
    c.push(format!(
        "fill {} {} {} {} {} {} minecraft:stone",
        x - 16,
        y + 3,
        z - 16,
        x + 79,
        y + 3,
        z + 79
    ));
    // The bait: villagers in glass cells nothing can enter or see through.
    let cell = |i: i32| (x - 16 + 12 + 14 * (i % 6), z - 16 + 12 + 14 * (i / 6));
    for i in 0..36 {
        let (cx, cz) = cell(i);
        c.push(format!(
            "fill {} {y} {} {} {} {} minecraft:glass",
            cx - 1,
            cz - 1,
            cx + 1,
            y + 2,
            cz + 1
        ));
        c.push(format!(
            "fill {cx} {y} {cz} {cx} {} {cz} minecraft:air",
            y + 1
        ));
        c.push(format!("summon minecraft:villager {cx}.5 {y} {cz}.5"));
    }
    let mut n = 0;
    for i in 0..46 * 46 {
        let (bx, bz) = (x - 16 + 2 + 2 * (i % 46), z - 16 + 2 + 2 * (i / 46));
        let in_cell = (0..36).any(|j| {
            let (cx, cz) = cell(j);
            (bx - cx).abs() <= 1 && (bz - cz).abs() <= 1
        });
        if in_cell {
            continue;
        }
        let kind = KINDS[n % KINDS.len()];
        n += 1;
        let nbt = if kind == "slime" {
            "{PersistenceRequired:1b,Size:1}"
        } else {
            "{PersistenceRequired:1b}"
        };
        c.push(format!("summon minecraft:{kind} {bx}.5 {y} {bz}.5 {nbt}"));
    }
    c
}

/// 1 000 pigs in a closed 1 × 2 stone pit three blocks high in the middle of the area, the
/// cramming rule off so the crowd stays.
pub(super) fn cramming(x: i32, y: i32, z: i32) -> Vec<String> {
    let (px, pz) = (x + 32, z + 32);
    let mut c = vec![
        "gamerule max_entity_cramming 0".to_owned(),
        format!(
            "fill {} {} {} {} {} {} minecraft:stone",
            px - 1,
            y - 1,
            pz - 1,
            px + 1,
            y + 3,
            pz + 2
        ),
        format!("fill {px} {y} {pz} {px} {} {} minecraft:air", y + 2, pz + 1),
    ];
    // Inside the pit (a pig is 0.9 wide) and not on one spot: pigs on the same spot do not push.
    for i in 0..1000 {
        let ax = f64::from(px) + 0.46 + f64::from(i % 9) * 0.01;
        let az = f64::from(pz) + 0.46 + f64::from(i % 37) * 0.03;
        c.push(format!("summon minecraft:pig {ax:.2} {y} {az:.2}"));
    }
    c
}

pub(super) fn villagers(x: i32, y: i32, z: i32) -> Vec<String> {
    const JOBS: [&str; 10] = [
        "composter",
        "lectern",
        "smoker",
        "barrel",
        "loom",
        "cartography_table",
        "brewing_stand",
        "fletching_table",
        "stonecutter",
        "grindstone",
    ];
    let mut c = hall(x, y, z, "smooth_stone", "glass", 2);
    c.push(format!("setblock {} {y} {} minecraft:bell", x + 32, z + 32));
    for i in 0..400 {
        // One plot of 4 × 4 blocks per villager: bed, job site and room to walk.
        let (px, pz) = (x - 16 + 4 + 4 * (i % 20), z - 16 + 4 + 4 * (i / 20));
        c.push(format!(
            "setblock {px} {y} {pz} minecraft:white_bed[part=foot,facing=north] strict"
        ));
        c.push(format!(
            "setblock {px} {y} {} minecraft:white_bed[part=head,facing=north] strict",
            pz - 1
        ));
        c.push(format!(
            "setblock {} {y} {pz} minecraft:{}",
            px + 2,
            JOBS[(i as usize) % JOBS.len()]
        ));
        c.push(format!(
            "summon minecraft:villager {}.5 {y} {}.5",
            px + 1,
            pz + 1
        ));
    }
    c
}

pub(super) fn mobs_far(x: i32, y: i32, z: i32) -> Vec<String> {
    let mut c = vec![format!(
        "forceload add {} {} {} {}",
        x - 32,
        z - 32,
        x + 95,
        z + 95
    )];
    c.extend(farm(x, y, z));
    c.push(format!("tp {OBSERVER} {} {} {}", x + 2032, y + 40, z + 32));
    c
}

pub(super) fn items(x: i32, y: i32, z: i32) -> Vec<String> {
    let mut c = vec![platform(x, y, z)];
    for i in 0..2000 {
        let ix = f64::from(x) + 1.0 + f64::from(i % 50) * 1.25;
        let iz = f64::from(z) + 1.0 + f64::from(i / 50) * 1.25;
        c.push(format!(
            "summon minecraft:item {ix} {y} {iz} {{Item:{{id:\"minecraft:cobblestone\",count:1}},PickupDelay:32767s,Age:-32768s}}"
        ));
    }
    c
}

pub(super) fn hoppers(x0: i32, y: i32, z0: i32) -> Vec<String> {
    let mut c = vec![platform(x0, y, z0)];
    for i in 0..16 {
        for j in 0..16 {
            let (x, z) = (x0 + 1 + 3 * i, z0 + 1 + 3 * j);
            c.push(format!(
                "setblock {x} {y} {z} minecraft:hopper[facing=east]{{Items:[{{Slot:0b,id:\"minecraft:cobblestone\",count:64}}]}}"
            ));
            c.push(format!(
                "setblock {} {y} {z} minecraft:hopper[facing=south]",
                x + 1
            ));
            c.push(format!(
                "setblock {} {y} {} minecraft:hopper[facing=west]",
                x + 1,
                z + 1
            ));
            c.push(format!(
                "setblock {x} {y} {} minecraft:hopper[facing=north]",
                z + 1
            ));
        }
    }
    c
}

pub(super) fn smelters(x0: i32, y: i32, z0: i32) -> Vec<String> {
    let mut c = vec![platform(x0, y, z0)];
    let stacks = |n: u8, item: &str| {
        (0..n)
            .map(|slot| format!("{{Slot:{slot}b,id:\"minecraft:{item}\",count:64}}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    for i in 0..16 {
        for j in 0..16 {
            let (x, z) = (x0 + 1 + 3 * i, z0 + 1 + 3 * j);
            c.push(format!("setblock {x} {y} {z} minecraft:shulker_box"));
            c.push(format!(
                "setblock {x} {} {z} minecraft:hopper[facing=down]",
                y + 1
            ));
            c.push(format!(
                "setblock {x} {} {z} minecraft:furnace{{Items:[{{Slot:0b,id:\"minecraft:cobblestone\",count:64}},{{Slot:1b,id:\"minecraft:coal\",count:64}}]}}",
                y + 2
            ));
            c.push(format!(
                "setblock {x} {} {z} minecraft:hopper[facing=down]{{Items:[{}]}}",
                y + 3,
                stacks(5, "cobblestone")
            ));
        }
    }
    c
}

pub(super) fn tnt(x: i32, y: i32, z: i32, _: usize) -> Vec<String> {
    vec![
        format!(
            "fill {x} {y} {z} {} {} {} minecraft:tnt",
            x + 15,
            y + 9,
            z + 15
        ),
        format!(
            "summon minecraft:tnt {} {} {} {{fuse:0}}",
            x + 8,
            y + 5,
            z + 8
        ),
    ]
}

pub(super) fn fluids_setup(x: i32, y: i32, z: i32) -> Vec<String> {
    let mut c = pen(x, y, z);
    // Water in the west half, lava in the east half.
    c.push(format!(
        "fill {} {y} {z} {} {} {} minecraft:glass",
        x + 32,
        x + 32,
        y + 1,
        z + 63
    ));
    c
}

pub(super) fn fluids(x: i32, y: i32, z: i32, i: usize) -> Vec<String> {
    if !i.is_multiple_of(2) {
        return ["water", "lava"]
            .iter()
            .map(|f| {
                format!(
                    "fill {x} {y} {z} {} {y} {} minecraft:air replace minecraft:{f}",
                    x + 63,
                    z + 63
                )
            })
            .collect();
    }
    let mut c = Vec::new();
    for gx in 0..4 {
        for gz in 0..8 {
            let (wx, wz) = (x + 4 + 8 * gx, z + 4 + 8 * gz);
            c.push(format!("setblock {wx} {y} {wz} minecraft:water"));
            c.push(format!("setblock {} {y} {wz} minecraft:lava", wx + 32));
        }
    }
    c
}

pub(super) fn light(x: i32, y: i32, z: i32, i: usize) -> Vec<String> {
    let block = if i.is_multiple_of(2) {
        "minecraft:glowstone"
    } else {
        "minecraft:air"
    };
    vec![format!(
        "fill {x} {y} {z} {} {} {} {block}",
        x + 31,
        y + 31,
        z + 31
    )]
}

// --- Publishing: latest.json, history.json and README.md ---
