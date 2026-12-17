//! The actions of the fuzzed behaviours, tick by tick.
#![allow(
    clippy::cast_precision_loss,
    reason = "statistics, timings and test data: counts and durations stay far below 2^52 and the target ranges"
)]

use super::{
    BLOCKS, Behaviour, Cell, Client, GROUND_TOP, REGION_MAX, REGION_MIN, Rng, Writer, dig_ticks,
};
use hybrid_base::jcast;
use hybrid_protocol::packets::play::serverbound::{
    Attack, ContainerClick, ContainerClose, ContainerInput, DigAction, Hand, HashedStack, Input,
    Interact, PaddleBoat, PlayerActionPacket, Punch, UseItem, UseItemOn,
};
use hybrid_protocol::types::{BlockPos as WirePos, LpVec3, Vec3 as WireVec3};

/// Runs one behaviour from `tick` on; returns the next free tick.
pub(super) fn act(
    rng: &mut Rng,
    w: &mut Writer,
    c: &mut Client,
    behaviour: Behaviour,
    mut tick: u32,
    mobs: &[(String, [f64; 3])],
) -> u32 {
    let end = w.ticks;
    match behaviour {
        Behaviour::Walk | Behaviour::Jump => tick = walk(rng, w, c, behaviour, tick, end),
        Behaviour::Idle => {
            for _ in 0..rng.range(1, 20) {
                if tick > end {
                    break;
                }
                step(w, c, tick);
                tick += 1;
            }
        }
        Behaviour::Look => {
            c.yaw = jcast::i2f(rng.range(-180, 180));
            c.pitch = jcast::i2f(rng.range(-90, 90));
            step(w, c, tick);
            tick += 1;
        }
        Behaviour::Mine => tick = mine(rng, w, c, tick, end),
        Behaviour::Place | Behaviour::Pillar => tick = place(rng, w, c, behaviour, tick, end),
        Behaviour::UseItem => tick = use_item(rng, w, c, tick, end),
        Behaviour::Attack | Behaviour::Interact if !mobs.is_empty() => {
            tick = attack_or_interact(rng, w, c, behaviour, tick, end, mobs);
        }
        Behaviour::Attack | Behaviour::Interact => {
            step(w, c, tick);
            tick += 1;
        }
        Behaviour::Inventory => tick = inventory(rng, w, c, tick, end),
        Behaviour::Drop => {
            let action = if rng.chance(0.7) {
                DigAction::DropItem
            } else {
                DigAction::DropAllItems
            };
            w.packet(
                tick,
                &PlayerActionPacket {
                    action,
                    pos: WirePos { x: 0, y: 0, z: 0 },
                    direction: 0,
                    sequence: 0,
                },
                None,
            );
            step(w, c, tick);
            tick += 1;
        }
        Behaviour::Swap => {
            w.packet(
                tick,
                &PlayerActionPacket {
                    action: DigAction::SwapItemWithOffhand,
                    pos: WirePos { x: 0, y: 0, z: 0 },
                    direction: 0,
                    sequence: 0,
                },
                None,
            );
            step(w, c, tick);
            tick += 1;
        }
        Behaviour::Ride => tick = ride(rng, w, c, tick, end, mobs),
    }
    tick
}

/// One client tick: the extra packets of the tick, the movement, then the move packet.
#[inline]
fn step(w: &mut Writer, c: &mut Client, tick: u32) {
    let hit = c.travel();
    c.send_move(w, tick, hit);
    if let Some(left) = c.using {
        if left == 0 {
            c.using = None;
            let seq = 0;
            w.packet(
                tick,
                &PlayerActionPacket {
                    action: DigAction::ReleaseUseItem,
                    pos: WirePos { x: 0, y: 0, z: 0 },
                    direction: 0,
                    sequence: seq,
                },
                None,
            );
        } else {
            c.using = Some(left - 1);
        }
    }
}

