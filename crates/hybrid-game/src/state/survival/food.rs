/// `FoodData`.
#[derive(Clone, Debug, PartialEq)]
pub struct FoodData {
    pub food_level: i32,
    pub saturation: f32,
    pub exhaustion: f32,
    pub tick_timer: i32,
    /// While plugins listen to `EntityExhaustionEvent`: the exhaustion caused since the last
    /// [`FoodData::take_pending`] as (reason, amount), added once the event allows it.
    pub pending: Option<Vec<(u32, f32)>>,
    /// The ticks per heal and per starvation hit (Vanilla's fixed 10, 80 and 80; plugins may
    /// change them, not saved).
    pub rates: FoodRates,
}

/// The ticks between the heals and starvation hits of [`FoodData::tick`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoodRates {
    /// Per heal while saturated with a full food bar.
    pub saturated: i32,
    /// Per heal at a food level of 18 or more without saturation.
    pub unsaturated: i32,
    /// Per starvation hit at food level 0.
    pub starvation: i32,
}
