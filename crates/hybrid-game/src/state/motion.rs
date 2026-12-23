use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::block::CollisionGrid;

/// `Entity.Movement`: one move of an entity within a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Movement {
    pub from: Vec3,
    pub to: Vec3,
    /// `axisDependentOriginalMovement`: the movement `Entity.move` was asked for; such a
    /// movement is walked axis by axis.
    pub original: Option<Vec3>,
}

/// What a walk ([`Walker::walk`]) gave, worked out ahead on any thread (`value`): it stands
/// for the walk of exactly the same way, size and fall while the blocks keep the same
/// [`BlockAccess::stamp`], so the walk can be left out then ([`WalkAhead::get`]).
#[derive(Clone, Debug, Default)]
pub struct WalkAhead<T> {
    pub(crate) stamp: Option<u64>,
    pub(crate) dims: [u32; 2],
    pub(crate) fast_fall: bool,
    pub(crate) path: Vec<Movement>,
    pub(crate) value: T,
}

/// A block the entity is inside on its way.
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub pos: BlockPos,
    pub state: BlockState,
    /// Inside the block (`getEntityInsideCollisionShape`): `entityInside` of the block runs.
    pub in_block: bool,
    /// The position segment on the first visit clips the full block (Entity.onInsideBlock).
    pub(crate) clips_block: bool,
    /// Inside the fluid of the block: `entityInside` of the fluid runs.
    pub in_fluid: bool,
    /// The step of the walk (`advanceStep`): effects collected in a step apply together.
    pub step: i32,
    /// `isPrecise`: the box at the end of the walk touches the block, or the walk was long.
    pub precise: bool,
}

/// The cell grid of a block's collision shape where it collides in the world: Vanilla's
/// `VoxelShape` moved by the block's random offset, then to its position.
#[derive(Clone, Copy, Debug)]
pub struct GridAt {
    pub(crate) grid: &'static CollisionGrid,
    pub(crate) offset: [f64; 3],
    pub(crate) pos: [f64; 3],
}

/// One shape an entity collides with (`Entity.collectColliders`): a box Vanilla stores as a
/// single cell, or a block shape of more cells.
#[derive(Clone, Copy, Debug)]
pub enum Collider {
    Box(Aabb),
    Grid(GridAt),
}

/// `mainSupportingBlockPos` with `onGroundNoBlocks`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SupportingBlock {
    /// `mainSupportingBlockPos`.
    pub pos: Option<BlockPos>,
    /// `onGroundNoBlocks`: on the ground without a block below the last time (on an entity).
    pub no_blocks: bool,
}

/// `Entity.moveDist` and `nextStep`: the way an entity moved and where its next step is due.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepDistance {
    pub moved: f32,
    pub next: f32,
}

impl Default for StepDistance {
    fn default() -> Self {
        StepDistance {
            moved: 0.0,
            next: 1.0,
        }
    }
}

/// What holds a leash in entity NBT (`leash`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeashRef {
    Entity(u128),
    Knot(BlockPos),
}

/// The result of `EntityFluidInteraction.update` for water and lava.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FluidContact {
    /// Height of the water above the box bottom (`getFluidHeight(WATER)`).
    pub water_height: f64,
    pub lava_height: f64,
    pub eye_in_water: bool,
    pub eye_in_lava: bool,
}

/// What `Entity.fluidInteraction` and `firstTick` keep between two `updateFluidInteraction`
/// calls of an entity without mob data (not saved).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FluidTracking {
    /// The first `baseTick` is over (`!firstTick`): only then falling into water splashes.
    pub ticked: bool,
    /// `isInWater()`: what the last update found.
    pub in_water: bool,
    /// The last update kept a fluid tracker ([`FluidContact::tracked`]).
    pub tracked: bool,
}

/// One fluid's accumulated current.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Current {
    pub sum: Vec3,
    pub count: u32,
}

/// The summed flows of the water and lava an entity touches
/// (`EntityFluidInteraction.CurrentAccumulator`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Currents {
    pub water: Current,
    pub lava: Current,
}
