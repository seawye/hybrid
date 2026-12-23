//! `NoiseGeneratorSettings` and `NoiseRouter` from `worldgen/noise_settings`.

use std::sync::Arc;

use hybrid_chunk::slots::{DensitySource, PluginDensity};
use hybrid_data::block::BlockState;
use hybrid_data::names;
use hybrid_datapack::LoadedPacks;
use serde_json::Value;

use crate::Error;
use crate::biome::climate::{Parameter, parameter_bounds};
use crate::blocks::parse_block_state;
use crate::density::{DensityFunction, DensityParser, External, ExternalDensity};
use crate::volume::DensityVolume;

/// `NoiseRouter`: the density functions the generator samples.
#[derive(Clone, Debug)]
pub struct NoiseRouter {
    pub temperature: DensityFunction,
    pub vegetation: DensityFunction,
    pub continents: DensityFunction,
    pub erosion: DensityFunction,
    pub depth: DensityFunction,
    pub ridges: DensityFunction,
    pub chunk_surface_level: DensityFunction,
    pub final_density: DensityFunction,
}

/// `Aquifer.Config`.
#[derive(Clone, Debug)]
pub struct AquiferConfig {
    pub barrier: DensityFunction,
    pub fluid_level_floodedness: DensityFunction,
    pub fluid_level_spread: DensityFunction,
    pub lava: DensityFunction,
    pub exclusion: DensityFunction,
    pub surface_level: DensityFunction,
}

/// `SpawnTargetPoint`: climate intervals the spawn search aims for, per density function.
#[derive(Clone, Debug)]
pub struct SpawnTargetPoint {
    /// `parameters`: each function with the interval its value should lie in.
    pub parameters: Vec<(DensityFunction, Parameter)>,
}

/// `NoiseGeneratorSettings` (debug functions are not needed for generation).
#[derive(Clone, Debug)]
pub struct NoiseGeneratorSettings {
    /// `noise.min_y`.
    pub min_y: i32,
    /// `noise.height`.
    pub height: i32,
    /// `default_block`: only in settings before 26.4, where the material rule ends in the
    /// solid block instead ([`crate::material::MaterialSystem::default_block`]).
    pub default_block: Option<BlockState>,
    pub default_fluid: BlockState,
    pub router: NoiseRouter,
    /// The `material_rule` value: a `worldgen/material_rule` id or an inline rule.
    pub material_rule: Value,
    pub sea_level: i32,
    pub aquifers: Option<AquiferConfig>,
    pub legacy_random_source: bool,
    /// `disable_mob_generation`: no animals when a chunk is generated (`spawnOriginalMobs`).
    pub disable_mob_generation: bool,
    /// `spawn_target`: where `NoiseSpawnFinder` looks for the dimension origin (empty: chunk
    /// 0, 0).
    pub spawn_target: Vec<SpawnTargetPoint>,
    /// `worldgen/density_function` entries (by id) the generator compiles a plugin's function
    /// for wherever a function references them ([`Self::replace_densities`]).
    pub replaced: Vec<(String, DensityFunction)>,
}

fn field<'v>(json: &'v Value, name: &str) -> Result<&'v Value, Error> {
    json.get(name)
        .ok_or_else(|| Error::new(format!("noise settings: missing field {name}")))
}

fn int(json: &Value, name: &str) -> Result<i32, Error> {
    field(json, name)?
        .as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| Error::new(format!("noise settings: {name} is not an int")))
}

/// An optional list field (missing: empty).
fn list<'v>(json: &'v Value, name: &str) -> Result<&'v [Value], Error> {
    match json.get(name) {
        None => Ok(&[]),
        Some(v) => v
            .as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| Error::new(format!("noise settings: {name} is not a list"))),
    }
}

fn boolean(json: &Value, name: &str) -> Result<bool, Error> {
    field(json, name)?
        .as_bool()
        .ok_or_else(|| Error::new(format!("noise settings: {name} is not a boolean")))
}

impl NoiseGeneratorSettings {
    /// The `worldgen/noise_settings` entry `id` of `packs`.
    pub fn load(packs: &LoadedPacks, id: &str) -> Result<Self, Error> {
        let entry = packs
            .registry(names::registry::WORLDGEN_NOISE_SETTINGS)
            .and_then(|r| r.get(id))
            .ok_or_else(|| Error::new(format!("unknown noise settings {id}")))?;
        let json: Value = serde_json::from_str(entry.json.get())
            .map_err(|e| Error::new(format!("noise settings {id}: {e}")))?;
        Self::from_json(&json, &mut DensityParser::new(packs))
    }

    /// The settings a generator's `settings` field holds (`NoiseGeneratorSettings.CODEC`, a
    /// `RegistryFileCodec`): a `worldgen/noise_settings` id or inline settings, whose density
    /// functions may again be references or inline.
    pub fn from_holder(packs: &LoadedPacks, json: &Value) -> Result<Self, Error> {
        match json {
            Value::String(id) => Self::load(packs, id),
            Value::Object(_) => Self::from_json(json, &mut DensityParser::new(packs)),
            _ => Err(Error::new(format!(
                "noise settings: expected an id or an object, got {json}"
            ))),
        }
    }

