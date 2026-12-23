//! What survival needs to know about blocks: tags, fluids, suffocation and the blocks an entity
//! touches (Vanilla's `EntityFluidInteraction`, `Entity.isInWall`, `checkInsideBlocks`).

pub(crate) use crate::contact_inside::fluid_height;
use crate::state::motion::FluidTracking;
use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_data::block::property::{AGE, EXTENDED, LIT, THICKNESS, VERTICAL_DIRECTION};
use hybrid_data::block::values::DripstoneThickness;
use hybrid_data::block::{BlockId, BlockState, flags};
use hybrid_data::fluid::FluidState;
use hybrid_data::names;

pub use crate::state::survival::blocks::{
    BlockAccess, BlockFacts, FluidContact, Inside, InsideAhead, InsidePortals, StepEffects,
};

/// Blocks with own behaviour.
mod special {
    use hybrid_data::block::{BlockId, ids};

    pub const FIRE: BlockId = ids::FIRE;
    pub const SOUL_FIRE: BlockId = ids::SOUL_FIRE;
    pub const MAGMA_BLOCK: BlockId = ids::MAGMA_BLOCK;
    pub const BUBBLE_COLUMN: BlockId = ids::BUBBLE_COLUMN;
    pub const HAY_BLOCK: BlockId = ids::HAY_BLOCK;
    pub const SLIME_BLOCK: BlockId = ids::SLIME_BLOCK;
    pub const HONEY_BLOCK: BlockId = ids::HONEY_BLOCK;
    pub const POINTED_DRIPSTONE: BlockId = ids::POINTED_DRIPSTONE;
    /// Blocks whose `isSuffocating` is `always`.
    pub const ALWAYS_SUFFOCATING: [BlockId; 4] =
        [ids::FARMLAND, ids::SOUL_SAND, ids::DIRT_PATH, ids::MUD];
}

/// Blocks whose `isSuffocating` is `never` though they are in `#causes_suffocation` with a
/// full cube: glass (plain, stained and tinted), leaves, mangrove roots, copper grates and the
/// moving piston.
pub fn never_suffocating(block: BlockId) -> bool {
    let name = block.info().name;
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    matches!(
        name,
        "glass" | "tinted_glass" | "mangrove_roots" | "moving_piston"
    ) || name.ends_with("_stained_glass")
        || name.ends_with("_leaves")
        || name.ends_with("copper_grate")
}

/// `Block.getBounceRestitution`: slime blocks, beds and shelf mushrooms bounce entities that
/// land on them.
pub fn bounce_restitution(block: BlockId) -> f32 {
    use hybrid_data::block::BlockKind;
    if block == special::SLIME_BLOCK {
        1.0
    } else if matches!(
        block.info().kind,
        BlockKind::BedBlock | BlockKind::ShelfMushroomBlock
    ) {
        0.75
    } else {
        0.0
    }
}

/// How a block reacts to an entity landing on it (`Block.fallOn`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Landing {
    /// `causeFallDamage(fallDistance, multiplier, fall)`.
    Fall(f32),
    /// Slime: no damage unless the entity suppresses the bounce (sneaks).
    Slime,
    /// Honey: damage times 0.2 and the slide sound.
    Honey,
    /// A pointed dripstone tip pointing up: `causeFallDamage(fallDistance + 2.5, 2.0, stalagmite)`.
    Stalagmite,
    /// Beds and shelf mushrooms (`fallDistanceReduction` 0.5): half the fall distance.
    Bed,
    /// Farmland: living entities may trample it (`FarmlandBlock.fallOn`), then a normal fall.
    Farmland,
    /// Powder snow: no damage, only the fall sound of falls from 4 blocks.
    PowderSnow,
}

/// [`BlockFacts::without_tags`], built once: water and lava for the entities that need no
/// block tags (experience orbs, arrows, primed TNT).
pub fn fluid_facts() -> &'static BlockFacts {
    static FACTS: std::sync::OnceLock<BlockFacts> = std::sync::OnceLock::new();
    FACTS.get_or_init(BlockFacts::without_tags)
}

