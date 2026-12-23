//! Explosions (`ServerLevel.explode`, `ServerExplosion`).
//!
//! An explosion casts Vanilla's 1352 rays from its centre (the surface of a 16³ grid), each with
//! a random power that blast and fluid resistance wear down in 0.3 block steps; every block a ray
//! still has power at is blown up. Entities in range are pushed away by their exposure (the share
//! of rays from their box to the centre that no block stops), then the blown up blocks are
//! destroyed in random order and their drops spawn after all of them.
//!
//! The damage of the living entities hit is queued in [`super::LevelOutput::explosion_hurts`]
//! for the mob system, which applies it right after the explosion's tick step. As in Vanilla
//! the entities take their damage (and die and drop) before the blocks are destroyed: while
//! damage is queued, the block phase waits for [`Level::finish_explosion`], which the mob
//! system calls after the damage.
//!
//! Items lose health and are destroyed, boats take damage like living entities.
//!
//! Fire explosions (ghast fireballs) set fire to a third of the blown up air above solid
//! blocks. `TRIGGER_BLOCK` explosions (wind charges) leave the blocks and open doors,
//! trapdoors and fence gates, press buttons, pull levers, ring bells and blow out candles.
//!
//! Not ported: damage of end crystals and other non-living entities and the special damage
//! calculators (wither skulls, wind charges, TNT that used a portal).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{Game, ItemEntityActions, MobBoss};

use hybrid_base::hash::FxHashSet;
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_block::StateExt;
use hybrid_data::block::property::LIT;
use hybrid_data::block::{BlockKind, BlockState, ids};
use hybrid_data::entity::ids as entity_ids;
use hybrid_world::entity::EntityId;

use super::{Level, update};
use crate::block::{drops, tnt};

mod exposure;
mod hurt;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use hurt::*;
pub use hybrid_gamedata::explosion::{
    BlockInteraction, BlockResistance, CustomExplosion, ExplosionStyle,
};

pub(super) use crate::state::level::explosion::{CubeBuffers, PendingBlast, Scratch};
pub use crate::state::level::explosion::{ExplosionEvent, ExplosionHurt};

/// The block states around an explosion's centre, read once for all its exposure rays
/// (the rays of all entities meet at the centre). Blocks do not change while an explosion
/// hurts entities, so this is exact.
struct Shapes {
    min: BlockPos,
    side: i32,
    /// Per block: [`Shapes::UNKNOWN`], [`Shapes::EMPTY`] or the state.
    states: Vec<u16>,
}

impl Shapes {
    const UNKNOWN: u16 = u16::MAX;
    /// A block without collision shape.
    const EMPTY: u16 = u16::MAX - 1;
    /// Cubes up to this side are used; rays outside read the level.
    const MAX_SIDE: i32 = 48;

    /// The cube around `center` that holds the rays of the entities `radius` reaches.
    fn new(center: Vec3, radius: f32, mut states: Vec<u16>) -> Self {
        // Entities within twice the radius, plus their boxes.
        let reach = (f64::from(radius) * 2.0 + 3.0).ceil();
        let fits = reach.is_finite()
            && reach * 2.0 + 1.0 <= f64::from(Self::MAX_SIDE)
            && center.x.abs() < 1.0e9
            && center.y.abs() < 1.0e9
            && center.z.abs() < 1.0e9;
        let (reach, side) = if fits {
            (reach as i32, reach as i32 * 2 + 1)
        } else {
            (0, 0)
        };
        states.clear();
        states.resize((side * side * side) as usize, Self::UNKNOWN);
        Shapes {
            min: BlockPos::containing(center.x, center.y, center.z).offset(-reach, -reach, -reach),
            side,
            states,
        }
    }

    /// [`shape_clips`] of the block at `pos`; blocks without a collision shape are marked
    /// once and skipped.
    #[inline(always)]
    fn clips(&mut self, level: &Level, pos: BlockPos, from: Vec3, to: Vec3, bottom: f64) -> bool {
        let (x, y, z) = (
            (pos.x - self.min.x) as u32,
            (pos.y - self.min.y) as u32,
            (pos.z - self.min.z) as u32,
        );
        let side = self.side as u32;
        if x < side && y < side && z < side {
            let cell = ((y * side + z) * side + x) as usize;
            match self.states[cell] {
                Self::EMPTY => return false,
                Self::UNKNOWN => {}
                state => return shape_clips(BlockState(state), pos, from, to, bottom),
            }
            return self.learn(level, cell, pos, from, to, bottom);
        }
        shape_clips(level.block(pos), pos, from, to, bottom)
    }

    /// [`Shapes::clips`] of a block not read yet.
    #[cold]
    #[inline(never)]
    fn learn(
        &mut self,
        level: &Level,
        cell: usize,
        pos: BlockPos,
        from: Vec3,
        to: Vec3,
        bottom: f64,
    ) -> bool {
        let state = level.block(pos);
        if state.collision_shape().is_empty() {
            self.states[cell] = Self::EMPTY;
            return false;
        }
        self.states[cell] = state.0;
        shape_clips(state, pos, from, to, bottom)
    }
}

impl ExplosionHurt {
    /// `EnderDragonPart.hurtServer`: a hit through a part lands on that part of the dragon.
    pub fn aim(&self, ents: &mut crate::state::Entities) {
        if let Some(i) = self.part
            && let Some(s) = ents.mob_mut(self.target).and_then(|m| m.boss.dragon_mut())
        {
            s.hit_part = Some(i);
        }
    }

