//! Random connected redstone circuits: everything grows from the inputs, so every part can be
//! reached from one. Every path ends in an output (a piston or a lamp); the scenario counts
//! how often they switch and flags the circuit if none ever does.

use std::collections::BTreeMap;

use super::{Act, Build, Expect, Pos, Shape};
use crate::fuzz::Rng;

/// The circuit's cells: `x` in `0..WIDTH`, `z` in `0..DEPTH`, on a floor at y 0.
const WIDTH: i32 = 16;
const DEPTH: i32 = 12;
const TICKS: u32 = 160;

const DIRS: [&str; 4] = ["north", "east", "south", "west"];
const LAMP: &str = "minecraft:redstone_lamp";
const PISTONS: [&str; 2] = ["minecraft:piston", "minecraft:sticky_piston"];

struct Circuit {
    rng: Rng,
    blocks: BTreeMap<Pos, String>,
}

/// What a walk puts into a cell.
#[derive(Clone, Copy)]
enum Part {
    Wire,
    Repeater,
    Comparator,
    Observer,
    Inverter,
    Piston,
    Lamp,
    Conductor,
}

const PARTS: [(Part, u32); 8] = [
    (Part::Wire, 40),
    (Part::Repeater, 12),
    (Part::Comparator, 7),
    (Part::Observer, 7),
    (Part::Inverter, 8),
    (Part::Piston, 9),
    (Part::Lamp, 4),
    (Part::Conductor, 4),
];

fn step([x, y, z]: Pos, dir: &str) -> Pos {
    super::offset([x, y, z], dir)
}

fn turn(dir: &str, right: bool) -> &'static str {
    let i = DIRS.iter().position(|d| *d == dir).unwrap_or(0);
    DIRS[(i + if right { 1 } else { 3 }) % 4]
}

impl Circuit {
    fn free(&self, p: Pos) -> bool {
        (0..WIDTH).contains(&p[0]) && (0..DEPTH).contains(&p[2]) && !self.blocks.contains_key(&p)
    }

    fn put(&mut self, p: Pos, state: String) {
        self.blocks.insert(p, state);
    }

    /// A path of parts from `cell` going `dir`, ending in an output; `depth` limits its
    /// branches.
    fn walk(&mut self, cell: Pos, dir: &'static str, len: u32, depth: u32) {
        if let Some((last, dir)) = self.path(cell, dir, len, depth) {
            self.cap(last, dir);
        }
    }

    /// A lamp after the last part of a path that ended without an output: ahead or to a side.
    fn cap(&mut self, last: Pos, dir: &'static str) {
        for d in [dir, turn(dir, true), turn(dir, false)] {
            let at = step(last, d);
            if self.free(at) {
                self.put(at, "minecraft:redstone_lamp[lit=false]".into());
                return;
            }
        }
    }

    /// The parts of [`Circuit::walk`]; the last part and the direction it leads on if the path
    /// did not end in an output.
    fn path(
        &mut self,
        mut cell: Pos,
        mut dir: &'static str,
        len: u32,
        depth: u32,
    ) -> Option<(Pos, &'static str)> {
        let mut last = None;
        for _ in 0..len {
            if !self.free(cell) {
                return last.map(|l| (l, dir));
            }
            let weights: Vec<u32> = PARTS.iter().map(|(_, w)| *w).collect();
            let part = PARTS[self.rng.weighted(&weights)].0;
            let back = super::opposite(dir);
            match part {
                Part::Wire => self.put(cell, "minecraft:redstone_wire".into()),
                Part::Repeater => {
                    let delay = self.rng.range(1, 4);
                    self.put(
                        cell,
                        format!("minecraft:repeater[delay={delay},facing={back},locked=false,powered=false]"),
                    );
                }
                Part::Comparator => {
                    let mode = if self.rng.chance(0.5) {
                        "compare"
                    } else {
                        "subtract"
                    };
                    self.put(
                        cell,
                        format!("minecraft:comparator[facing={back},mode={mode},powered=false]"),
                    );
                }
                Part::Observer => {
                    self.put(
                        cell,
                        format!("minecraft:observer[facing={back},powered=false]"),
                    );
                }
                Part::Inverter => {
                    self.put(cell, "minecraft:stone".into());
                    let next = step(cell, dir);
                    if !self.free(next) {
                        return Some((cell, dir));
                    }
                    self.put(
                        next,
                        format!("minecraft:redstone_wall_torch[facing={dir},lit=true]"),
                    );
                    cell = next;
                }
                Part::Piston => {
                    self.piston(cell, dir);
                    return None;
                }
                Part::Lamp => {
                    self.put(cell, "minecraft:redstone_lamp[lit=false]".into());
                    return None;
                }
                Part::Conductor => {
                    let block = if self.rng.chance(0.5) {
                        "minecraft:stone"
                    } else {
                        "minecraft:target[power=0]"
                    };
                    self.put(cell, block.into());
                }
            }
            last = Some(cell);
            if self.rng.chance(0.15) {
                let above = step(cell, "up");
                let decor = *self.rng.pick(&[
                    "minecraft:stone",
                    "minecraft:glass",
                    "minecraft:slime_block",
                    "minecraft:redstone_lamp[lit=false]",
                    "minecraft:honey_block",
                ]);
                self.blocks.entry(above).or_insert_with(|| decor.to_owned());
            }
            if matches!(part, Part::Wire) && depth < 3 && self.rng.chance(0.15) {
                let side = turn(dir, self.rng.chance(0.5));
                let len = self.rng.range(3, 10).unsigned_abs();
                self.walk(step(cell, side), side, len, depth + 1);
            }
            if matches!(part, Part::Wire) && self.rng.chance(0.25) {
                dir = turn(dir, self.rng.chance(0.5));
            }
            cell = step(cell, dir);
        }
        last.map(|l| (l, dir))
    }

