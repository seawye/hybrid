//! Block cracks: the own dig as the Java server times it, and the digs of others.
//!
//! Bedrock draws a crack only from `level_event`s (start with a speed, speed update, stop), also
//! for the player's own dig, while Java leaves the own crack to the client and sends the stages
//! of other players' digs. The frontend keeps the Java blocks of the loaded chunks
//! ([`BlockView`], sections shared with the section cache) and times the own dig like the server
//! (`BlockState.getDestroyProgress`): the held tool, the mining attributes, the dig effects, water
//! at the eyes and the ground. Digs of others get their speed from the timing of their stages.

use hybrid_data::block::{BlockState, flags};
use rustc_hash::FxHashMap;

use super::Session;
use crate::chunk::{Container, JavaBlocks};
use crate::num::f32_of;
use crate::packets::{self as bp, id, level_event};
use hybrid_protocol::packets::play::clientbound::{self as pcb, GameMode};

/// Most chunks a view keeps (a view distance of 32 needs 65 x 65).
const MAX_CHUNKS: usize = 65 * 65;

/// Java's latency allowance: a stop from 70 % of the dig breaks at once (fast-break check).
const ACCEPTED: f32 = 0.7;

/// Ticks a break the server finishes later may take beyond its computed end before the client
/// gets the block back.
const LATE_GRACE: i32 = 40;

/// Crack speed of another player's dig until its second stage tells the real one: slow (30 s),
/// so the crack never runs ahead.
const UNKNOWN_RATE: i32 = 65_535 / 600;

/// The Java block sections of a chunk, lowest first.
type Sections = Box<[Option<JavaBlocks>]>;

/// Sections a view keeps unpacked: a dig reads one, the eyes two.
const OPEN: usize = 8;

/// The Java blocks of the chunks the client has, by chunk. Sections stay packed (shared with the
/// section cache and other views); the few last read or changed are unpacked, and a changed one
/// is packed again when it makes room.
#[derive(Debug, Default)]
pub(super) struct BlockView {
    chunks: FxHashMap<(i32, i32), Sections>,
    min_section: i32,
    /// Unpacked sections, least recently used first.
    open: Vec<Open>,
    scratch: Vec<u8>,
}

/// An unpacked section of a [`BlockView`].
#[derive(Debug)]
struct Open {
    chunk: (i32, i32),
    section: usize,
    blocks: Container,
    /// Changed since unpacked: its packed form is old.
    changed: bool,
}

impl BlockView {
    /// Forgets every chunk (another dimension).
    pub(super) fn clear(&mut self) {
        self.chunks = FxHashMap::default();
        self.open.clear();
    }

    /// The Java sections of a chunk, lowest first (at section `min_section`).
    pub(super) fn insert(
        &mut self,
        x: i32,
        z: i32,
        min_section: i32,
        sections: Vec<Option<JavaBlocks>>,
    ) {
        if self.min_section != min_section {
            self.clear();
            self.min_section = min_section;
        }
        if self.chunks.len() >= MAX_CHUNKS && !self.chunks.contains_key(&(x, z)) {
            self.clear();
        }
        self.open.retain(|o| o.chunk != (x, z));
        self.chunks.insert((x, z), sections.into_boxed_slice());
    }

    /// `forget_level_chunk`.
    pub(super) fn forget(&mut self, x: i32, z: i32) {
        self.open.retain(|o| o.chunk != (x, z));
        self.chunks.remove(&(x, z));
    }

    fn index(&self, pos: [i32; 3]) -> Option<((i32, i32), usize)> {
        let section = (pos[1] >> 4).checked_sub(self.min_section)?;
        Some(((pos[0] >> 4, pos[2] >> 4), usize::try_from(section).ok()?))
    }

    fn slot(&self, chunk: (i32, i32), section: usize) -> Option<&JavaBlocks> {
        self.chunks.get(&chunk)?.get(section)?.as_ref()
    }

    /// The unpacked section, now the most recently used one (the last).
    fn touch(&mut self, chunk: (i32, i32), section: usize) -> Option<usize> {
        let i = self
            .open
            .iter()
            .position(|o| o.chunk == chunk && o.section == section)?;
        let o = self.open.remove(i);
        self.open.push(o);
        self.open.len().checked_sub(1)
    }

