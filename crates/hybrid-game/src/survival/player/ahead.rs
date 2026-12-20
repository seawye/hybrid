//! What a player's tick asks of the blocks, worked out ahead on any thread.
//!
//! The players' ticks read the level but never write it while they run: the world lends them
//! its blocks, border and block entities shared, and what the ticks change of the world is
//! applied after the last player ticked. So every player of the phase sees the blocks as they
//! were when the phase started, and the pure block questions of its tick (the walk through the
//! blocks, the fluids it touches, its server-side step, whether its pose fits) can be answered
//! ahead, in parallel, for the state the player starts its tick in.
//!
//! The tick takes an answer only for exactly the same question (bit-equal inputs) against the
//! same blocks ([`BlockAccess::stamp`]) and asks the blocks itself otherwise, so the outcome
//! is the same with any number of threads.

use crate::actions::{ElytraActions, Game};

use hybrid_base::{Aabb, Vec3};
use hybrid_world::entity::{Dimensions, EntityFlags, EntityRef};

use super::blocks::{self, BlockAccess, BlockFacts, FluidContact};
use super::client_travel::{StepQuestion, client_motion, edge_fall, server_collide, step_way};
use crate::state::PlayerData;

/// The bits of a box: answers are kept for exactly the same box.
fn box_bits(b: &Aabb) -> [u64; 6] {
    [
        b.min_x.to_bits(),
        b.min_y.to_bits(),
        b.min_z.to_bits(),
        b.max_x.to_bits(),
        b.max_y.to_bits(),
        b.max_z.to_bits(),
    ]
}

/// The bits of a vector.
fn vec_bits(v: Vec3) -> [u64; 3] {
    [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()]
}

/// The box `Player.canPlayerFitWithinBlocksAndEntitiesWhen` tests for a pose of the size
/// `dims` at `pos`.
pub(super) fn pose_box(pos: Vec3, dims: Dimensions) -> Aabb {
    dims.bounding_box(pos).inflate(-1.0e-7, -1.0e-7, -1.0e-7)
}

pub use crate::state::survival::player::ahead::PlayerAhead;

/// What [`PlayerAhead::work_out`] reads of the world besides the player.
#[derive(Clone, Copy)]
pub struct AheadWorld<'a> {
    pub blocks: &'a (dyn BlockAccess + Sync),
    pub facts: &'a BlockFacts,
    pub border: Option<&'a crate::state::level::border::WorldBorder>,
}

impl std::fmt::Debug for AheadWorld<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AheadWorld").finish_non_exhaustive()
    }
}

