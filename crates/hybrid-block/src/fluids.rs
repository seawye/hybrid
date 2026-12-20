//! Registry ids of the fluids block behaviour schedules.

use hybrid_data::names;
use hybrid_data::registry::Registry;

/// The `minecraft:fluid` registry id of `name` (0, the empty fluid, if it is unknown).
fn fluid_id(name: &str) -> u16 {
    Registry::by_name(names::registry::FLUID)
        .and_then(|r| r.id(name))
        .unwrap_or(0)
}

/// `Fluids.WATER`'s registry id.
#[inline]
pub fn fluid_water() -> u16 {
    static ID: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
    *ID.get_or_init(|| fluid_id(names::fluid::WATER))
}

/// `Fluids.LAVA`'s registry id.
#[inline]
pub fn fluid_lava() -> u16 {
    static ID: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
    *ID.get_or_init(|| fluid_id(names::fluid::LAVA))
}
