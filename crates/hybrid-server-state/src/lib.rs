//! The parts of the server-wide state without logic dependencies: who is online
//! ([`parts::Roster`]), the game state all worlds share ([`parts::WorldState`]) and the tick
//! rate ([`parts::Ticking`]), with the [`WorldId`] of a world. Each part names its one owner;
//! the server composes them with its other parts into its `Global`.

use hybrid_data::names;
pub mod access;
pub mod clock;
pub mod dimensions;
pub mod host;
pub mod level;
pub mod parts;
pub mod player_list;
pub mod tick_rate;
pub mod world_values;

/// A world (dimension): its index in Vanilla's tick order (overworld, nether, end, others).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WorldId(pub u16);

impl WorldId {
    /// The index into the server's world list.
    pub fn index(self) -> usize {
        usize::from(self.0)
    }
}

/// Vanilla's built-in dimensions, in tick order; every server has them, data packs add more
/// ([`dimensions::Dimensions`]).
pub const VANILLA_DIMENSIONS: [&str; 3] = [
    names::dimension::OVERWORLD,
    names::dimension::THE_NETHER,
    names::dimension::THE_END,
];