    /// `shouldAffectBlocklikeEntities`.
    pub fn affects_blocklike(&self, mob_griefing: bool) -> bool {
        if mob_griefing {
            !self.wind
        } else {
            self.blocklike
        }
    }
}

impl Level {
    /// `ServerLevel.explode(source, ..., x, y, z, radius, fire = false, interaction)` with the
    /// default particles and sound. `source` is the exploding entity (already removed or not),
    /// `indirect` the entity that caused it (`getIndirectSourceEntity`). Returns the number of
    /// blocks blown up.
    pub fn explode(
        &mut self,
        source: Option<EntityId>,
        indirect: Option<EntityId>,
        center: Vec3,
        radius: f32,
        interaction: BlockInteraction,
    ) -> usize {
        self.explode_with(
            source,
            indirect,
            center,
            radius,
            interaction,
            ExplosionStyle::default(),
        )
    }

    /// [`Self::explode`] with a damage calculator and client style (wind charges: no damage,
    /// more knockback, gusts).
    pub fn explode_with(
        &mut self,
        source: Option<EntityId>,
        indirect: Option<EntityId>,
        center: Vec3,
        radius: f32,
        interaction: BlockInteraction,
        style: ExplosionStyle,
    ) -> usize {
        self.explode_full(source, indirect, center, radius, interaction, style, None)
    }

    /// [`Self::explode_with`] of an enchantment's `explode` effect with its immune blocks,
    /// particles and sound.
    pub fn explode_custom(
        &mut self,
        source: Option<EntityId>,
        center: Vec3,
        radius: f32,
        interaction: BlockInteraction,
        style: ExplosionStyle,
        custom: CustomExplosion,
    ) -> usize {
        self.custom_explosion = Some(custom);
        let count = self.explode_full(source, None, center, radius, interaction, style, None);
        self.custom_explosion = None;
        count
    }

    /// [`Self::explode_with`] of a block without a source entity (a bed or respawn anchor):
    /// `block` is the exploding block and its state before it went, for the plugins.
    pub fn explode_block(
        &mut self,
        block: (BlockPos, BlockState),
        center: Vec3,
        radius: f32,
        interaction: BlockInteraction,
        style: ExplosionStyle,
    ) -> usize {
        self.explode_full(None, None, center, radius, interaction, style, Some(block))
    }

    #[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
    fn explode_full(
        &mut self,
        source: Option<EntityId>,
        indirect: Option<EntityId>,
        center: Vec3,
        radius: f32,
        interaction: BlockInteraction,
        style: ExplosionStyle,
        block: Option<(BlockPos, BlockState)>,
    ) -> usize {
        // The blocks of an earlier explosion nobody applied the damage of.
        self.finish_explosion();
        let (mut radius, mut interaction, mut style) = (radius, interaction, style);
        let mut planned = None;
        if let Some(hooks) = self.hooks_for(crate::hooks::EventKind::EntityExplode) {
            // Bukkit's `EntityExplodeEvent` names the blocks: they are known before the event.
            let mut targets = self.exploded_positions(center, radius, style.resistance);
            let Some((r, i, fire, kept)) = self.explode_event(
                &*hooks,
                source,
                center,
                radius,
                interaction,
                &style,
                block,
                &targets,
            ) else {
                return 0;
            };
            if r.to_bits() != radius.to_bits() {
                targets = self.exploded_positions(center, r, style.resistance);
            }
            if let Some(kept) = kept {
                targets.retain(|p| kept.contains(p) || self.block(*p).is_air());
            }
            (radius, interaction, style.fire) = (r, i, fire);
            planned = Some(targets);
        }
        let context = super::game_event::GameEventContext::of(source);
        self.game_event(super::game_event::events().explode, center, context);
        let targets = match planned {
            Some(targets) => targets,
            None => self.exploded_positions(center, radius, style.resistance),
        };
        let destroys = matches!(
            interaction,
            BlockInteraction::Destroy | BlockInteraction::DestroyWithDecay
        );
        let queued = self.output.explosion_hurts.len();
        let hit_players = self.hurt_entities(source, indirect, center, radius, style, destroys);
        let count = targets.len();
        self.output.explosions.push(ExplosionEvent {
            center,
            radius,
            block_count: i32::try_from(count).unwrap_or(i32::MAX),
            small: radius < 2.0 || interaction == BlockInteraction::Keep,
            hit_players,
            wind_sound: style.wind_sound,
            look: self.custom_explosion.as_ref().map(|c| c.look.clone()),
        });
        self.output.order.push(super::EventKind::Explosion);
        self.pending_blast = Some(PendingBlast {
            targets,
            source,
            indirect,
            interaction,
            radius,
            center,
            fire: style.fire,
            source_leaves: false,
        });
        // `hurtEntities` comes before `interactWithBlocks`: the blocks wait for the damage.
        if self.output.explosion_hurts.len() == queued {
            self.finish_explosion();
        }
        count
    }

