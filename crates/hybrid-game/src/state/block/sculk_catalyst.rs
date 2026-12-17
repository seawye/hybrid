use hybrid_base::BlockPos;

/// `SculkSpreader.ChargeCursor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChargeCursor {
    pub pos: BlockPos,
    pub charge: i32,
    pub update_delay: i32,
    pub decay_delay: i32,
    /// `facings` as a bit set by `Direction` ordinal; `None` = `null`.
    pub facings: Option<u8>,
}

/// The data of a `SculkCatalystBlockEntity`: its spreader's cursors.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Catalyst {
    pub cursors: Vec<ChargeCursor>,
}