/// Walks or jumps (a run of ticks with one input).
fn walk(
    rng: &mut Rng,
    w: &mut Writer,
    c: &mut Client,
    behaviour: Behaviour,
    mut tick: u32,
    end: u32,
) -> u32 {
    let n = rng.range(4, 30).cast_unsigned();
    c.yaw = (rng.below(8) * 45) as f32 + if rng.chance(0.3) { 10.0 } else { 0.0 };
    let sprint = rng.chance(0.3);
    let sneak = !sprint && rng.chance(0.2);
    let mut input = Input {
        forward: rng.chance(0.85),
        left: rng.chance(0.1),
        shift: sneak,
        sprint,
        ..Input::default()
    };
    input.backward = !input.forward && !input.left;
    c.set_input(w, tick, input);
    c.set_sprint(w, tick, sprint && input.forward);
    for _ in 0..n {
        if tick > end {
            break;
        }
        let jump = matches!(behaviour, Behaviour::Jump) && c.on_ground && rng.chance(0.6);
        if jump != c.input.jump {
            let mut i = c.input;
            i.jump = jump;
            c.set_input(w, tick, i);
        }
        step(w, c, tick);
        tick += 1;
    }
    c.set_sprint(w, tick.min(end), false);
    c.set_input(w, tick.min(end), Input::default());
    tick
}

/// Mines a block next to or under the player.
fn mine(rng: &mut Rng, w: &mut Writer, c: &mut Client, mut tick: u32, end: u32) -> u32 {
    // A block next to or under the player.
    let (bx, by, bz) = (
        jcast::d2i(c.pos[0].floor()),
        jcast::d2i(c.pos[1].floor()),
        jcast::d2i(c.pos[2].floor()),
    );
    let options = [
        (bx, by - 1, bz, 1u8),
        (bx + 1, by, bz, 4),
        (bx - 1, by, bz, 5),
        (bx, by, bz + 1, 2),
        (bx, by, bz - 1, 3),
        (bx + 1, by - 1, bz, 4),
        (bx, by + 1, bz + 1, 2),
    ];
    let solid: Vec<_> = options
        .iter()
        .filter(|o| matches!(c.cell(o.0, o.1, o.2), Cell::Solid(_)))
        .copied()
        .collect();
    let Some(&(x, y, z, face)) = (!solid.is_empty()).then(|| rng.pick(&solid)) else {
        step(w, c, tick);
        return tick + 1;
    };
    if let Some(slot) = c.find(rng, |n| {
        n.ends_with("_pickaxe") || n.ends_with("_shovel") || n.ends_with("_axe")
    }) && rng.chance(0.7)
    {
        c.select(w, tick, slot);
    }
    c.look_at([f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5]);
    let pos = WirePos { x, y, z };
    let seq = c.next_sequence();
    w.packet(
        tick,
        &PlayerActionPacket {
            action: DigAction::StartDestroyBlock,
            pos,
            direction: face,
            sequence: seq,
        },
        None,
    );
    let name = c.block_name(x, y, z);
    let need = dig_ticks(&name, c.held());
    let hold = if rng.chance(0.6) {
        need.min(80)
    } else {
        rng.range(1, 40).cast_unsigned()
    };
    for _ in 0..hold {
        if tick > end {
            break;
        }
        w.packet(tick, &Punch, None);
        step(w, c, tick);
        tick += 1;
    }
    if tick > end {
        return tick;
    }
    let abort = rng.chance(0.2);
    let seq = c.next_sequence();
    w.packet(
        tick,
        &PlayerActionPacket {
            action: if abort {
                DigAction::AbortDestroyBlock
            } else {
                DigAction::StopDestroyBlock
            },
            pos,
            direction: face,
            sequence: seq,
        },
        None,
    );
    if !abort && hold >= need {
        c.cells
            .insert((x, y, z), (Cell::Open, "minecraft:air".to_owned()));
    }
    step(w, c, tick);
    tick += 1;
    tick
}