impl PlayerAhead {
    /// Works out the answers of the tick of the player `entity` for the state it is in now,
    /// read-only: the walk of its movements, its fluid contact, its server-side step against
    /// the `solid` entity boxes in its way ([`super::client_travel::server_step_solids`]) and
    /// whether its desired pose fits.
    pub fn work_out(
        &mut self,
        world: AheadWorld<'_>,
        entity: &EntityRef<'_>,
        player: &PlayerData,
        solid: &[Aabb],
    ) {
        let AheadWorld {
            blocks,
            facts,
            border,
        } = world;
        let (pos, aabb, flags) = (entity.pos(), entity.aabb(), entity.flags());
        let stuck = player.connection.movement.stuck;
        let stuck = (stuck.length_sqr() > 1.0e-7).then_some(stuck);
        let velocity = super::travel::travel_velocity(entity, player, blocks);
        let asked = client_motion(entity, player, false, stuck, velocity).delta;
        let on_ground = flags.contains(EntityFlags::ON_GROUND);
        let edge_fall = edge_fall(flags, player);
        let fast_fall = player.survival.fall_distance > 2.5;
        let step = (aabb, asked, on_ground, edge_fall, fast_fall);
        let (delta, movement) = server_collide(blocks, border, step, solid);
        // The walk of the tick: the packets' moves, then the way of the server's step, to
        // where the step took the player.
        self.way.clear();
        self.way.extend_from_slice(&player.connection.movement.path);
        let way = step_way(pos, delta, movement);
        if let Some(way) = way {
            crate::survival::inside::record(&mut self.way, way);
        }
        blocks::inside_blocks_ahead(
            blocks,
            facts,
            entity.dims(),
            player.survival.fall_distance > 2.5,
            &self.way,
            way.map_or(pos, |w| w.to),
            &mut self.inside,
        );
        self.stamp = blocks.stamp();
        if self.stamp.is_none() {
            return;
        }
        let eye = Vec3::new(
            pos.x,
            pos.y + super::player_eye(entity.pose(), player),
            pos.z,
        );
        let contact = blocks::fluid_contact(blocks, facts, aabb, eye);
        self.fluids = Some((box_bits(&aabb), vec_bits(eye), contact));
        let (mut key, _) = self.step.take().unwrap_or_default();
        key.aabb = box_bits(&aabb);
        key.delta = vec_bits(asked);
        key.on_ground = on_ground;
        key.fast_fall = fast_fall;
        key.edge_fall = edge_fall.map(f64::to_bits);
        key.solid.clear();
        key.solid.extend(solid.iter().map(box_bits));
        self.step = Some((key, (delta, movement)));
        let survival = &player.survival;
        let pose = Game::desired_pose(flags, survival.spin_attack.is_some(), survival.flying);
        let scale = crate::player_size::scale_of(&survival.effects.modifiers);
        // Where the server's step took the player (`Player.tick` fits the pose there).
        let stepped = way.map_or(pos, |w| w.to);
        let pose_box = pose_box(stepped, crate::player_size::scaled_dimensions(pose, scale));
        let fits = crate::physics::no_collision_in_context(
            &super::MoveBlocks(blocks, border),
            &pose_box,
            stepped.y,
            super::travel::snow_collision(player.survival.fall_distance),
            &mut Vec::new(),
        );
        self.fits = Some((box_bits(&pose_box), fast_fall, fits));
    }

    /// Whether the answers hold for `blocks`.
    fn holds(&self, blocks: &dyn BlockAccess) -> bool {
        self.stamp.is_some() && self.stamp == blocks.stamp()
    }

    /// The fluid contact of the box `aabb` with the eye at `eye`, if worked out for them.
    pub fn fluids(&self, blocks: &dyn BlockAccess, aabb: Aabb, eye: Vec3) -> Option<FluidContact> {
        let (b, e, contact) = self.fluids.as_ref()?;
        (*b == box_bits(&aabb) && *e == vec_bits(eye) && self.holds(blocks)).then_some(*contact)
    }

    /// The motion and movement of the server's step ([`server_collide`]), if worked out for
    /// exactly its question.
    pub(super) fn step(
        &self,
        blocks: &dyn BlockAccess,
        (aabb, delta, on_ground, edge_fall, fast_fall): StepQuestion,
        solid: &[Aabb],
    ) -> Option<(Vec3, Vec3)> {
        let (key, movement) = self.step.as_ref()?;
        (key.aabb == box_bits(&aabb)
            && key.delta == vec_bits(delta)
            && key.on_ground == on_ground
            && key.fast_fall == fast_fall
            && key.edge_fall == edge_fall.map(f64::to_bits)
            && key.solid.len() == solid.len()
            && key.solid.iter().zip(solid).all(|(k, b)| *k == box_bits(b))
            && self.holds(blocks))
        .then_some(*movement)
    }

    /// `noCollision` of the pose box `aabb` ([`pose_box`]), if worked out for it.
    /// `fast_fall`: after a fall of more than 2.5 (powder snow collides).
    pub fn fits(&self, blocks: &dyn BlockAccess, aabb: &Aabb, fast_fall: bool) -> Option<bool> {
        let (b, fast, fits) = self.fits.as_ref()?;
        (*b == box_bits(aabb) && *fast == fast_fall && self.holds(blocks)).then_some(*fits)
    }
}
