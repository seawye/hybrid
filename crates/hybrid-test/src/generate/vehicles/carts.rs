//! Minecarts of the `vehicles` family. The track runs east along z = 2 at y = -60 (the ground
//! is the grass at y = -61); the cart under test starts at x = 2.5 unless an action says
//! otherwise, and the client player (where there is one) stands west of it at x = 0.5.

use super::{Build, attack, input, interact, look, select};

/// The actions every minecart does.
pub(super) const ACTIONS: &[&str] = &[
    "straight",
    "junction",
    "slopes",
    "powered",
    "activator",
    "detector",
    "collide",
    "stack",
    "fall",
    "crash",
    "ride",
    "interact",
    "break",
    "chunk_border",
    "portal",
    "water",
    "hoppers",
];

/// A kind of minecart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cart {
    Plain,
    Chest,
    Hopper,
    Furnace,
    Tnt,
    CommandBlock,
    Spawner,
}

impl Cart {
    /// The kind of the minecart entity type with registry path `path`.
    pub(super) fn of(path: &str) -> Result<Cart, String> {
        Ok(match path {
            "minecart" => Cart::Plain,
            "chest_minecart" => Cart::Chest,
            "hopper_minecart" => Cart::Hopper,
            "furnace_minecart" => Cart::Furnace,
            "tnt_minecart" => Cart::Tnt,
            "command_block_minecart" => Cart::CommandBlock,
            "spawner_minecart" => Cart::Spawner,
            other => return Err(format!("minecart {other}: unknown")),
        })
    }

    /// What the cart under test starts with.
    fn nbt(self) -> &'static str {
        match self {
            Cart::Plain | Cart::Tnt => "",
            Cart::Chest | Cart::Hopper => {
                "{Items:[{Slot:0b,id:\"minecraft:cobblestone\",count:5},\
                 {Slot:1b,id:\"minecraft:diamond_sword\",count:1}]}"
            }
            Cart::Furnace => "{Fuel:400s,PushX:1d,PushZ:0d}",
            Cart::CommandBlock => "{Command:\"setblock ~ ~2 ~ minecraft:gold_block\"}",
            Cart::Spawner => "{SpawnData:{entity:{id:\"minecraft:chicken\"}},Delay:20s}",
        }
    }

    /// The saved data the probes compare besides position and motion.
    fn keys(self) -> &'static [&'static str] {
        match self {
            Cart::Plain | Cart::Spawner => &[],
            Cart::Chest => &["Items"],
            Cart::Hopper => &["Items", "Enabled"],
            Cart::Furnace => &["Fuel", "PushX", "PushZ"],
            Cart::Tnt => &["fuse"],
            // `LastOutput` starts with the time of day.
            Cart::CommandBlock => &["SuccessCount"],
        }
    }

    fn container(self) -> bool {
        matches!(self, Cart::Chest | Cart::Hopper)
    }
}

const Z: i32 = 2;
const Y: i32 = -60;
const START: [f64; 3] = [2.5, -60.0, 2.5];
const RAIL: &str = "minecraft:rail[shape=east_west]";

pub(super) fn scenario(b: &mut Build, cart: Cart, action: &str) -> Result<(), String> {
    match action {
        "straight" => straight(b, cart),
        "junction" => junction(b, cart),
        "slopes" => slopes(b, cart),
        "powered" => powered(b, cart),
        "activator" => activator(b, cart),
        "detector" => detector(b, cart),
        "collide" => collide(b, cart),
        "stack" => stack(b, cart),
        "fall" => fall(b, cart),
        "crash" => crash(b, cart),
        "ride" => ride(b, cart),
        "interact" => use_cart(b, cart),
        "break" => breaking(b, cart),
        "chunk_border" => chunk_border(b, cart),
        "portal" => portal(b, cart),
        "water" => water(b, cart),
        "hoppers" => hoppers(b, cart),
        other => return Err(format!("minecart action {other}: unknown")),
    }
    Ok(())
}

