//! Small Vanilla helpers shared by the vegetation and End features: `Util.shuffle`,
//! `Direction` parsing and planes, `Vec3i.distManhattan`, block state setters and the
//! iteration order of `java.util.HashSet<BlockPos>`.

use serde_json::Value;
use hybrid_base::jcast;
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Direction};
use hybrid_data::fluid::FluidState;

use crate::Error;

/// `Direction.Plane.HORIZONTAL` in Vanilla's order.
pub(crate) const HORIZONTAL: [Direction; 4] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
];

/// `Util.shuffle(list, random)`: Vanilla's Fisher–Yates variant (swap from the end).
pub(crate) fn shuffle<T, R: RandomSource>(list: &mut [T], random: &mut R) {
    for i in (2..=list.len()).rev() {
        let swap_to = jcast::index(random.next_int_bounded(jcast::len(i)));
        list.swap(i - 1, swap_to);
    }
}

/// `Direction.getAxis()` as an index (x = 0, y = 1, z = 2).
pub(crate) const fn axis(direction: Direction) -> u8 {
    match direction {
        Direction::West | Direction::East => 0,
        Direction::Down | Direction::Up => 1,
        Direction::North | Direction::South => 2,
    }
}

/// `Direction.CODEC`: a direction by its serialized name.
pub(crate) fn parse_direction(json: &Value) -> Result<Direction, Error> {
    Ok(match json.as_str() {
        Some("down") => Direction::Down,
        Some("up") => Direction::Up,
        Some("north") => Direction::North,
        Some("south") => Direction::South,
        Some("west") => Direction::West,
        Some("east") => Direction::East,
        _ => return Err(Error::new(format!("invalid direction {json}"))),
    })
}

/// `BlockPos.CODEC`: `[x, y, z]`.
pub(crate) fn parse_block_pos(json: &Value) -> Result<BlockPos, Error> {
    let coordinate = |v: &Value| {
        v.as_i64()
            .and_then(|v| i32::try_from(v).ok())
            .ok_or_else(|| Error::new(format!("invalid block position {json}")))
    };
    match json.as_array().map(Vec::as_slice) {
        Some([x, y, z]) => Ok(BlockPos::new(
            coordinate(x)?,
            coordinate(y)?,
            coordinate(z)?,
        )),
        _ => Err(Error::new(format!("invalid block position {json}"))),
    }
}

/// `Vec3i.distManhattan`: the sum is taken in `float`, as Vanilla does.
pub(crate) fn dist_manhattan(a: BlockPos, b: BlockPos) -> i32 {
    let xd = jcast::i2f(b.x.wrapping_sub(a.x)).abs();
    let yd = jcast::i2f(b.y.wrapping_sub(a.y)).abs();
    let zd = jcast::i2f(b.z.wrapping_sub(a.z)).abs();
    jcast::f2i(xd + yd + zd)
}

/// `fluidState.is(FluidTags.WATER)`.
pub(crate) fn is_water(fluid: FluidState) -> bool {
    crate::feature::kinds::terrain::is_water(fluid)
}

/// Pre-26.4 `fluidState.is(Fluids.WATER)`, since 26.4 `isSourceOfType(Fluids.WATER)`.
pub(crate) fn is_water_fluid(fluid: FluidState) -> bool {
    crate::feature::kinds::terrain::is_still_water(fluid)
}

/// `fluidState.isSourceOfType(Fluids.WATER)`.
pub(crate) fn is_water_source(fluid: FluidState) -> bool {
    is_water_fluid(fluid) && fluid.info().source
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shuffle_matches_vanilla_swaps() {
        use hybrid_base::random::LegacyRandom;
        let mut list = [0, 1, 2, 3];
        let mut random = LegacyRandom::new(0);
        let mut expected = [0, 1, 2, 3];
        let mut check = LegacyRandom::new(0);
        for i in (2..=4).rev() {
            let j = jcast::index(check.next_int_bounded(i));
            expected.swap(jcast::index(i) - 1, j);
        }
        shuffle(&mut list, &mut random);
        assert_eq!(list, expected);
    }
}