    /// Unpacks a section as the most recently used one, packing the least recently used one
    /// away when the view is full.
    fn open(&mut self, chunk: (i32, i32), section: usize) -> Option<usize> {
        let packed = self.slot(chunk, section)?.clone();
        let mut blocks = Container::default();
        if self.open.len() >= OPEN {
            let old = self.open.remove(0);
            if old.changed
                && let Some(slot) = self
                    .chunks
                    .get_mut(&old.chunk)
                    .and_then(|s| s.get_mut(old.section))
            {
                *slot = Some(JavaBlocks::pack(&old.blocks, &mut self.scratch));
            }
            blocks = old.blocks;
        }
        if !packed.unpack_into(&mut blocks, &mut self.scratch) {
            return None;
        }
        self.open.push(Open {
            chunk,
            section,
            blocks,
            changed: false,
        });
        self.open.len().checked_sub(1)
    }

    /// The Java block state at `pos`, if its chunk is loaded.
    pub(super) fn get(&mut self, pos: [i32; 3]) -> Option<u32> {
        let (chunk, section) = self.index(pos)?;
        let i = if let Some(i) = self.touch(chunk, section) {
            i
        } else {
            if let JavaBlocks::Single(state) = self.slot(chunk, section)? {
                return Some(*state);
            }
            self.open(chunk, section)?
        };
        Some(self.open.get(i)?.blocks.block(pos[0], pos[1], pos[2]))
    }

    /// A block update.
    pub(super) fn set(&mut self, pos: [i32; 3], state: u32) {
        let Some((chunk, section)) = self.index(pos) else {
            return;
        };
        let i = if let Some(i) = self.touch(chunk, section) {
            i
        } else {
            match self.slot(chunk, section) {
                None => return,
                Some(JavaBlocks::Single(s)) if *s == state => return,
                Some(_) => {}
            }
            let Some(i) = self.open(chunk, section) else {
                return;
            };
            i
        };
        if let Some(o) = self.open.get_mut(i)
            && o.blocks.block(pos[0], pos[1], pos[2]) != state
        {
            o.blocks.set_block(pos[0], pos[1], pos[2], state);
            o.changed = true;
        }
    }
}

/// The own dig and what times it, and the cracks of others.
#[derive(Debug)]
pub(super) struct Mining {
    /// Auth inputs so far (client ticks).
    pub clock: i32,
    dig: Option<Dig>,
    /// Haste and Conduit Power amplifiers, Mining Fatigue amplifier.
    haste: Option<i32>,
    conduit: Option<i32>,
    fatigue: Option<i32>,
    /// `mining_efficiency`, `block_break_speed` and `submerged_mining_speed`.
    efficiency: f32,
    break_speed: f32,
    submerged: f32,
    pub on_ground: bool,
    /// Cracks of others by Java breaker id.
    others: FxHashMap<i32, Crack>,
}

impl Default for Mining {
    fn default() -> Self {
        Self {
            clock: 0,
            dig: None,
            haste: None,
            conduit: None,
            fatigue: None,
            efficiency: 0.0,
            break_speed: 1.0,
            submerged: 0.2,
            on_ground: true,
            others: FxHashMap::default(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Dig {
    pos: [i32; 3],
    /// Ticks since the start.
    ticks: i32,
}

/// Another player's crack: its last stage, when it came, the progress shown then and the
/// speed sent since.
#[derive(Debug, Clone, Copy)]
struct Crack {
    pos: [i32; 3],
    stage: u8,
    at: i32,
    shown: f32,
    rate: i32,
}

impl Crack {
    /// The progress the client shows at tick `clock`.
    fn shown_at(&self, clock: i32) -> f32 {
        let elapsed = clock.wrapping_sub(self.at).max(1);
        #[allow(
            clippy::cast_precision_loss,
            clippy::as_conversions,
            reason = "ticks and rates are small"
        )]
        let gained = self.rate as f32 * elapsed as f32 / 65_535.0;
        (self.shown + gained).clamp(0.0, 1.0)
    }
}

/// The crack speed of a progress per tick.
fn rate_of(progress: f32) -> i32 {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::as_conversions,
        reason = "clamped to 1..=65535 first"
    )]
    let rate = (progress * 65_535.0).ceil().clamp(1.0, 65_535.0) as i32;
    rate
}

