//! Fluid state, currents and flying travel of living mobs.

use crate::actions::{Game, VehicleActions};
use hybrid_data::names;

use super::super::physics::Blocks;
use super::super::{Tick, kinds};
use super::{move_relative, move_self, post_game_event};
use crate::survival::blocks::fluid_contact_in;
use hybrid_base::math::floor;
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_world::entity::EntityFlags;

/// `updateFluidInteraction` for water and lava: the heights, whether the eyes are inside and
/// the push of flowing fluids (`EntityFluidInteraction.applyCurrentTo`) unless the kind is
/// not pushed (`isPushedByFluid`).
pub(super) fn update_fluids(t: &mut Tick<'_, '_>) {
    let p = t.pos();
    let eye = Vec3::new(p.x, t.eye_y(), p.z);
    // `Drowned.isPushedByFluid`: not while swimming.
    let pushed = super::super::fam::pushed_by_fluid(t.mob_ref())
        && !(t.mob_ref().kind == super::super::Kind::Drowned
            && t.core().flags().contains(EntityFlags::SWIMMING));
    let aabb = t.aabb();
    let (contact, currents) = match Game::fluid_interaction_box(t.ents, t.id, aabb) {
        // A boat keeps all fluids off it.
        None => Default::default(),
        Some(b) if pushed => fluid_currents_in(t.level, t.env.facts, aabb.min_y, b, eye),
        Some(b) => (
            fluid_contact_in(t.env.blocks, t.env.facts, aabb.min_y, b, eye),
            Currents::default(),
        ),
    };
    let first_tick = t.mob_ref().tick_count <= 1;
    let m = t.mob();
    let was_in_water = m.fluids.in_water();
    let was_tracked = m.fluids.tracked();
    m.fluids = contact;
    if let Some(r) = &mut m.move_ctl.rabbit {
        r.in_water = contact.in_water();
    }
    // 26.4 `updateFluidInteraction` no longer ends the fall: the fluid's fall distance
    // multiplier does (`applyEffectsFromBlocks`).
    if contact.in_water() && !was_in_water && !first_tick {
        water_splash_effect(t);
    }
    if pushed {
        let scale = if t.level.settings.fast_lava {
            0.007
        } else {
            0.002_333_333_333_333_333_5
        };
        let fluids = (contact.in_water(), contact.in_lava());
        let v = currents.apply(t.velocity(), fluids, was_tracked, scale);
        t.set_velocity(v);
    }
}

pub use crate::contact_blocks::water_splash_draws;

/// What [`water_splash_draws`] drew, heard: the sound of `Entity.doWaterSplashEffect` and its
/// `SPLASH` game event, of an entity without a splash sound of its own.
pub fn splash_effects(
    out: &mut Vec<crate::output::Effect>,
    seeds: &crate::seeds::Seeds,
    id: hybrid_world::entity::EntityId,
    pos: Vec3,
    source: hybrid_protocol::packets::play::clientbound::SoundSource,
    (volume, pitch): (f32, f32),
) {
    crate::output::play_sound(
        out,
        None,
        pos,
        names::sound_event::ENTITY_GENERIC_SPLASH,
        source,
        volume,
        pitch,
        crate::output::sound_seed(seeds),
    );
    crate::output::game_event(out, crate::game_events::events().splash, pos, Some(id));
}

/// `Entity.doWaterSplashEffect`: the splash sound and particles of a mob falling into water.
fn water_splash_effect(t: &mut Tick<'_, '_>) {
    // With a `getControllingPassenger()` it is that one's speed, and louder.
    let data = t.level.game_data();
    let rider = super::super::has_controlling_passenger(data, t.ents, t.id)
        .then(|| t.ents.passengers_of(t.id).first().copied())
        .flatten()
        .and_then(|p| t.ents.store.get(p));
    let (v, modifier) = rider.map_or((t.velocity(), 0.2), |p| (p.velocity(), 0.9));
    let width = t.core().dims().width;
    let (speed, pitch) = water_splash_draws(&mut t.mob().random, v, width, modifier);
    let kind = t.mob_ref().kind;
    let sound = match kind {
        super::super::Kind::Axolotl if speed < 0.25 => names::sound_event::ENTITY_AXOLOTL_SPLASH,
        super::super::Kind::Dolphin if speed < 0.25 => names::sound_event::ENTITY_DOLPHIN_SPLASH,
        _ if speed < 0.25 && hostile_swimmer(kind) => names::sound_event::ENTITY_HOSTILE_SPLASH,
        _ => names::sound_event::ENTITY_GENERIC_SPLASH,
    };
    kinds::play_sound(t, sound, speed, pitch);
    let pos = t.pos();
    post_game_event(t, crate::game_events::events().splash, pos, None);
}

