//! Boats and rafts of the `vehicles` family. A pool of water fills x 0..=15, z 3..=12 at
//! y = -61 (its surface at y = -60); the client player (where there is one) stands on the
//! bank north of it at (4.5, -60, 2.5), looking south.

use hybrid_protocol::packets::play::serverbound::{ContainerInput, PlayerAction, PlayerCommand};

use super::{Build, PLAYER, attack, input, interact, select, steer};

/// The actions every boat does.
pub(super) const ACTIONS: &[&str] = &[
    "drift",
    "ride",
    "collide",
    "stack",
    "ice",
    "fall",
    "break",
    "open",
    "pickup",
    "seats",
    "chunk_border",
    "portal",
];

/// What a chest boat under test starts with.
const ITEMS: &str = "{Items:[{Slot:0b,id:\"minecraft:cobblestone\",count:5},\
                     {Slot:1b,id:\"minecraft:diamond_sword\",count:1}]}";

/// Where a boat floats in the pool.
const IN_POOL: [f64; 3] = [4.5, -60.0, 4.5];

/// A boat sunk to the bottom of the pool: its eyes are under water, so nobody can get in.
const SUNK: [f64; 3] = [4.5, -61.0, 4.5];

pub(super) fn scenario(b: &mut Build, chest: bool, action: &str) -> Result<(), String> {
    let keys: &[&str] = if chest { &["Items"] } else { &[] };
    let nbt = if chest { ITEMS } else { "" };
    match action {
        "drift" => drift(b, nbt),
        "ride" => ride(b, nbt),
        "collide" => collide(b, nbt),
        "stack" => stack(b, nbt),
        "ice" => ice(b, nbt),
        "fall" => fall(b, nbt),
        "break" => breaking(b, nbt, keys),
        "open" => open(b, nbt, chest),
        "pickup" => pickup(b, nbt),
        "seats" => seats(b, nbt),
        "chunk_border" => chunk_border(b, nbt, keys),
        "portal" => portal(b, nbt),
        other => return Err(format!("boat action {other}: unknown")),
    }
    watch(b, keys, 60, 20);
    Ok(())
}

fn pool(b: &mut Build) {
    b.fill([0, -61, 3], [15, -61, 12], "minecraft:water");
}

fn watch(b: &mut Build, keys: &[&str], ticks: u32, every: u32) {
    let mut left = ticks;
    while left > 0 {
        let step = every.min(left);
        b.s.wait(step);
        left -= step;
        b.probe(keys);
    }
}

/// Another boat of the same kind.
fn other(b: &mut Build, pos: [f64; 3], motion: [f64; 3], extra: &str) {
    let [dx, dy, dz] = motion;
    b.summon(
        b.kind,
        pos,
        &format!("{{Motion:[{dx}d,{dy}d,{dz}d]{extra}}}"),
    );
}

/// Carried along a channel of flowing water.
fn drift(b: &mut Build, nbt: &str) {
    b.vehicle([2.5, -60.0, 9.0], -90.0, [0.0, 0.0, 0.0], nbt);
    b.fill([0, -60, 7], [14, -60, 7], "minecraft:stone");
    b.fill([0, -60, 10], [14, -60, 10], "minecraft:stone");
    b.set([0, -60, 8], "minecraft:stone");
    b.set([0, -60, 9], "minecraft:stone");
    b.s.command("fill 1 -60 8 1 -60 9 minecraft:water");
}

/// The client player gets in, paddles south with its moves sent (one too far, which the
/// server takes back), and gets out with shift.
fn ride(b: &mut Build, nbt: &str) {
    pool(b);
    b.vehicle(IN_POOL, 0.0, [0.0, 0.0, 0.0], nbt);
    b.player([4.5, -60.0, 2.5], 0.0);
    b.s.wait(5);
    interact(&mut b.s, "vehicle", false);
    b.s.wait(3);
    steer(&mut b.s, [4.5, -60.0, 4.5], [0.0, 0.0, 0.15], 20, 0.0, true);
    super::move_vehicle(&mut b.s, [4.5, -60.0, 24.5], 0.0, false);
    b.s.wait(5);
    b.probe(&[]);
    input(&mut b.s, false, false, true);
    b.s.wait(2);
    input(&mut b.s, false, false, false);
}

/// Into a boat of its kind coming the other way, then into the bank.
fn collide(b: &mut Build, nbt: &str) {
    pool(b);
    b.vehicle([3.5, -60.0, 7.5], -90.0, [0.5, 0.0, 0.0], nbt);
    other(b, [11.5, -60.0, 7.5], [-0.5, 0.0, 0.0], "");
    watch(b, &[], 40, 20);
}

/// Eight boats of its kind on one spot and four more next to it.
fn stack(b: &mut Build, nbt: &str) {
    pool(b);
    b.vehicle([7.5, -60.0, 7.5], 0.0, [0.0, 0.0, 0.0], nbt);
    for _ in 0..7 {
        other(b, [7.5, -60.0, 7.5], [0.0, 0.0, 0.0], "");
    }
    for x in 8..12 {
        other(b, [f64::from(x) + 0.5, -60.0, 8.5], [0.0, 0.0, 0.0], "");
    }
    watch(b, &[], 40, 20);
}

/// Sliding along blue ice into a wall, a second one along packed ice.
fn ice(b: &mut Build, nbt: &str) {
    b.fill([0, -61, 1], [22, -61, 3], "minecraft:blue_ice");
    b.fill([0, -61, 6], [22, -61, 8], "minecraft:packed_ice");
    b.fill([23, -60, 0], [23, -59, 9], "minecraft:stone");
    b.vehicle([1.5, -60.0, 2.5], -90.0, [1.0, 0.0, 0.0], nbt);
    other(b, [1.5, -60.0, 7.5], [1.0, 0.0, 0.0], "");
    watch(b, &[], 40, 20);
}

