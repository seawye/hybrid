//! The `vehicles` family: every vehicle of the game doing every kind of thing a vehicle does
//! (`gen_vehicles_<action>_<vehicle>`), compared with the vehicles' positions and motion in
//! every frame and, through command feedback, where the vehicle is, what it holds (items,
//! fuel, fuse) and who rides it at fixed ticks, so a vehicle that is lost, duplicated or
//! empties wrongly shows up even outside the observed region.
//!
//! Vehicles ([`vehicles`]): every entity type that is a minecart or a boat (by its registry
//! name) and every mob a player rides with a saddle or a harness (the entity type tags
//! `can_equip_saddle` and `can_equip_harness`). A minecart, boat or rideable mob the family
//! does not know is an error, so a new version cannot leave it out unnoticed.
//!
//! - Minecarts ([`carts::ACTIONS`]): straight track and its ends, junctions switched by
//!   redstone, slopes up and down, powered rails, activator rails (TNT primes, hoppers lock,
//!   command blocks run, riders are thrown off), detector rails read by comparators,
//!   collisions, many carts on one spot, a fall off a ledge, a crash into a wall between
//!   containers, a client player riding it, using it (fuel, menus), breaking it while it
//!   moves, crossing into chunks that stop ticking and unload, a nether portal, water, and
//!   hoppers that load and unload it.
//! - Boats ([`boats::ACTIONS`]): drifting in a current, a client player riding and paddling it
//!   with corrected moves, collisions, many boats at once, ice, a fall onto land and into
//!   water, breaking it, its chest, mobs it picks up, a second seat, chunk borders and a nether
//!   portal.
//! - Rideable mobs ([`mounts::ACTIONS`]): a client player mounts, steers, jumps and dismounts
//!   it, dismounts between walls, and rides it through a nether portal.

mod boats;
mod carts;
mod mounts;

use serde_json::{Value, json};
use hybrid_protocol::packets::play::serverbound::{
    Attack, Hand, Input, Interact, MoveFlags, MovePlayerRot, MoveVehicle, PaddleBoat, PlayerInput,
    SetCarriedItem,
};
use hybrid_protocol::types::{LpVec3, Vec3};

use super::client::{PLAYER, Script};

/// A vehicle of the family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Vehicle {
    Cart(carts::Cart),
    Boat { chest: bool },
    Mount(mounts::Mount),
}

/// Every vehicle by entity type name, sorted.
fn vehicles() -> Result<Vec<(&'static str, Vehicle)>, String> {
    let pack = super::client::Pack::vanilla()?;
    let mut riders = pack.entity_tag("minecraft:can_equip_saddle")?;
    riders.extend(pack.entity_tag("minecraft:can_equip_harness")?);
    let mut out = Vec::new();
    for t in &hybrid_data::entity::ENTITY_TYPES {
        let path = super::path(t.name);
        let vehicle = if path.ends_with("minecart") {
            Vehicle::Cart(carts::Cart::of(path)?)
        } else if path.ends_with("_boat") || path.ends_with("_raft") {
            Vehicle::Boat {
                chest: path.contains("_chest_"),
            }
        } else if riders.iter().any(|r| r == t.name) {
            Vehicle::Mount(mounts::Mount::of(path)?)
        } else {
            continue;
        };
        out.push((t.name, vehicle));
    }
    if let Some(r) = riders
        .iter()
        .find(|r| !out.iter().any(|(name, _)| name == r))
    {
        return Err(format!("rideable mob {r}: not an entity type"));
    }
    out.sort_by_key(|(name, _)| *name);
    Ok(out)
}