    /// The plugins' explosion event (`crate::hooks::EventKind::EntityExplode`): `None` when a
    /// plugin cancelled it, else the radius, block interaction and fire it may have changed,
    /// and the blocks it left to blow up when it changed the list (`targets` without air).
    #[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
    fn explode_event(
        &self,
        hooks: &dyn crate::hooks::GameHooks,
        source: Option<EntityId>,
        center: Vec3,
        radius: f32,
        interaction: BlockInteraction,
        style: &ExplosionStyle,
        block: Option<(BlockPos, BlockState)>,
        targets: &[BlockPos],
    ) -> Option<(f32, BlockInteraction, bool, Option<FxHashSet<BlockPos>>)> {
        use crate::hooks::codes::explode_flag;
        let destroys = matches!(
            interaction,
            BlockInteraction::Destroy | BlockInteraction::DestroyWithDecay
        );
        let mut flags = 0;
        if destroys {
            flags |= explode_flag::BREAK_BLOCKS;
        }
        if style.fire {
            flags |= explode_flag::FIRE;
        }
        let entity = source.and_then(|s| self.entities.store.get(s));
        let mut ev = crate::hooks::Event {
            entity: entity
                .as_ref()
                .map_or(0, hybrid_world::entity::EntityRef::uuid),
            entity_type: entity
                .as_ref()
                .map_or_else(String::new, |e| e.kind().name().to_owned()),
            pos: block.map_or(BlockPos::containing(center.x, center.y, center.z), |b| b.0),
            state: block.map(|b| b.1),
            to: crate::hooks::Place::at(center),
            amount: f64::from(radius),
            flags,
            text: crate::hooks::positions_text(
                targets.iter().filter(|p| !self.block(**p).is_air()),
            ),
            ..crate::hooks::Event::new(crate::hooks::EventKind::EntityExplode)
        };
        hooks.event(crate::hooks::HookWorld::of(self), &mut ev);
        if ev.cancelled {
            return None;
        }
        let kept = ev
            .text_out
            .as_ref()
            .map(|t| crate::hooks::parse_positions(t.as_str()).collect());
        let radius = if ev.amount.is_finite() {
            ev.amount.clamp(0.0, crate::hooks::MAX_EXPLOSION_RADIUS) as f32
        } else {
            radius
        };
        let breaks = ev.flags & explode_flag::BREAK_BLOCKS != 0;
        let interaction = match (destroys, breaks) {
            (true, false) => BlockInteraction::Keep,
            (false, true) => BlockInteraction::Destroy,
            _ => interaction,
        };
        Some((
            radius,
            interaction,
            ev.flags & explode_flag::FIRE != 0,
            kept,
        ))
    }

    /// The block phase of the last explosion (`interactWithBlocks`, `createFire`), once the
    /// entities it hit took their damage. Does nothing when no explosion waits.
    pub fn finish_explosion(&mut self) {
        let Some(mut blast) = self.pending_blast.take() else {
            return;
        };
        if blast.interaction != BlockInteraction::Keep {
            // Nothing moves while the blocks break: one batch for the navigating mobs.
            self.block_batch(|level| {
                level.interact_with_blocks(
                    &mut blast.targets,
                    blast.source,
                    blast.indirect,
                    blast.interaction,
                    blast.radius,
                    blast.center,
                );
            });
        }
        if blast.fire {
            self.create_fire(&blast.targets);
        }
        if blast.source_leaves
            && let Some(source) = blast.source
        {
            self.despawn_for(source, crate::gameplay_actions::remove_cause::EXPLODE);
        }
    }

    /// Takes the entity `id` out of the level after it exploded: at once, or with
    /// [`Self::finish_explosion`] while the damage of its explosion waits, so the plugins'
    /// damage events still find what hit.
    pub(crate) fn despawn_exploded(&mut self, id: EntityId) {
        match &mut self.pending_blast {
            Some(blast) if blast.source == Some(id) => blast.source_leaves = true,
            _ => self.despawn_for(id, crate::gameplay_actions::remove_cause::EXPLODE),
        }
    }

    /// `calculateExplodedPositions`: the blocks the rays reach, in the iteration order of
    /// Vanilla's `HashSet<BlockPos>`.
    fn exploded_positions(
        &mut self,
        center: Vec3,
        radius: f32,
        override_resistance: BlockResistance,
    ) -> Vec<BlockPos> {
        let mut positions = Vec::new();
        match Cube::geometry(center, radius, override_resistance) {
            Some((min, side)) => {
                let buffers = std::mem::take(&mut self.explosion_scratch.cube);
                let mut cube = Cube::new(min, side, buffers);
                self.cube_rays(
                    &mut cube,
                    center,
                    radius,
                    override_resistance,
                    &mut positions,
                );
                self.explosion_scratch.cube = cube.finish();
            }
            None => self.set_rays(center, radius, override_resistance, &mut positions),
        }
        java_hash_set_order(&mut positions);
        positions
    }

