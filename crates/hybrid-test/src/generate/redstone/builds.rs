//! The machines of the `redstone` family, in their own coordinates (they work towards +x).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "indices of the machines' few parts (under 10) as coordinates and ticks"
)]

use super::{Act, Build, Expect, Pos, Shape};

const WIRE: &str = "minecraft:redstone_wire";
const STONE: &str = "minecraft:stone";
const GLASS: &str = "minecraft:glass";
const BRICKS: &str = "minecraft:stone_bricks";
const SLIME: &str = "minecraft:slime_block";
const POWER: &str = "minecraft:redstone_block";
const AIR: &str = "minecraft:air";
const HONEY: &str = "minecraft:honey_block";

/// Every machine.
pub fn all() -> Vec<Build> {
    vec![
        sorter(),
        door(),
        extender(false),
        extender(true),
        flying_machine(false),
        flying_machine(true),
        zero_tick(),
        update_order(),
    ]
}

fn block(shapes: &mut Vec<Shape>, pos: Pos, state: &'static str) {
    shapes.push(Shape::Block(pos, state));
}

/// Power at `pos` switched by a redstone block: `(tick, on)` pairs.
fn toggles(actions: &mut Vec<Act>, pos: Pos, schedule: &[(u32, bool)]) {
    for (tick, on) in schedule {
        actions.push(Act::Place(*tick, pos, if *on { POWER } else { AIR }));
    }
}

/// The sorted items and their filter hoppers' slices.
const SORTED: [&str; 5] = [
    "minecraft:redstone",
    "minecraft:iron_ingot",
    "minecraft:gold_ingot",
    "minecraft:emerald",
    "minecraft:lapis_lazuli",
];

/// A five-slice hopper item sorter fed by summoned items. Per slice: the stream hopper above
/// a filter hopper (64 + 24 of its item and three named sticks: comparator level 4) that
/// points at its comparator; the comparator's signal runs four wires on glass to a stone
/// that holds the torch locking the hopper below the filter. A second item raises the level
/// to 5, the last wire powers the stone, the torch goes off and the unlocked hopper takes
/// one item into the chest.
fn sorter() -> Build {
    let mut s = Vec::new();
    let mut a = Vec::new();
    let slices = SORTED.len() as i32;
    let last = 4 * (slices - 1) + 3;
    for x in -1..=last {
        block(
            &mut s,
            [x, 3, 0],
            "minecraft:hopper[enabled=true,facing=east]",
        );
    }
    block(
        &mut s,
        [last + 1, 3, 0],
        "minecraft:chest[facing=west,type=single,waterlogged=false]",
    );
    for (i, item) in SORTED.iter().enumerate() {
        let c = 4 * i as i32 + 2;
        // The torch before the hopper it locks: the setup has no neighbour updates.
        block(&mut s, [c - 2, 1, 0], STONE);
        block(
            &mut s,
            [c - 1, 1, 0],
            "minecraft:redstone_wall_torch[facing=east,lit=true]",
        );
        block(
            &mut s,
            [c, 2, 0],
            "minecraft:hopper[enabled=true,facing=south]",
        );
        block(
            &mut s,
            [c, 1, 0],
            "minecraft:hopper[enabled=false,facing=down]",
        );
        block(
            &mut s,
            [c, 0, 0],
            "minecraft:chest[facing=north,type=single,waterlogged=false]",
        );
        block(
            &mut s,
            [c, 2, -1],
            "minecraft:comparator[facing=south,mode=compare,powered=false]",
        );
        block(&mut s, [c, 1, -1], GLASS);
        // The glass before the wire on it: wire set on air is dropped.
        for (x, z) in [(c, -2), (c - 1, -2), (c - 2, -2), (c - 2, -1)] {
            block(&mut s, [x, 1, z], GLASS);
            block(&mut s, [x, 2, z], WIRE);
        }
        block(&mut s, [c - 2, 2, 0], WIRE);
        a.push(Act::Items(
            1,
            [c, 2, 0],
            vec![
                (0, item, 64, None),
                (1, item, 24, None),
                (2, "minecraft:stick", 1, Some("filter")),
                (3, "minecraft:stick", 1, Some("filter")),
                (4, "minecraft:stick", 1, Some("filter")),
            ],
        ));
    }
    for (i, item) in SORTED.iter().enumerate() {
        a.push(Act::Summon(2 + i as u32, [-1, 4, 0], 0.2, item, 3));
    }
    a.push(Act::Summon(8, [-1, 4, 0], 0.2, "minecraft:cobblestone", 4));
    let end = 420;
    // Each item in its own slice (two in the chest, one held in the locked hopper), the
    // filters as they were, the cobblestone in the overflow chest, nothing left anywhere else.
    let mut e = Vec::new();
    for (i, item) in SORTED.iter().enumerate() {
        let c = 4 * i as i32 + 2;
        e.push(Expect::Items(end, [c, 0, 0], vec![(item, 2)]));
        e.push(Expect::Items(end, [c, 1, 0], vec![(item, 1)]));
        e.push(Expect::Items(
            end,
            [c, 2, 0],
            vec![(item, 88), ("minecraft:stick", 3)],
        ));
    }
    for x in -1..=last {
        e.push(Expect::Items(end, [x, 3, 0], vec![]));
    }
    e.push(Expect::Items(
        end,
        [last + 1, 3, 0],
        vec![("minecraft:cobblestone", 4)],
    ));
    e.push(Expect::Entities(end, "minecraft:item", None, 0));
    Build {
        name: "sorter".into(),
        description: "A five-slice hopper item sorter (filter hoppers read by comparators, \
            torch-locked hoppers, wires on glass) sorts 15 summoned items and passes 4 \
            cobblestone to the overflow chest."
            .into(),
        shapes: s,
        actions: a,
        reach: vec![[-1, 5, 0]],
        ticks: end,
        level_rng: false,
        expect: e,
    }
}