impl BlockFacts {
    /// Facts from the ids of three block tags and the fluid registry ids of water and lava.
    pub fn new(
        causes_suffocation: &[u32],
        climbable: &[u32],
        trapdoors: &[u32],
        water: u16,
        lava: u16,
    ) -> BlockFacts {
        let set = |ids: &[u32]| {
            let mut v = vec![false; hybrid_data::block::BLOCK_COUNT];
            for &id in ids {
                if let Some(slot) = usize::try_from(id).ok().and_then(|i| v.get_mut(i)) {
                    *slot = true;
                }
            }
            v
        };
        BlockFacts {
            causes_suffocation: set(causes_suffocation),
            climbable: set(climbable),
            trapdoor: set(trapdoors),
            water,
            lava,
        }
    }

    /// Facts without tags, for servers without data packs: water and lava by Vanilla's ids.
    pub fn without_tags() -> BlockFacts {
        let fluid = |name: &str| hybrid_data::registry::FLUID.id(name).unwrap_or(u16::MAX);
        BlockFacts::new(
            &[],
            &[],
            &[],
            fluid(names::fluid::WATER),
            fluid(names::fluid::LAVA),
        )
    }

    /// [`without_tags`](Self::without_tags), built once: enough for what only needs water and
    /// lava (`EntityFluidInteraction` of entities outside the mob tick).
    pub fn fluids_only() -> &'static BlockFacts {
        static FACTS: std::sync::OnceLock<BlockFacts> = std::sync::OnceLock::new();
        FACTS.get_or_init(BlockFacts::without_tags)
    }

    fn has(v: &[bool], block: BlockId) -> bool {
        v.get(usize::from(block.0)).copied().unwrap_or(false)
    }

    /// `#minecraft:climbable`.
    pub fn is_climbable(&self, block: BlockId) -> bool {
        Self::has(&self.climbable, block)
    }

    /// Entity.isStateClimbable for movement sounds and vibrations.
    pub(crate) fn step_climbable(&self, block: BlockId) -> bool {
        self.is_climbable(block) || block == hybrid_data::block::ids::POWDER_SNOW
    }

    /// `#minecraft:trapdoors`.
    pub fn is_trapdoor(&self, block: BlockId) -> bool {
        Self::has(&self.trapdoor, block)
    }

    /// Whether a fluid state is water (`FluidTags.WATER`).
    pub fn is_water(&self, fluid: FluidState) -> bool {
        !fluid.is_empty() && fluid.info().fluid == self.water
    }

    /// Whether a fluid state is lava (`FluidTags.LAVA`).
    pub fn is_lava(&self, fluid: FluidState) -> bool {
        !fluid.is_empty() && fluid.info().fluid == self.lava
    }

    /// `BlockState.isSuffocating`: in `#causes_suffocation` with a full collision cube, or one
    /// of the always suffocating blocks; a piston only while retracted.
    pub fn is_suffocating(&self, state: BlockState) -> bool {
        let block = state.block();
        if special::ALWAYS_SUFFOCATING.contains(&block) {
            return true;
        }
        if block == hybrid_data::block::ids::PISTON
            || block == hybrid_data::block::ids::STICKY_PISTON
        {
            return state.get(EXTENDED) == Some(false);
        }
        Self::has(&self.causes_suffocation, block)
            && state.has(flags::COLLISION_FULL_BLOCK)
            && !never_suffocating(block)
    }

    /// `Block.fallOn` of a block.
    pub fn landing(&self, state: BlockState) -> Landing {
        let block = state.block();
        if block == special::HAY_BLOCK {
            Landing::Fall(0.2)
        } else if block == special::SLIME_BLOCK {
            Landing::Slime
        } else if block == special::HONEY_BLOCK {
            Landing::Honey
        } else if (block == special::POINTED_DRIPSTONE || block == hybrid_data::block::ids::ICICLE)
            && state.get(VERTICAL_DIRECTION) == Some(Direction::Up)
            && state.get(THICKNESS) == Some(DripstoneThickness::Tip)
        {
            Landing::Stalagmite
        } else if block == hybrid_data::block::ids::FARMLAND {
            Landing::Farmland
        } else if block == hybrid_data::block::ids::POWDER_SNOW {
            Landing::PowderSnow
        } else if bounce_restitution(block) > 0.0 && block != special::SLIME_BLOCK {
            Landing::Bed
        } else {
            Landing::Fall(1.0)
        }
    }

    /// `MagmaBlock.stepOn` hurts.
    pub fn is_hot_floor(&self, state: BlockState) -> bool {
        state.block() == special::MAGMA_BLOCK
    }

    /// The fire damage of a fire block (`BaseFireBlock.fireDamage`).
    pub fn fire_damage(&self, state: BlockState) -> Option<f32> {
        match state.block() {
            special::FIRE => Some(1.0),
            special::SOUL_FIRE => Some(2.0),
            _ => None,
        }
    }

    /// `Blocks.BUBBLE_COLUMN`.
    pub fn is_bubble_column(&self, state: BlockState) -> bool {
        state.block() == special::BUBBLE_COLUMN
    }
}

