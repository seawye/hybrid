//! Rideable mobs of the `vehicles` family: saddled (or harnessed, tamed where the mob needs
//! it) at (4.5, -60, 4.5), with the client player at (4.5, -60, 2.5) looking south.

use hybrid_protocol::packets::play::serverbound::{PlayerAction, PlayerCommand};

use super::{Build, PLAYER, input, interact, move_vehicle, steer};

/// The actions every rideable mob does.
pub(super) const ACTIONS: &[&str] = &["ride", "walls", "portal"];

/// How a player rides a mob.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mount {
    /// Steered with an item on a stick (pig, strider).
    Stick(&'static str),
    /// A horse, donkey, mule or camel: tamed and saddled.
    Horse,
    /// A nautilus: tamed and saddled, in water.
    Nautilus,
    /// A happy ghast: harnessed, flies.
    Ghast,
}

impl Mount {
    /// The way to ride the mob with registry path `path`.
    pub(super) fn of(path: &str) -> Result<Mount, String> {
        Ok(match path {
            "pig" => Mount::Stick("minecraft:carrot_on_a_stick"),
            "strider" => Mount::Stick("minecraft:warped_fungus_on_a_stick"),
            "horse" | "skeleton_horse" | "zombie_horse" | "donkey" | "mule" | "camel"
            | "camel_husk" => Mount::Horse,
            "nautilus" | "zombie_nautilus" => Mount::Nautilus,
            "happy_ghast" => Mount::Ghast,
            other => return Err(format!("rideable mob {other}: unknown")),
        })
    }
}

const AT: [f64; 3] = [4.5, -60.0, 4.5];

pub(super) fn scenario(b: &mut Build, mount: Mount, action: &str) -> Result<(), String> {
    match action {
        "ride" => ride(b, mount),
        "walls" => walls(b, mount),
        "portal" => portal(b, mount),
        other => return Err(format!("rideable mob action {other}: unknown")),
    }
    for _ in 0..3 {
        b.s.wait(20);
        b.probe(&[]);
    }
    Ok(())
}

/// The mob under test at `pos`, saddled or harnessed and tamed, and the client player.
fn prepare(b: &mut Build, mount: Mount, pos: [f64; 3], player: [f64; 3]) {
    // Nautili are tame with an owner (`TamableAnimal`); a stranger's will do.
    let tame = match mount {
        Mount::Horse => "{Tame:1b}",
        Mount::Nautilus => "{Owner:[I;1,2,3,4]}",
        Mount::Stick(_) | Mount::Ghast => "",
    };
    b.vehicle(pos, 0.0, [0.0, 0.0, 0.0], tame);
    b.player(player, 0.0);
    let gear = match mount {
        Mount::Ghast => "armor.body with minecraft:white_harness",
        Mount::Stick(_) | Mount::Horse | Mount::Nautilus => "saddle with minecraft:saddle",
    };
    b.s.command(format!("item replace entity @e[tag=main,limit=1] {gear}"));
    if let Mount::Stick(item) = mount {
        b.s.give(0, item, 1);
    }
    if mount == Mount::Nautilus {
        b.fill([0, -61, 3], [15, -59, 12], "minecraft:water");
    }
}

/// The ride command, for a mob the player's own try did not seat (a nautilus cannot be tamed
/// by data); it fails while the player rides it already.
fn seat(b: &mut Build) {
    b.s.command(format!("ride {PLAYER} mount @e[tag=main,limit=1]"));
}

/// The client player gets on, rides south, jumps, sends a move that is too far, and gets off.
fn ride(b: &mut Build, mount: Mount) {
    prepare(b, mount, AT, [4.5, -60.0, 2.5]);
    b.s.wait(3);
    interact(&mut b.s, "vehicle", false);
    b.s.wait(3);
    seat(b);
    b.s.wait(2);
    b.probe(&[]);
    steer(&mut b.s, AT, [0.0, 0.0, 0.2], 15, 0.0, false);
    for (action, data) in [
        (PlayerAction::StartRidingJump, 80),
        (PlayerAction::StopRidingJump, 0),
    ] {
        b.s.packet(
            &PlayerCommand {
                entity_id: 0,
                action,
                data,
            },
            Some(PLAYER),
        );
        b.s.wait(1);
    }
    steer(&mut b.s, [4.5, -60.0, 7.5], [0.0, 0.0, 0.2], 5, 0.0, false);
    move_vehicle(&mut b.s, [4.5, -60.0, 28.5], 0.0, true);
    b.s.wait(3);
    b.probe(&[]);
    input(&mut b.s, false, false, true);
    b.s.wait(2);
    input(&mut b.s, false, false, false);
}

/// The player rides it inside a ring of walls and gets off (where the dismount search finds
/// room), then again once the ring has an opening.
fn walls(b: &mut Build, mount: Mount) {
    prepare(b, mount, AT, [4.5, -60.0, 8.5]);
    b.fill([2, -60, 2], [6, -58, 6], "minecraft:stone");
    b.fill([3, -60, 3], [5, -58, 5], "minecraft:air");
    for _ in 0..2 {
        b.s.wait(2);
        b.s.command(format!("ride {PLAYER} mount @e[tag=main,limit=1]"));
        b.s.wait(5);
        input(&mut b.s, false, false, true);
        b.s.wait(2);
        input(&mut b.s, false, false, false);
        b.s.wait(3);
        b.probe(&[]);
        b.s.command("fill 4 -60 2 4 -59 2 minecraft:air");
    }
}

/// The player rides it east into a nether portal.
fn portal(b: &mut Build, mount: Mount) {
    let at = [3.5, -60.0, 3.0];
    prepare(b, mount, at, [1.5, -60.0, 3.0]);
    b.portal();
    b.s.wait(2);
    b.s.command(format!("ride {PLAYER} mount @e[tag=main,limit=1]"));
    b.s.wait(2);
    steer(&mut b.s, at, [0.25, 0.0, 0.0], 20, -90.0, false);
}