/// Six blocks down onto grass; a second one of its kind with a pig in it into the pool.
fn fall(b: &mut Build, nbt: &str) {
    pool(b);
    b.vehicle([3.5, -54.0, 1.5], 0.0, [0.0, 0.0, 0.0], nbt);
    other(
        b,
        [6.5, -54.0, 7.5],
        [0.0, 0.0, 0.0],
        ",Passengers:[{id:\"minecraft:pig\",NoAI:1b}]",
    );
}

/// The client player hits it on land with its fist, then breaks it with a sword (a chest
/// boat's items spill).
fn breaking(b: &mut Build, nbt: &str, keys: &[&str]) {
    b.vehicle([4.5, -60.0, 4.5], 0.0, [0.0, 0.0, 0.0], nbt);
    b.player([4.5, -60.0, 2.5], 0.0);
    b.s.give(1, "minecraft:diamond_sword", 1);
    b.s.wait(5);
    attack(&mut b.s, "vehicle");
    b.s.wait(12);
    b.probe(keys);
    select(&mut b.s, 1);
    b.s.wait(1);
    attack(&mut b.s, "vehicle");
}

/// The client player uses it sneaking (a chest boat opens), takes an item out, tries to get in
/// while it lies sunk at the bottom of the pool, then gets in once it floats, opens its
/// inventory from the seat and gets out.
fn open(b: &mut Build, nbt: &str, chest: bool) {
    pool(b);
    b.vehicle(SUNK, 0.0, [0.0, 0.0, 0.0], nbt);
    b.player([4.5, -60.0, 2.5], 0.0);
    b.s.wait(5);
    interact(&mut b.s, "vehicle", true);
    b.s.wait(2);
    if chest {
        let id = b.s.opened();
        b.s.click(id, 0, 0, ContainerInput::QuickMove);
        b.s.wait(2);
        b.s.close(id);
    }
    b.s.wait(3);
    interact(&mut b.s, "vehicle", false);
    b.s.wait(3);
    b.s.command("tp @e[tag=main,limit=1] 4.5 -60 4.5");
    b.s.wait(3);
    interact(&mut b.s, "vehicle", false);
    b.s.wait(3);
    b.s.packet(
        &PlayerCommand {
            entity_id: 0,
            action: PlayerAction::OpenInventory,
            data: 0,
        },
        Some(PLAYER),
    );
    b.s.wait(2);
    let id = b.s.opened();
    if chest {
        b.s.click(id, 1, 0, ContainerInput::QuickMove);
        b.s.wait(2);
    }
    b.s.close(id);
    b.s.wait(2);
    input(&mut b.s, false, false, true);
    b.s.wait(2);
    input(&mut b.s, false, false, false);
}

/// Sliding on blue ice into a pig and a cow that it picks up.
fn pickup(b: &mut Build, nbt: &str) {
    b.fill([0, -61, 1], [22, -61, 3], "minecraft:blue_ice");
    b.vehicle([1.5, -60.0, 2.5], -90.0, [0.6, 0.0, 0.0], nbt);
    b.summon("minecraft:pig", [8.5, -60.0, 2.5], "{NoAI:1b}");
    b.summon("minecraft:cow", [14.5, -60.0, 2.5], "{NoAI:1b}");
    watch(b, &[], 40, 10);
}

/// A pig sits in it; the client player takes the other seat, paddles and gets out.
fn seats(b: &mut Build, nbt: &str) {
    pool(b);
    b.vehicle(IN_POOL, 0.0, [0.0, 0.0, 0.0], nbt);
    b.player([4.5, -60.0, 2.5], 0.0);
    b.summon("minecraft:pig", IN_POOL, "{NoAI:1b}");
    b.s.command("ride @e[type=minecraft:pig,limit=1] mount @e[tag=main,limit=1]");
    b.s.wait(5);
    interact(&mut b.s, "vehicle", false);
    b.s.wait(3);
    b.probe(&[]);
    steer(&mut b.s, [4.5, -60.0, 4.5], [0.0, 0.0, 0.1], 10, 0.0, true);
    input(&mut b.s, false, false, true);
    b.s.wait(2);
    input(&mut b.s, false, false, false);
}

/// Sliding along blue ice out of the forced chunks (like a minecart's `chunk_border`).
fn chunk_border(b: &mut Build, nbt: &str, keys: &[&str]) {
    b.region = [[0, -61, 0], [15, -57, 4]];
    b.fill([24, -61, 1], [62, -61, 3], "minecraft:blue_ice");
    b.fill([63, -60, 1], [63, -60, 3], "minecraft:stone");
    b.vehicle([26.5, -60.0, 2.5], -90.0, [1.2, 0.0, 0.0], nbt);
    watch(b, keys, 25, 5);
    b.chunks("force", &[[2, 0]]);
    watch(b, keys, 30, 10);
    b.chunks("unforce", &[[1, -1], [1, 0], [1, 1], [2, 0]]);
    watch(b, keys, 10, 5);
    b.chunks("force", &[[1, -1], [1, 0], [1, 1], [2, 0]]);
    watch(b, keys, 10, 5);
    b.chunks("force", &[[3, 0]]);
}

/// Sliding on blue ice into a nether portal.
fn portal(b: &mut Build, nbt: &str) {
    b.fill([0, -61, 2], [6, -61, 3], "minecraft:blue_ice");
    b.vehicle([1.5, -60.0, 3.0], -90.0, [0.6, 0.0, 0.0], nbt);
    b.portal();
}
