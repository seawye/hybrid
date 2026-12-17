//! Entity state that plugins set through the Paper and Bukkit API and Vanilla does not have.
//! Only entities that have any keep an entry, so a world without plugins pays nothing. The mob
//! states plugins write through Vanilla's own fields are [`crate::mob::fam::plugin_state`].

pub(crate) mod entity;
pub(crate) mod extra;
pub(crate) mod more;

pub use entity::{CartMods, default_max_air};
pub use extra::{default_air_drag, default_gravity, living_air_drag};
pub use more::{OrbCause, PiglinItems};