/// `FluidState.getHeightForCamera`: a source under a sturdy bottom face counts as full.
fn fluid_height_for_camera(
    blocks: &dyn BlockAccess,
    facts: &BlockFacts,
    pos: BlockPos,
    fluid: FluidState,
) -> f32 {
    if fluid.info().source {
        let above = blocks.block_state(BlockPos::new(pos.x, pos.y.saturating_add(1), pos.z));
        // Bit 0 of `sturdy_full` is the down face.
        if above.is_some_and(|s| s.misc().sturdy_full & 1 != 0) {
            return 1.0;
        }
    }
    fluid_height(blocks, facts, pos, fluid)
}

impl FluidContact {
    /// `isInFluid(WATER)`.
    pub fn in_water(&self) -> bool {
        self.water_height > 0.0
    }

    /// `isInFluid(LAVA)`.
    pub fn in_lava(&self) -> bool {
        self.lava_height > 0.0
    }

    /// Whether `EntityFluidInteraction` keeps a fluid tracker after this update: the entity
    /// touches a fluid or has its eyes in one (the tracker survives the next update too).
    pub fn tracked(&self) -> bool {
        self.in_water() || self.in_lava() || self.eye_in_water || self.eye_in_lava
    }
}

impl FluidTracking {
    /// `updateFluidInteraction` found `contact`: whether the entity fell into water and splashes
    /// (`forEnteredFluids`, never in its first tick).
    pub fn update(&mut self, contact: &FluidContact) -> bool {
        let entered = contact.in_water() && !self.in_water && self.ticked;
        *self = FluidTracking {
            ticked: true,
            in_water: contact.in_water(),
            tracked: contact.tracked(),
        };
        entered
    }
}

/// The draws of `Entity.doWaterSplashEffect` for an entity of `width` moving with `v`: the
/// volume and the pitch of the splash sound, then the bubble and splash particles (the
/// server adds none, but they draw from the entity's random). `modifier` is 0.2, or 0.9
/// when a passenger controls the entity.
#[allow(clippy::cast_possible_truncation, reason = "Vanilla's `(float)` cast")]
pub fn water_splash_draws(
    random: &mut impl RandomSource,
    v: Vec3,
    width: f32,
    modifier: f32,
) -> (f32, f32) {
    let point_two = f64::from(0.2_f32);
    let volume = ((v.x * v.x * point_two + v.y * v.y + v.z * v.z * point_two).sqrt() as f32
        * modifier)
        .min(1.0);
    let pitch = 1.0 + (random.next_float() - random.next_float()) * 0.4;
    // The bubbles' x, z and y speed, then the splashes' x and z.
    for draws in [3, 2] {
        let mut i = 0_u16;
        while f32::from(i) < 1.0 + width * 20.0 {
            for _ in 0..draws {
                random.next_double();
            }
            i += 1;
        }
    }
    (volume, pitch)
}

fn floor(v: f64) -> i32 {
    hybrid_base::math::floor(v)
}

/// `Mth.ceil`.
fn ceil(v: f64) -> i32 {
    let f = floor(v);
    if f64::from(f) < v {
        f.saturating_add(1)
    } else {
        f
    }
}

/// `EntityFluidInteraction.update` for an entity with bounding box `aabb` and eyes at
/// `eye`. Unloaded chunks around the box mean no contact.
pub fn fluid_contact(
    blocks: &dyn BlockAccess,
    facts: &BlockFacts,
    aabb: Aabb,
    eye: Vec3,
) -> FluidContact {
    fluid_contact_in(blocks, facts, aabb.min_y, interaction_box(aabb), eye)
}