/// A 2×2 sticky piston door: the lintel blocks above the upper pistons turn into redstone
/// blocks and back (both in the same tick) and power them; the lower ones only by
/// quasi-connectivity, when the upper ones' moves update them. (Driven by a wire bus on the
/// lintel, the far half missed the update of the bus switching off at some places and stayed
/// closed in Vanilla.)
fn door() -> Build {
    let mut s = Vec::new();
    let mut a = Vec::new();
    for z in -3..=4 {
        block(&mut s, [0, 0, z], STONE);
        block(&mut s, [0, 3, z], STONE);
    }
    for y in 1..=2 {
        block(
            &mut s,
            [0, y, -2],
            "minecraft:sticky_piston[extended=false,facing=south]",
        );
        block(&mut s, [0, y, -1], BRICKS);
        block(
            &mut s,
            [0, y, 3],
            "minecraft:sticky_piston[extended=false,facing=north]",
        );
        block(&mut s, [0, y, 2], BRICKS);
    }
    let schedule = [
        (5, true),
        (40, false),
        (60, true),
        (61, false),
        (80, true),
        (82, false),
        (100, true),
        (100, false),
    ];
    for (tick, on) in schedule {
        for z in [-2, 3] {
            a.push(Act::Place(tick, [0, 3, z], if on { POWER } else { STONE }));
        }
    }
    // Closed (both rows pushed together, the lower ones by quasi-connectivity), open, the
    // blocks left in the doorway by the one-tick pulse, open again.
    let mut e = Vec::new();
    for y in 1..=2 {
        for (tick, closed, extended) in [
            (7, true, true),
            (42, false, false),
            (63, true, false),
            (84, false, false),
            (140, false, false),
        ] {
            let (inner, outer) = if closed { (BRICKS, AIR) } else { (AIR, BRICKS) };
            e.push(Expect::Block(tick, [0, y, 0], inner));
            e.push(Expect::Block(tick, [0, y, 1], inner));
            if extended {
                e.push(Expect::Block(
                    tick,
                    [0, y, -1],
                    "minecraft:piston_head[facing=south,type=sticky]",
                ));
                e.push(Expect::Block(
                    tick,
                    [0, y, 2],
                    "minecraft:piston_head[facing=north,type=sticky]",
                ));
            } else {
                e.push(Expect::Block(tick, [0, y, -1], outer));
                e.push(Expect::Block(tick, [0, y, 2], outer));
            }
            let piston = if extended {
                "minecraft:sticky_piston[extended=true]"
            } else {
                "minecraft:sticky_piston[extended=false]"
            };
            e.push(Expect::Block(tick, [0, y, -2], piston));
            e.push(Expect::Block(tick, [0, y, 3], piston));
        }
    }
    Build {
        name: "door".into(),
        description: "A 2×2 sticky piston door powered through its lintel, its lower pistons \
            by quasi-connectivity only; opened and closed with long, two-tick, one-tick and \
            same-tick pulses."
            .into(),
        shapes: s,
        actions: a,
        reach: vec![],
        ticks: 140,
        level_rng: false,
        expect: e,
    }
}