    /// The rays of [`Self::exploded_positions`] with the reached blocks and their losses in a
    /// [`Cube`] around the centre.
    fn cube_rays(
        &mut self,
        cube: &mut Cube,
        center: Vec3,
        radius: f32,
        override_resistance: BlockResistance,
        positions: &mut Vec<BlockPos>,
    ) {
        let step = f64::from(0.3_f32);
        if !(center.x.abs() < 1.0e9 && center.y.abs() < 1.0e9 && center.z.abs() < 1.0e9) {
            let (min, side) = (cube.min, cube.side);
            let max = min.offset(side - 1, side - 1, side - 1);
            // Rays only leave the world through the cube's sides.
            let checked = !(self.in_height(min.y)
                && self.in_height(max.y)
                && in_world_bounds_horizontal(min)
                && in_world_bounds_horizontal(max));
            for &(xd, yd, zd) in ray_directions() {
                let mut power = radius * (0.7 + self.random.next_float() * 0.6);
                let (mut xp, mut yp, mut zp) = (center.x, center.y, center.z);
                while power > 0.0 {
                    let pos = BlockPos::containing(xp, yp, zp);
                    if checked && (!self.in_height(pos.y) || !in_world_bounds_horizontal(pos)) {
                        break;
                    }
                    cube.ray_step(self, pos, override_resistance, &mut power, positions);
                    xp += xd * step;
                    yp += yd * step;
                    zp += zd * step;
                    power -= 0.225_000_01;
                }
            }
            return;
        }
        // The fast path, for points small enough for `small_floor`. The rays read no random,
        // so their powers are drawn first, in the same order.
        let mut powers = std::mem::take(&mut cube.buffers.powers);
        powers.clear();
        powers.extend(
            ray_directions()
                .iter()
                .map(|_| radius * (0.7 + self.random.next_float() * 0.6)),
        );
        cube.fast_rays(self, center, &powers, &override_resistance, positions);
        cube.buffers.powers = powers;
    }

    /// The rays of [`Self::exploded_positions`] with a hash set of the reached blocks (large
    /// radii and rail protection).
    fn set_rays(
        &mut self,
        center: Vec3,
        radius: f32,
        override_resistance: BlockResistance,
        positions: &mut Vec<BlockPos>,
    ) {
        let mut seen = FxHashSet::default();
        let step = f64::from(0.3_f32);
        for &(xd, yd, zd) in ray_directions() {
            let mut power = radius * (0.7 + self.random.next_float() * 0.6);
            let (mut xp, mut yp, mut zp) = (center.x, center.y, center.z);
            while power > 0.0 {
                let pos = BlockPos::containing(xp, yp, zp);
                if !self.in_height(pos.y) || !in_world_bounds_horizontal(pos) {
                    break;
                }
                let (loss, rail_protected) = self.ray_loss(pos, override_resistance);
                if let Some(loss) = loss {
                    power -= loss;
                }
                if power > 0.0 && !rail_protected && seen.insert(pos) {
                    positions.push(pos);
                }
                xp += xd * step;
                yp += yd * step;
                zp += zd * step;
                power -= 0.225_000_01;
            }
        }
    }

    /// What a ray loses in the block at `pos` (`None`: nothing, for air without fluid) and
    /// whether the block is rail protected (`ExplosionDamageCalculator`).
    fn ray_loss(&self, pos: BlockPos, override_resistance: BlockResistance) -> (Option<f32>, bool) {
        let state = self.block(pos);
        let fluid = state.fluid_state();
        // `ExplosionDamageCalculator.getBlockExplosionResistance`.
        let rail_protected = override_resistance == BlockResistance::TntMinecart
            && (crate::block::is_rail(state.block())
                || crate::block::is_rail(self.block(pos.offset(0, 1, 0)).block()))
            || override_resistance == BlockResistance::UsedPortal
                && state.block() == hybrid_data::block::ids::NETHER_PORTAL;
        let loss = if override_resistance == BlockResistance::Immune {
            self.custom_explosion
                .as_ref()
                .is_some_and(|c| c.immune.binary_search(&state.block().0).is_ok())
                .then_some((3_600_000.0 + 0.3) * 0.3)
        } else if override_resistance == BlockResistance::WindCharge {
            // `SimpleExplosionDamageCalculator` with immune blocks: only those resist,
            // everything else lets the ray through.
            crate::block::block_tags()
                .blocks_wind_charge_explosions
                .contains(state)
                .then_some((3_600_000.0 + 0.3) * 0.3)
        } else if override_resistance == BlockResistance::WaterAt(pos) {
            let water = hybrid_data::block::ids::WATER.default_state();
            Some((water.block().info().blast_resistance + 0.3) * 0.3)
        } else if !(state.is_air() && fluid.is_empty()) {
            let mut resistance = if rail_protected {
                0.0
            } else {
                state
                    .block()
                    .info()
                    .blast_resistance
                    .max(fluid.info().explosion_resistance)
            };
            if override_resistance == BlockResistance::DangerousWitherSkull {
                resistance = Game::skull_block_resistance(true, state, resistance);
            }
            Some((resistance + 0.3) * 0.3)
        } else {
            None
        };
        (loss, rail_protected)
    }