/// `Entity.getFluidInteractionBox` of an entity without a vehicle: its box shrunk by 0.001.
pub fn interaction_box(aabb: Aabb) -> Aabb {
    aabb.inflate(-0.001, -0.001, -0.001)
}

/// [`fluid_contact`] in the fluid interaction box `b` of an entity whose bounding box starts
/// at `min_y` (the fluid heights are measured from there).
pub fn fluid_contact_in(
    blocks: &dyn BlockAccess,
    facts: &BlockFacts,
    min_y: f64,
    b: Aabb,
    eye: Vec3,
) -> FluidContact {
    let mut out = FluidContact::default();
    let (x0, y0, z0) = (floor(b.min_x), floor(b.min_y), floor(b.min_z));
    let (x1, y1, z1) = (
        ceil(b.max_x).saturating_sub(1),
        ceil(b.max_y).saturating_sub(1),
        ceil(b.max_z).saturating_sub(1),
    );
    let (eye_x, eye_z) = (floor(eye.x), floor(eye.z));
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                let pos = BlockPos::new(x, y, z);
                let Some(state) = blocks.block_state(pos) else {
                    return FluidContact::default();
                };
                let fluid = state.fluid_state();
                if fluid.is_empty() {
                    continue;
                }
                let water = facts.is_water(fluid);
                let lava = facts.is_lava(fluid);
                if !water && !lava {
                    continue;
                }
                let bottom = f64::from(y);
                let top = bottom + f64::from(fluid_height(blocks, facts, pos, fluid));
                if top < b.min_y {
                    continue;
                }
                let eyes = x == eye_x
                    && z == eye_z
                    && eye.y >= bottom
                    && eye.y
                        <= bottom + f64::from(fluid_height_for_camera(blocks, facts, pos, fluid));
                let height = top - min_y;
                if water {
                    out.water_height = out.water_height.max(height);
                    out.eye_in_water |= eyes;
                } else {
                    out.lava_height = out.lava_height.max(height);
                    out.eye_in_lava |= eyes;
                }
            }
        }
    }
    out
}

/// The block cells a box touches (`BlockPos.betweenClosed` of its floored corners).
fn cells(aabb: Aabb) -> impl Iterator<Item = BlockPos> {
    let (x0, y0, z0) = (floor(aabb.min_x), floor(aabb.min_y), floor(aabb.min_z));
    let (x1, y1, z1) = (floor(aabb.max_x), floor(aabb.max_y), floor(aabb.max_z));
    (x0..=x1).flat_map(move |x| {
        (y0..=y1).flat_map(move |y| (z0..=z1).map(move |z| BlockPos::new(x, y, z)))
    })
}

/// Whether one of the collision boxes of `state` at `pos` intersects `aabb`.
fn collides(state: BlockState, pos: BlockPos, aabb: &Aabb) -> bool {
    let (px, py, pz) = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
    state.collision_shape().iter().any(|b| {
        let shape = Aabb {
            min_x: px + b[0],
            min_y: py + b[1],
            min_z: pz + b[2],
            max_x: px + b[3],
            max_y: py + b[4],
            max_z: pz + b[5],
        };
        shape.intersects(aabb)
    })
}

/// `Entity.isInWall` for an entity of `width` with eyes at `eye`.
pub fn is_in_wall(blocks: &dyn BlockAccess, facts: &BlockFacts, eye: Vec3, width: f32) -> bool {
    let half = f64::from(width * 0.8) / 2.0;
    let eye_box = Aabb {
        min_x: eye.x - half,
        min_y: eye.y - 5.0e-7,
        min_z: eye.z - half,
        max_x: eye.x + half,
        max_y: eye.y + 5.0e-7,
        max_z: eye.z + half,
    };
    cells(eye_box).any(|pos| {
        blocks.block_state(pos).is_some_and(|state| {
            !state.is_air() && facts.is_suffocating(state) && collides(state, pos, &eye_box)
        })
    })
}

impl Inside {
    /// Steps with effects kept apart; the effects of later ones join the last.
    pub(crate) const STEPS: usize = 4;

    /// The collected effects, step by step in the order they apply.
    pub fn steps(&self) -> &[StepEffects] {
        &self.steps[..usize::from(self.step_count)]
    }

