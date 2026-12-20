//! Block change modes and block boxes of the plugin block API.

/// How plugin block changes update the world ([`hybrid_abi::blocks::set_mode`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetMode {
    /// Vanilla's `setBlock` with neighbour and shape updates.
    Update,
    /// No neighbour and shape updates and no `onPlace` of the new block; clients still see
    /// the change.
    NoPhysics,
}

impl SetMode {
    /// From [`hybrid_abi::blocks::set_mode`]; `None` for unknown values.
    pub fn from_abi(mode: u32) -> Option<SetMode> {
        match mode {
            hybrid_abi::blocks::set_mode::UPDATE => Some(SetMode::Update),
            hybrid_abi::blocks::set_mode::NO_PHYSICS => Some(SetMode::NoPhysics),
            _ => None,
        }
    }
}

/// A box of block positions, both corners inclusive; its blocks are ordered by Y, then Z,
/// then X (X fastest), as [`hybrid_abi::BlockBox`] arrays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockBox {
    /// The lowest corner.
    pub min: [i32; 3],
    /// The highest corner.
    pub max: [i32; 3],
}

impl BlockBox {
    /// The positions in array order.
    pub fn positions(self) -> impl Iterator<Item = [i32; 3]> {
        let [x0, y0, z0] = self.min;
        let [x1, y1, z1] = self.max;
        (y0..=y1).flat_map(move |y| (z0..=z1).flat_map(move |z| (x0..=x1).map(move |x| [x, y, z])))
    }
}