/// Places a block or item (or pillars up).
fn place(
    rng: &mut Rng,
    w: &mut Writer,
    c: &mut Client,
    behaviour: Behaviour,
    mut tick: u32,
    end: u32,
) -> u32 {
    let pillar = matches!(behaviour, Behaviour::Pillar);
    let Some(slot) = c.find(rng, |n| {
        !n.contains("pickaxe")
            && (BLOCKS.iter().any(|b| b.0 == n)
                || n.ends_with("bucket")
                || n == "minecraft:torch"
                || n == "minecraft:rail"
                || n == "minecraft:bone_meal"
                || n == "minecraft:flint_and_steel"
                || n == "minecraft:minecart")
    }) else {
        step(w, c, tick);
        return tick + 1;
    };
    c.select(w, tick, slot);
    let (bx, by, bz) = (
        jcast::d2i(c.pos[0].floor()),
        jcast::d2i(c.pos[1].floor()),
        jcast::d2i(c.pos[2].floor()),
    );
    if pillar {
        // Jump and place under the feet at the top of the jump.
        let mut i = c.input;
        i.jump = true;
        c.set_input(w, tick, i);
        for _ in 0..4 {
            if tick > end {
                return tick;
            }
            step(w, c, tick);
            tick += 1;
            let mut i = c.input;
            i.jump = false;
            c.set_input(w, tick, i);
        }
    }
    if tick > end {
        return tick;
    }
    // Click the top of the block under (pillar) or the side of a neighbour.
    let (target, face, hit) = if pillar || rng.chance(0.4) {
        ((bx, by - 1, bz), 1, [0.5, 1.0, 0.5])
    } else {
        let (dx, dz, face) = *rng.pick(&[(1, 0, 4u8), (-1, 0, 5), (0, 1, 2), (0, -1, 3)]);
        let hit = match face {
            4 => [0.0, 0.5, 0.5],
            5 => [1.0, 0.5, 0.5],
            2 => [0.5, 0.5, 0.0],
            _ => [0.5, 0.5, 1.0],
        };
        (
            (bx + dx * 2, by - 1 + rng.range(0, 1), bz + dz * 2),
            face,
            hit,
        )
    };
    let (tx, ty, tz) = target;
    c.look_at([
        f64::from(tx) + hit[0],
        f64::from(ty) + hit[1],
        f64::from(tz) + hit[2],
    ]);
    step(w, c, tick);
    let seq = c.next_sequence();
    w.packet(
        tick,
        &UseItemOn {
            hand: Hand::MainHand,
            pos: WirePos {
                x: tx,
                y: ty,
                z: tz,
            },
            face: i32::from(face),
            cursor_x: jcast::d2f(hit[0]),
            cursor_y: jcast::d2f(hit[1]),
            cursor_z: jcast::d2f(hit[2]),
            inside: false,
            world_border_hit: false,
            sequence: seq,
        },
        None,
    );
    w.packet(tick, &Punch, None);
    if let Some((name, count)) = c.hotbar[c.selected].as_mut()
        && let Some(&(_, h)) = BLOCKS.iter().find(|b| b.0 == name.as_str())
    {
        let (dx, dy, dz) = match face {
            0 => (0, -1, 0),
            1 => (0, 1, 0),
            2 => (0, 0, -1),
            3 => (0, 0, 1),
            4 => (-1, 0, 0),
            _ => (1, 0, 0),
        };
        if matches!(
            c.cells.get(&(tx, ty, tz)).map(|x| x.0),
            Some(Cell::Solid(_)) | None
        ) && ty <= GROUND_TOP + 30
        {
            *count -= 1;
            let n = name.clone();
            c.cells
                .insert((tx + dx, ty + dy, tz + dz), (Cell::Solid(h), n));
        }
    }
    tick += 1;
    tick
}

/// Uses the held item.
fn use_item(rng: &mut Rng, w: &mut Writer, c: &mut Client, mut tick: u32, end: u32) -> u32 {
    let Some(slot) = c.find(rng, |n| {
        [
            "minecraft:bread",
            "minecraft:cooked_beef",
            "minecraft:golden_apple",
            "minecraft:bow",
            "minecraft:snowball",
            "minecraft:egg",
            "minecraft:ender_pearl",
            "minecraft:shield",
            "minecraft:iron_chestplate",
            "minecraft:leather_boots",
            "minecraft:water_bucket",
            "minecraft:bucket",
        ]
        .contains(&n)
    }) else {
        step(w, c, tick);
        return tick + 1;
    };
    c.select(w, tick, slot);
    if rng.chance(0.5) {
        c.yaw = (rng.below(8) * 45) as f32;
        c.pitch = jcast::i2f(rng.range(-60, 30));
    }
    aim_inside(rng, c);
    let seq = c.next_sequence();
    w.packet(
        tick,
        &UseItem {
            hand: Hand::MainHand,
            sequence: seq,
            y_rot: c.yaw,
            x_rot: c.pitch,
        },
        None,
    );
    let held = c.held().unwrap_or_default();
    if [
        "minecraft:bow",
        "minecraft:shield",
        "minecraft:bread",
        "minecraft:cooked_beef",
        "minecraft:golden_apple",
    ]
    .contains(&held)
    {
        c.using = Some(rng.range(3, 40).cast_unsigned());
    }
    for _ in 0..rng.range(1, 45) {
        if tick > end {
            break;
        }
        step(w, c, tick);
        tick += 1;
    }
    tick
}