/// Three sticky pistons in a line (or a column, `up`) with two blocks and a slime block with
/// a passenger, switched by redstone blocks next to each place a piston can be at, in a
/// sequence with same-tick, one-tick and simultaneous pulses.
fn extender(up: bool) -> Build {
    let mut s = Vec::new();
    let mut a = Vec::new();
    // Line along +x at y 1, or a column along +y at x 0; `at(i)` is the i-th place on it.
    let at = |i: i32| if up { [0, i + 1, 0] } else { [i, 1, 0] };
    // The pad next to the i-th place, and the side the slime block sticks out to.
    let pad = |i: i32| if up { [1, i + 1, 0] } else { [i, 1, -1] };
    let side = |i: i32| if up { [-1, i + 1, 0] } else { [i, 1, 1] };
    let piston = |sticky: bool| -> &'static str {
        match (up, sticky) {
            (true, true) => "minecraft:sticky_piston[extended=false,facing=up]",
            (true, false) => "minecraft:piston[extended=false,facing=up]",
            (false, true) => "minecraft:sticky_piston[extended=false,facing=east]",
            (false, false) => "minecraft:piston[extended=false,facing=east]",
        }
    };
    if up {
        block(&mut s, [0, 0, 0], STONE);
    } else {
        for x in 0..=9 {
            block(&mut s, [x, 0, 0], STONE);
        }
    }
    block(&mut s, at(0), piston(true));
    block(&mut s, at(1), piston(true));
    block(&mut s, at(2), piston(false));
    block(&mut s, at(3), BRICKS);
    block(
        &mut s,
        at(4),
        "minecraft:observer[facing=down,powered=false]",
    );
    block(&mut s, side(1), SLIME);
    let honey = if up { [-1, 2, 1] } else { [1, 1, 2] };
    block(&mut s, honey, "minecraft:honey_block");
    a.push(Act::Summon(1, side(1), 1.0, "minecraft:redstone", 1));
    #[rustfmt::skip]
    let schedule: [(u32, i32, bool); 18] = [
        (5, 0, true), (9, 3, true), (13, 2, true), (20, 3, false), (24, 2, false),
        (28, 0, false), (34, 2, true), (35, 2, false), (40, 1, true), (40, 0, true),
        (46, 1, false), (46, 0, false), (52, 0, true), (52, 0, false), (60, 4, true),
        (61, 1, true), (61, 4, false), (75, 1, false),
    ];
    for (tick, i, on) in schedule {
        a.push(Act::Place(tick, pad(i), if on { POWER } else { AIR }));
    }
    // Full length, all retracted (the plain piston and the blocks left where the pushes put
    // them), extended again from the moved piston, retracted.
    #[rustfmt::skip]
    let states: [(u32, [&str; 8]); 4] = [
        (11, [SP_ON, "minecraft:piston_head[type=sticky]", SP_OFF, "minecraft:piston[extended=true]",
              "minecraft:piston_head[type=normal]", BRICKS, OBSERVER, AIR]),
        (30, [SP_OFF, SP_OFF, AIR, AIR, P_OFF, BRICKS, OBSERVER, AIR]),
        (63, [SP_OFF, SP_ON, "minecraft:piston_head[type=sticky]", AIR, P_OFF, AIR, BRICKS, OBSERVER]),
        (100, [SP_OFF, SP_OFF, AIR, AIR, P_OFF, AIR, BRICKS, OBSERVER]),
    ];
    let e = states
        .iter()
        .flat_map(|(tick, line)| {
            line.iter()
                .enumerate()
                .map(move |(i, state)| Expect::Block(*tick, at(i as i32), state))
        })
        .collect();
    Build {
        name: if up {
            "extender_up".into()
        } else {
            "extender_line".into()
        },
        description: format!(
            "Three pistons {} (two sticky) with stone bricks, an observer and a slime block \
             carrying an item, switched by redstone blocks next to them: pushes of pistons \
             that were moved, extended pistons that cannot move, simultaneous, one-tick and \
             same-tick pulses.",
            if up {
                "in a column pushing up"
            } else {
                "in a line"
            }
        ),
        shapes: s,
        actions: a,
        reach: vec![at(9)],
        ticks: 100,
        level_rng: false,
        expect: e,
    }
}