    /// Fire or lava touched on the way.
    pub fn burns(&self) -> bool {
        self.steps()
            .iter()
            .any(|s| s.fire.is_some() || s.lava_blocks > 0)
    }

    /// `flushStep`: the effects of a finished step.
    fn flush(&mut self, step: StepEffects) {
        if step == StepEffects::default() {
            return;
        }
        let count = usize::from(self.step_count);
        if count < Inside::STEPS {
            self.steps[count] = step;
            self.step_count += 1;
            return;
        }
        let last = &mut self.steps[Inside::STEPS - 1];
        last.freeze |= step.freeze;
        last.clear_freeze |= step.clear_freeze;
        last.fire = match (last.fire, step.fire) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        last.fire_blocks = last.fire_blocks.saturating_add(step.fire_blocks);
        last.lava_blocks = last.lava_blocks.saturating_add(step.lava_blocks);
        last.fire_pos = last.fire_pos.or(step.fire_pos);
        last.lava_pos = last.lava_pos.or(step.lava_pos);
        last.melt_snow = last.melt_snow.or(step.melt_snow);
        last.cauldron = last.cauldron.or(step.cauldron);
        last.extinguish |= step.extinguish;
    }
}

/// [`inside_blocks`] of `movements` finished at `pos` ([`crate::contact_inside::finish`]) into `out`,
/// read-only and on any thread; [`crate::contact_inside::WalkAhead::get`] hands it to the tick.
pub fn inside_blocks_ahead(
    blocks: &dyn BlockAccess,
    facts: &BlockFacts,
    dims: hybrid_world::entity::Dimensions,
    fast_fall: bool,
    movements: &[crate::contact_inside::Movement],
    pos: hybrid_base::Vec3,
    out: &mut InsideAhead,
) {
    if let Some((path, (inside, cells))) = out.start(blocks, dims, fast_fall, movements, pos) {
        cells.clear();
        walk_cells(blocks, facts, dims, fast_fall, path, cells);
        *inside = inside_of_cells(facts, cells, None, |_| {});
    }
}

/// The blocks an entity of the size `dims` is inside on the movements of a tick
/// ([`crate::contact_inside`]), each block once; `each` sees every block whose `entityInside` runs.
pub fn inside_blocks(
    blocks: &dyn BlockAccess,
    facts: &BlockFacts,
    dims: hybrid_world::entity::Dimensions,
    fast_fall: bool,
    movements: &[crate::contact_inside::Movement],
    mut each: impl FnMut(&crate::contact_inside::Cell),
) -> Inside {
    let walker = crate::contact_inside::Walker {
        blocks,
        facts: Some(facts),
        dims,
        fast_fall,
    };
    let mut fold = Fold::default();
    walker.walk(movements, |cell| {
        fold.cell(facts, cell, true, &mut each);
        true
    });
    fold.finish()
}

/// Whether the block of `state` has an `entityInside` of its own that [`inside_blocks`] works
/// out rather than a `Level` behaviour: fire, cactus, cobwebs, sweet berry bushes, powder
/// snow, honey, bubble columns, wither roses, campfires, eyeblossoms, crops and filled
/// cauldrons. Paper's
/// `EntityInsideBlockEvent` of these fires in [`inside_blocks_vetoed`], of the others in
/// `Level::entity_inside`.
pub fn acts_inside(state: BlockState) -> bool {
    use hybrid_block::{Class, class_of_block};
    use hybrid_data::block::BlockKind as K;
    matches!(
        state.block().info().kind,
        K::FireBlock
            | K::SoulFireBlock
            | K::CactusBlock
            | K::WebBlock
            | K::SweetBerryBushBlock
            | K::PowderSnowBlock
            | K::HoneyBlock
            | K::BubbleColumnBlock
            | K::WitherRoseBlock
            | K::CampfireBlock
            | K::EyeblossomBlock
            | K::LavaCauldronBlock
            | K::LayeredCauldronBlock
    ) || matches!(
        class_of_block(state.block()),
        Class::Crop | Class::PitcherCrop
    )
}

