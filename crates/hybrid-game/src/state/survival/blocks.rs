use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;

/// Block state access of a world. `None` outside loaded chunks.
pub trait BlockAccess {
    /// The block state at `pos`.
    fn block_state(&self, pos: BlockPos) -> Option<BlockState>;
    /// A number that stays the same while every block state reads the same
    /// ([`hybrid_world::chunks::Chunks::change_epoch`]); `None` when that cannot be told.
    fn stamp(&self) -> Option<u64> {
        None
    }
    /// The collision boxes (relative to `pos`) of the moving piston at `pos`, from its block
    /// entity; none without one or without access to block entities. Returns their cell grid
    /// (see [`crate::block::piston::collision_grid`]).
    fn moving_piston_boxes(
        &self,
        _pos: BlockPos,
        _out: &mut Vec<[f64; 6]>,
    ) -> Option<&'static hybrid_data::block::CollisionGrid> {
        None
    }
    /// [`BlockAccess::block_state`] of every position in the box from `min` to `max`
    /// (inclusive) in X, then Z, then Y order (Y varies fastest).
    fn block_states_in(&self, min: BlockPos, max: BlockPos, f: &mut dyn FnMut(Option<BlockState>)) {
        for x in min.x..=max.x {
            for z in min.z..=max.z {
                for y in min.y..=max.y {
                    f(self.block_state(BlockPos::new(x, y, z)));
                }
            }
        }
    }
}

/// Per-block facts from the data packs' block tags and special blocks.
#[derive(Clone, Debug, Default)]
pub struct BlockFacts {
    pub(crate) causes_suffocation: Vec<bool>,
    pub(crate) climbable: Vec<bool>,
    pub(crate) trapdoor: Vec<bool>,
    /// `minecraft:fluid` registry ids of water (still and flowing).
    pub(crate) water: [u16; 2],
    /// `minecraft:fluid` registry ids of lava (still and flowing).
    pub(crate) lava: [u16; 2],
}

/// The effects one step of the way collected (`InsideBlockEffectApplier.StepBasedCollector`).
/// They apply in this order: `FREEZE`, `CLEAR_FREEZE`, `FIRE_IGNITE` and the fire damage,
/// `LAVA_IGNITE` and `lavaHurt`, what runs before `EXTINGUISH` (melting powder snow, the
/// cauldron), `EXTINGUISH`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepEffects {
    /// `FREEZE` (powder snow).
    pub freeze: bool,
    /// `CLEAR_FREEZE` (fire, lava cauldrons).
    pub clear_freeze: bool,
    /// `FIRE_IGNITE` with the highest fire damage of the fire blocks touched
    /// (`BaseFireBlock.entityInside`).
    pub fire: Option<f32>,
    /// Number of fire blocks touched.
    pub fire_blocks: u8,
    /// The first fire block touched (Bukkit's `EntityCombustByBlockEvent`).
    pub fire_pos: Option<BlockPos>,
    /// `LAVA_IGNITE`: number of lava fluid blocks and lava cauldrons touched.
    pub lava_blocks: u8,
    /// The first lava block or lava cauldron touched.
    pub lava_pos: Option<BlockPos>,
    /// The first powder snow block touched: a burning entity melts it before the fire goes
    /// out (`runBefore(EXTINGUISH)`).
    pub melt_snow: Option<BlockPos>,
    /// The first water or powder snow cauldron touched: a burning entity takes a level of
    /// it before the fire goes out (`LayeredCauldronBlock.entityInside`).
    pub cauldron: Option<BlockPos>,
    /// `EXTINGUISH` (water, powder snow, filled cauldrons).
    pub extinguish: bool,
}

/// What an entity touches on its way (the effects of `checkInsideBlocks`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Inside {
    /// `CactusBlock.entityInside`.
    pub cactus: bool,
    /// `SweetBerryBushBlock.entityInside`: a bush touched, and whether one of them is grown
    /// (`age != 0`, it hurts entities that move).
    pub berry_bush: Option<bool>,
    /// `CampfireBlock.entityInside`: the damage of the first lit campfire (soul campfires
    /// hurt twice as much).
    pub campfire: Option<f32>,
    /// `WitherRoseBlock.entityInside`.
    pub wither_rose: bool,
    /// `EyeblossomBlock.entityInside`: an eyeblossom that attracts bees (`Bee.attractsBees`).
    pub eyeblossom: bool,
    /// `PowderSnowBlock.entityInside`: the first powder snow block touched.
    pub powder_snow: Option<BlockPos>,
    /// `WebBlock.entityInside`.
    pub cobweb: bool,
    /// `visitedFluidDuringMovement` of water (26.4): the fall distance multiplier becomes 0.
    pub water_visited: bool,
    pub(crate) steps: [StepEffects; Inside::STEPS],
    pub(crate) step_count: u8,
}

/// [`inside_blocks`] worked out ahead: what it gives and every cell of the walk (the blocks
/// `each` sees are those `in_block`; [`inside_of_cells`] collects them again).
pub type InsideAhead = crate::state::motion::WalkAhead<(Inside, Vec<crate::state::motion::Cell>)>;

/// The first portal block of each kind an entity's box touches on its way (`entityInside` of
/// the portal blocks): nether portals and End gateways fill their block, End portals only the
/// slab between 6 and 12 pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InsidePortals {
    pub nether: Option<BlockPos>,
    pub end: Option<BlockPos>,
    pub gateway: Option<BlockPos>,
}

pub use crate::state::motion::FluidContact;
