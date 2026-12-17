//! `BiomeManager`: the block-level biome lookup that picks one of the eight surrounding noise
//! biomes (quarts) with seeded jitter ("biome zoom"), plus `obfuscateSeed` and
//! `LinearCongruentialGenerator`.

use hybrid_chunk::BiomeId;

use super::source::BiomeResolver;

/// The zoomed biome lookup of a world (`BiomeManager` without its source: the noise biome lookup
/// is passed per call, as Vanilla's `withDifferentSource` swaps it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BiomeManager {
    biome_zoom_seed: i64,
}

impl BiomeManager {
    /// A manager with the obfuscated seed (`BiomeManager(source, obfuscateSeed(seed))`).
    pub fn new(biome_zoom_seed: i64) -> Self {
        Self { biome_zoom_seed }
    }

    /// A manager for a world seed: `new(obfuscate_seed(seed))`.
    pub fn for_world_seed(seed: i64) -> Self {
        Self::new(obfuscate_seed(seed))
    }

    /// The zoom seed (`biomeZoomSeed`).
    pub fn biome_zoom_seed(&self) -> i64 {
        self.biome_zoom_seed
    }

    /// `getBiome(x, y, z)`: the noise biome of the quart [`Self::zoom`] picks.
    #[inline]
    pub fn get_biome(&self, x: i32, y: i32, z: i32, source: &mut impl BiomeResolver) -> BiomeId {
        let (qx, qy, qz) = self.zoom(x, y, z);
        source.noise_biome(qx, qy, qz)
    }

    /// The quart coordinates whose noise biome `getBiome(x, y, z)` returns.
    pub fn zoom(&self, x: i32, y: i32, z: i32) -> (i32, i32, i32) {
        let abs_x = x.wrapping_sub(2);
        let abs_y = y.wrapping_sub(2);
        let abs_z = z.wrapping_sub(2);
        let parent = [abs_x >> 2, abs_y >> 2, abs_z >> 2];
        let fract = [
            f64::from(abs_x & 3) / 4.0,
            f64::from(abs_y & 3) / 4.0,
            f64::from(abs_z & 3) / 4.0,
        ];
        let seed = self.biome_zoom_seed;
        // The corners in Vanilla's order (x, then y, then z bit). A corner whose fiddled
        // distance cannot get below the best so far is not hashed: it could never win.
        let corner = |axis: usize, odd: bool| {
            if odd {
                (parent[axis].wrapping_add(1), fract[axis] - 1.0)
            } else {
                (parent[axis], fract[axis])
            }
        };
        let mut min_i = 0;
        let mut min_fiddled_distance = f64::INFINITY;
        for i in 0..8 {
            let (corner_x, distance_x) = corner(0, i & 4 != 0);
            let (corner_y, distance_y) = corner(1, i & 2 != 0);
            let (corner_z, distance_z) = corner(2, i & 1 != 0);
            let bound = min_square(distance_x) + min_square(distance_y) + min_square(distance_z);
            if bound > min_fiddled_distance {
                continue;
            }
            let next = fiddled_distance(
                seed, corner_x, corner_y, corner_z, distance_x, distance_y, distance_z,
            );
            if min_fiddled_distance > next {
                min_i = i;
                min_fiddled_distance = next;
            }
        }
        (
            corner(0, min_i & 4 != 0).0,
            corner(1, min_i & 2 != 0).0,
            corner(2, min_i & 1 != 0).0,
        )
    }
}

/// A lower bound of `square(distance + fiddle)` over every value of [`fiddle`] (in
/// [-0.45, 0.45]), slightly lowered so rounding never puts it above the exact value.
#[inline]
fn min_square(distance: f64) -> f64 {
    let gap = distance.abs() - 0.45;
    if gap <= 0.0 {
        0.0
    } else {
        gap * gap * 0.999_999
    }
}

fn fiddled_distance(
    seed: i64,
    x: i32,
    y: i32,
    z: i32,
    distance_x: f64,
    distance_y: f64,
    distance_z: f64,
) -> f64 {
    let (x, y, z) = (i64::from(x), i64::from(y), i64::from(z));
    let mut rval = lcg_next(seed, x);
    rval = lcg_next(rval, y);
    rval = lcg_next(rval, z);
    rval = lcg_next(rval, x);
    rval = lcg_next(rval, y);
    rval = lcg_next(rval, z);
    let fiddle_x = fiddle(rval);
    rval = lcg_next(rval, seed);
    let fiddle_y = fiddle(rval);
    rval = lcg_next(rval, seed);
    let fiddle_z = fiddle(rval);
    square(distance_z + fiddle_z) + square(distance_y + fiddle_y) + square(distance_x + fiddle_x)
}

#[inline]
fn square(d: f64) -> f64 {
    d * d
}

pub use hybrid_chunk::biome_zoom::{fiddle, lcg_next, obfuscate_seed};