/// `Monster` (and hoglins) with the hostile swim and splash sounds.
pub(super) fn hostile_swimmer(kind: super::super::Kind) -> bool {
    use super::super::Kind;
    !matches!(
        kind,
        Kind::Slime | Kind::MagmaCube | Kind::Ghast | Kind::Phantom
    ) && kind.is_monster()
}

pub use crate::state::motion::{Currents, FluidTracking};

pub use crate::state::motion::Current;

/// `FluidState.getHeight`: full under the same fluid, else its own height.
pub(crate) fn fluid_height(
    level: &crate::state::Level,
    facts: &crate::survival::blocks::BlockFacts,
    pos: BlockPos,
    fluid: hybrid_data::fluid::FluidState,
) -> f32 {
    let above = level
        .block(BlockPos::new(pos.x, pos.y + 1, pos.z))
        .fluid_state();
    let same = (facts.is_water(fluid) && facts.is_water(above))
        || (facts.is_lava(fluid) && facts.is_lava(above));
    if same { 1.0 } else { fluid.info().own_height }
}

/// `EntityFluidInteraction.update` with the currents: the contact like
/// [`crate::survival::blocks::fluid_contact`], and per fluid the flow of every block the box touches (scaled by the
/// height while it is below 0.4).
pub fn fluid_currents(
    level: &crate::state::Level,
    facts: &crate::survival::blocks::BlockFacts,
    aabb: Aabb,
    eye: Vec3,
) -> (crate::survival::blocks::FluidContact, Currents) {
    let b = crate::survival::blocks::interaction_box(aabb);
    fluid_currents_in(level, facts, aabb.min_y, b, eye)
}

/// [`fluid_currents`] in the fluid interaction box `b` of an entity whose bounding box starts
/// at `min_y`.
pub fn fluid_currents_in(
    level: &crate::state::Level,
    facts: &crate::survival::blocks::BlockFacts,
    min_y: f64,
    b: Aabb,
    eye: Vec3,
) -> (crate::survival::blocks::FluidContact, Currents) {
    let mut contact = crate::survival::blocks::FluidContact::default();
    let mut currents = Currents::default();
    let ceil = |v: f64| hybrid_base::math::ceil(v);
    let (x0, y0, z0) = (floor(b.min_x), floor(b.min_y), floor(b.min_z));
    let (x1, y1, z1) = (ceil(b.max_x) - 1, ceil(b.max_y) - 1, ceil(b.max_z) - 1);
    // `hasFluidAndLoaded`: the chunks around the box are loaded (corners in one chunk are
    // looked up once).
    let mut checked = [None; 4];
    for (i, (x, z)) in [
        (x0 - 1, z0 - 1),
        (x1 + 1, z1 + 1),
        (x0 - 1, z1 + 1),
        (x1 + 1, z0 - 1),
    ]
    .into_iter()
    .enumerate()
    {
        let chunk = BlockPos::new(x, y0, z).chunk();
        if checked[..i].contains(&Some(chunk)) {
            continue;
        }
        checked[i] = Some(chunk);
        if !level.chunks.is_accessible(chunk) {
            return (contact, currents);
        }
    }
    // Sections without a fluid add nothing: their blocks are not read, only what reading them
    // does to `unknown` chunk tickets is kept.
    let view = level.view().chunks();
    let dry = (x0 >> 4..=x1 >> 4).all(|cx| {
        (z0 >> 4..=z1 >> 4).all(|cz| {
            (y0 >> 4..=y1 >> 4).all(|sy| {
                view.section_summary(hybrid_base::ChunkPos::new(cx, cz), sy)
                    .is_none_or(|summary| summary.fluids == 0)
            })
        })
    });
    if dry {
        level
            .chunks
            .note_box_reads(BlockPos::new(x0, y0, z0), BlockPos::new(x1, y1, z1), false);
        return (contact, currents);
    }
    let (eye_x, eye_z) = (floor(eye.x), floor(eye.z));
    let (mut water_height, mut lava_height) = (0.0_f64, 0.0_f64);
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                let pos = BlockPos::new(x, y, z);
                let state = level.block(pos);
                let fluid = state.fluid_state();
                if fluid.is_empty() {
                    continue;
                }
                let water = facts.is_water(fluid);
                if !water && !facts.is_lava(fluid) {
                    continue;
                }
                let bottom = f64::from(y);
                let top = bottom + f64::from(fluid_height(level, facts, pos, fluid));
                if top < b.min_y {
                    continue;
                }
                let eyes = x == eye_x && z == eye_z && eye.y >= bottom && {
                    // `getHeightForCamera`: a source under a sturdy bottom face is full.
                    let above = level.block(BlockPos::new(x, y + 1, z));
                    let camera = if fluid.info().source && above.misc().sturdy_full & 1 != 0 {
                        1.0
                    } else {
                        fluid_height(level, facts, pos, fluid)
                    };
                    eye.y <= bottom + f64::from(camera)
                };
                let height = top - min_y;
                let (running, current) = if water {
                    contact.water_height = contact.water_height.max(height);
                    contact.eye_in_water |= eyes;
                    water_height = water_height.max(height);
                    (water_height, &mut currents.water)
                } else {
                    contact.lava_height = contact.lava_height.max(height);
                    contact.eye_in_lava |= eyes;
                    lava_height = lava_height.max(height);
                    (lava_height, &mut currents.lava)
                };
                let mut flow = fluid_flow(level, facts, pos, fluid, water);
                if running < 0.4 {
                    flow = flow * running;
                }
                current.sum = current.sum + flow;
                current.count += 1;
            }
        }
    }
    (contact, currents)
}