    /// A piston (sticky or not) facing on or up or to a side, with a block in front.
    fn piston(&mut self, cell: Pos, dir: &'static str) {
        let facing = *self
            .rng
            .pick(&[dir, "up", turn(dir, true), turn(dir, false)]);
        let kind = if self.rng.chance(0.5) {
            "sticky_piston"
        } else {
            "piston"
        };
        self.put(
            cell,
            format!("minecraft:{kind}[extended=false,facing={facing}]"),
        );
        let front = step(cell, facing);
        if facing == "up" || self.free(front) {
            let observer = format!(
                "minecraft:observer[facing={},powered=false]",
                self.rng.pick(&DIRS)
            );
            let block = match self.rng.below(5) {
                0 => "minecraft:slime_block".to_owned(),
                1 => "minecraft:redstone_block".to_owned(),
                2 => observer,
                3 => "minecraft:glass".to_owned(),
                _ => "minecraft:stone_bricks".to_owned(),
            };
            self.blocks.entry(front).or_insert(block);
        }
    }

    /// An observer next to a part, watching it, with wire or a lamp behind it.
    fn watcher(&mut self) {
        let parts: Vec<Pos> = self.blocks.keys().copied().filter(|p| p[1] == 1).collect();
        if parts.is_empty() {
            return;
        }
        let watched = *self.rng.pick(&parts);
        let dir = *self.rng.pick(&DIRS);
        let at = step(watched, dir);
        if !self.free(at) {
            return;
        }
        let back = super::opposite(dir);
        self.put(
            at,
            format!("minecraft:observer[facing={back},powered=false]"),
        );
        let behind = step(at, dir);
        if self.free(behind) {
            let out = if self.rng.chance(0.5) {
                "minecraft:redstone_wire"
            } else {
                "minecraft:redstone_lamp[lit=false]"
            };
            self.put(behind, out.into());
        }
    }
}

/// The circuit of `seed`.
pub fn circuit(seed: u64) -> Build {
    let mut c = Circuit {
        rng: Rng::new(seed.wrapping_mul(0x9E37_79B9) ^ 0x5ED5_7011E),
        blocks: BTreeMap::new(),
    };
    let inputs = c.rng.range(1, 3);
    let mut actions = Vec::new();
    let mut pads = Vec::new();
    for _ in 0..inputs {
        let (pad, first, dir) = if c.rng.chance(0.5) {
            let z = c.rng.range(0, DEPTH - 1);
            ([-1, 1, z], [0, 1, z], "east")
        } else {
            let x = c.rng.range(0, WIDTH - 1);
            ([x, 1, -1], [x, 1, 0], "south")
        };
        if pads.contains(&pad) {
            continue;
        }
        pads.push(pad);
        let len = c.rng.range(8, 24).unsigned_abs();
        c.walk(first, dir, len, 0);
        actions.extend(pulses(&mut c.rng, pad));
    }
    for _ in 0..c.rng.range(1, 4) {
        c.watcher();
    }
    actions.sort_by_key(|a| match a {
        Act::Place(t, ..) | Act::Summon(t, ..) | Act::Items(t, ..) => *t,
    });
    let parts = c.blocks.len();
    let mut shapes = vec![Shape::Fill(
        [-1, 0, -1],
        [WIDTH, 0, DEPTH],
        "minecraft:smooth_stone",
    )];
    shapes.extend(c.blocks.into_iter().map(|(p, s)| Shape::State(p, s)));
    Build {
        name: format!("random_{seed}"),
        description: format!(
            "A random connected circuit of {parts} parts from {} redstone block inputs (wire, \
             repeaters, comparators, observers, torch inverters, pistons, lamps, watching \
             observers), its inputs pulsed at random ticks, also for one tick and within one \
             tick.",
            pads.len()
        ),
        shapes,
        actions,
        reach: vec![[-1, 3, -1], [WIDTH, 3, DEPTH]],
        ticks: TICKS,
        level_rng: false,
        expect: vec![
            Expect::Changes("lamps", vec![LAMP], 0),
            Expect::Changes("pistons", PISTONS.to_vec(), 0),
            Expect::Changes("repeaters", vec!["minecraft:repeater"], 0),
            Expect::Active("outputs", vec![LAMP, PISTONS[0], PISTONS[1]]),
        ],
    }
}

/// Two to six pulses on an input: within one tick, one tick long or longer.
fn pulses(rng: &mut Rng, pad: Pos) -> Vec<Act> {
    let mut out = Vec::new();
    for _ in 0..rng.range(2, 6) {
        let on = rng.range(2, 110).unsigned_abs();
        let off = match rng.below(20) {
            0..=2 => on,
            3..=7 => on + 1,
            _ => on + rng.range(2, 30).unsigned_abs(),
        };
        out.push(Act::Place(on, pad, "minecraft:redstone_block"));
        out.push(Act::Place(off, pad, "minecraft:air"));
    }
    out
}