    /// Parses inline noise settings.
    pub fn from_json(json: &Value, parser: &mut DensityParser<'_>) -> Result<Self, Error> {
        let noise = field(json, "noise")?;
        let router = field(json, "noise_router")?;
        let mut df = |json: &Value, name: &str| parser.parse(field(json, name)?);
        let router = NoiseRouter {
            temperature: df(router, "temperature")?,
            vegetation: df(router, "vegetation")?,
            continents: df(router, "continents")?,
            erosion: df(router, "erosion")?,
            depth: df(router, "depth")?,
            ridges: df(router, "ridges")?,
            chunk_surface_level: df(router, "chunk_surface_level")?,
            final_density: df(router, "final_density")?,
        };
        let aquifers = match json.get("aquifers") {
            None => None,
            Some(a) => Some(AquiferConfig {
                barrier: df(a, "barrier")?,
                fluid_level_floodedness: df(a, "fluid_level_floodedness")?,
                fluid_level_spread: df(a, "fluid_level_spread")?,
                lava: df(a, "lava")?,
                exclusion: df(a, "exclusion")?,
                surface_level: df(a, "surface_level")?,
            }),
        };
        let spawn_target = list(json, "spawn_target")?
            .iter()
            .map(|point| {
                let entries = point
                    .as_object()
                    .ok_or_else(|| Error::new("noise settings: spawn target is not a map"))?;
                let parameters = entries
                    .iter()
                    .map(|(function, bounds)| {
                        let (min, max) = parameter_bounds(bounds).ok_or_else(|| {
                            Error::new(format!("noise settings: invalid spawn target {bounds}"))
                        })?;
                        Ok((
                            parser.parse(&Value::String(function.clone()))?,
                            Parameter::span(min, max)?,
                        ))
                    })
                    .collect::<Result<_, Error>>()?;
                Ok(SpawnTargetPoint { parameters })
            })
            .collect::<Result<_, Error>>()?;
        let min_y = int(noise, "min_y")?;
        let height = int(noise, "height")?;
        if height % 16 != 0 || min_y % 16 != 0 || height < 0 {
            return Err(Error::new(
                "noise settings: min_y and height must be multiples of 16",
            ));
        }
        Ok(Self {
            min_y,
            height,
            default_block: json
                .get("default_block")
                .map(parse_block_state)
                .transpose()?,
            default_fluid: parse_block_state(field(json, "default_fluid")?)?,
            router,
            material_rule: field(json, "material_rule")?.clone(),
            sea_level: int(json, "sea_level")?,
            aquifers,
            legacy_random_source: boolean(json, "legacy_random_source")?,
            disable_mob_generation: json
                .get("disable_mob_generation")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            spawn_target,
            replaced: Vec::new(),
        })
    }

    /// Makes the generator sample a plugin's `densities` instead of the named functions they
    /// replace: a field of the noise router or of the aquifers here, a
    /// `worldgen/density_function` entry of `packs` wherever a function the generator compiles
    /// references it (the ore veins' too). A density that wraps ([`PluginDensity::wraps`]) gets
    /// the replaced function's values. An error for an unknown router field or entry, an
    /// aquifer field of settings without aquifers, a target given twice or invalid bounds.
    pub fn replace_densities(
        &mut self,
        packs: &LoadedPacks,
        densities: &[PluginDensity],
    ) -> Result<(), Error> {
        let mut parser = DensityParser::new(packs);
        for (i, density) in densities.iter().enumerate() {
            let err = |what: &str| {
                Error::new(format!(
                    "plugin density function {} for {}: {what}",
                    density.function, density.target
                ))
            };
            if densities[..i].iter().any(|d| d.target == density.target) {
                return Err(err("the target is replaced twice"));
            }
            let external = External::new(
                &density.function,
                Arc::new(PluginSampler(Arc::clone(&density.source))),
                density.min,
                density.max,
                density.axes,
            )
            .ok_or_else(|| err("invalid bounds"))?;
            let replace = |replaced: &DensityFunction| {
                if density.wraps {
                    DensityFunction::wrapping(external.clone(), replaced.clone())
                } else {
                    DensityFunction::external(external.clone())
                }
            };
            let router = &mut self.router;
            let field = match density.target.as_str() {
                "temperature" => &mut router.temperature,
                "vegetation" => &mut router.vegetation,
                "continents" => &mut router.continents,
                "erosion" => &mut router.erosion,
                "depth" => &mut router.depth,
                "ridges" => &mut router.ridges,
                "chunk_surface_level" => &mut router.chunk_surface_level,
                "final_density" => &mut router.final_density,
                "barrier"
                | "fluid_level_floodedness"
                | "fluid_level_spread"
                | "lava"
                | "exclusion"
                | "surface_level" => {
                    let aquifers = self
                        .aquifers
                        .as_mut()
                        .ok_or_else(|| err("the noise settings have no aquifers"))?;
                    match density.target.as_str() {
                        "barrier" => &mut aquifers.barrier,
                        "fluid_level_floodedness" => &mut aquifers.fluid_level_floodedness,
                        "fluid_level_spread" => &mut aquifers.fluid_level_spread,
                        "lava" => &mut aquifers.lava,
                        "exclusion" => &mut aquifers.exclusion,
                        _ => &mut aquifers.surface_level,
                    }
                }
                id if id.contains(':') => {
                    packs
                        .registry(names::registry::WORLDGEN_DENSITY_FUNCTION)
                        .and_then(|r| r.get(id))
                        .ok_or_else(|| err("no such density function"))?;
                    let entry = parser.entry(id)?;
                    self.replaced.push((id.to_owned(), replace(&entry)));
                    continue;
                }
                _ => return Err(err("no such noise router field")),
            };
            *field = replace(field);
        }
        Ok(())
    }
}

/// A plugin's density function as the density program samples it.
#[derive(Debug)]
struct PluginSampler(Arc<dyn DensitySource>);

impl ExternalDensity for PluginSampler {
    fn sample_volume(&self, out: &mut [f32], v: &DensityVolume) {
        self.0.sample(
            [v.min_x, v.min_y, v.min_z],
            [v.step_x, v.step_y, v.step_z],
            [v.size_x, v.size_y, v.size_z],
            out,
        );
    }

    fn failed(&self) -> bool {
        self.0.failed()
    }
}