/// `MobEffectUtil.hasDigSpeed` / `getDigSpeedAmplification` and the Mining Fatigue factor, as
/// the server applies them.
fn dig_effects(speed: f32, dig: Option<i32>, fatigue: Option<i32>) -> f32 {
    let mut speed = speed;
    if let Some(amplification) = dig {
        #[allow(
            clippy::cast_precision_loss,
            clippy::as_conversions,
            reason = "Java's primitive cast"
        )]
        let factor = 1.0 + (amplification as f32 + 1.0) * 0.2;
        speed *= factor;
    }
    if let Some(amplifier) = fatigue {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::as_conversions,
            reason = "Java's primitive cast"
        )]
        let scale = 0.3f64.powi(amplifier.saturating_add(1)) as f32;
        speed *= scale;
    }
    speed
}

/// The position of a crack event: the block's own coordinates, like Bedrock's server.
fn corner(pos: [i32; 3]) -> [f32; 3] {
    pos.map(|v| f32_of(f64::from(v)))
}

/// Whether a block state holds water (`FluidTags.WATER`).
fn water(state: u32) -> bool {
    let Ok(s) = u16::try_from(state) else {
        return false;
    };
    let s = BlockState(s);
    let f = s.fluid_state();
    s.is_valid()
        && !f.is_empty()
        && matches!(
            hybrid_data::registry::FLUID.name(f.info().fluid),
            Some("minecraft:water" | "minecraft:flowing_water")
        )
}

