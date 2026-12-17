use crate::state::decoration::hanging::Attached;

/// A cushion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cushion {
    pub attached: Attached,
    /// `DATA_COLOR` (`DyeColor` id).
    pub color: u8,
}