/// Plain rails from x0 to x1 (inclusive) along z at y.
fn rails(b: &mut Build, x0: i32, x1: i32, z: i32, y: i32) {
    b.fill([x0, y, z], [x1, y, z], RAIL);
}

/// Waits `ticks` in steps of `every`, probing the cart after each.
fn watch(b: &mut Build, cart: Cart, ticks: u32, every: u32) {
    let mut left = ticks;
    while left > 0 {
        let step = every.min(left);
        b.s.wait(step);
        left -= step;
        b.probe(cart.keys());
    }
}

/// Another cart of the same kind (without the start data of the one under test).
fn other(b: &mut Build, pos: [f64; 3], motion: [f64; 3]) {
    let [dx, dy, dz] = motion;
    b.summon(b.kind, pos, &format!("{{Motion:[{dx}d,{dy}d,{dz}d]}}"));
}

/// Derailing: the cart leaves a track that ends in the air, a second one runs into a block at
/// the end of its track.
fn straight(b: &mut Build, cart: Cart) {
    b.vehicle(START, -90.0, [0.4, 0.0, 0.0], cart.nbt());
    rails(b, 1, 9, Z, Y);
    rails(b, 1, 9, 6, Y);
    b.set([10, Y, 6], "minecraft:stone");
    other(b, [2.5, -60.0, 6.5], [0.4, 0.0, 0.0]);
    watch(b, cart, 60, 15);
}

/// A T junction at x = 9 with branches north and south, switched by a redstone block between
/// two carts; a third cart comes up the south branch.
fn junction(b: &mut Build, cart: Cart) {
    b.vehicle(START, -90.0, [0.4, 0.0, 0.0], cart.nbt());
    rails(b, 1, 8, Z, Y);
    b.fill([9, Y, -1], [9, Y, 1], "minecraft:rail[shape=north_south]");
    b.fill([9, Y, 3], [9, Y, 9], "minecraft:rail[shape=north_south]");
    b.setup
        .push(serde_json::json!({"op": "place", "pos": [9, Y, Z], "block": "minecraft:rail"}));
    watch(b, cart, 30, 10);
    b.s.command("setblock 10 -60 2 minecraft:redstone_block");
    other(b, START, [0.4, 0.0, 0.0]);
    watch(b, cart, 30, 10);
    b.s.command("setblock 10 -60 2 minecraft:air");
    other(b, [9.5, -60.0, 8.5], [0.0, 0.0, -0.4]);
    watch(b, cart, 40, 10);
}

/// Up a chain of three ascending rails, along the top and down three descending ones; a second
/// cart starts at rest on the top of a second such track and rolls down both sides' slopes.
fn slopes(b: &mut Build, cart: Cart) {
    b.vehicle(START, -90.0, [0.4, 0.0, 0.0], cart.nbt());
    for z in [Z, 6] {
        rails(b, 1, 4, z, Y);
        for x in 5..=7 {
            let y = Y + x - 5;
            if y > Y {
                b.fill([x, Y, z], [x, y - 1, z], "minecraft:stone");
            }
            b.set([x, y, z], "minecraft:rail[shape=ascending_east]");
        }
        b.fill([8, Y, z], [10, Y + 2, z], "minecraft:stone");
        rails(b, 8, 10, z, Y + 3);
        for x in 11..=13 {
            let y = Y + 13 - x;
            if y > Y {
                b.fill([x, Y, z], [x, y - 1, z], "minecraft:stone");
            }
            b.set([x, y, z], "minecraft:rail[shape=ascending_west]");
        }
        rails(b, 14, 22, z, Y);
    }
    other(b, [9.5, -57.0, 6.5], [-0.1, 0.0, 0.0]);
    watch(b, cart, 100, 20);
}

