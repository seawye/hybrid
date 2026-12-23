//! `Player.maybeBackOffFromEdge`: a sneaking player's own moves (`MoverType.PLAYER` from its
//! client, `MoverType.SELF` of the server's travel) stop short of an edge it would fall from.

use hybrid_base::{Aabb, Vec3};

use crate::physics::{self, Blocks};

/// The most steps of 0.05 blocks a move backs off from an edge.
const MAX_STEPS: u32 = 400;

/// What `maybeBackOffFromEdge` reads of the player besides the blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    /// `onGround()`.
    pub on_ground: bool,
    /// `fallDistance`.
    pub fall_distance: f64,
    /// `maxUpStep()`, also the step down it keeps to.
    pub max_step: f32,
}

/// `maybeBackOffFromEdge` of the player with the box `aabb` that stays on the ground surface
/// (`isStayingOnGroundSurface`: sneaking, and not `abilities.flying`): the horizontal motion of
/// `delta` cut back in steps of 0.05 until no fall of `max_step` opens below the box. `solid`:
/// the entity boxes it stands on like blocks (`getEntityCollisions`).
pub fn back_off(blocks: &dyn Blocks, solid: &[Aabb], aabb: Aabb, delta: Vec3, edge: Edge) -> Vec3 {
    let max_step = f64::from(edge.max_step);
    let can_fall =
        |dx: f64, dz: f64, height: f64| can_fall_at_least(blocks, solid, aabb, dx, dz, height);
    let above_ground = edge.on_ground
        || edge.fall_distance < max_step && !can_fall(0.0, 0.0, max_step - edge.fall_distance);
    if delta.y > 0.0 || !above_ground {
        return delta;
    }
    let (mut dx, mut dz) = (delta.x, delta.z);
    // Vanilla steps back all the way; a move that far beyond the edge fails either way.
    let mut steps = MAX_STEPS;
    let mut go_on = || {
        steps = steps.saturating_sub(1);
        steps > 0
    };
    let step_x = dx.signum() * 0.05;
    let step_z = dz.signum() * 0.05;
    while dx != 0.0 && can_fall(dx, 0.0, max_step) {
        if dx.abs() <= 0.05 || !go_on() {
            dx = 0.0;
            break;
        }
        dx -= step_x;
    }
    while dz != 0.0 && can_fall(0.0, dz, max_step) {
        if dz.abs() <= 0.05 || !go_on() {
            dz = 0.0;
            break;
        }
        dz -= step_z;
    }
    while dx != 0.0 && dz != 0.0 && can_fall(dx, dz, max_step) {
        if !go_on() {
            (dx, dz) = (0.0, 0.0);
            break;
        }
        if dx.abs() <= 0.05 {
            dx = 0.0;
        } else {
            dx -= step_x;
        }
        if dz.abs() <= 0.05 {
            dz = 0.0;
        } else {
            dz -= step_z;
        }
    }
    Vec3::new(dx, delta.y, dz)
}

/// `canFallAtLeast`: nothing below the box moved by `dx`, `dz` (shrunk by `1.0E-7` at the
/// sides) for `height` blocks (`noCollision`).
fn can_fall_at_least(
    blocks: &dyn Blocks,
    solid: &[Aabb],
    aabb: Aabb,
    dx: f64,
    dz: f64,
    height: f64,
) -> bool {
    let below = Aabb::new(
        aabb.min_x + 1.0e-7 + dx,
        aabb.min_y - height - 1.0e-7,
        aabb.min_z + 1.0e-7 + dz,
        aabb.max_x - 1.0e-7 + dx,
        aabb.min_y,
        aabb.max_z - 1.0e-7 + dz,
    );
    physics::no_collision(blocks, &below, &mut Vec::new())
        && !solid.iter().any(|b| b.intersects(&below))
}

#[cfg(test)]
mod tests {
    use hybrid_base::BlockPos;
    use hybrid_data::block::BlockState;

    use super::*;

    /// Stone below y 0 for x < 1, air elsewhere.
    struct Ledge;

    impl Blocks for Ledge {
        fn state(&self, pos: BlockPos) -> BlockState {
            if pos.y < 0 && pos.x < 1 {
                hybrid_data::block::ids::STONE.default_state()
            } else {
                BlockState::AIR
            }
        }
    }

    fn player_box(x: f64) -> Aabb {
        Aabb::new(x - 0.3, 0.0, 0.2, x + 0.3, 1.8, 0.8)
    }

    #[test]
    fn a_sneaking_player_stops_at_the_edge_also_when_its_server_step_landed_it() {
        let edge = Edge {
            on_ground: true,
            fall_distance: 6.2,
            max_step: 0.6,
        };
        // Standing at x 0.5, the ledge ends at x 1: a move of 1.0 east stops at the edge.
        let moved = back_off(
            &Ledge,
            &[],
            player_box(0.5),
            Vec3::new(1.0, -0.36, 0.0),
            edge,
        );
        assert!(moved.x < 0.85, "{moved:?}");
        assert_eq!(moved.y.to_bits(), (-0.36_f64).to_bits());
        // In the air with a long fall behind it, it does not.
        let falling = Edge {
            on_ground: false,
            ..edge
        };
        let delta = Vec3::new(1.0, -0.36, 0.0);
        assert_eq!(
            back_off(&Ledge, &[], player_box(0.5), delta, falling),
            delta
        );
    }
}