/// `FlowingFluid.getFlow(level, pos, fluid)`.
pub fn fluid_flow(
    level: &dyn Blocks,
    facts: &crate::survival::blocks::BlockFacts,
    pos: BlockPos,
    fluid: hybrid_data::fluid::FluidState,
    water: bool,
) -> Vec3 {
    // `Direction` 3D data values: north 2, south 3, west 4, east 5.
    const FACES: [(i32, i32, u8); 4] = [
        (0, -1, 1 << 2),
        (1, 0, 1 << 5),
        (0, 1, 1 << 3),
        (-1, 0, 1 << 4),
    ];
    // `Direction.Plane.HORIZONTAL`: north, east, south, west.
    const HORIZONTAL: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
    let same = |f: hybrid_data::fluid::FluidState| {
        if water {
            facts.is_water(f)
        } else {
            facts.is_lava(f)
        }
    };
    // `affectsFlow`: empty or the same fluid.
    let affects = |f: hybrid_data::fluid::FluidState| f.is_empty() || same(f);
    let own = fluid.info().own_height;
    let (mut fx, mut fz) = (0.0_f64, 0.0_f64);
    for (dx, dz) in HORIZONTAL {
        let n = BlockPos::new(pos.x + dx, pos.y, pos.z + dz);
        let state = level.state(n);
        let nf = state.fluid_state();
        if !affects(nf) {
            continue;
        }
        let mut height = if nf.is_empty() {
            0.0
        } else {
            nf.info().own_height
        };
        let mut distance = 0.0_f32;
        if height == 0.0 {
            if !blocks_fluid_flow(state) {
                let below = level.state(BlockPos::new(n.x, n.y - 1, n.z)).fluid_state();
                if affects(below) {
                    height = if below.is_empty() {
                        0.0
                    } else {
                        below.info().own_height
                    };
                    if height > 0.0 {
                        distance = own - (height - 0.888_888_9);
                    }
                }
            }
        } else if height > 0.0 {
            distance = own - height;
        }
        if distance != 0.0 {
            {
                fx += f64::from(dx as f32 * distance);
                fz += f64::from(dz as f32 * distance);
            }
        }
    }
    let mut flow = Vec3::new(fx, 0.0, fz);
    if fluid.info().falling {
        // `isSolidFace` towards each side at the block or the one above.
        let solid_face = |p: BlockPos, face_bit: u8| {
            let state = level.state(p);
            let f = state.fluid_state();
            if same(f) {
                return false;
            }
            // `IceBlock` (ice, frosted ice, brittle ice) never counts.
            if matches!(
                state.block().name(),
                names::block::ICE | names::block::FROSTED_ICE | names::block::BRITTLE_ICE
            ) {
                return false;
            }
            state.misc().sturdy_full & face_bit != 0
        };
        for (dx, dz, bit) in FACES {
            let p = BlockPos::new(pos.x + dx, pos.y, pos.z + dz);
            let up = BlockPos::new(p.x, p.y + 1, p.z);
            if solid_face(p, bit) || solid_face(up, bit) {
                flow = flow.normalize() + Vec3::new(0.0, -6.0, 0.0);
                break;
            }
        }
    }
    flow.normalize()
}