pub(super) fn vehicles_family() -> Result<Vec<(String, Value)>, String> {
    let mut out = Vec::new();
    for (name, vehicle) in vehicles()? {
        let actions = match vehicle {
            Vehicle::Cart(_) => carts::ACTIONS,
            Vehicle::Boat { .. } => boats::ACTIONS,
            Vehicle::Mount(_) => mounts::ACTIONS,
        };
        for action in actions {
            let mut b = Build::new(name);
            match vehicle {
                Vehicle::Cart(cart) => carts::scenario(&mut b, cart, action)?,
                Vehicle::Boat { chest } => boats::scenario(&mut b, chest, action)?,
                Vehicle::Mount(mount) => mounts::scenario(&mut b, mount, action)?,
            }
            out.push((
                format!("gen_vehicles_{action}_{}", super::path(name)),
                b.finish(&format!("Generated: {name} does {action}.")),
            ));
        }
    }
    Ok(out)
}

/// A scenario being built: the client player's script, the world, the entities.
struct Build {
    /// The vehicle's entity type.
    kind: &'static str,
    s: Script,
    setup: Vec<Value>,
    entities: Vec<Value>,
    region: [[i32; 3]; 2],
    /// More regions of other dimensions (a portal's other side).
    views: Vec<Value>,
    /// Whether there is a client player (with its view and state in every frame).
    client: bool,
    /// Whether all dimensions run (client players and portals).
    dimensions: bool,
    /// Ticks after the script's last tick.
    tail: u32,
}

impl Build {
    fn new(kind: &'static str) -> Build {
        Build {
            kind,
            s: Script::new(),
            setup: Vec::new(),
            entities: Vec::new(),
            region: [[-2, -62, -2], [24, -55, 12]],
            views: Vec::new(),
            client: false,
            dimensions: false,
            tail: 10,
        }
    }

    fn fill(&mut self, from: [i32; 3], to: [i32; 3], block: &str) {
        self.setup
            .push(json!({"op": "fill", "from": from, "to": to, "block": block}));
    }

    fn set(&mut self, pos: [i32; 3], block: &str) {
        self.setup
            .push(json!({"op": "set", "pos": pos, "block": block}));
    }

    /// The vehicle under test (scenario entity `vehicle`, tagged `main` before the first tick),
    /// with `nbt` merged into it.
    fn vehicle(&mut self, pos: [f64; 3], yaw: f32, motion: [f64; 3], nbt: &str) {
        self.entities
            .push(json!({"name": "vehicle", "type": self.kind, "pos": pos,
            "rot": [yaw, 0], "motion": motion, "seed": 5}));
        let [x, y, z] = pos;
        let tick = self.s.tick;
        self.s.tick = 1;
        self.s.command(format!(
            "execute positioned {x} {y} {z} run tag @e[type={},sort=nearest,limit=1] add main",
            self.kind
        ));
        if !nbt.is_empty() {
            self.s
                .command(format!("data merge entity @e[tag=main,limit=1] {nbt}"));
        }
        self.s.tick = tick;
    }

    /// The client player at `pos` looking at `yaw`, holding `item` (if any) in hotbar slot 0.
    fn player(&mut self, pos: [f64; 3], yaw: f32) {
        self.client = true;
        self.dimensions = true;
        self.entities.insert(
            0,
            json!({"name": PLAYER, "type": "minecraft:player", "client": true, "pos": pos,
                "rot": [yaw, 0]}),
        );
    }

    /// `summon <kind> <pos> <nbt>`.
    fn summon(&mut self, kind: &str, pos: [f64; 3], nbt: &str) {
        let [x, y, z] = pos;
        let line = format!("summon {kind} {x} {y} {z} {nbt}");
        self.s.command(line.trim_end());
    }

    fn chunks(&mut self, op: &str, chunks: &[[i32; 2]]) {
        self.s
            .actions
            .push(json!({"tick": self.s.tick, "op": op, "chunks": chunks}));
    }

    /// Command feedback of where the vehicle is, how it moves, what it holds (`keys`) and the
    /// number of vehicles of its type, items and riders.
    fn probe(&mut self, keys: &[&str]) {
        for key in ["Pos", "Motion"].iter().chain(keys) {
            self.s
                .command(format!("data get entity @e[tag=main,limit=1] {key}"));
        }
        self.s
            .command(format!("execute if entity @e[type={}]", self.kind));
        self.s.command("execute if entity @e[type=minecraft:item]");
        self.s
            .command("execute as @e[tag=main] on passengers run data get entity @s id");
        if self.client {
            self.s.command(format!(
                "execute as {PLAYER} on vehicle run data get entity @s id"
            ));
        }
    }