    /// `interactWithBlocks`: the blocks in random order, then their drops.
    fn interact_with_blocks(
        &mut self,
        targets: &mut [BlockPos],
        source: Option<EntityId>,
        indirect: Option<EntityId>,
        interaction: BlockInteraction,
        radius: f32,
        center: Vec3,
    ) {
        // `Util.shuffle(targetBlocks, level.random)`.
        for i in (2..=targets.len()).rev() {
            let swap = self.random.next_int_bounded(i as i32) as usize;
            targets.swap(i - 1, swap);
        }
        // `StackCollector`s: the drops merged into stacks of up to 16 (`addOrAppendStack`).
        let mut stacks: Vec<(BlockPos, crate::item::ItemStack)> = Vec::new();
        let mut loot = Vec::new();
        let decay = (interaction == BlockInteraction::DestroyWithDecay).then_some(radius);
        let trigger =
            interaction == BlockInteraction::TriggerBlock && self.can_trigger_blocks(source);
        for &pos in targets.iter() {
            // `Block.onExplosionHit`.
            let state = self.block(pos);
            if trigger {
                self.trigger_block(state, pos);
            }
            let hive = crate::block::beehive::is_beehive(state.block());
            if state.is_air() || interaction == BlockInteraction::TriggerBlock {
                // `BeehiveBlock.onExplosionHit` angers the bees around in any explosion.
                if hive {
                    crate::block::beehive::anger_nearby_bees(self, pos);
                }
                continue;
            }
            if state.is(ids::CREAKING_HEART) {
                crate::block::creaking_heart::on_explosion_hit(
                    self, pos, state, source, indirect, center,
                );
            }
            // `dropFromExplosion`: everything but TNT; the loot is rolled block by block.
            if !state.is(ids::TNT) {
                if hive {
                    crate::block::beehive::exploded(self, pos, state, source);
                }
                loot.clear();
                // `spawnAfterBreak` with experience only for a player's explosion.
                let by_player = indirect.is_some_and(|i| self.entities.player(i).is_some());
                crate::block::break_hooks::spawn_after_break(
                    self,
                    state,
                    pos,
                    &crate::item::ItemStack::EMPTY,
                    by_player,
                );
                drops::explosion_loot(self, pos, state, decay, source, &mut loot);
                // `addOrAppendStack`: an empty stack only starts a collector when there is none.
                'stacks: for mut stack in loot.drain(..) {
                    for (_, collected) in &mut stacks {
                        if Game::are_mergable(collected, &stack) {
                            *collected = Game::merge_stacks_max(collected, &mut stack, 16);
                        }
                        if stack.is_empty() {
                            continue 'stacks;
                        }
                    }
                    stacks.push((pos, stack));
                }
            }
            self.set_block(pos, BlockState::AIR, update::ALL);
            // `wasExploded`.
            if state.is(ids::TNT) {
                tnt::was_exploded(self, pos, indirect);
            }
            if hive {
                crate::block::beehive::anger_nearby_bees(self, pos);
            }
        }
        // `Block.popResource` of the merged stacks (it draws the positions even without
        // `block_drops`).
        for (pos, stack) in stacks {
            drops::pop_resource(self, pos, stack);
        }
    }

    /// `canTriggerBlocks`: a breeze's wind charge only with `mobGriefing`.
    fn can_trigger_blocks(&self, source: Option<EntityId>) -> bool {
        let breeze = source
            .and_then(|s| self.entities.store.get(s))
            .is_some_and(|e| e.kind() == entity_ids::BREEZE_WIND_CHARGE);
        !breeze || self.settings.mob_griefing
    }

    /// The `onExplosionHit` overrides of the blocks a triggering explosion reaches.
    fn trigger_block(&mut self, state: BlockState, pos: BlockPos) {
        use crate::block::redstone;
        match state.block().info().kind {
            BlockKind::DoorBlock | BlockKind::WeatheringCopperDoorBlock => {
                redstone::door_explosion_hit(self, state, pos);
            }
            BlockKind::TrapDoorBlock | BlockKind::WeatheringCopperTrapDoorBlock => {
                redstone::trapdoor_explosion_hit(self, state, pos);
            }
            BlockKind::FenceGateBlock => redstone::fence_gate_explosion_hit(self, state, pos),
            BlockKind::ButtonBlock => redstone::button_explosion_hit(self, state, pos),
            BlockKind::LeverBlock => redstone::lever_pull(self, state, pos),
            BlockKind::BellBlock => {
                crate::block::bell::attempt_to_ring(self, None, pos, None);
            }
            BlockKind::CandleBlock | BlockKind::CandleCakeBlock if state.flag(LIT) => {
                // `AbstractCandleBlock.extinguish(null, ...)`; the smoke is the client's.
                self.set_block(pos, state.set(LIT, false), update::ALL | update::IMMEDIATE);
                let sound = crate::block::sound_id("block.candle.extinguish");
                self.play_block_sound(None, pos, sound, crate::output::SOUND_BLOCKS, 1.0, 1.0);
                let event = super::game_event::events().block_change;
                self.game_event_at(None, event, pos);
            }
            _ => {}
        }
    }

    /// `createFire`: a third of the blown up air positions above solid blocks catch fire.
    fn create_fire(&mut self, targets: &[BlockPos]) {
        for &pos in targets {
            if self.random.next_int_bounded(3) == 0
                && self.block(pos).is_air()
                && hybrid_block::is_solid_render(self.block(pos.offset(0, -1, 0)))
            {
                let fire = crate::block::place::fire_state(self.game_data(), &*self, pos);
                self.set_block_and_update(pos, fire);
            }
        }
    }
}

