use super::*;
use hybrid_data::block::ids;
use hybrid_data::block::property::LEVEL;

/// A water source at the origin flowing east into a level 1 block, on stone.
struct Stream;
impl Blocks for Stream {
    fn state(&self, pos: BlockPos) -> BlockState {
        if pos.y < 64 {
            return ids::STONE.default_state();
        }
        if pos.y == 64 && pos.z == 0 {
            let water = ids::WATER.default_state();
            match pos.x {
                0 => return water,
                1 => return water.with(LEVEL, 1).unwrap_or(water),
                _ => {}
            }
        }
        BlockState::AIR
    }
}

fn facts() -> crate::survival::blocks::BlockFacts {
    use crate::block::fluid::{LAVA, WATER};
    crate::survival::blocks::BlockFacts::new(&[], &[], &[], [WATER, WATER], [LAVA, LAVA])
}

#[test]
fn water_flows_down_its_slope() {
    let facts = facts();
    let pos = BlockPos::new(0, 64, 0);
    let fluid = Stream.state(pos).fluid_state();
    let flow = fluid_flow(&Stream, &facts, pos, fluid, true);
    assert!((flow.x - 1.0).abs() < 1.0e-9, "{flow:?}");
    assert!(flow.y.abs() < 1.0e-9 && flow.z.abs() < 1.0e-9);
    // The flowing block pushes on to the east too (its east neighbour is lower).
    let next = BlockPos::new(1, 64, 0);
    let flow = fluid_flow(
        &Stream,
        &facts,
        next,
        Stream.state(next).fluid_state(),
        true,
    );
    assert!(flow.x > 0.0, "{flow:?}");
}