/// Turns a projectile's aim (a throw, or a bow at full power) away from where it would leave
/// the region: outside it the world has no chunks of its own, and Vanilla's flight there
/// depends on when chunks around it happen to load. Another random aim that keeps it inside,
/// else straight down.
fn aim_inside(rng: &mut Rng, c: &mut Client) {
    let flight = match c.held().unwrap_or_default() {
        "minecraft:snowball" | "minecraft:egg" | "minecraft:ender_pearl" => (1.5, 0.03),
        "minecraft:bow" => (3.0, 0.05),
        _ => return,
    };
    let eye = [c.pos[0], c.pos[1] + 1.62, c.pos[2]];
    for _ in 0..16 {
        if stays_inside(eye, c.yaw, c.pitch, flight) {
            return;
        }
        c.yaw = (rng.below(8) * 45) as f32;
        c.pitch = jcast::i2f(rng.range(-60, 30));
    }
    if !stays_inside(eye, c.yaw, c.pitch, flight) {
        c.pitch = 90.0;
    }
}

/// Whether a projectile shot from `eye` (`shootFromRotation` with `(speed, gravity)`, drag
/// 0.99) comes down to the ground at least a block inside the region's sides; a margin covers
/// the shot's inaccuracy and the shooter's own movement.
fn stays_inside(eye: [f64; 3], yaw: f32, pitch: f32, (speed, gravity): (f64, f64)) -> bool {
    const MARGIN: f64 = 1.0;
    let (min_x, max_x) = (f64::from(REGION_MIN[0]), f64::from(REGION_MAX[0] + 1));
    let (min_z, max_z) = (f64::from(REGION_MIN[2]), f64::from(REGION_MAX[2] + 1));
    let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let mut v = [
        -y.sin() * p.cos() * speed,
        -p.sin() * speed,
        y.cos() * p.cos() * speed,
    ];
    let mut at = eye;
    for _ in 0..400 {
        for (a, d) in at.iter_mut().zip(v) {
            *a += d;
        }
        if at[0] < min_x + MARGIN
            || at[0] > max_x - MARGIN
            || at[2] < min_z + MARGIN
            || at[2] > max_z - MARGIN
        {
            return false;
        }
        if at[1] < f64::from(GROUND_TOP + 1) {
            return true;
        }
        v = [v[0] * 0.99, v[1] * 0.99 - gravity, v[2] * 0.99];
    }
    false
}

/// Attacks or interacts with a mob.
fn attack_or_interact(
    rng: &mut Rng,
    w: &mut Writer,
    c: &mut Client,
    behaviour: Behaviour,
    mut tick: u32,
    end: u32,
    mobs: &[(String, [f64; 3])],
) -> u32 {
    let (target, at) = rng.pick(mobs).clone();
    // A real client hits what it looks at: mostly aim at where the target started.
    if rng.chance(0.7) && tick < end {
        c.look_at([at[0], at[1] + 0.6, at[2]]);
        step(w, c, tick);
        tick += 1;
    }
    if rng.chance(0.5)
        && let Some(slot) = c.find(rng, |n| {
            n.ends_with("_sword")
                || n.ends_with("_axe")
                || n == "minecraft:shears"
                || n == "minecraft:wheat"
                || n == "minecraft:bucket"
        })
    {
        c.select(w, tick, slot);
    }
    for _ in 0..rng.range(1, 4) {
        if tick > end {
            break;
        }
        if matches!(behaviour, Behaviour::Attack) {
            w.packet(tick, &Attack { entity_id: 0 }, Some(&target));
            w.packet(tick, &Punch, None);
        } else {
            w.packet(
                tick,
                &Interact {
                    entity_id: 0,
                    hand: Hand::MainHand,
                    location: LpVec3(WireVec3 {
                        x: 0.0,
                        y: 0.5,
                        z: 0.0,
                    }),
                    using_secondary_action: c.sneaking,
                },
                Some(&target),
            );
        }
        for _ in 0..rng.range(1, 15) {
            if tick > end {
                break;
            }
            step(w, c, tick);
            tick += 1;
        }
    }
    tick
}