/// From rest on a powered rail against a block, through a powered section and onto two
/// unpowered powered rails that brake it.
fn powered(b: &mut Build, cart: Cart) {
    b.vehicle([1.5, -60.0, 2.5], -90.0, [0.0, 0.0, 0.0], cart.nbt());
    b.set([0, Y, Z], "minecraft:stone");
    b.set([1, -61, Z], "minecraft:redstone_block");
    b.set(
        [1, Y, Z],
        "minecraft:powered_rail[shape=east_west,powered=true]",
    );
    rails(b, 2, 8, Z, Y);
    b.fill([9, -61, Z], [11, -61, Z], "minecraft:redstone_block");
    b.fill(
        [9, Y, Z],
        [11, Y, Z],
        "minecraft:powered_rail[shape=east_west,powered=true]",
    );
    rails(b, 12, 16, Z, Y);
    b.fill(
        [17, Y, Z],
        [18, Y, Z],
        "minecraft:powered_rail[shape=east_west,powered=false]",
    );
    rails(b, 19, 23, Z, Y);
    watch(b, cart, 80, 20);
}

/// Over a powered activator rail and an unpowered one, with a pig riding it (thrown off by the
/// activation where it can ride at all).
fn activator(b: &mut Build, cart: Cart) {
    b.vehicle(START, -90.0, [0.3, 0.0, 0.0], cart.nbt());
    rails(b, 1, 20, Z, Y);
    b.fill([6, -61, Z], [7, -61, Z], "minecraft:redstone_block");
    b.fill(
        [6, Y, Z],
        [7, Y, Z],
        "minecraft:activator_rail[shape=east_west,powered=true]",
    );
    b.set(
        [12, Y, Z],
        "minecraft:activator_rail[shape=east_west,powered=false]",
    );
    b.summon("minecraft:pig", START, "{NoAI:1b}");
    b.s.command("ride @e[type=minecraft:pig,limit=1] mount @e[tag=main,limit=1]");
    // A primed TNT minecart explodes 80 ticks after the rail.
    watch(b, cart, 120, 20);
}

/// Slowly over a detector rail with a comparator and a lamp; a second cart stands on a second
/// detector rail.
fn detector(b: &mut Build, cart: Cart) {
    b.vehicle(START, -90.0, [0.1, 0.0, 0.0], cart.nbt());
    for z in [Z, 6] {
        rails(b, 1, 10, z, Y);
        b.set(
            [6, Y, z],
            "minecraft:detector_rail[shape=east_west,powered=false]",
        );
        b.set(
            [6, Y, z + 1],
            "minecraft:comparator[facing=north,mode=compare,powered=false]",
        );
        b.set([6, Y, z + 2], "minecraft:redstone_lamp[lit=false]");
        b.set([6, Y, z - 1], "minecraft:redstone_lamp[lit=false]");
    }
    b.summon(b.kind, [6.5, -60.0, 6.5], cart.nbt());
    watch(b, cart, 80, 20);
}

/// Head on into another cart of its kind, after hitting a plain minecart at rest.
fn collide(b: &mut Build, cart: Cart) {
    b.vehicle(START, -90.0, [0.4, 0.0, 0.0], cart.nbt());
    rails(b, 1, 22, Z, Y);
    b.summon("minecraft:minecart", [7.5, -60.0, 2.5], "");
    other(b, [16.5, -60.0, 2.5], [-0.4, 0.0, 0.0]);
    watch(b, cart, 80, 20);
}

/// Eight carts of its kind on one spot and four more next to it, then one more rolling into
/// them.
fn stack(b: &mut Build, cart: Cart) {
    b.vehicle([8.5, -60.0, 2.5], -90.0, [0.0, 0.0, 0.0], cart.nbt());
    rails(b, 1, 22, Z, Y);
    for _ in 0..7 {
        other(b, [8.5, -60.0, 2.5], [0.0, 0.0, 0.0]);
    }
    for x in 9..13 {
        other(b, [f64::from(x) + 0.5, -60.0, 2.5], [0.0, 0.0, 0.0]);
    }
    b.s.wait(20);
    other(b, START, [0.4, 0.0, 0.0]);
    watch(b, cart, 100, 20);
}

