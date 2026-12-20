//! The `redstone` family: complex redstone machines and seed-reproducible random circuits,
//! compared block by block, with their block entities and items, every tick.
//!
//! Machines ([`builds::BUILDS`], `gen_redstone_<machine>_<orientation>_<position>`): a large
//! hopper item sorter, a 2×2 piston door with quasi-connectivity, horizontal and vertical
//! multi-piston extenders driven by exact pulses, a slime flying machine carrying an item, a
//! world eater (a flying machine that primes TNT in the ground below it), zero-tick and
//! one-tick pulses on every kind of piston, and update-order races (pistons that push into the
//! same cell from one wire network). Each one is built in all four rotations, plain and
//! mirrored (`r0`..`r3`, `m0`..`m3`), at every [`POSITIONS`] entry: near the origin, across
//! the chunk corner at the origin, at negative coordinates, across a section border, against
//! the top and the bottom of the world, and a million blocks out. Vanilla's wire update
//! order follows the hash order of block positions and its piston order the neighbour update
//! order, so the same machine behaves differently at different places and rotations; the
//! family holds Hybrid to every one of them.
//!
//! Random circuits ([`random`], `gen_redstone_random_<seed>`): wire paths from redstone block
//! inputs through repeaters, comparators, observers, torch inverters, pistons and lamps,
//! branched, with observers and loose blocks around them; every part hangs off an input, so
//! the circuit is connected. The inputs toggle at random ticks with one-tick and same-tick
//! pulses. The seed (in the name, the description and `"seed"`) gives the same circuit,
//! orientation and position every time.
//!
//! Redstone wire is set with the connections a player placing it would give it (computed
//! after the rotation, [`wire_state`]); everything else as written. Blocks are set in the order
//! the build lists them, the same in every orientation: the setup has no neighbour updates,
//! so a block placed sees only the blocks before it (a hopper locks only if its torch is
//! already there).
//!
//! Every scenario says what its build must do (`"expect"`, [`crate::expect`]): the sorter
//! sorts, the door opens and closes, the flying machines arrive, the TNT blows up the ground,
//! one piston of each race wins. A random circuit reports how often its lamps, pistons and
//! repeaters switch and is flagged if no output ever does (its circuit is dead in Vanilla). `parity fuzz` checks it
//! on Vanilla's trace, so a build that does nothing cannot compare equal unnoticed.

mod builds;
mod random;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde_json::{Value, json};

/// Random circuits in the family.
pub const RANDOM_CIRCUITS: u64 = 112;

/// A block position.
pub type Pos = [i32; 3];

/// Horizontal directions in clockwise order.
const HORIZONTAL: [&str; 4] = ["north", "east", "south", "west"];