/// [`inside_blocks`] behind Paper's `EntityInsideBlockEvent`: the way is walked first, then
/// `veto` decides, in the order the entity meets them, about every block of [`acts_inside`]
/// (`false`: cancelled), and only then are the effects collected. A cancelled block adds no
/// effect and is not passed to `each`; its fluid still acts. Blocks `veto` changes count from
/// the next walk on. Unlike Vanilla, where some blocks act at once, every decision of the
/// way comes before its effects.
pub fn inside_blocks_vetoed(
    blocks: &dyn BlockAccess,
    facts: &BlockFacts,
    dims: hybrid_world::entity::Dimensions,
    fast_fall: bool,
    movements: &[crate::contact_inside::Movement],
    veto: &mut dyn FnMut(&crate::contact_inside::Cell) -> bool,
    each: impl FnMut(&crate::contact_inside::Cell),
) -> Inside {
    let mut cells = Vec::new();
    walk_cells(blocks, facts, dims, fast_fall, movements, &mut cells);
    inside_of_cells(facts, &cells, Some(veto), each)
}

/// The walk of a tick for an entity of the size `dims` and its fall (`fast_fall`): the one
/// worked out `ahead` where it stands for this walk ([`crate::contact_inside::WalkAhead::get`]), else
/// walked now; behind `veto` where it is set ([`inside_blocks_vetoed`]).
pub fn inside_walk(
    blocks: &dyn BlockAccess,
    facts: &BlockFacts,
    (dims, fast_fall): (hybrid_world::entity::Dimensions, bool),
    movements: &[crate::contact_inside::Movement],
    ahead: Option<&(Inside, Vec<crate::contact_inside::Cell>)>,
    mut veto: Option<impl FnMut(&crate::contact_inside::Cell) -> bool>,
    mut each: impl FnMut(&crate::contact_inside::Cell),
) -> Inside {
    let veto = veto
        .as_mut()
        .map(|v| v as &mut dyn FnMut(&crate::contact_inside::Cell) -> bool);
    match (ahead, veto) {
        (Some((inside, cells)), None) => {
            cells.iter().filter(|c| c.in_block).for_each(&mut each);
            *inside
        }
        (Some((_, cells)), veto) => inside_of_cells(facts, cells, veto, each),
        (None, Some(veto)) => {
            inside_blocks_vetoed(blocks, facts, dims, fast_fall, movements, veto, each)
        }
        (None, None) => inside_blocks(blocks, facts, dims, fast_fall, movements, each),
    }
}

/// Every cell of the walk of `movements` ([`crate::contact_inside::Walker::walk`]) into `out`.
fn walk_cells(
    blocks: &dyn BlockAccess,
    facts: &BlockFacts,
    dims: hybrid_world::entity::Dimensions,
    fast_fall: bool,
    movements: &[crate::contact_inside::Movement],
    out: &mut Vec<crate::contact_inside::Cell>,
) {
    let walker = crate::contact_inside::Walker {
        blocks,
        facts: Some(facts),
        dims,
        fast_fall,
    };
    walker.walk(movements, |cell| {
        out.push(*cell);
        true
    });
}

/// The effects of the cells of a walk ([`InsideAhead`]); with a `veto`, it decides about
/// every block of [`acts_inside`] first ([`inside_blocks_vetoed`]).
pub fn inside_of_cells(
    facts: &BlockFacts,
    cells: &[crate::contact_inside::Cell],
    veto: Option<&mut dyn FnMut(&crate::contact_inside::Cell) -> bool>,
    mut each: impl FnMut(&crate::contact_inside::Cell),
) -> Inside {
    let mut fold = Fold::default();
    match veto {
        None => {
            for cell in cells {
                fold.cell(facts, cell, true, &mut each);
            }
        }
        Some(veto) => {
            let allowed: Vec<bool> = cells
                .iter()
                .map(|c| !(c.in_block && acts_inside(c.state)) || veto(c))
                .collect();
            for (cell, ok) in cells.iter().zip(allowed) {
                fold.cell(facts, cell, ok, &mut each);
            }
        }
    }
    fold.finish()
}

/// [`Inside`] being collected over the cells of a walk.
#[derive(Default)]
struct Fold {
    out: Inside,
    step: StepEffects,
    /// `advanceStep`: effects of one step apply together.
    last_step: Option<i32>,
}

