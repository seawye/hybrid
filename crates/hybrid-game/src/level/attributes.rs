//! The level's `EnvironmentAttributeSystem`: this tick's inputs of the time-based and weather
//! layers (set by the world with the [`crate::mob::Environment`]), and `getValue(attribute,
//! pos)` for the attributes the simulation reads at a position. Attributes no biome changes
//! have their dimension value everywhere: those reads take this tick's value of the
//! environment and cost one bit test.

use hybrid_base::{BlockPos, Vec3};

use super::Level;
use hybrid_gamedata::environment::{
    Discrete, EnvironmentAttributes, Sample, discrete_bit, float_bit,
};

pub use crate::state::level::attributes::LevelEnvironment;

impl LevelEnvironment {
    /// Sets this tick's clocks without reallocating.
    pub fn set_clocks(&mut self, ticks: impl IntoIterator<Item = i64>) {
        self.clock_ticks.clear();
        self.clock_ticks.extend(ticks);
    }

    /// Runs `f` with the sample of this tick at the noise biome `biome` (`None`: the dimension
    /// value).
    pub fn with_sample<R>(&self, biome: Option<&str>, f: impl FnOnce(&Sample<'_>) -> R) -> R {
        let clock = |c: usize| self.clock_ticks.get(c).copied().unwrap_or(0);
        f(&Sample {
            dimension_type: &self.dimension_type,
            biome,
            clock_ticks: &clock,
            weather: self.weather,
        })
    }
}

impl Level {
    /// `getValue(attribute, pos)` of a boolean attribute whose dimension value this tick is
    /// `dimension_value`.
    #[inline]
    pub fn bool_attribute_at(&self, attribute: u16, pos: Vec3, dimension_value: bool) -> bool {
        if self.spawner_env.env.positional_attributes & discrete_bit(attribute) == 0 {
            return dimension_value;
        }
        self.at_biome(pos, |env, sample| env.bool_value(attribute, sample))
            .unwrap_or(dimension_value)
    }

    /// `getValue(attribute, pos)` of a `TriState` attribute (`None`: `default`).
    #[inline]
    pub fn tri_state_attribute_at(
        &self,
        attribute: u16,
        pos: Vec3,
        dimension_value: Option<bool>,
    ) -> Option<bool> {
        if self.spawner_env.env.positional_attributes & discrete_bit(attribute) == 0 {
            return dimension_value;
        }
        self.at_biome(pos, |env, sample| env.tri_state_value(attribute, sample))
            .unwrap_or(dimension_value)
    }

    /// `getValue(attribute, pos)` of a float attribute.
    #[inline]
    pub fn float_attribute_at(&self, attribute: u16, pos: Vec3, dimension_value: f32) -> f32 {
        if self.spawner_env.env.positional_attributes & float_bit(attribute) == 0 {
            return dimension_value;
        }
        self.at_biome(pos, |env, sample| env.float_value(attribute, sample))
            .unwrap_or(dimension_value)
    }

    /// `getValue(attribute, pos)` of a discrete attribute the level keeps the dimension type's
    /// constant of (its settings): computed from all layers where a biome, a timeline or the
    /// weather changes it, else `None` (the constant applies).
    pub fn attribute_at(&self, attribute: u16, pos: Vec3) -> Option<Discrete> {
        if self.spawner_env.env.varying_attributes & discrete_bit(attribute) == 0
            || self.attribute_inputs.dimension_type.is_empty()
        {
            return None;
        }
        self.at_biome(pos, |env, sample| env.discrete_value(attribute, sample))
    }

    /// Runs `f` with the installed attribute layers and this tick's sample at the biome of
    /// `pos` (`BiomeLayer.biomeAt`: `getBiome` of the block, per block since 26.4).
    fn at_biome<R>(
        &self,
        pos: Vec3,
        f: impl FnOnce(&EnvironmentAttributes, &Sample<'_>) -> R,
    ) -> Option<R> {
        let p = BlockPos::containing(pos.x, pos.y, pos.z);
        let id = self.biome(p);
        let climate_name = self.climate().map(|c| c.biomes.get(id).name.as_str());
        let table = climate_name
            .is_none()
            .then(|| crate::spawn_data::INSTALLED.get())
            .flatten();
        let name = climate_name.or_else(|| Some(&*table.as_ref()?.biome(id)?.name));
        let data = self.game_data()?;
        Some(
            self.attribute_inputs
                .with_sample(name, |sample| f(&data.environment, sample)),
        )
    }
}

pub use crate::game_events::center;
