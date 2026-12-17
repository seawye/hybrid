/// What the attribute layers of a level read besides the position: the dimension type, the
/// clocks' total ticks and the weather (`canHaveWeather` with the rain and thunder levels).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelEnvironment {
    /// The dimension type, e.g. `minecraft:overworld`; empty before the world set it (the
    /// level then reads its settings).
    pub dimension_type: String,
    /// The total ticks of each clock by index.
    pub clock_ticks: Vec<i64>,
    pub weather: Option<(f32, f32)>,
}