impl Session {
    /// `Player.getDestroySpeed` / `BlockState.getDestroyProgress`: the part of the block at
    /// `pos` the own player breaks per tick now; `None` if the block is unknown.
    fn dig_progress(&mut self, pos: [i32; 3]) -> Option<f32> {
        let state = BlockState(u16::try_from(self.blocks.get(pos)?).ok()?);
        if !state.is_valid() {
            return None;
        }
        let hardness = state.misc().destroy_speed;
        if hardness < 0.0 {
            return Some(0.0);
        }
        let in_water = self.eyes_in_water();
        let tools = self.enchantments.tags().tools();
        let slot = 36 + usize::from(self.inv.selected);
        let stack = self.inv.slots.get(slot).map(|s| &s.stack)?;
        let m = &self.mining;
        let mut speed = tools.destroy_speed(stack, state);
        if speed > 1.0 {
            speed += m.efficiency;
        }
        let dig = match (m.haste, m.conduit) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or(0).max(b.unwrap_or(0))),
        };
        speed = dig_effects(speed, dig, m.fatigue) * m.break_speed;
        if in_water {
            speed *= m.submerged;
        }
        if !m.on_ground {
            speed /= 5.0;
        }
        let correct =
            !state.has(flags::REQUIRES_CORRECT_TOOL) || tools.is_correct_for_drops(stack, state);
        let progress = if hardness == 0.0 {
            1.0
        } else {
            speed / hardness / if correct { 30.0 } else { 100.0 }
        };
        Some(progress)
    }

    /// `isEyeInFluid(WATER)`: the eyes (less a ninth) under the water surface of their block.
    fn eyes_in_water(&mut self) -> bool {
        let Some(w) = &self.world else {
            return false;
        };
        let eye = w.pos[1] + if w.sneaking { 1.27 } else { 1.62 } - 0.111_111_11;
        let pos = [
            crate::num::floor_i32(w.pos[0]),
            crate::num::floor_i32(eye),
            crate::num::floor_i32(w.pos[2]),
        ];
        let Some(state) = self.blocks.get(pos).filter(|&s| water(s)) else {
            return false;
        };
        let above = [pos[0], pos[1].saturating_add(1), pos[2]];
        let height = if self.blocks.get(above).is_some_and(water) {
            1.0
        } else {
            u16::try_from(state).map_or(0.0, |s| BlockState(s).fluid_state().info().own_height)
        };
        f64::from(pos[1]) + f64::from(height) > eye
    }

    /// Whether the own player's digs show a crack (survival and adventure).
    fn cracks_own(&self) -> bool {
        self.world
            .as_ref()
            .is_some_and(|w| matches!(w.game_mode, GameMode::Survival | GameMode::Adventure))
    }

    /// The own player starts digging the block at `pos` (after the Java start).
    pub(super) fn dig_started(&mut self, pos: [i32; 3]) {
        self.dig_stopped();
        if !self.cracks_own() {
            return;
        }
        let Some(progress) = self.dig_progress(pos) else {
            return;
        };
        // Instant breaks have no crack; neither have blocks that never break.
        if progress >= 1.0 || progress <= 0.0 {
            return;
        }
        let rate = rate_of(progress);
        self.send(
            id::LEVEL_EVENT,
            &bp::level_event(level_event::START_BLOCK_CRACKING, corner(pos), rate),
        );
        self.mining.dig = Some(Dig { pos, ticks: 0 });
    }

    /// The own dig ends (aborted, or another block).
    pub(super) fn dig_stopped(&mut self) {
        if let Some(d) = self.mining.dig.take() {
            self.send(
                id::LEVEL_EVENT,
                &bp::level_event(level_event::STOP_BLOCK_CRACKING, corner(d.pos), 0),
            );
        }
    }

    /// The client broke the block at `pos` (and the Java stop is sent): the ticks until the
    /// server finishes the break if it does so later (it took the stop before 70 % of the dig
    /// and keeps digging, `hasDelayedDestroy`).
    pub(super) fn dig_finished(&mut self, pos: [i32; 3]) -> Option<i32> {
        let dig = self.mining.dig.filter(|d| d.pos == pos);
        self.dig_stopped();
        let dig = dig?;
        let per_tick = self.dig_progress(pos).filter(|&p| p > 0.0)?;
        #[allow(
            clippy::cast_precision_loss,
            clippy::as_conversions,
            reason = "Java's primitive cast"
        )]
        let done = per_tick * (dig.ticks.saturating_add(1)) as f32;
        if done >= ACCEPTED {
            return None;
        }
        #[allow(
            clippy::cast_possible_truncation,
            clippy::as_conversions,
            reason = "clamped to a day of ticks"
        )]
        let left = ((1.0 - done) / per_tick).ceil().clamp(0.0, 24_000.0) as i32;
        Some(left.saturating_add(LATE_GRACE))
    }

    /// One client tick: the cracks go on; the own dig's speed follows effects, attributes, water,
    /// the ground and the held item.
    pub(super) fn mining_tick(&mut self) {
        self.mining.clock = self.mining.clock.wrapping_add(1);
        self.predictions_overdue();
        let others: Vec<_> = self
            .mining
            .others
            .values()
            .map(|c| (c.pos, c.rate))
            .collect();
        for (pos, rate) in others {
            self.send_crack_speed(pos, rate);
        }
        let Some(mut dig) = self.mining.dig else {
            return;
        };
        dig.ticks = dig.ticks.saturating_add(1);
        let progress = self.dig_progress(dig.pos).unwrap_or(0.0);
        if progress <= 0.0 {
            self.dig_stopped();
            return;
        }
        self.send_crack_speed(dig.pos, rate_of(progress));
        self.mining.dig = Some(dig);
    }

    /// The speed of a crack. Bedrock's server repeats it every tick of a dig.
    fn send_crack_speed(&mut self, pos: [i32; 3], rate: i32) {
        self.send(
            id::LEVEL_EVENT,
            &bp::level_event(level_event::UPDATE_BLOCK_CRACKING, corner(pos), rate),
        );
    }

    /// The own player's effects that change its dig speed (`None`: removed).
    pub(super) fn mining_effect(&mut self, name: &str, amplifier: Option<i32>) {
        match name {
            "minecraft:haste" => self.mining.haste = amplifier,
            "minecraft:conduit_power" => self.mining.conduit = amplifier,
            "minecraft:mining_fatigue" => self.mining.fatigue = amplifier,
            _ => {}
        }
    }

    /// The own player's mining attributes (`Attribute.sanitizeValue` ranges).
    pub(super) fn mining_attribute(&mut self, name: &str, value: f64) {
        let m = &mut self.mining;
        match name {
            "minecraft:mining_efficiency" => m.efficiency = f32_of(value.clamp(0.0, 1024.0)),
            "minecraft:block_break_speed" => m.break_speed = f32_of(value.clamp(0.0, 1024.0)),
            "minecraft:submerged_mining_speed" => m.submerged = f32_of(value.clamp(0.0, 20.0)),
            _ => {}
        }
    }

    /// Another world: the digs and effects start over, the chunks come again.
    pub(super) fn mining_reset(&mut self, dimension_changed: bool) {
        let clock = self.mining.clock;
        let (efficiency, break_speed, submerged) = (
            self.mining.efficiency,
            self.mining.break_speed,
            self.mining.submerged,
        );
        self.mining = Mining {
            clock,
            efficiency,
            break_speed,
            submerged,
            ..Mining::default()
        };
        if dimension_changed {
            self.blocks.clear();
        }
    }

    /// `block_destruction`: the crack of another player's dig. Java sends its stages (0-9, more
    /// to remove it); Bedrock wants a speed: the first stage starts a slow crack, each further
    /// one sets the speed that reaches the next stage when the stages so far suggest.
    pub(super) fn java_block_destruction(&mut self, d: &pcb::BlockDestruction) {
        let pos = [d.pos.x, d.pos.y, d.pos.z];
        let clock = self.mining.clock;
        let old = self.mining.others.get(&d.id).copied();
        if d.progress > 9 {
            if let Some(c) = self.mining.others.remove(&d.id) {
                self.stop_crack(c.pos);
            } else {
                self.stop_crack(pos);
            }
            return;
        }
        let event = match old {
            Some(c) if c.pos == pos && d.progress == c.stage => return,
            // Slower than before (a tool change, haste ended): Java's stage falls back. Bedrock
            // cannot take a crack back, so it waits until the dig has caught up.
            Some(c) if c.pos == pos && d.progress < c.stage && (d.progress > 0 || c.stage == 1) => {
                let shown = c.shown_at(clock);
                self.mining.others.insert(
                    d.id,
                    Crack {
                        pos,
                        stage: d.progress,
                        at: clock,
                        shown,
                        rate: 0,
                    },
                );
                (level_event::UPDATE_BLOCK_CRACKING, 0)
            }
            Some(c) if c.pos == pos && d.progress > c.stage => {
                let elapsed = clock.wrapping_sub(c.at).max(1);
                let shown = c.shown_at(clock);
                #[allow(
                    clippy::cast_precision_loss,
                    clippy::as_conversions,
                    reason = "ticks are small"
                )]
                let per_stage =
                    (elapsed as f32 / f32::from(d.progress.saturating_sub(c.stage))).max(1.0);
                let next = f32::from(d.progress.saturating_add(1)) / 10.0;
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::as_conversions,
                    reason = "clamped to 0..=65535 first"
                )]
                let rate = ((next - shown) * 65_535.0 / per_stage)
                    .ceil()
                    .clamp(0.0, 65_535.0) as i32;
                self.mining.others.insert(
                    d.id,
                    Crack {
                        pos,
                        stage: d.progress,
                        at: clock,
                        shown,
                        rate,
                    },
                );
                (level_event::UPDATE_BLOCK_CRACKING, rate)
            }
            _ => {
                if let Some(c) = old.filter(|c| c.pos != pos) {
                    self.stop_crack(c.pos);
                }
                if self.mining.others.len() >= 256 && old.is_none() {
                    return;
                }
                self.mining.others.insert(
                    d.id,
                    Crack {
                        pos,
                        stage: d.progress,
                        at: clock,
                        shown: 0.0,
                        rate: UNKNOWN_RATE,
                    },
                );
                (level_event::START_BLOCK_CRACKING, UNKNOWN_RATE)
            }
        };
        self.send(
            id::LEVEL_EVENT,
            &bp::level_event(event.0, corner(pos), event.1),
        );
    }

    fn stop_crack(&mut self, pos: [i32; 3]) {
        self.send(
            id::LEVEL_EVENT,
            &bp::level_event(level_event::STOP_BLOCK_CRACKING, corner(pos), 0),
        );
    }

    /// `forget_level_chunk`.
    pub(super) fn java_forget_chunk(&mut self, pos: i64) {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::as_conversions,
            reason = "`ChunkPos.asLong` packs x and z in 32 bits each"
        )]
        let (x, z) = (pos as i32, pos.wrapping_shr(32) as i32);
        self.blocks.forget(x, z);
    }
}