    /// A nether portal at x = 7 across z = 2..3 (axis z) on the ground, and the Nether around
    /// its other side observed.
    fn portal(&mut self) {
        self.dimensions = true;
        self.fill([7, -61, 1], [7, -57, 4], "minecraft:obsidian");
        self.fill([7, -60, 2], [7, -58, 3], "minecraft:nether_portal[axis=z]");
        self.views.push(json!({"dimension": "minecraft:the_nether",
            "region": [[-16, 0, -16], [31, 10, 31]]}));
    }

    fn finish(self, description: &str) -> Value {
        let mut out = json!({
            "description": description,
            "tier": "bulk",
            "dimensions": self.dimensions,
            "client_view": self.client,
            "client_combat": self.client,
            "player_state": self.client,
            "block_entities": true,
            "feedback": true,
            "rules": {"spawn_monsters": "false"},
            "region": self.region,
            "ticks": self.s.tick + self.tail,
            "setup": self.setup,
            "entities": self.entities,
            "actions": self.s.actions,
        });
        if !self.views.is_empty() {
            out["views"] = Value::Array(self.views);
        }
        out
    }
}

/// `interact` with the main hand on the scenario entity `target` (sneaking if `sneak`).
fn interact(s: &mut Script, target: &str, sneak: bool) {
    s.packet(
        &Interact {
            entity_id: 0,
            hand: Hand::MainHand,
            location: LpVec3(Vec3 {
                x: 0.0,
                y: 0.3,
                z: 0.0,
            }),
            using_secondary_action: sneak,
        },
        Some(target),
    );
}

fn attack(s: &mut Script, target: &str) {
    s.packet(&Attack { entity_id: 0 }, Some(target));
}

/// `player_input` with these keys held.
fn input(s: &mut Script, forward: bool, jump: bool, shift: bool) {
    s.packet(
        &PlayerInput(Input {
            forward,
            jump,
            shift,
            ..Input::default()
        }),
        None,
    );
}

/// `move_player_rot`: the client turns to `yaw`.
fn look(s: &mut Script, yaw: f32) {
    s.packet(
        &MovePlayerRot {
            y_rot: yaw,
            x_rot: 0.0,
            flags: MoveFlags {
                on_ground: false,
                horizontal_collision: false,
            },
        },
        None,
    );
}

/// `move_vehicle`: the client moved the vehicle it controls to `pos`.
fn move_vehicle(s: &mut Script, pos: [f64; 3], yaw: f32, on_ground: bool) {
    let [x, y, z] = pos;
    s.packet(
        &MoveVehicle {
            x,
            y,
            z,
            y_rot: yaw,
            x_rot: 0.0,
            on_ground,
        },
        None,
    );
}

/// The client steers the vehicle it controls from `from` by `step` a tick for `ticks` ticks
/// with `forward` held (and the boat's paddles turning if `paddle`).
fn steer(s: &mut Script, from: [f64; 3], step: [f64; 3], ticks: u32, yaw: f32, paddle: bool) {
    for i in 1..=ticks {
        let k = f64::from(i);
        input(s, true, false, false);
        look(s, yaw);
        if paddle {
            s.packet(
                &PaddleBoat {
                    left: true,
                    right: true,
                },
                None,
            );
        }
        let pos = [
            from[0] + step[0] * k,
            from[1] + step[1] * k,
            from[2] + step[2] * k,
        ];
        move_vehicle(s, pos, yaw, !paddle);
        s.wait(1);
    }
    input(s, false, false, false);
}

/// Hotbar slot `slot` selected.
fn select(s: &mut Script, slot: i16) {
    s.packet(&SetCarriedItem { slot }, None);
}
