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
    crate::survival::blocks::BlockFacts::new(&[], &[], &[], WATER, LAVA)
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

/// `aiStep` goes on after a goal discarded its mob (`SilverfishMergeWithStoneGoal`): it still
/// pushes the mobs around it in that tick.
#[test]
fn a_silverfish_going_into_stone_still_pushes_its_neighbour() {
    use crate::mob::{Kind, MobData};
    let mut w = crate::mob::boss::dragon::sim_tests::World::new();
    let feet = BlockPos::new(0, -60, 0);
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let stone = ids::STONE.default_state();
        w.level.set_block(feet.offset(dx, 0, dz), stone, 3);
    }
    let network_ids = std::sync::Arc::clone(w.level.network_ids_arc());
    let mut spawn = |uuid, x| {
        crate::mob::spawn(
            &mut w.level.entities,
            &network_ids,
            uuid,
            Vec3::new(x, -60.0, 0.5),
            hybrid_world::entity::Rotation::default(),
            MobData::new(Kind::Silverfish, 7),
        )
    };
    let (silverfish, neighbour) = (spawn(1, 0.4), spawn(2, 0.6));
    for _ in 0..2000 {
        // Both stay where they are; only this tick's push counts.
        for (id, x) in [(silverfish, 0.4), (neighbour, 0.6)] {
            let mut e = w.level.entities.store.get_mut(id).unwrap();
            e.set_pos(Vec3::new(x, -60.0, 0.5));
            e.set_velocity(Vec3::ZERO);
        }
        w.tick_mob(silverfish);
        if w.level.entities.mob(silverfish).is_none_or(|m| m.removed) {
            let pushed = w.level.entities.store.get(neighbour).unwrap().velocity();
            assert!(pushed.x > 0.0, "{pushed:?}");
            return;
        }
    }
    panic!("the silverfish never went into the stone");
}
