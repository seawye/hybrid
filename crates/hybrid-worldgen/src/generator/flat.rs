//! Superflat terrain: its settings and the layers it builds.

use hybrid_base::jcast;
use hybrid_data::names;

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// `FlatLevelGeneratorSettings`: the `settings` of a `minecraft:flat` generator.
#[derive(Clone, Debug)]
pub struct FlatSettings {
    /// `layers`, one state per block row from the bottom of the level (`getLayers()`).
    pub layers: Vec<BlockState>,
    /// `biome` (default `minecraft:plains`).
    pub biome: String,
    /// `lakes`.
    pub lakes: bool,
    /// `features`.
    pub features: bool,
    /// `structure_overrides`: structure set ids and `#` tags; `None` for every set.
    pub structure_overrides: Option<Vec<String>>,
}

impl FlatSettings {
    /// `FlatLevelGeneratorSettings.getDefault`: bedrock, two dirt, grass block in plains, with
    /// villages and strongholds.
    pub fn classic() -> Self {
        use hybrid_data::block::ids;
        let state = |id: BlockId| id.default_state();
        Self {
            layers: vec![
                state(ids::BEDROCK),
                state(ids::DIRT),
                state(ids::DIRT),
                state(ids::GRASS_BLOCK),
            ],
            biome: names::worldgen::biome::PLAINS.to_owned(),
            lakes: false,
            features: false,
            structure_overrides: Some(vec![
                names::worldgen::structure_set::STRONGHOLDS.to_owned(),
                names::worldgen::structure_set::VILLAGES.to_owned(),
            ]),
        }
    }

    /// Parses the settings as `FlatLevelGeneratorSettings.CODEC` reads them.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "registry, table and node indices stay far below the id type's range"
    )]
    pub fn from_json(json: &Value) -> Result<Self, Error> {
        let mut layers = Vec::new();
        for layer in json
            .get("layers")
            .and_then(Value::as_array)
            .ok_or_else(|| Error::new("flat settings: no layers"))?
        {
            let name = layer
                .get("block")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::new(format!("flat layer without block: {layer}")))?;
            let block = BlockId::by_name(name)
                .ok_or_else(|| Error::new(format!("flat layer: unknown block {name}")))?;
            let height = layer
                .get("height")
                .and_then(Value::as_u64)
                .filter(|h| *h <= 4064)
                .ok_or_else(|| Error::new(format!("flat layer: bad height in {layer}")))?;
            // `validateHeight`: the layers fit `DimensionType.Y_SIZE`.
            if layers.len() + height as usize > 4064 {
                return Err(Error::new("flat settings: layers higher than 4064"));
            }
            layers.extend(std::iter::repeat_n(block.default_state(), height as usize));
        }
        let flag = |name: &str| json.get(name).and_then(Value::as_bool).unwrap_or(false);
        let structure_overrides = match json.get("structure_overrides") {
            None => None,
            Some(Value::String(name)) => Some(vec![name.clone()]),
            Some(Value::Array(names)) => Some(
                names
                    .iter()
                    .filter_map(|n| n.as_str().map(str::to_owned))
                    .collect(),
            ),
            Some(other) => {
                return Err(Error::new(format!(
                    "flat settings: unsupported structure_overrides {other}"
                )));
            }
        };
        Ok(Self {
            layers,
            biome: json.get("biome").and_then(Value::as_str).map_or_else(
                || names::worldgen::biome::PLAINS.to_owned(),
                |name| hybrid_data::registry::qualify(name).into_owned(),
            ),
            lakes: flag("lakes"),
            features: flag("features"),
            structure_overrides,
        })
    }
}

/// The layers of a flat generator after `adjustGenerationSettings`: layers that do not block
/// motion are `None` (the `fill_layer` feature places them).
#[derive(Debug)]
pub(super) struct FlatTerrain {
    pub(super) layers: Vec<Option<BlockState>>,
}

impl FlatTerrain {
    /// `FlatLevelSource.getBaseHeight`.
    pub(super) fn base_height(&self, heightmap: HeightmapKind, level: LevelHeight) -> i32 {
        let top = (jcast::len(self.layers.len()) - 1).min(level.max_y());
        for index in (0..=top).rev() {
            if let Some(state) = self.layers[jcast::index(index)]
                && heightmap.matches(facts::block_flags(state.0))
            {
                return level.min_y + index + 1;
            }
        }
        level.min_y
    }

    /// `FlatLevelSource.buildTerrain`.
    pub(super) fn build(&self, chunk: &mut ProtoChunk) {
        self.place_layers(chunk);
        chunk.finish_terrain();
    }

    /// [`Self::build`] without the end of the terrain stage.
    pub(super) fn place_layers(&self, chunk: &mut ProtoChunk) {
        let rows = self.layers.len().min(jcast::index(chunk.height()));
        for (index, layer) in self.layers[..rows].iter().enumerate() {
            let Some(state) = *layer else {
                continue;
            };
            let y = chunk.min_y() + jcast::len(index);
            for z in 0..16 {
                for x in 0..16 {
                    chunk.set_block(x, y, z, state);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_above_the_height_limit_are_refused_while_they_are_read() {
        let layer = serde_json::json!({ "block": "minecraft:stone", "height": 4064 });
        let settings = |n: usize| serde_json::json!({ "layers": vec![layer.clone(); n] });
        let one = FlatSettings::from_json(&settings(1)).unwrap();
        assert_eq!(one.layers.len(), 4064);
        assert!(FlatSettings::from_json(&settings(100_000)).is_err());
    }
}