/// The ray directions of `calculateExplodedPositions` (the 16 × 16 × 16 grid's surface), in
/// Vanilla's order: float arithmetic, widened to double, normalised.
fn ray_directions() -> &'static [(f64, f64, f64)] {
    static RAYS: std::sync::OnceLock<Vec<(f64, f64, f64)>> = std::sync::OnceLock::new();
    RAYS.get_or_init(|| {
        let mut rays = Vec::with_capacity(1352);
        for xx in 0..16 {
            for yy in 0..16 {
                for zz in 0..16 {
                    if !(xx == 0 || xx == 15 || yy == 0 || yy == 15 || zz == 0 || zz == 15) {
                        continue;
                    }
                    let xd = f64::from(xx as f32 / 15.0 * 2.0 - 1.0);
                    let yd = f64::from(yy as f32 / 15.0 * 2.0 - 1.0);
                    let zd = f64::from(zz as f32 / 15.0 * 2.0 - 1.0);
                    let d = (xd * xd + yd * yd + zd * zd).sqrt();
                    rays.push((xd / d, yd / d, zd / d));
                }
            }
        }
        rays
    })
}

/// The blocks an explosion's rays can reach (rays cross the blocks near the centre many
/// times): which of them a ray reached and what a ray loses in each, looked up once.
struct Cube {
    min: BlockPos,
    side: i32,
    /// `side³`.
    cells: usize,
    buffers: CubeBuffers,
    /// Reached positions outside the cube (cannot happen; kept for safety).
    outside: FxHashSet<BlockPos>,
}

impl Cube {
    /// Cubes up to this side are used.
    const MAX_SIDE: i32 = 64;
    const UNKNOWN: f32 = f32::NEG_INFINITY;

    /// The cube's corner and side around `center`; `None` for radii too large for one and for
    /// rail and portal protection (a block's loss depends on the one above it there, and it hides
    /// blocks).
    fn geometry(
        center: Vec3,
        radius: f32,
        override_resistance: BlockResistance,
    ) -> Option<(BlockPos, i32)> {
        if matches!(
            override_resistance,
            BlockResistance::TntMinecart | BlockResistance::UsedPortal
        ) {
            return None;
        }
        // The longest ray: power `radius * 1.3`, 0.225 per 0.3-block step, plus the block
        // around the start and rounding.
        let reach = f64::from(radius).max(0.0) * 1.3 / 0.225 * 0.3 + 2.0;
        if !(reach.is_finite() && reach * 2.0 + 1.0 <= f64::from(Self::MAX_SIDE)) {
            return None;
        }
        let reach = reach.ceil() as i32;
        let min = BlockPos::containing(center.x, center.y, center.z).offset(-reach, -reach, -reach);
        Some((min, reach * 2 + 1))
    }

    fn new(min: BlockPos, side: i32, mut buffers: CubeBuffers) -> Self {
        let cells = (side * side * side) as usize;
        if buffers.losses.len() < cells {
            buffers.losses.resize(cells, Self::UNKNOWN);
        }
        if buffers.reached.len() < cells {
            buffers.reached.resize(cells, false);
        }
        Self {
            min,
            side,
            cells,
            buffers,
            outside: FxHashSet::default(),
        }
    }

    /// The buffers back, cleared.
    fn finish(mut self) -> CubeBuffers {
        let b = &mut self.buffers;
        b.reached[..self.cells].fill(false);
        for &cell in &b.known {
            b.losses[cell as usize] = Self::UNKNOWN;
        }
        b.known.clear();
        self.buffers
    }

    /// The cell of `pos`, `None` outside the cube.
    #[inline]
    fn cell(&self, pos: BlockPos) -> Option<usize> {
        let (x, y, z) = (pos.x - self.min.x, pos.y - self.min.y, pos.z - self.min.z);
        let side = self.side;
        if (x | y | z) < 0 || x >= side || y >= side || z >= side {
            return None;
        }
        Some(((y * side + z) * side + x) as usize)
    }

    /// The rays from `center` with `powers`, stepped (the fast path of [`Level::cube_rays`]).
    /// Blocks outside the world lose everything ([`learn_loss`]). Kept out of line: inlined
    /// into [`Level::exploded_positions`] its loop takes about a quarter more instructions
    /// (callgrind, `tnt_chain_bench`).
    #[inline(never)]
    fn fast_rays(
        &mut self,
        level: &Level,
        center: Vec3,
        powers: &[f32],
        override_resistance: &BlockResistance,
        positions: &mut Vec<BlockPos>,
    ) {
        let (min, side) = (self.min, self.side);
        let b = &mut self.buffers;
        let losses = &mut b.losses[..self.cells];
        let reached = &mut b.reached[..losses.len()];
        let known = &mut b.known;
        // The step `xd * 0.3F` is the same product every step, so it is taken once.
        let step = f64::from(0.3_f32);
        for (&(xd, yd, zd), &power) in ray_directions().iter().zip(powers) {
            let mut power = power;
            let (dx, dy, dz) = (xd * step, yd * step, zd * step);
            let (mut xp, mut yp, mut zp) = (center.x, center.y, center.z);
            while power > 0.0 {
                let (x, y, z) = (small_floor(xp), small_floor(yp), small_floor(zp));
                // The cube holds every ray, so the local coordinates are inside it.
                let cell = (x - min.x) + ((z - min.z) + (y - min.y) * side) * side;
                let c = cell as usize;
                let pos = BlockPos::new(x, y, z);
                if let Some(&loss) = losses.get(c) {
                    let loss = if loss == Self::UNKNOWN {
                        let loss = learn_loss(level, pos, override_resistance);
                        losses[c] = loss;
                        known.push(c as u32);
                        loss
                    } else {
                        loss
                    };
                    // Air loses nothing (`power - 0.0` is `power`); a block outside the world
                    // takes all power, so the ray reaches nothing more and ends.
                    power -= loss;
                    if power > 0.0 && !reached[c] {
                        reached[c] = true;
                        positions.push(pos);
                    }
                } else {
                    outside_step(
                        level,
                        pos,
                        *override_resistance,
                        &mut power,
                        &mut self.outside,
                        positions,
                    );
                }
                xp += dx;
                yp += dy;
                zp += dz;
                power -= 0.225_000_01;
            }
        }
    }