/// Something a build places before frame 0.
#[derive(Clone, Debug)]
pub enum Shape {
    Block(Pos, &'static str),
    /// An owned block state (generated circuits).
    State(Pos, String),
    Fill(Pos, Pos, &'static str),
}

/// What happens before a tick.
#[derive(Clone, Debug)]
pub enum Act {
    /// A block placed with updates.
    Place(u32, Pos, &'static str),
    /// Item entities summoned at rest at the centre of the block's bottom (plus `dy`).
    Summon(u32, Pos, f64, &'static str, u32),
    /// The items of a container: slot, item, count, custom name.
    Items(u32, Pos, Vec<(u8, &'static str, u32, Option<&'static str>)>),
}

/// What a build must do at the end of a tick, in its own coordinates ([`crate::expect`]).
#[derive(Clone, Debug)]
pub enum Expect {
    /// The block has this name and these properties.
    Block(u32, Pos, &'static str),
    /// A container holds exactly these items.
    Items(u32, Pos, Vec<(&'static str, u32)>),
    /// This many entities of a type in a box (none: the whole region).
    Entities(u32, &'static str, Option<(Pos, Pos)>, u32),
    /// At most this many blocks of a name in the region.
    AtMost(u32, &'static str, u32),
    /// Blocks of these names change at least this often over the run (named).
    Changes(&'static str, Vec<&'static str>, u32),
    /// Blocks of these names change over the run; flagged (not failed) if they never do.
    Active(&'static str, Vec<&'static str>),
    /// The checks of one of the (named) alternatives hold.
    OneOf(Vec<(&'static str, Vec<Expect>)>),
}

/// A machine or circuit in its own coordinates.
#[derive(Clone, Debug)]
pub struct Build {
    pub name: String,
    pub description: String,
    pub shapes: Vec<Shape>,
    pub actions: Vec<Act>,
    /// More positions the region holds (where a machine moves to).
    pub reach: Vec<Pos>,
    pub ticks: u32,
    /// Frames also hold the level random (TNT, explosions).
    pub level_rng: bool,
    pub expect: Vec<Expect>,
}

/// A rotation (clockwise seen from above, quarter turns) after an optional mirror in x.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Orient {
    pub turns: u8,
    pub mirror: bool,
}

impl Orient {
    pub const ALL: [Orient; 8] = [
        Orient {
            turns: 0,
            mirror: false,
        },
        Orient {
            turns: 1,
            mirror: false,
        },
        Orient {
            turns: 2,
            mirror: false,
        },
        Orient {
            turns: 3,
            mirror: false,
        },
        Orient {
            turns: 0,
            mirror: true,
        },
        Orient {
            turns: 1,
            mirror: true,
        },
        Orient {
            turns: 2,
            mirror: true,
        },
        Orient {
            turns: 3,
            mirror: true,
        },
    ];

    pub fn tag(self) -> String {
        format!("{}{}", if self.mirror { 'm' } else { 'r' }, self.turns)
    }

    pub fn pos(self, [x, y, z]: Pos) -> Pos {
        let (mut x, mut z) = (if self.mirror { -x } else { x }, z);
        for _ in 0..self.turns {
            (x, z) = (-z, x);
        }
        [x, y, z]
    }

    /// A horizontal direction name turned the same way (others unchanged).
    pub fn dir(self, name: &str) -> String {
        let Some(mut i) = HORIZONTAL.iter().position(|d| *d == name) else {
            return name.to_owned();
        };
        if self.mirror && i % 2 == 1 {
            i = 4 - i;
        }
        HORIZONTAL[(i + usize::from(self.turns)) % 4].to_owned()
    }

    /// A block state turned: `facing`, `axis` and a chest's `type`.
    pub fn state(self, state: &str) -> String {
        let Some((name, props)) = state.strip_suffix(']').and_then(|s| s.split_once('[')) else {
            return state.to_owned();
        };
        let props: Vec<String> = props
            .split(',')
            .map(|p| match p.split_once('=') {
                Some(("facing", v)) => format!("facing={}", self.dir(v)),
                Some(("axis", "x")) if self.turns % 2 == 1 => "axis=z".to_owned(),
                Some(("axis", "z")) if self.turns % 2 == 1 => "axis=x".to_owned(),
                Some(("type", "left")) if self.mirror => "type=right".to_owned(),
                Some(("type", "right")) if self.mirror => "type=left".to_owned(),
                _ => p.to_owned(),
            })
            .collect();
        format!("{name}[{}]", props.join(","))
    }
}

/// Where a build goes: its name and how its box (min, max) is moved there.
pub struct Position {
    pub name: &'static str,
    /// The world position of the box's minimum corner for a box of `size`.
    pub at: fn(Pos) -> Pos,
}

/// Lowest y builds stand on in the flat world (its grass is at -61).
const GROUND: i32 = -58;

pub const POSITIONS: [Position; 7] = [
    Position {
        name: "origin",
        at: |_| [3, GROUND, 3],
    },
    // Centred on the corner of four chunks at the origin.
    Position {
        name: "chunk",
        at: |s| [-s[0] / 2, GROUND, -s[2] / 2],
    },
    Position {
        name: "negative",
        at: |s| [-21 - s[0], GROUND, -37 - s[2]],
    },
    // Centred on the section border between y -49 and -48, across a chunk border in x.
    Position {
        name: "section",
        at: |s| [16 - s[0] / 2, -48 - s[1] / 2, -40],
    },
    // Up to the top of the world.
    Position {
        name: "top",
        at: |s| [40, 319 - s[1], 8],
    },
    // Down to the bottom of the world (the bedrock cleared).
    Position {
        name: "bottom",
        at: |_| [-60, -64, 20],
    },
    Position {
        name: "far",
        at: |s| [-1_000_000 - s[0] / 2, GROUND, 1_000_000 - s[2] / 2],
    },
];

/// Every scenario of the family.
pub fn redstone() -> Vec<(String, Value)> {
    let mut out = Vec::new();
    for build in builds::all() {
        for orient in Orient::ALL {
            for position in &POSITIONS {
                let name = format!(
                    "gen_redstone_{}_{}_{}",
                    build.name,
                    orient.tag(),
                    position.name
                );
                out.push((name, scenario(&build, orient, position, None)));
            }
        }
    }
    for seed in 0..RANDOM_CIRCUITS {
        let build = random::circuit(seed);
        let orient = Orient::ALL[(seed % 8) as usize];
        let position = &POSITIONS[((seed / 8) % POSITIONS.len() as u64) as usize];
        out.push((
            format!("gen_redstone_random_{seed}"),
            scenario(&build, orient, position, Some(seed)),
        ));
    }
    out
}

/// The scenario of `build` turned by `orient` at `position`.
pub fn scenario(build: &Build, orient: Orient, position: &Position, seed: Option<u64>) -> Value {
    let mut blocks: BTreeMap<Pos, String> = BTreeMap::new();
    // The build's order (a block written again keeps its first place).
    let mut order: Vec<Pos> = Vec::new();
    let mut put = |p: Pos, s: String| {
        if blocks.insert(p, s).is_none() {
            order.push(p);
        }
    };
    let mut points: Vec<Pos> = build.reach.iter().map(|p| orient.pos(*p)).collect();
    for shape in &build.shapes {
        match shape {
            Shape::Block(p, s) => put(orient.pos(*p), orient.state(s)),
            Shape::State(p, s) => put(orient.pos(*p), orient.state(s)),
            Shape::Fill(a, b, s) => {
                let (a, b) = (orient.pos(*a), orient.pos(*b));
                for x in a[0].min(b[0])..=a[0].max(b[0]) {
                    for y in a[1].min(b[1])..=a[1].max(b[1]) {
                        for z in a[2].min(b[2])..=a[2].max(b[2]) {
                            put([x, y, z], orient.state(s));
                        }
                    }
                }
            }
        }
    }
    points.extend(blocks.keys().copied());
    for act in &build.actions {
        points.push(orient.pos(act_pos(act)));
    }
    let (lo, hi) = bounds(&points);
    let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let at = (position.at)(size);
    let shift = |p: Pos| {
        [
            p[0] - lo[0] + at[0],
            p[1] - lo[1] + at[1],
            p[2] - lo[2] + at[2],
        ]
    };
    let world: BTreeMap<Pos, String> = blocks.into_iter().map(|(p, s)| (shift(p), s)).collect();
    let region_lo = [at[0] - 2, (at[1] - 2).max(-64), at[2] - 2];
    let region_hi = [
        at[0] + size[0] + 2,
        (at[1] + size[1] + 2).min(319),
        at[2] + size[2] + 2,
    ];
    let mut setup = vec![json!({"op": "fill", "from": region_lo, "to": region_hi,
        "block": "minecraft:air"})];
    for p in order.iter().map(|p| shift(*p)) {
        let Some(s) = world.get(&p) else { continue };
        let state = if s.starts_with("minecraft:redstone_wire") {
            wire_state(&world, p)
        } else {
            s.clone()
        };
        setup.push(json!({"op": "set", "pos": p, "block": state}));
    }
    let actions: Vec<Value> = build
        .actions
        .iter()
        .map(|a| act_json(a, orient, &shift))
        .collect();
    let mut description = format!(
        "Generated redstone: {} Turned {} (quarter turns clockwise{}), at {}.",
        build.description,
        orient.turns,
        if orient.mirror {
            ", mirrored in x first"
        } else {
            ""
        },
        position.name
    );
    if let Some(seed) = seed {
        let _ = write!(description, " Seed {seed}.");
    }
    let mut v = json!({
        "description": description,
        "tier": "bulk",
        "region": [region_lo, region_hi],
        "ticks": build.ticks,
        "block_entities": true,
        "setup": setup,
        "actions": actions,
    });
    if build.level_rng {
        v["level_rng"] = json!(true);
    }
    let world_pos = |p: &Pos| shift(orient.pos(*p));
    v["expect"] = build
        .expect
        .iter()
        .map(|e| expect_json(e, orient, &world_pos))
        .collect();
    if let Some(seed) = seed {
        v["seed"] = json!(seed);
    }
    v
}

fn act_pos(act: &Act) -> Pos {
    match act {
        Act::Place(_, p, _) | Act::Summon(_, p, ..) | Act::Items(_, p, _) => *p,
    }
}

fn act_json(act: &Act, orient: Orient, shift: &dyn Fn(Pos) -> Pos) -> Value {
    let at = |p: &Pos| shift(orient.pos(*p));
    match act {
        Act::Place(tick, p, s) => {
            json!({"tick": tick, "op": "place", "pos": at(p), "block": orient.state(s)})
        }
        Act::Summon(tick, p, dy, item, count) => {
            let [x, y, z] = at(p);
            let command = format!(
                "summon minecraft:item {} {} {} {{Item:{{id:\"{item}\",count:{count}}},\
                 Motion:[0.0d,0.0d,0.0d]}}",
                f64::from(x) + 0.5,
                f64::from(y) + dy,
                f64::from(z) + 0.5
            );
            json!({"tick": tick, "op": "command", "command": command})
        }
        Act::Items(tick, p, items) => {
            let [x, y, z] = at(p);
            let stacks: Vec<String> = items
                .iter()
                .map(|(slot, item, count, name)| {
                    let components = name.map_or(String::new(), |n| {
                        format!(",components:{{\"minecraft:custom_name\":\"{n}\"}}")
                    });
                    format!("{{Slot:{slot}b,id:\"{item}\",count:{count}{components}}}")
                })
                .collect();
            let command = format!(
                "data merge block {x} {y} {z} {{Items:[{}]}}",
                stacks.join(",")
            );
            json!({"tick": tick, "op": "command", "command": command})
        }
    }
}

fn expect_json(e: &Expect, orient: Orient, at: &dyn Fn(&Pos) -> Pos) -> Value {
    match e {
        Expect::Block(tick, p, s) => json!({"tick": tick, "pos": at(p), "block": orient.state(s)}),
        Expect::Items(tick, p, items) => {
            let items: serde_json::Map<String, Value> = items
                .iter()
                .map(|(i, n)| ((*i).to_owned(), json!(n)))
                .collect();
            json!({"tick": tick, "pos": at(p), "items": items})
        }
        Expect::Entities(tick, kind, area, count) => {
            let mut v = json!({"tick": tick, "entities": kind, "count": count});
            if let Some((a, b)) = area {
                let (lo, hi) = bounds(&[at(a), at(b)]);
                v["from"] = json!(lo);
                v["to"] = json!(hi);
            }
            v
        }
        Expect::AtMost(tick, name, n) => json!({"tick": tick, "blocks": name, "at_most": n}),
        Expect::Changes(name, names, n) => json!({"changes": names, "at_least": n, "name": name}),
        Expect::Active(name, names) => json!({"changes": names, "flag_below": 1, "name": name}),
        Expect::OneOf(alternatives) => {
            let alternatives: Vec<Value> = alternatives
                .iter()
                .map(|(name, all)| {
                    let all: Vec<Value> = all.iter().map(|e| expect_json(e, orient, at)).collect();
                    json!({"name": name, "all": all})
                })
                .collect();
            json!({"one_of": alternatives})
        }
    }
}

fn bounds(points: &[Pos]) -> (Pos, Pos) {
    let mut lo = [i32::MAX; 3];
    let mut hi = [i32::MIN; 3];
    for p in points {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (lo, hi)
}

fn offset([x, y, z]: Pos, dir: &str) -> Pos {
    match dir {
        "north" => [x, y, z - 1],
        "south" => [x, y, z + 1],
        "east" => [x + 1, y, z],
        "west" => [x - 1, y, z],
        "up" => [x, y + 1, z],
        _ => [x, y - 1, z],
    }
}

fn opposite(dir: &str) -> &'static str {
    match dir {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        "west" => "east",
        "up" => "down",
        _ => "up",
    }
}

/// The block name and a property of a state.
fn prop<'a>(state: &'a str, key: &str) -> Option<&'a str> {
    let props = state.split_once('[')?.1.strip_suffix(']')?;
    props
        .split(',')
        .find_map(|p| p.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| v))
}

fn block_name(state: &str) -> &str {
    state.split_once('[').map_or(state, |(n, _)| n)
}

/// `BlockState.isRedstoneConductor` for the blocks the family uses.
fn conductor(state: Option<&String>) -> bool {
    state.is_some_and(|s| {
        matches!(
            block_name(s),
            "minecraft:stone"
                | "minecraft:smooth_stone"
                | "minecraft:stone_bricks"
                | "minecraft:cobblestone"
                | "minecraft:white_wool"
                | "minecraft:redstone_lamp"
                | "minecraft:target"
                | "minecraft:note_block"
                | "minecraft:dispenser"
                | "minecraft:dropper"
                | "minecraft:obsidian"
                | "minecraft:tnt"
        )
    })
}

/// Whether the top face is sturdy enough to hold wire (`RedStoneWireBlock.canSurviveOn`).
fn holds_wire(state: Option<&String>) -> bool {
    conductor(state)
        || state.is_some_and(|s| {
            matches!(
                block_name(s),
                "minecraft:glass"
                    | "minecraft:slime_block"
                    | "minecraft:redstone_block"
                    | "minecraft:observer"
                    | "minecraft:hopper"
            ) || (matches!(
                block_name(s),
                "minecraft:piston" | "minecraft:sticky_piston"
            ) && prop(s, "extended") != Some("true"))
        })
}

/// `RedStoneWireBlock.shouldConnectTo(state, direction)`: `dir` from the wire to the block.
fn connects(state: Option<&String>, dir: &str) -> bool {
    let Some(s) = state else { return false };
    match block_name(s) {
        "minecraft:redstone_wire" => true,
        "minecraft:repeater" => prop(s, "facing").is_some_and(|f| f == dir || f == opposite(dir)),
        "minecraft:observer" => prop(s, "facing") == Some(dir),
        n => {
            matches!(
                n,
                "minecraft:comparator"
                    | "minecraft:redstone_block"
                    | "minecraft:redstone_torch"
                    | "minecraft:redstone_wall_torch"
                    | "minecraft:lever"
                    | "minecraft:target"
                    | "minecraft:stone_button"
                    | "minecraft:daylight_detector"
                    | "minecraft:trapped_chest"
            )
        }
    }
}

fn is_wire(state: Option<&String>) -> bool {
    state.is_some_and(|s| block_name(s) == "minecraft:redstone_wire")
}

/// The state a player placing redstone wire at `pos` gets (`getStateForPlacement`: the
/// connections from `getConnectingSide`, then a lone or one-sided wire extended to a line or
/// a cross).
pub fn wire_state(world: &BTreeMap<Pos, String>, pos: Pos) -> String {
    let can_climb = !conductor(world.get(&offset(pos, "up")));
    let mut sides = [""; 4];
    for (i, dir) in HORIZONTAL.iter().enumerate() {
        let rel = offset(pos, dir);
        let rel_state = world.get(&rel);
        sides[i] = if can_climb && holds_wire(rel_state) && is_wire(world.get(&offset(rel, "up"))) {
            // A hopper's sides are not sturdy; every other block wire climbs onto here is a
            // full cube.
            if rel_state.is_some_and(|s| block_name(s) == "minecraft:hopper") {
                "side"
            } else {
                "up"
            }
        } else if connects(rel_state, dir)
            || (!conductor(rel_state) && is_wire(world.get(&offset(rel, "down"))))
        {
            "side"
        } else {
            "none"
        };
    }
    let on = sides.map(|s| s != "none");
    let (ns_missing, ew_missing) = (!on[0] && !on[2], !on[1] && !on[3]);
    for i in 0..4 {
        if !on[i] && if i % 2 == 0 { ew_missing } else { ns_missing } {
            sides[i] = "side";
        }
    }
    format!(
        "minecraft:redstone_wire[east={},north={},power=0,south={},west={}]",
        sides[1], sides[0], sides[2], sides[3]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circuits_follow_their_seed_and_wire_connects_like_a_player_places_it() {
        let a = scenario(&random::circuit(5), Orient::ALL[5], &POSITIONS[3], Some(5));
        let b = scenario(&random::circuit(5), Orient::ALL[5], &POSITIONS[3], Some(5));
        let c = scenario(&random::circuit(6), Orient::ALL[5], &POSITIONS[3], Some(6));
        assert_eq!(a, b);
        assert_ne!(a["setup"], c["setup"]);
        let wire = "minecraft:redstone_wire[east=none,north=none,power=0,south=none,west=none]";
        let mut world = BTreeMap::new();
        for x in 0..3 {
            world.insert([x, 0, 0], wire.to_owned());
        }
        world.insert([0, 0, 1], wire.to_owned());
        world.insert([3, 1, 0], wire.to_owned());
        world.insert([3, 0, 0], "minecraft:stone".to_owned());
        world.insert([1, 1, 0], "minecraft:stone".to_owned());
        // A corner, a straight piece under a conductor (no climbing), a lone end that becomes
        // a line, and a step up onto a block.
        assert!(
            wire_state(&world, [0, 0, 0])
                .contains("east=side,north=none,power=0,south=side,west=none")
        );
        assert!(
            wire_state(&world, [1, 0, 0])
                .contains("east=side,north=none,power=0,south=none,west=side")
        );
        assert!(
            wire_state(&world, [2, 0, 0])
                .contains("east=up,north=none,power=0,south=none,west=side")
        );
        assert!(
            wire_state(&world, [0, 0, 1])
                .contains("east=none,north=side,power=0,south=side,west=none")
        );
        // Items land on the block's centre at negative coordinates too.
        let summon = act_json(
            &Act::Summon(1, [-3, 0, -2], 0.2, "minecraft:stone", 1),
            Orient::ALL[0],
            &|p| p,
        );
        assert!(
            summon["command"]
                .as_str()
                .unwrap()
                .starts_with("summon minecraft:item -2.5 0.2 -1.5 ")
        );
        assert_eq!(Orient::ALL[5].dir("east"), "north");
        assert_eq!(Orient::ALL[5].pos([1, 0, 0]), [0, 0, -1]);
    }
}