/// The two-piston slime flying machine flying 19 blocks east to an obsidian stopper with an
/// item riding on its honey block (slime does not carry entities sideways). As a world eater
/// (`tnt`) it drags a redstone block over a stone field with TNT every third block: the TNT
/// primes as the block passes and blows up the ground behind the machine; its stopper is 8
/// blocks farther, out of reach of the last blast.
fn flying_machine(tnt: bool) -> Build {
    let mut s = Vec::new();
    let mut a = Vec::new();
    let stop = if tnt { 30 } else { 22 };
    block(
        &mut s,
        [0, 0, 0],
        "minecraft:sticky_piston[extended=false,facing=east]",
    );
    block(&mut s, [0, 1, 0], HONEY);
    block(&mut s, [1, 0, 0], SLIME);
    block(
        &mut s,
        [1, 1, 0],
        "minecraft:sticky_piston[extended=false,facing=west]",
    );
    block(
        &mut s,
        [2, 0, 0],
        "minecraft:observer[facing=east,powered=false]",
    );
    block(
        &mut s,
        [-1, 1, 0],
        "minecraft:observer[facing=west,powered=false]",
    );
    block(&mut s, [stop, 0, 0], "minecraft:obsidian");
    a.push(Act::Summon(1, [0, 2, 0], 0.0, "minecraft:redstone", 2));
    a.push(Act::Place(3, [-2, 1, 0], STONE));
    let end = if tnt { 340 } else { 260 };
    // At the stopper, all its blocks there and none left behind.
    let mut e = vec![
        Expect::Block(
            end,
            [stop - 3, 0, 0],
            "minecraft:sticky_piston[extended=false,facing=east]",
        ),
        Expect::Block(end, [stop - 2, 0, 0], SLIME),
        Expect::Block(end, [stop - 1, 0, 0], "minecraft:observer[facing=east]"),
        Expect::Block(end, [stop - 4, 1, 0], "minecraft:observer[facing=west]"),
        Expect::Block(end, [stop - 3, 1, 0], HONEY),
        Expect::Block(
            end,
            [stop - 2, 1, 0],
            "minecraft:sticky_piston[extended=false,facing=west]",
        ),
        Expect::Block(end, [0, 0, 0], AIR),
        Expect::Block(end, [1, 1, 0], AIR),
    ];
    if tnt {
        // Every TNT went off and the ground is blown up.
        e.extend([
            Expect::Block(end, [stop - 2, -1, 0], SLIME),
            Expect::Block(end, [stop - 2, -2, 0], POWER),
            Expect::AtMost(end, "minecraft:tnt", 0),
            Expect::Entities(end, "minecraft:tnt", None, 0),
            Expect::AtMost(end, STONE, 444),
        ]);
    } else {
        e.push(Expect::Entities(
            end,
            "minecraft:item",
            Some(([stop - 4, 1, 0], [stop - 2, 2, 0])),
            1,
        ));
    }
    if tnt {
        block(&mut s, [1, -1, 0], SLIME);
        block(&mut s, [1, -2, 0], POWER);
        s.push(Shape::Fill([-2, -6, -2], [22, -3, 2], STONE));
        for x in (4..=19).step_by(3) {
            block(&mut s, [x, -3, 0], "minecraft:tnt[unstable=false]");
        }
    }
    Build {
        name: if tnt {
            "world_eater".into()
        } else {
            "flying_machine".into()
        },
        description: if tnt {
            "A slime flying machine dragging a redstone block over a stone field with TNT \
             every third block: each TNT primes as it passes and blows up the ground (and \
             items) behind the machine; 27 blocks to an obsidian stopper."
                .into()
        } else {
            "A two-piston slime flying machine with an item on its honey block flies 19 blocks \
             east to an obsidian stopper."
                .into()
        },
        shapes: s,
        actions: a,
        reach: vec![[stop + 1, 3, 0]],
        ticks: end,
        level_rng: tnt,
        expect: e,
    }
}

const SP_ON: &str = "minecraft:sticky_piston[extended=true]";
const SP_OFF: &str = "minecraft:sticky_piston[extended=false]";
const P_OFF: &str = "minecraft:piston[extended=false]";
const P_ON: &str = "minecraft:piston[extended=true]";
const OBSERVER: &str = "minecraft:observer";

