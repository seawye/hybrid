//! Biomes (`/fillbiome`) and light of a world for plugins.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use super::ReadWorld;
use hybrid_abi::status;
use hybrid_base::BlockPos;
use hybrid_plugin_host::BlockBox;

use super::PluginWorld;

type Result<T> = std::result::Result<T, i32>;

/// The biome at a position (`getBiome`, as Bukkit's `World.getBiome` reads it, per block since
/// 26.4); outside loaded chunks the generator's biome there (`getUncachedBiome`: the zoomed
/// noise biome), [`status::NOT_FOUND`] without one.
pub(super) fn biome(w: &impl ReadWorld, [x, y, z]: [i32; 3]) -> Result<String> {
    use hybrid_worldgen::biome::BiomeResolver;
    let level = w.level()?;
    let pos = BlockPos::new(x, y, z);
    if !level.is_loaded(pos) {
        let generation = level.generation.as_ref().ok_or(status::NOT_FOUND)?;
        let terrain = generation.terrain();
        let mut resolver = terrain
            .biome_source()
            .create_caching_resolver(terrain.program(), terrain.climate());
        let manager = hybrid_worldgen::biome::BiomeManager::for_world_seed(level.seed());
        let id = manager.get_biome(x, y, z, &mut |qx, qy, qz| {
            terrain
                .custom_biome(qx, qy, qz)
                .unwrap_or_else(|| resolver.noise_biome(qx, qy, qz))
        });
        return Ok(terrain.biomes().get(id).name.clone());
    }
    let climate = level.climate().ok_or(status::UNSUPPORTED)?;
    level.chunks.chunk(pos.chunk()).ok_or(status::NOT_FOUND)?;
    let id = level.biome(pos);
    climate
        .biomes
        .all()
        .get(usize::from(id))
        .map(|b| b.name.clone())
        .ok_or(status::NOT_FOUND)
}

/// `/fillbiome` without a filter over the box: every chunk of it must be loaded; clients get
/// the changed chunks' biomes again.
pub(super) fn set_biome(w: &mut PluginWorld<'_>, area: BlockBox, biome: &str) -> Result<()> {
    let level = w.0.level_mut();
    let climate = level.climate().ok_or(status::UNSUPPORTED)?;
    let biome = climate
        .biomes
        .id_of(&hybrid_data::registry::qualify(biome))
        .ok_or(status::INVALID_ARGUMENT)?;
    let corner = |[x, y, z]: [i32; 3]| BlockPos::new(x, y, z);
    hybrid_command_exec::fill_biome_box(
        level,
        corner(area.min),
        corner(area.max),
        biome,
        &|_| true,
    )
    .map(|_| ())
    .map_err(|_| status::NOT_FOUND)
}

/// `getBrightness(SKY)` and `getBrightness(BLOCK)`; [`status::NOT_FOUND`] outside loaded
/// chunks.
pub(super) fn light(w: &impl ReadWorld, [x, y, z]: [i32; 3]) -> Result<(u32, u32)> {
    let level = w.level()?;
    let pos = BlockPos::new(x, y, z);
    if !level.is_loaded(pos) {
        return Err(status::NOT_FOUND);
    }
    let (sky, block) = level.light(pos);
    let clamp = |v: i32| u32::try_from(v.clamp(0, 15)).unwrap_or(0);
    Ok((clamp(sky), clamp(block)))
}

// --- Chunks -------------------------------------------------------------------------------
