//! `MultiNoiseBiomeSourceParameterList.Preset`: the built-in biome parameter lists `nether` and
//! `overworld`.
//!
//! Vanilla computes the overworld list in Java (`OverworldBiomeBuilder`); the data pack's
//! `worldgen/multi_noise_biome_source_parameter_list` entries only name the preset. The list is
//! embedded from Vanilla's `biome_parameters` report (compressed by `build.rs`), which
//! writes every quantized value `q` as the float `q / 10000`; rounding `value * 10000` recovers
//! `q` exactly, so the list equals the one Vanilla builds (the goldens check a hash of it). The
//! nether list is five literal entries, ported as code.

use hybrid_base::jcast;
use hybrid_data::names;

use hybrid_data::registry::qualify;
use serde_json::Value;

use super::climate::{Parameter, ParameterPoint, parameter_bounds};
use crate::Error;

/// The overworld report: `[{"biome": id, "parameters": {...}}, ...]`.
const OVERWORLD_ZLIB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/overworld.json.zlib"));
const OVERWORLD_LEN: usize = hybrid_data::raw::OVERWORLD_BIOME_PARAMETERS_JSON.len();

/// A built-in parameter list preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Preset {
    /// `minecraft:nether`.
    Nether,
    /// `minecraft:overworld`.
    Overworld,
}

impl Preset {
    /// The preset with the id `id` (`Preset.CODEC`).
    pub fn by_id(id: &str) -> Option<Self> {
        match id.strip_prefix("minecraft:").unwrap_or(id) {
            "nether" => Some(Self::Nether),
            "overworld" => Some(Self::Overworld),
            _ => None,
        }
    }

    /// The preset id.
    pub fn id(self) -> &'static str {
        match self {
            Self::Nether => names::worldgen::material_rule::NETHER,
            Self::Overworld => names::dimension::OVERWORLD,
        }
    }

    /// The entries in Vanilla's order with biome ids (`provider.apply(key -> key)`). Built on
    /// each call and not kept: a generator keeps its own list ([`super::source::BiomeSource`]),
    /// and the overworld's entries with their names hold about 1 MiB.
    pub fn entries(self) -> Vec<(ParameterPoint, String)> {
        match self {
            Self::Nether => nether(),
            #[allow(
                clippy::expect_used,
                reason = "the embedded Vanilla report, parsed by the unit tests"
            )]
            Self::Overworld => parse_report().expect("embedded overworld biome parameters"),
        }
    }
}

/// `Preset.NETHER`.
fn nether() -> Vec<(ParameterPoint, String)> {
    let p = ParameterPoint::of_points;
    [
        (p(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0), "nether_wastes"),
        (p(0.0, -0.5, 0.0, 0.0, 0.0, 0.0, 0.0), "soul_sand_valley"),
        (p(0.4, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0), "crimson_forest"),
        (p(0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.375), "warped_forest"),
        (p(-0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.175), "basalt_deltas"),
    ]
    .into_iter()
    .map(|(point, name)| (point, qualify(name).into_owned()))
    .collect()
}

/// Parses a `biome_parameters` report, recovering the exact quantized values.
fn parse_report() -> Result<Vec<(ParameterPoint, String)>, Error> {
    let json: Value = {
        let mut bytes = vec![0; OVERWORLD_LEN];
        let len = libdeflater::Decompressor::new()
            .zlib_decompress(OVERWORLD_ZLIB, &mut bytes)
            .map_err(|e| Error::new(format!("overworld biome parameters: {e:?}")))?;
        serde_json::from_slice(&bytes[..len]).map_err(|e| Error::new(e.to_string()))?
    };
    let entries = json
        .as_array()
        .ok_or_else(|| Error::new("biome parameters: not a list"))?;
    entries
        .iter()
        .map(|entry| {
            let biome = entry["biome"]
                .as_str()
                .ok_or_else(|| Error::new("biome parameters: biome missing"))?;
            let p = &entry["parameters"];
            let param = |name: &str| -> Result<Parameter, Error> {
                let (min, max) = parameter_bounds(&p[name])
                    .ok_or_else(|| Error::new(format!("biome parameters: bad {name}")))?;
                Ok(Parameter {
                    min: recover(min),
                    max: recover(max),
                })
            };
            let offset = p["offset"]
                .as_f64()
                .ok_or_else(|| Error::new("biome parameters: offset missing"))?;
            let point = ParameterPoint {
                temperature: param("temperature")?,
                humidity: param("humidity")?,
                continentalness: param("continentalness")?,
                erosion: param("erosion")?,
                depth: param("depth")?,
                weirdness: param("weirdness")?,
                offset: recover(jcast::d2f(offset)),
            };
            Ok((point, biome.to_owned()))
        })
        .collect()
}

/// The quantized value `q` of a reported `unquantizeCoord(q)`.
fn recover(value: f32) -> i64 {
    jcast::d2l((f64::from(value) * 10000.0).round())
}