/// `#minecraft:blocks_fluid_flow` (`#blocks_motion` and the signs): blocks that stop the flow
/// towards a lower neighbour.
fn blocks_fluid_flow(state: BlockState) -> bool {
    let block = state.block();
    let name = block.name();
    if name.ends_with("_sign") {
        return true;
    }
    if block == hybrid_data::block::ids::COBWEB || name == names::block::BAMBOO_SAPLING {
        return false;
    }
    state.has(hybrid_data::block::flags::SOLID)
}

impl Current {
    /// `CurrentAccumulator.getImpulse(entity, scale)` for an entity that is no player: the
    /// normalized summed flow times `scale`, zero without a current.
    pub fn impulse(self, scale: f64) -> Vec3 {
        if self.count == 0 || self.sum.length_sqr() < f64::from(1.0e-5_f32) {
            return Vec3::ZERO;
        }
        self.sum.normalize() * scale
    }
}

impl Currents {
    /// `EntityFluidInteraction.applyCurrentsTo` (26.4) for an entity that is no player and
    /// touches water (`in_water`) or lava (`in_lava`): the impulses of both fluids summed
    /// (lava with `lava_scale`) and added to `old` by [`apply_fluid_impulse`]. `old` unchanged
    /// without a fluid tracker: it touches neither and `was_tracked` (the last update kept no
    /// tracker, [`crate::survival::blocks::FluidContact::tracked`]) is false.
    pub fn apply(
        self,
        old: Vec3,
        (in_water, in_lava): (bool, bool),
        was_tracked: bool,
        lava_scale: f64,
    ) -> Vec3 {
        if !in_water && !in_lava && !was_tracked {
            return old;
        }
        let mut impulse = Vec3::ZERO;
        if in_water {
            impulse = impulse + self.water.impulse(0.014);
        }
        if in_lava {
            impulse = impulse + self.lava.impulse(lava_scale);
        }
        apply_fluid_impulse(old, impulse)
    }
}

/// The end of `EntityFluidInteraction.applyCurrentsTo`: an impulse between 1e-5 and 0.0045
/// long grows to 0.0045 when the entity would barely move sideways with it; then it is added
/// to the movement `old` (always, so a `-0.0` of the movement becomes `0.0`).
pub fn apply_fluid_impulse(old: Vec3, mut impulse: Vec3) -> Vec3 {
    let x = old.x + impulse.x;
    let z = old.z + impulse.z;
    let length = impulse.length();
    if x * x + z * z < 9.0e-6
        && length > f64::from(1.0e-5_f32)
        && length < 0.004_500_000_000_000_000_5
    {
        impulse = impulse.normalize() * 0.004_500_000_000_000_000_5;
    }
    old + impulse
}

/// `LivingEntity.travelFlying(input, fluidSpeed, airSpeed)`: flying mobs without gravity
/// (ghasts, phantoms, allays, happy ghasts). In a fluid (`fluidInteraction.getDrag()`: the
/// least drag of the fluids it touches, lava 0.5 before water 0.8) it moves with
/// `fluid_speed`, in the air with `air_speed` and 91 % drag.
pub fn travel_flying(t: &mut Tick<'_, '_>, input: Vec3, fluid_speed: f32, air_speed: f32) {
    let fluids = t.mob_ref().fluids;
    let (speed, drag) = if fluids.in_lava() {
        (fluid_speed, 0.5)
    } else if fluids.in_water() {
        (fluid_speed, f64::from(0.8_f32))
    } else {
        (air_speed, f64::from(0.91_f32))
    };
    move_relative(t, speed, input);
    let v = t.velocity();
    move_self(t, v);
    if !t.exists() {
        return;
    }
    let v = t.velocity();
    t.set_velocity(v * drag);
}

/// `getFluidJumpThreshold`: 0.4 blocks, or the eye height for small mobs.
pub(crate) fn fluid_jump_threshold(t: &Tick<'_, '_>) -> f64 {
    if let Some(v) =
        super::super::fam::undead::cubes::fluid_jump_threshold(t.mob_ref(), t.core().dims().height)
    {
        return v;
    }
    let eye = super::super::eye_height(t.mob_ref());
    // `Breeze.getFluidJumpThreshold`: its eye height.
    if t.mob_ref().kind == super::super::Kind::Breeze {
        return eye;
    }
    if eye < 0.4 { 0.0 } else { 0.4 }
}