/// Clicks in the inventory.
fn inventory(rng: &mut Rng, w: &mut Writer, c: &mut Client, mut tick: u32, end: u32) -> u32 {
    // Clicks in the inventory menu (container 0): pick up, place, shift-click, swap,
    // throw, and sometimes a 2x2 craft (logs to planks).
    let empty = HashedStack { item: None };
    let click = |w: &mut Writer, tick: u32, slot: i16, button: i8, input: ContainerInput| {
        w.packet(
            tick,
            &ContainerClick {
                container_id: 0,
                state_id: 0,
                slot,
                button,
                input,
                changed: Vec::new(),
                carried: HashedStack { item: None },
            },
            None,
        );
    };
    let _ = empty;
    for _ in 0..rng.range(1, 5) {
        if tick > end {
            break;
        }
        // Menu slots: 0 result, 1-4 crafting, 5-8 armor, 9-35 main, 36-44 hotbar,
        // 45 off hand.
        match rng.below(6) {
            0 => {
                let from = jcast::i2s(rng.range(9, 44));
                click(w, tick, from, 0, ContainerInput::Pickup);
                click(
                    w,
                    tick,
                    jcast::i2s(rng.range(1, 4)),
                    1,
                    ContainerInput::Pickup,
                );
                click(w, tick, from, 0, ContainerInput::Pickup);
                click(w, tick, 0, 0, ContainerInput::QuickMove);
            }
            1 => click(
                w,
                tick,
                jcast::i2s(rng.range(9, 44)),
                0,
                ContainerInput::QuickMove,
            ),
            2 => click(
                w,
                tick,
                jcast::i2s(rng.range(9, 44)),
                jcast::i2b(rng.range(0, 8)),
                ContainerInput::Swap,
            ),
            3 => click(
                w,
                tick,
                jcast::i2s(rng.range(9, 44)),
                jcast::i2b(rng.range(0, 1)),
                ContainerInput::Throw,
            ),
            4 => {
                click(
                    w,
                    tick,
                    jcast::i2s(rng.range(5, 45)),
                    0,
                    ContainerInput::Pickup,
                );
                click(
                    w,
                    tick,
                    jcast::i2s(rng.range(5, 45)),
                    jcast::i2b(rng.range(0, 1)),
                    ContainerInput::Pickup,
                );
            }
            _ => click(
                w,
                tick,
                jcast::i2s(rng.range(9, 44)),
                0,
                ContainerInput::PickupAll,
            ),
        }
        step(w, c, tick);
        tick += 1;
    }
    if tick <= end {
        w.packet(tick, &ContainerClose { container_id: 0 }, None);
    }
    tick
}

/// Rides a vehicle.
fn ride(
    rng: &mut Rng,
    w: &mut Writer,
    c: &mut Client,
    mut tick: u32,
    end: u32,
    mobs: &[(String, [f64; 3])],
) -> u32 {
    if mobs.iter().any(|m| m.0 == "cart") {
        w.packet(
            tick,
            &Interact {
                entity_id: 0,
                hand: Hand::MainHand,
                location: LpVec3(WireVec3 {
                    x: 0.0,
                    y: 0.3,
                    z: 0.0,
                }),
                using_secondary_action: false,
            },
            Some("cart"),
        );
        for _ in 0..rng.range(5, 30) {
            if tick > end {
                break;
            }
            w.packet(
                tick,
                &PaddleBoat {
                    left: false,
                    right: false,
                },
                None,
            );
            tick += 1;
        }
        if tick <= end {
            let mut i = c.input;
            i.shift = true;
            c.set_input(w, tick, i);
            tick += 1;
            c.set_input(w, tick.min(end), Input::default());
        }
    } else {
        step(w, c, tick);
        tick += 1;
    }
    tick
}