impl Fold {
    /// The effects of `cell`; those of its block only if `block_acts`.
    fn cell(
        &mut self,
        facts: &BlockFacts,
        cell: &crate::contact_inside::Cell,
        block_acts: bool,
        each: &mut impl FnMut(&crate::contact_inside::Cell),
    ) {
        if self.last_step != Some(cell.step) {
            self.last_step = Some(cell.step);
            self.out.flush(std::mem::take(&mut self.step));
        }
        if cell.in_block && block_acts {
            self.block(facts, cell);
            each(cell);
        }
        if cell.in_fluid {
            let step = &mut self.step;
            let fluid = cell.state.fluid_state();
            if facts.is_lava(fluid) {
                // `LavaFluid.entityInside`.
                step.clear_freeze = true;
                step.lava_blocks = step.lava_blocks.saturating_add(1);
                step.lava_pos.get_or_insert(cell.pos);
            } else if facts.is_water(fluid) {
                step.extinguish = true;
                self.out.water_visited = true;
            }
        }
    }

    /// `entityInside` of the block of `cell`.
    fn block(&mut self, facts: &BlockFacts, cell: &crate::contact_inside::Cell) {
        let (out, step) = (&mut self.out, &mut self.step);
        let (state, pos) = (cell.state, cell.pos);
        let block = state.block();
        if block == hybrid_data::block::ids::LAVA_CAULDRON {
            // `LavaCauldronBlock.entityInside`: `LAVA_IGNITE` and `lavaHurt`.
            step.clear_freeze = true;
            step.lava_blocks = step.lava_blocks.saturating_add(1);
            step.lava_pos.get_or_insert(pos);
        } else if block == hybrid_data::block::ids::WATER_CAULDRON
            || block == hybrid_data::block::ids::POWDER_SNOW_CAULDRON
        {
            step.extinguish = true;
            step.cauldron.get_or_insert(pos);
        }
        match block.info().kind {
            hybrid_data::block::BlockKind::CactusBlock => out.cactus = true,
            hybrid_data::block::BlockKind::SweetBerryBushBlock => {
                let grown = state.get(AGE).unwrap_or(0) != 0;
                out.berry_bush = Some(out.berry_bush.unwrap_or(false) || grown);
            }
            hybrid_data::block::BlockKind::CampfireBlock if state.flag(LIT) => {
                let damage = if block == hybrid_data::block::ids::SOUL_CAMPFIRE {
                    2.0
                } else {
                    1.0
                };
                out.campfire.get_or_insert(damage);
            }
            hybrid_data::block::BlockKind::WitherRoseBlock => out.wither_rose = true,
            hybrid_data::block::BlockKind::EyeblossomBlock => {
                out.eyeblossom |= crate::block_types::attracts_bees(state);
            }
            hybrid_data::block::BlockKind::PowderSnowBlock => {
                out.powder_snow.get_or_insert(pos);
                step.melt_snow.get_or_insert(pos);
                step.freeze = true;
                step.extinguish = true;
            }
            hybrid_data::block::BlockKind::WebBlock => out.cobweb = true,
            _ => {}
        }
        if let Some(damage) = facts.fire_damage(state) {
            step.clear_freeze = true;
            step.fire = Some(step.fire.map_or(damage, |d| d.max(damage)));
            step.fire_blocks = step.fire_blocks.saturating_add(1);
            step.fire_pos.get_or_insert(pos);
        }
    }

    /// The collected effects.
    fn finish(mut self) -> Inside {
        self.out.flush(self.step);
        self.out
    }
}

/// The box [`inside_portals`] reads the blocks of.
fn portal_box(swept: Aabb) -> Aabb {
    Aabb {
        min_x: swept.min_x + 1.0e-5,
        min_y: swept.min_y + 1.0e-5,
        min_z: swept.min_z + 1.0e-5,
        max_x: swept.max_x - 1.0e-5,
        max_y: swept.max_y - 1.0e-5,
        max_z: swept.max_z - 1.0e-5,
    }
}

/// The box of blocks (min and max, inclusive) [`inside_portals`] reads for `swept`.
pub fn portal_cells(swept: Aabb) -> (BlockPos, BlockPos) {
    let b = portal_box(swept);
    (
        BlockPos::new(floor(b.min_x), floor(b.min_y), floor(b.min_z)),
        BlockPos::new(floor(b.max_x), floor(b.max_y), floor(b.max_z)),
    )
}