/// Pulses of 0 (on and off before the same tick), 1, 2 and 3 ticks on a sticky piston with a
/// block, one with a slime block and its neighbour, a plain piston, and a sticky piston that
/// moves a redstone block next to a lamp; observers watch each piston head and drive wire to
/// lamps.
fn zero_tick() -> Build {
    let mut s = Vec::new();
    let mut a = Vec::new();
    let pistons = [
        ("minecraft:sticky_piston[extended=false,facing=up]", BRICKS),
        ("minecraft:sticky_piston[extended=false,facing=up]", SLIME),
        ("minecraft:piston[extended=false,facing=up]", BRICKS),
        ("minecraft:sticky_piston[extended=false,facing=up]", POWER),
    ];
    for (i, (piston, top)) in pistons.iter().enumerate() {
        let x = 4 * i as i32;
        block(&mut s, [x, 0, 0], STONE);
        block(&mut s, [x, 1, 0], piston);
        block(&mut s, [x, 2, 0], top);
        // The observer watches the head's place and powers the wire behind it.
        block(
            &mut s,
            [x, 2, 1],
            "minecraft:observer[facing=north,powered=false]",
        );
        block(&mut s, [x, 1, 2], STONE);
        block(&mut s, [x, 2, 2], WIRE);
        block(&mut s, [x, 1, 3], STONE);
        block(&mut s, [x, 2, 3], WIRE);
        block(&mut s, [x, 2, 4], "minecraft:redstone_lamp[lit=false]");
        // Pulses at the side pad: same tick, 1, 2, 3 ticks, then same tick again.
        toggles(
            &mut a,
            [x - 1, 1, 0],
            &[
                (5, true),
                (5, false),
                (15, true),
                (16, false),
                (25, true),
                (27, false),
                (35, true),
                (38, false),
                (45, true),
                (45, false),
                (46, true),
                (46, false),
            ],
        );
    }
    // Bricks stuck to the slime block; a lamp next to where the redstone block is pushed to.
    block(&mut s, [4, 2, -1], BRICKS);
    block(&mut s, [12, 3, -1], "minecraft:redstone_lamp[lit=false]");
    // Same-tick pulses do nothing; a one-tick pulse leaves the block on top of the head (the
    // sticky pistons drop it, the slime block takes its neighbour along); two- and three-tick
    // pulses pull it back on the sticky pistons; the redstone block pushed up powers its own
    // piston by quasi-connectivity, which stays out. Observers light the lamps.
    let lit = "minecraft:redstone_lamp[lit=true]";
    let mut e = vec![
        Expect::Block(10, [0, 2, 0], BRICKS),
        Expect::Block(10, [4, 2, 0], SLIME),
        Expect::Block(10, [4, 2, -1], BRICKS),
        Expect::Block(10, [8, 2, 0], BRICKS),
        Expect::Block(10, [12, 2, 0], POWER),
        Expect::Block(17, [0, 2, 4], lit),
        Expect::Block(17, [8, 2, 4], lit),
        Expect::Block(20, [0, 2, 0], AIR),
        Expect::Block(20, [0, 3, 0], BRICKS),
        Expect::Block(20, [4, 2, 0], AIR),
        Expect::Block(20, [4, 3, 0], SLIME),
        Expect::Block(20, [4, 3, -1], BRICKS),
        Expect::Block(20, [8, 2, 0], AIR),
        Expect::Block(20, [8, 3, 0], BRICKS),
        Expect::Block(20, [12, 3, 0], POWER),
        Expect::Block(20, [12, 3, -1], lit),
    ];
    for tick in [10, 20, 30, 40, 69] {
        for x in [0, 4, 8] {
            e.push(Expect::Block(
                tick,
                [x, 1, 0],
                if x == 8 { P_OFF } else { SP_OFF },
            ));
        }
    }
    for tick in [30, 40, 69] {
        e.extend([
            Expect::Block(tick, [0, 2, 0], BRICKS),
            Expect::Block(tick, [0, 3, 0], AIR),
            Expect::Block(tick, [4, 2, 0], SLIME),
            Expect::Block(tick, [4, 3, 0], AIR),
            Expect::Block(tick, [4, 2, -1], BRICKS),
            Expect::Block(tick, [8, 2, 0], AIR),
            Expect::Block(tick, [8, 3, 0], BRICKS),
            Expect::Block(tick, [12, 1, 0], SP_ON),
        ]);
    }
    Build {
        name: "zero_tick".into(),
        description: "Same-tick, one-, two- and three-tick pulses on a sticky piston with a \
            block, one with a slime block and its neighbour, a plain piston and a sticky piston \
            moving a redstone block past a lamp; observers watch the heads and light lamps \
            through wire."
            .into(),
        shapes: s,
        actions: a,
        reach: vec![[13, 4, 0]],
        ticks: 70,
        level_rng: false,
        expect: e,
    }
}

