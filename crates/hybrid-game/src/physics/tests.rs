use super::*;

struct Floor;
impl Blocks for Floor {
    fn state(&self, pos: BlockPos) -> BlockState {
        if pos.y < 64 || (pos.y == 64 && pos.x == 2) {
            hybrid_data::block::ids::STONE.default_state()
        } else {
            BlockState::AIR
        }
    }
}

fn mob_box(pos: Vec3) -> Aabb {
    Aabb::new(
        pos.x - 0.3,
        pos.y,
        pos.z - 0.3,
        pos.x + 0.3,
        pos.y + 1.8,
        pos.z + 0.3,
    )
}

#[test]
fn lands_on_the_floor() {
    let mut scratch = Vec::new();
    let moved = collide(
        &Floor,
        mob_box(Vec3::new(0.5, 64.5, 0.5)),
        Vec3::new(0.0, -1.0, 0.0),
        0.6,
        false,
        &mut scratch,
    );
    assert!((moved.y + 0.5).abs() < 1.0e-9);
}

/// A long move ends where the whole box around it would let it end.
#[test]
fn a_long_move_collides_like_a_short_one() {
    let from = mob_box(Vec3::new(-60.5, 90.0, -7.5));
    for way in [
        Vec3::new(200.0, 0.0, 90.0),
        Vec3::new(200.0, -25.5, 90.0),
        Vec3::new(200.0, -40.0, 250.0),
        Vec3::new(-50.0, 40.0, 0.0),
        Vec3::new(0.0, -300.0, 0.0),
    ] {
        let mut scratch = Vec::new();
        let area = from.expand_towards(way.x, way.y, way.z);
        colliders(&Floor, &area, &mut scratch);
        let whole = collide_with_shapes(way, from, &scratch);
        let moved = collide(&Floor, from, way, 0.0, false, &mut scratch);
        assert_eq!(moved, whole, "{way:?}");
    }
}

#[test]
fn steps_up_a_block_only_with_jump_height() {
    let mut scratch = Vec::new();
    // A full block is higher than the 0.6 step height: the move stops at the wall.
    let moved = collide(
        &Floor,
        mob_box(Vec3::new(1.5, 64.0, 0.5)),
        Vec3::new(0.3, 0.0, 0.0),
        0.6,
        true,
        &mut scratch,
    );
    assert!((moved.x - 0.2).abs() < 1.0e-9);
    assert_eq!(moved.y, 0.0);
}

#[test]
fn clip_hits_the_wall() {
    let hit = clip(&Floor, Vec3::new(0.5, 64.5, 0.5), Vec3::new(4.5, 64.5, 0.5));
    assert_eq!(hit.map(|h| h.0), Some(BlockPos::new(2, 64, 0)));
    assert!(clip(&Floor, Vec3::new(0.5, 65.5, 0.5), Vec3::new(4.5, 65.5, 0.5)).is_none());
}