/// Whether a portal block ([`inside_portals`]) may be in the sections of `swept`'s blocks
/// by their palettes; `false` only if none can be there.
pub fn portal_may_be_in(chunks: &hybrid_world::chunks::ChunkView<'_>, swept: Aabb) -> bool {
    use hybrid_data::block::ids;
    let b = portal_box(swept);
    let (x0, y0, z0) = (
        floor(b.min_x) >> 4,
        floor(b.min_y) >> 4,
        floor(b.min_z) >> 4,
    );
    let (x1, y1, z1) = (
        floor(b.max_x) >> 4,
        floor(b.max_y) >> 4,
        floor(b.max_z) >> 4,
    );
    let portal = |s: u16| {
        let block = BlockState(s).block();
        block == ids::NETHER_PORTAL || block == ids::END_GATEWAY || block == ids::END_PORTAL
    };
    (x0..=x1).any(|cx| {
        (z0..=z1).any(|cz| {
            (y0..=y1).any(|sy| {
                // Outside full chunks and the build height the reads give (void) air.
                chunks
                    .section_may_contain(hybrid_base::ChunkPos::new(cx, cz), sy, portal)
                    .unwrap_or(false)
            })
        })
    })
}

/// The box an entity covered on its way this tick: its box `now` and the one it had (`last`).
pub fn swept_box(now: Aabb, last: Option<Aabb>) -> Aabb {
    let Some(last) = last else {
        return now;
    };
    Aabb {
        min_x: now.min_x.min(last.min_x),
        min_y: now.min_y.min(last.min_y),
        min_z: now.min_z.min(last.min_z),
        max_x: now.max_x.max(last.max_x),
        max_y: now.max_y.max(last.max_y),
        max_z: now.max_z.max(last.max_z),
    }
}

/// The portal blocks inside `swept`, the box an entity covered on its way this tick.
pub fn inside_portals(blocks: &dyn BlockAccess, swept: Aabb) -> InsidePortals {
    use crate::state::portal::PortalKind;
    let b = portal_box(swept);
    let mut out = InsidePortals::default();
    for pos in cells(b) {
        let Some(state) = blocks.block_state(pos) else {
            continue;
        };
        match portal_touched(state, pos, &b) {
            Some(PortalKind::Nether) => {
                out.nether.get_or_insert(pos);
            }
            Some(PortalKind::Gateway) => {
                out.gateway.get_or_insert(pos);
            }
            Some(PortalKind::End) => {
                out.end.get_or_insert(pos);
            }
            None => {}
        }
    }
    out
}

/// Every portal block of `kind` inside `swept`, in the order of [`inside_portals`]: each one's
/// `entityInside` runs (Bukkit's `EntityPortalEnterEvent` fires for each).
pub fn portal_blocks(
    blocks: &dyn BlockAccess,
    swept: Aabb,
    kind: crate::state::portal::PortalKind,
) -> Vec<BlockPos> {
    let b = portal_box(swept);
    cells(b)
        .filter(|&pos| {
            blocks
                .block_state(pos)
                .is_some_and(|state| portal_touched(state, pos, &b) == Some(kind))
        })
        .collect()
}

/// The portal `state` at `pos` is for the box `b` touching its cell: nether portals and End
/// gateways fill their block, End portals only the slab between 6 and 12 pixels.
#[inline]
fn portal_touched(
    state: BlockState,
    pos: BlockPos,
    b: &Aabb,
) -> Option<crate::state::portal::PortalKind> {
    use crate::state::portal::PortalKind;
    use hybrid_data::block::ids;
    let block = state.block();
    if block == ids::NETHER_PORTAL {
        Some(PortalKind::Nether)
    } else if block == ids::END_GATEWAY {
        Some(PortalKind::Gateway)
    } else if block == ids::END_PORTAL {
        let y = f64::from(pos.y);
        (b.min_y < y + 0.75 && b.max_y > y + 0.375).then_some(PortalKind::End)
    } else {
        None
    }
}

/// `Entity.getTicksRequiredToFreeze`.
pub const TICKS_TO_FREEZE: i32 = 140;