/// Off the end of a track four blocks up, onto the ground next to a chest of items.
fn fall(b: &mut Build, cart: Cart) {
    b.vehicle([2.5, -56.0, 2.5], -90.0, [0.4, 0.0, 0.0], cart.nbt());
    b.fill([0, Y, Z], [7, -57, Z], "minecraft:stone");
    rails(b, 0, 7, Z, -56);
    chest(b, [11, Y, 3]);
    watch(b, cart, 80, 20);
}

/// A chest at `pos` holding items.
fn chest(b: &mut Build, pos: [i32; 3]) {
    b.set(pos, "minecraft:chest[facing=north]");
    let [x, y, z] = pos;
    b.s.command(format!(
        "data merge block {x} {y} {z} {{Items:[{{Slot:0b,id:\"minecraft:iron_ingot\",count:9}},\
         {{Slot:4b,id:\"minecraft:shulker_box\",count:1,components:{{\"minecraft:container\":\
         [{{slot:0,item:{{id:\"minecraft:gold_ingot\",count:3}}}}]}}}}]}}"
    ));
}

/// Into a wall at the end of its track at full speed, between a chest and a hopper of items
/// and next to a chest minecart of items.
fn crash(b: &mut Build, cart: Cart) {
    b.vehicle(START, -90.0, [0.4, 0.0, 0.0], cart.nbt());
    rails(b, 1, 10, Z, Y);
    b.fill([11, Y, 1], [11, -59, 3], "minecraft:stone");
    chest(b, [10, Y, 1]);
    b.set([10, Y, 3], "minecraft:hopper[facing=down,enabled=true]");
    b.s.command("data merge block 10 -60 3 {Items:[{Slot:0b,id:\"minecraft:redstone\",count:12}]}");
    rails(b, 6, 10, 5, Y);
    b.summon(
        "minecraft:chest_minecart",
        [9.5, -60.0, 5.5],
        "{Items:[{Slot:0b,id:\"minecraft:emerald\",count:7}]}",
    );
    watch(b, cart, 100, 20);
}

/// The client player gets in (or opens it), turns east and holds forward, lets go, and gets
/// out with shift.
fn ride(b: &mut Build, cart: Cart) {
    b.vehicle(START, -90.0, [0.0, 0.0, 0.0], cart.nbt());
    b.player([0.5, -60.0, 2.5], -90.0);
    rails(b, 1, 22, Z, Y);
    b.s.wait(1);
    interact(&mut b.s, "vehicle", false);
    let menu = cart.container().then(|| b.s.opened());
    b.s.wait(2);
    for _ in 0..20 {
        look(&mut b.s, -90.0);
        input(&mut b.s, true, false, false);
        b.s.wait(1);
    }
    input(&mut b.s, false, false, false);
    b.probe(cart.keys());
    b.s.wait(20);
    if let Some(id) = menu {
        b.s.close(id);
    }
    input(&mut b.s, false, false, true);
    b.s.wait(2);
    input(&mut b.s, false, false, false);
    watch(b, cart, 30, 10);
}

/// The client player uses it with coal twice (fuel for a furnace minecart, a menu or a seat
/// otherwise) and once more sneaking with an empty hand.
fn use_cart(b: &mut Build, cart: Cart) {
    b.vehicle(START, -90.0, [0.0, 0.0, 0.0], cart.nbt());
    b.player([0.5, -60.0, 2.5], -90.0);
    rails(b, 1, 22, Z, Y);
    b.s.give(0, "minecraft:coal", 3);
    b.s.wait(1);
    for _ in 0..2 {
        interact(&mut b.s, "vehicle", false);
        if cart.container() {
            let id = b.s.opened();
            b.s.wait(2);
            b.s.close(id);
        }
        b.s.wait(10);
        b.probe(cart.keys());
        input(&mut b.s, false, false, true);
        b.s.wait(1);
        input(&mut b.s, false, false, false);
        b.s.wait(5);
    }
    select(&mut b.s, 1);
    b.s.wait(1);
    interact(&mut b.s, "vehicle", true);
    if cart.container() {
        let id = b.s.opened();
        b.s.wait(2);
        b.s.close(id);
    }
    watch(b, cart, 40, 10);
}

