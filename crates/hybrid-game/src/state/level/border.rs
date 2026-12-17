/// `BorderExtent`: a static size or a size moving between two sizes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Extent {
    Static(f64),
    Moving {
        from: f64,
        to: f64,
        lerp_begin: i64,
        lerp_end: i64,
        lerp_duration: f64,
        lerp_progress: i64,
        size: f64,
        previous_size: f64,
    },
}

/// `WorldBorder`.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldBorder {
    pub(crate) damage_per_block: f64,
    pub(crate) safe_zone: f64,
    pub(crate) warning_time: i32,
    pub(crate) warning_blocks: i32,
    pub(crate) center_x: f64,
    pub(crate) center_z: f64,
    pub(crate) absolute_max_size: i32,
    pub(crate) extent: Extent,
    /// `SavedData.isDirty`.
    pub(crate) dirty: bool,
}