    /// A ray step in the block at `pos` (inside the cube or not): its loss, and the block when
    /// the ray still has power.
    fn ray_step(
        &mut self,
        level: &Level,
        pos: BlockPos,
        override_resistance: BlockResistance,
        power: &mut f32,
        positions: &mut Vec<BlockPos>,
    ) {
        let Some(cell) = self.cell(pos) else {
            outside_step(
                level,
                pos,
                override_resistance,
                power,
                &mut self.outside,
                positions,
            );
            return;
        };
        let b = &mut self.buffers;
        let mut loss = b.losses[cell];
        if loss == Self::UNKNOWN {
            loss = learn_loss(level, pos, &override_resistance);
            b.losses[cell] = loss;
            b.known.push(cell as u32);
        }
        *power -= loss;
        if *power > 0.0 && !b.reached[cell] {
            b.reached[cell] = true;
            positions.push(pos);
        }
    }
}

/// What a ray loses in the block at `pos` (0 for nothing): everything outside the world
/// (`isInWorldBounds`), where Vanilla ends the ray before the block counts.
#[cold]
#[inline(never)]
fn learn_loss(level: &Level, pos: BlockPos, override_resistance: &BlockResistance) -> f32 {
    if level.in_height(pos.y) && in_world_bounds_horizontal(pos) {
        level.ray_loss(pos, *override_resistance).0.unwrap_or(0.0)
    } else {
        f32::INFINITY
    }
}

/// A ray step in a block outside the explosion's [`Cube`] (the cube holds every ray, so this
/// cannot happen): as without a cube.
#[cold]
#[inline(never)]
fn outside_step(
    level: &Level,
    pos: BlockPos,
    override_resistance: BlockResistance,
    power: &mut f32,
    outside: &mut FxHashSet<BlockPos>,
    positions: &mut Vec<BlockPos>,
) {
    if !(level.in_height(pos.y) && in_world_bounds_horizontal(pos)) {
        // `isInWorldBounds` ends the ray.
        *power = f32::NEG_INFINITY;
        return;
    }
    if let (Some(loss), _) = level.ray_loss(pos, override_resistance) {
        *power -= loss;
    }
    if *power > 0.0 && outside.insert(pos) {
        positions.push(pos);
    }
}

/// `Mth.floor(x)` for `|x| < 2^31`: the nearest integer from the mantissa of `x + 1.5 * 2^52`
/// (round to nearest), one less if that is above `x`. Exact, with no saturating conversion.
#[inline(always)]
fn small_floor(x: f64) -> i32 {
    const MAGIC: f64 = 6_755_399_441_055_744.0;
    let r = x + MAGIC;
    let i = r.to_bits() as u32 as i32;
    i - i32::from(r - MAGIC > x)
}

/// `Level.isInWorldBoundsHorizontal(pos)`.
fn in_world_bounds_horizontal(pos: BlockPos) -> bool {
    pos.x >= -30_000_000 && pos.z >= -30_000_000 && pos.x < 30_000_000 && pos.z < 30_000_000
}