/// The client player hits it with its fist while it rolls past, then breaks it with a sword
/// (its contents spill, a TNT minecart moving that slowly drops as an item).
fn breaking(b: &mut Build, cart: Cart) {
    b.vehicle(START, -90.0, [0.05, 0.0, 0.0], cart.nbt());
    b.player([2.5, -60.0, 4.5], 180.0);
    rails(b, 1, 22, Z, Y);
    b.s.give(1, "minecraft:diamond_sword", 1);
    b.s.wait(1);
    attack(&mut b.s, "vehicle");
    b.s.wait(12);
    b.probe(cart.keys());
    select(&mut b.s, 1);
    b.s.wait(1);
    attack(&mut b.s, "vehicle");
    watch(b, cart, 60, 20);
}

/// Along powered rails out of the forced chunks: it stops where entities stop ticking, goes on
/// once its chunk is forced, stops again, is unloaded with its chunk, loaded again and goes on.
fn chunk_border(b: &mut Build, cart: Cart) {
    // Chunks -1..=1 are forced for the region: chunk 2 (x 32..47) is block ticking only,
    // chunk 3 a border chunk.
    b.region = [[0, -61, 0], [15, -57, 4]];
    b.vehicle([26.5, -60.0, 2.5], -90.0, [0.4, 0.0, 0.0], cart.nbt());
    b.fill([24, -61, Z], [60, -61, Z], "minecraft:redstone_block");
    b.fill(
        [24, Y, Z],
        [60, Y, Z],
        "minecraft:powered_rail[shape=east_west,powered=true]",
    );
    b.set([61, Y, Z], "minecraft:stone");
    watch(b, cart, 25, 5);
    b.chunks("force", &[[2, 0]]);
    watch(b, cart, 50, 10);
    // Chunk 3 is three chunks from the nearest forced one now: unloaded with the cart.
    b.chunks("unforce", &[[1, -1], [1, 0], [1, 1], [2, 0]]);
    watch(b, cart, 10, 5);
    b.chunks("force", &[[1, -1], [1, 0], [1, 1], [2, 0]]);
    watch(b, cart, 10, 5);
    b.chunks("force", &[[3, 0]]);
    watch(b, cart, 40, 10);
}

/// Into a nether portal at the end of its track.
fn portal(b: &mut Build, cart: Cart) {
    b.vehicle(START, -90.0, [0.4, 0.0, 0.0], cart.nbt());
    rails(b, 1, 6, Z, Y);
    b.portal();
    watch(b, cart, 60, 10);
}

/// Through waterlogged rails.
fn water(b: &mut Build, cart: Cart) {
    b.vehicle(START, -90.0, [0.4, 0.0, 0.0], cart.nbt());
    rails(b, 1, 16, Z, Y);
    b.fill(
        [5, Y, Z],
        [9, Y, Z],
        "minecraft:rail[shape=east_west,waterlogged=true]",
    );
    b.fill([4, -61, 1], [10, -61, 3], "minecraft:stone");
    b.fill([5, Y, 1], [9, Y, 1], "minecraft:water");
    b.fill([5, Y, 3], [9, Y, 3], "minecraft:water");
    watch(b, cart, 80, 20);
}

/// At rest between a hopper above (loading it) and a hopper below into a chest (unloading
/// it), the minecart unloader of storage systems.
fn hoppers(b: &mut Build, cart: Cart) {
    b.vehicle([4.5, -60.0, 2.5], -90.0, [0.0, 0.0, 0.0], cart.nbt());
    rails(b, 1, 8, Z, Y);
    b.set([4, -61, Z], "minecraft:hopper[facing=down,enabled=true]");
    b.set([4, -62, Z], "minecraft:chest[facing=north]");
    b.set([4, -59, Z], "minecraft:hopper[facing=down,enabled=true]");
    b.s.command(
        "data merge block 4 -59 2 {Items:[{Slot:0b,id:\"minecraft:cobblestone\",count:10},\
         {Slot:1b,id:\"minecraft:bone\",count:3}]}",
    );
    watch(b, cart, 200, 40);
}