/// A wire cross around a redstone block pad: each arm powers a piston, and two pairs of
/// pistons push rows of blocks into the same cell. Which one wins is the order of their block
/// events, set by the wire's neighbour updates (which follow the hash order of positions in
/// Vanilla). Observers on the pistons light lamps above.
fn update_order() -> Build {
    let mut s = Vec::new();
    let mut a = Vec::new();
    s.push(Shape::Fill([-4, 0, -4], [4, 0, 4], STONE));
    for i in 1..=2 {
        for p in [[i, 1, 0], [-i, 1, 0], [0, 1, i], [0, 1, -i]] {
            block(&mut s, p, WIRE);
        }
    }
    let arms: [(Pos, &str, [Pos; 2]); 4] = [
        (
            [3, 1, 0],
            "minecraft:sticky_piston[extended=false,facing=south]",
            [[3, 1, 1], [3, 1, 2]],
        ),
        (
            [0, 1, 3],
            "minecraft:piston[extended=false,facing=east]",
            [[1, 1, 3], [2, 1, 3]],
        ),
        (
            [-3, 1, 0],
            "minecraft:piston[extended=false,facing=north]",
            [[-3, 1, -1], [-3, 1, -2]],
        ),
        (
            [0, 1, -3],
            "minecraft:sticky_piston[extended=false,facing=west]",
            [[-1, 1, -3], [-2, 1, -3]],
        ),
    ];
    for (p, piston, row) in arms {
        block(&mut s, p, piston);
        for r in row {
            block(&mut s, r, BRICKS);
        }
        block(
            &mut s,
            [p[0], 2, p[2]],
            "minecraft:observer[facing=down,powered=false]",
        );
        block(
            &mut s,
            [p[0], 3, p[2]],
            "minecraft:redstone_lamp[lit=false]",
        );
    }
    toggles(
        &mut a,
        [0, 1, 0],
        &[
            (3, true),
            (20, false),
            (30, true),
            (31, false),
            (40, true),
            (40, false),
            (50, true),
            (70, false),
        ],
    );
    // At tick 10 one piston of each pair has pushed its row into the shared cell and the
    // other one, finding a moving block there, has not moved; which one is the order of
    // their block events, different by position and orientation.
    let race = |sticky: Pos, sticky_row: [Pos; 2], plain: Pos, plain_row: [Pos; 2]| {
        let won = |piston: Pos,
                   row: [Pos; 2],
                   on: &'static str,
                   other: Pos,
                   other_row: [Pos; 2],
                   off: &'static str| {
            vec![
                Expect::Block(10, piston, on),
                Expect::Block(10, row[0], "minecraft:piston_head"),
                Expect::Block(10, row[1], BRICKS),
                Expect::Block(10, beyond(row[0], row[1]), BRICKS),
                Expect::Block(10, other, off),
                Expect::Block(10, other_row[0], BRICKS),
                Expect::Block(10, other_row[1], BRICKS),
            ]
        };
        Expect::OneOf(vec![
            (
                "sticky piston wins",
                won(sticky, sticky_row, SP_ON, plain, plain_row, P_OFF),
            ),
            (
                "plain piston wins",
                won(plain, plain_row, P_ON, sticky, sticky_row, SP_OFF),
            ),
        ])
    };
    let e = vec![
        race(
            [3, 1, 0],
            [[3, 1, 1], [3, 1, 2]],
            [0, 1, 3],
            [[1, 1, 3], [2, 1, 3]],
        ),
        race(
            [0, 1, -3],
            [[-1, 1, -3], [-2, 1, -3]],
            [-3, 1, 0],
            [[-3, 1, -1], [-3, 1, -2]],
        ),
    ];
    Build {
        name: "update_order".into(),
        description: "A wire cross around a redstone block pad powers four pistons; two pairs \
            push rows of bricks into the same cell, the first block event wins. Observers on \
            the pistons light lamps."
            .into(),
        shapes: s,
        actions: a,
        reach: vec![],
        ticks: 90,
        level_rng: false,
        expect: e,
    }
}

/// The cell after `b` on the line from its neighbour `a` through it.
fn beyond(a: Pos, b: Pos) -> Pos {
    [2 * b[0] - a[0], 2 * b[1] - a[1], 2 * b[2] - a[2]]
}