/// Orders unique positions, given in insertion order, as Java's `HashSet<BlockPos>` iterates
/// them: by bucket of the final table (`Vec3i.hashCode`, spread by `HashMap.hash`), insertion
/// order within a bucket. Buckets of eight or more entries, which Java turns into trees, do not
/// occur for the positions of one explosion.
fn java_hash_set_order(positions: &mut [BlockPos]) {
    let mut capacity: usize = 16;
    while positions.len() * 4 > capacity * 3 {
        capacity *= 2;
    }
    let mask = capacity - 1;
    // Bucket, then insertion order: a counting sort by bucket keeps insertion order.
    let buckets: Vec<u32> = positions
        .iter()
        .map(|pos| {
            let h = pos
                .y
                .wrapping_add(pos.z.wrapping_mul(31))
                .wrapping_mul(31)
                .wrapping_add(pos.x);
            let spread = h ^ ((h as u32) >> 16) as i32;
            (spread as u32 as usize & mask) as u32
        })
        .collect();
    let mut starts = vec![0u32; capacity + 1];
    for &b in &buckets {
        starts[b as usize + 1] += 1;
    }
    for i in 1..starts.len() {
        starts[i] += starts[i - 1];
    }
    let unordered = positions.to_vec();
    for (pos, b) in unordered.into_iter().zip(buckets) {
        let slot = &mut starts[b as usize];
        positions[*slot as usize] = pos;
        *slot += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposure_uses_the_targets_feet_even_for_cached_scaffolding() {
        let mut level = crate::level::tests::flat_level();
        let pos = BlockPos::new(6, 0, 8);
        level.set_block(pos, ids::SCAFFOLDING.default_state(), update::CLIENTS);
        let from = Vec3::new(6.5, 1.5, 8.5);
        let to = Vec3::new(6.5, 0.5, 8.5);
        let mut shapes = Shapes::new(to, 2.0, Vec::new());
        assert!(!shapes.clips(&level, pos, from, to, 0.0));
        assert!(shapes.clips(&level, pos, from, to, 1.0));
    }

    /// The cube's rays blow up the same blocks in the same order with the same random calls as the plain rays, also where rays leave
    /// the world at the bottom and the top.
    #[test]
    fn cube_rays_match_plain_rays() {
        let mut level = crate::level::tests::flat_level();
        let blocks = [
            ids::OBSIDIAN,
            ids::STONE,
            ids::WATER,
            ids::OAK_PLANKS,
            ids::TNT,
        ];
        for x in 0..16 {
            for z in 0..16 {
                let block = blocks[((x * 7 + z * 3) % 5) as usize];
                let y = -60 + (x + z) % 4;
                level.set_block(
                    BlockPos::new(x, y, z),
                    block.default_state(),
                    update::CLIENTS,
                );
            }
        }
        // A hole through the bedrock: rays below the world.
        for y in -64..-56 {
            level.set_block(BlockPos::new(8, y, 8), BlockState::AIR, update::CLIENTS);
        }
        let bottom = Vec3::new(8.5, -63.2, 8.5);
        let centres = [
            bottom,
            bottom,
            bottom,
            Vec3::new(5.3, -59.7, 5.9),
            Vec3::new(8.1, 318.6, 8.9),
            Vec3::new(8.1, 318.6, 8.9),
            Vec3::new(8.1, 318.6, 8.9),
            Vec3::new(3.75, -58.0, 12.25),
        ];
        for radius in [4.0, 6.0, 1.5] {
            for centre in centres {
                let random = level.random.clone();
                let fast = level.exploded_positions(centre, radius, BlockResistance::Default);
                let after = std::mem::replace(&mut level.random, random);
                let mut plain = Vec::new();
                level.set_rays(centre, radius, BlockResistance::Default, &mut plain);
                java_hash_set_order(&mut plain);
                assert_eq!(fast, plain, "centre {centre:?}, radius {radius}");
                assert_eq!(level.random, after);
            }
        }
    }

    /// Two explosions at one centre in one tick: the first destroys the glass between the
    /// centre and a primed TNT, so the second one pushes the TNT with the exposure Vanilla
    /// computes without the glass, not the cached one of the first explosion.
    #[test]
    fn exposure_cache_sees_blocks_the_first_explosion_destroyed() {
        let push = |same_tick: bool| {
            let mut level = crate::level::tests::flat_level();
            let glass = BlockPos::new(6, 0, 8);
            level.set_block(glass, ids::GLASS.default_state(), update::CLIENTS);
            let tnt = tnt::spawn_primed(&mut level, Vec3::new(8.5, 0.0, 8.5), None, Some(|_| 80));
            if let Some(mut e) = level.entities.store.get_mut(tnt) {
                e.set_velocity(Vec3::ZERO);
            }
            let velocity = |level: &Level| level.entities.store.get(tnt).map(|e| e.velocity());
            let center = Vec3::new(4.5, 0.5, 8.5);
            level.explode(None, None, center, 4.0, BlockInteraction::Destroy);
            level.finish_explosion();
            let first = velocity(&level);
            assert!(
                level.block(glass).is_air(),
                "the first explosion destroys the glass"
            );
            if !same_tick {
                level.game_time += 1;
            }
            level.explode(None, None, center, 4.0, BlockInteraction::Keep);
            (first, velocity(&level))
        };
        let (first, vanilla) = push(false);
        assert_eq!(push(true).1, vanilla);
        // A reused exposure from behind the glass would push the TNT the same again.
        assert_ne!(vanilla, first.map(|v| v * 2.0));
    }

    /// An exploded TNT stays readable while the damage of its explosion waits, no longer.
    #[test]
    fn exploded_source_leaves_after_its_damage() {
        let mut level = crate::level::tests::flat_level();
        let mut tnt = || tnt::spawn_primed(&mut level, Vec3::new(8.5, 0.0, 8.5), None, None);
        let (source, other) = (tnt(), tnt());
        level.pending_blast = Some(PendingBlast {
            targets: Vec::new(),
            source: Some(source),
            indirect: None,
            interaction: BlockInteraction::Keep,
            radius: 4.0,
            center: Vec3::ZERO,
            fire: false,
            source_leaves: false,
        });
        level.despawn_exploded(source);
        level.despawn_exploded(other);
        assert!(level.entities.store.contains(source));
        assert!(!level.entities.store.contains(other));
        level.finish_explosion();
        assert!(!level.entities.store.contains(source));
    }

    #[test]
    fn hash_set_order_matches_java() {
        // Hashes 0, 1, 961 and 31 fall into buckets 0, 1, 1 and 15: Java iterates (0,0,0),
        // then (1,0,0) and (0,0,1) in insertion order, then (0,1,0).
        let mut positions = vec![
            BlockPos::new(0, 0, 0),
            BlockPos::new(1, 0, 0),
            BlockPos::new(0, 0, 1),
            BlockPos::new(0, 1, 0),
        ];
        java_hash_set_order(&mut positions);
        assert_eq!(
            positions,
            vec![
                BlockPos::new(0, 0, 0),
                BlockPos::new(1, 0, 0),
                BlockPos::new(0, 0, 1),
                BlockPos::new(0, 1, 0),
            ]
        );
    }
}
