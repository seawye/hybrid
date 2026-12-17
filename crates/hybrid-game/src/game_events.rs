//! Game event ids and vibration frequencies.

use hybrid_base::jcast;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::registry::GAME_EVENT;
use std::sync::OnceLock;

macro_rules! game_events {
    ($($field:ident),* $(,)?) => {
        /// The `minecraft:game_event` ids of the Vanilla game events.
        #[derive(Debug)]
        pub struct GameEvents {
            $(#[doc = concat!("`minecraft:", stringify!($field), "`.")] pub $field: u16,)*
        }

        impl GameEvents {
            fn resolve() -> Self {
                let id = |name: &str| GAME_EVENT.id(name).unwrap_or(u16::MAX);
                GameEvents { $($field: id(stringify!($field)),)* }
            }
        }
    };
}

game_events!(
    block_activate,
    block_attach,
    block_change,
    block_close,
    block_deactivate,
    block_destroy,
    block_detach,
    block_open,
    block_place,
    bounce,
    container_close,
    container_open,
    drink,
    eat,
    elytra_glide,
    entity_damage,
    entity_die,
    entity_dismount,
    entity_interact,
    entity_mount,
    entity_place,
    entity_action,
    equip,
    explode,
    flap,
    fluid_pickup,
    fluid_place,
    hit_ground,
    instrument_play,
    item_interact_finish,
    item_interact_start,
    jukebox_play,
    jukebox_stop_play,
    lightning_strike,
    note_block_play,
    prime_fuse,
    projectile_land,
    projectile_shoot,
    sculk_sensor_tendrils_clicking,
    shear,
    shriek,
    splash,
    step,
    swim,
    teleport,
    unequip,
    resonate_1,
    resonate_2,
    resonate_3,
    resonate_4,
    resonate_5,
    resonate_6,
    resonate_7,
    resonate_8,
    resonate_9,
    resonate_10,
    resonate_11,
    resonate_12,
    resonate_13,
    resonate_14,
    resonate_15,
);

/// The ids of the Vanilla game events.
pub fn events() -> &'static GameEvents {
    static EVENTS: OnceLock<GameEvents> = OnceLock::new();
    EVENTS.get_or_init(GameEvents::resolve)
}

/// `VibrationSystem.getGameEventFrequency(event)`: 0 for events without a frequency.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "redstone power, levels, map bytes and frequencies are small bounded values (0..=255)"
)]
pub fn frequency(event: u16) -> i32 {
    static TABLE: OnceLock<Vec<u8>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let e = events();
        let mut table = vec![0u8; GAME_EVENT.len()];
        let pairs = [
            (e.step, 1),
            (e.swim, 1),
            (e.flap, 1),
            (e.projectile_land, 2),
            (e.hit_ground, 2),
            (e.splash, 2),
            (e.bounce, 2),
            (e.item_interact_finish, 3),
            (e.projectile_shoot, 3),
            (e.instrument_play, 3),
            (e.entity_action, 4),
            (e.elytra_glide, 4),
            (e.unequip, 4),
            (e.entity_dismount, 5),
            (e.equip, 5),
            (e.entity_interact, 6),
            (e.shear, 6),
            (e.entity_mount, 6),
            (e.entity_damage, 7),
            (e.drink, 8),
            (e.eat, 8),
            (e.container_close, 9),
            (e.block_close, 9),
            (e.block_deactivate, 9),
            (e.block_detach, 9),
            (e.container_open, 10),
            (e.block_open, 10),
            (e.block_activate, 10),
            (e.block_attach, 10),
            (e.prime_fuse, 10),
            (e.note_block_play, 10),
            (e.block_change, 11),
            (e.block_destroy, 12),
            (e.fluid_pickup, 12),
            (e.block_place, 13),
            (e.fluid_place, 13),
            (e.entity_place, 14),
            (e.lightning_strike, 14),
            (e.teleport, 14),
            (e.entity_die, 15),
            (e.explode, 15),
        ];
        for (event, frequency) in pairs {
            if let Some(slot) = table.get_mut(usize::from(event)) {
                *slot = frequency;
            }
        }
        for frequency in 1..=15 {
            let event = resonance_event(frequency);
            if let Some(slot) = table.get_mut(usize::from(event)) {
                *slot = frequency as u8;
            }
        }
        table
    });
    table.get(usize::from(event)).map_or(0, |&f| i32::from(f))
}

/// `VibrationSystem.getResonanceEventByFrequency(frequency)` (1 to 15).
pub fn resonance_event(frequency: i32) -> u16 {
    let e = events();
    let all = [
        e.resonate_1,
        e.resonate_2,
        e.resonate_3,
        e.resonate_4,
        e.resonate_5,
        e.resonate_6,
        e.resonate_7,
        e.resonate_8,
        e.resonate_9,
        e.resonate_10,
        e.resonate_11,
        e.resonate_12,
        e.resonate_13,
        e.resonate_14,
        e.resonate_15,
    ];
    all[jcast::index(frequency.clamp(1, 15) - 1)]
}

/// `GameEvent.notificationRadius()`.
pub fn notification_radius(event: u16) -> i32 {
    let e = events();
    if event == e.jukebox_play || event == e.jukebox_stop_play {
        10
    } else if event == e.shriek {
        32
    } else {
        16
    }
}

/// `Vec3.atCenterOf(pos)`.
#[inline]
pub fn center(pos: BlockPos) -> Vec3 {
    Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
    )
}
/// `BlockPos.containing(x, y, z)`.
#[inline]
pub(crate) fn containing(pos: Vec3) -> BlockPos {
    BlockPos::new(
        jcast::d2i(pos.x.floor()),
        jcast::d2i(pos.y.floor()),
        jcast::d2i(pos.z.floor()),
    )
}

/// `a.distSqr(b)` of block positions.
#[inline]
pub(crate) fn dist_sqr(a: BlockPos, b: BlockPos) -> f64 {
    let (dx, dy, dz) = (
        f64::from(a.x - b.x),
        f64::from(a.y - b.y),
        f64::from(a.z - b.z),
    );
    dx * dx + dy * dy + dz * dz
}
