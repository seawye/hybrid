//! The live block entities of a level (`LevelChunk.blockEntities` and `Level.blockEntityTickers`).
//!
//! A block entity is plain data of its kind ([`BlockEntity`]); its behaviour are functions in
//! [`crate::block`] like every other block behaviour. Block entities are created and removed by
//! [`Level::set_block`] as in `LevelChunk.setBlockState`, and kinds with a ticker tick in
//! [`Level::tick_block_entities`] in Vanilla's order: in the order their tickers were added,
//! tickers added during a tick run from the next tick on.

use crate::actions::{ExperienceOrbActions, Game};
use hybrid_data::names;

use hybrid_base::hash::FxHashMap;
use hybrid_base::{BlockPos, ChunkPos};
use hybrid_block::StateExt;
use hybrid_chunk::slots::BlockEntityData;
use hybrid_data::block::BlockState;
use hybrid_data::block::property::TRIGGERED;
use hybrid_nbt::{Compound, Tag};

use super::Level;
use super::game_event::Listener;
use super::tiles::Fork;
use super::timings::{BlockCost, Timer, Untimed};
use crate::block::bell::Bell;
use crate::block::lectern::Lectern;
use crate::block::sculk::SculkSensor;

mod item_components;
mod nbt;
mod order;
mod pass;
mod runtime;
mod update;
pub use item_components::*;
pub use nbt::*;

pub use crate::state::level::block_entity::{BlockEntities, BlockEntity, Shelf};
use crate::state::level::block_entity::{Entry, Kept};

impl Shelf {
    fn load(&mut self, nbt: &Compound) {
        self.items = Default::default();
        crate::block::container::load_items(nbt, &mut self.items);
        self.align_items_to_bottom = nbt.get_bool_or("align_items_to_bottom", false);
    }

    fn save(&self, nbt: &mut Compound) {
        crate::block::container::save_items_always(&self.items, nbt);
        nbt.insert(
            "align_items_to_bottom",
            Tag::Byte(i8::from(self.align_items_to_bottom)),
        );
    }
}

/// `BlockEntityTicker.tick(level, pos, state, blockEntity)`: the block entity is looked up at
/// `pos`.
pub type TickerFn = fn(&mut Level, BlockPos, BlockState);

impl Kept {
    /// `kept` without what is empty, `None` when nothing is left.
    fn pruned(kept: Kept) -> Option<Box<Kept>> {
        (!kept.components.is_empty() || !kept.foreign.is_empty()).then(|| Box::new(kept))
    }
}

/// Whether a key of saved block entity data is one another server or a mod adds and Vanilla
/// never reads: Bukkit's persistent data (`PublicBukkitValues`), keys with a `Bukkit.`, `Paper.`
/// or `Spigot.` prefix and mod data ([`crate::state::entities::mod_data_key`]). Hybrid keeps them
/// on the block entity and saves them again.
pub fn foreign_key(key: &str) -> bool {
    key == "PublicBukkitValues"
        || key.starts_with("Bukkit.")
        || key.starts_with("Paper.")
        || key.starts_with("Spigot.")
        || crate::state::entities::mod_data_key(key)
}

/// The foreign keys ([`foreign_key`]) of saved block entity data; empty compounds are dropped.
fn foreign_of(nbt: &Compound) -> Compound {
    nbt.filtered(|key, value| {
        foreign_key(key) && !matches!(value, Tag::Compound(c) if c.is_empty())
    })
}

impl BlockEntities {
    #[inline]
    fn entry(&self, pos: BlockPos) -> Option<&Entry> {
        self.chunks.get(&pos.chunk())?.get(&pos)
    }

    /// The block entity at `pos`.
    #[inline]
    pub fn get(&self, pos: BlockPos) -> Option<&BlockEntity> {
        self.entry(pos).map(|e| &e.entity)
    }

    /// The identity of the block entity at `pos` (`getBlockEntity(pos) == this`): stays the
    /// same while that block entity lives, changes when another one takes its place.
    #[inline]
    pub fn identity(&self, pos: BlockPos) -> Option<u32> {
        self.entry(pos).map(|e| e.id)
    }

    /// The block entity at `pos`, mutably. Counts as a change ([`Self::changed`]).
    #[inline]
    pub fn get_mut(&mut self, pos: BlockPos) -> Option<&mut BlockEntity> {
        let entry = self.chunks.get_mut(&pos.chunk())?.get_mut(&pos)?;
        self.change_seq += 1;
        entry.changed = self.change_seq;
        Some(&mut entry.entity)
    }

    /// The block entity at `pos`, mutably, without counting as a change: only for data no
    /// other block entity's behaviour reads (timers, a lid; hoppers read the slots only).
    #[inline]
    pub(crate) fn get_mut_unchanged(&mut self, pos: BlockPos) -> Option<&mut BlockEntity> {
        self.chunks
            .get_mut(&pos.chunk())?
            .get_mut(&pos)
            .map(|e| &mut e.entity)
    }

    /// Counts the block entity at `pos` as changed ([`Self::changed`]): for tickers that
    /// change their timers unchanged and their slots now and then.
    #[inline]
    pub(crate) fn mark_changed(&mut self, pos: BlockPos) {
        if let Some(entry) = self
            .chunks
            .get_mut(&pos.chunk())
            .and_then(|chunk| chunk.get_mut(&pos))
        {
            self.change_seq += 1;
            entry.changed = self.change_seq;
        }
    }

    /// The change sequence: grows with every mutable access to a block entity and every
    /// replacement.
    #[inline]
    pub fn change_seq(&self) -> u64 {
        self.change_seq
    }

    /// The [`Self::change_seq`] of the last change of the block entity at `pos`.
    #[inline]
    pub fn changed(&self, pos: BlockPos) -> Option<u64> {
        self.entry(pos).map(|e| e.changed)
    }

    /// Number of live block entities.
    pub fn len(&self) -> usize {
        self.chunks.values().map(FxHashMap::len).sum()
    }

    /// Whether there are no live block entities.
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    /// Whether an End gateway is loaded.
    pub fn has_gateways(&self) -> bool {
        self.gateways > 0
    }

    /// Whether a moving piston is loaded.
    pub fn has_moving_pistons(&self) -> bool {
        self.moving_pistons > 0
    }

    /// How often a shulker box lid moved: collision shapes stay the same while it does not
    /// change (and no block changes).
    pub fn lid_epoch(&self) -> u64 {
        self.lid_epoch
    }

    /// A shulker box lid moved ([`BlockEntities::lid_epoch`]).
    pub fn lid_moved(&mut self) {
        self.lid_epoch = self.lid_epoch.wrapping_add(1);
    }

    /// `setBlockEntity` / `addAndRegisterBlockEntity`: replaces the block entity at `pos`; a
    /// ticking kind keeps the ticker slot of the one it replaces (`RebindableTickingBlockEntity
    /// Wrapper.rebind`) or gets a new one at the end of the tick order.
    pub fn insert(&mut self, pos: BlockPos, entity: BlockEntity) {
        let ticks = ticker_of(&entity).is_some();
        let chunk = pos.chunk();
        self.touched.insert(chunk);
        let entries = self.chunks.entry(chunk).or_default();
        let old_ticker = entries.get(&pos).and_then(|e| e.ticker);
        let id = if let Some(old) = entries.get(&pos) {
            old.id
        } else {
            self.next_id = self.next_id.wrapping_add(1);
            self.next_id
        };
        let ticker = match (ticks, old_ticker) {
            (true, Some(id)) => Some(id),
            (true, None) => {
                let id = self.next_ticker;
                self.next_ticker = self.next_ticker.wrapping_add(1);
                self.pending.push((pos, id));
                Some(id)
            }
            (false, old) => {
                self.ticker_deaths += usize::from(old.is_some());
                None
            }
        };
        let new_listener = listener_of(pos, &entity);
        self.change_seq += 1;
        let changed = self.change_seq;
        let gateway = matches!(entity, BlockEntity::EndGateway(_));
        let moving = matches!(entity, BlockEntity::MovingPiston(_));
        let old = entries.insert(
            pos,
            Entry {
                entity,
                id,
                ticker,
                kept: None,
                changed,
            },
        );
        let old_gateway = matches!(
            old,
            Some(Entry {
                entity: BlockEntity::EndGateway(_),
                ..
            })
        );
        self.gateways = self.gateways + usize::from(gateway) - usize::from(old_gateway);
        let old_moving = matches!(
            old,
            Some(Entry {
                entity: BlockEntity::MovingPiston(_),
                ..
            })
        );
        self.moving_pistons = self.moving_pistons + usize::from(moving) - usize::from(old_moving);
        if let Some(old) = old
            && let Some(listener) = listener_of(pos, &old.entity)
            && Some(listener) != new_listener
        {
            self.listeners.unregister(listener);
        }
        // `addGameEventListener`.
        if let Some(listener) = new_listener {
            self.listeners.register(listener);
        }
    }

    /// `removeBlockEntity(pos)`: the block entity, its ticker and its game event listener go.
    pub fn remove(&mut self, pos: BlockPos) -> Option<BlockEntity> {
        let chunk = pos.chunk();
        let entries = self.chunks.get_mut(&chunk)?;
        let removed = entries.remove(&pos)?;
        self.ticker_deaths += usize::from(removed.ticker.is_some());
        if entries.is_empty() {
            self.chunks.remove(&chunk);
        }
        self.touched.insert(chunk);
        match removed.entity {
            BlockEntity::EndGateway(_) => self.gateways -= 1,
            BlockEntity::MovingPiston(_) => self.moving_pistons -= 1,
            _ => {}
        }
        if let Some(listener) = listener_of(pos, &removed.entity) {
            self.listeners.unregister(listener);
        }
        Some(removed.entity)
    }

    /// The components the block entity at `pos` keeps (`BlockEntity.components`).
    pub fn kept_components(&self, pos: BlockPos) -> Option<&Compound> {
        let kept = self.chunks.get(&pos.chunk())?.get(&pos)?.kept.as_deref()?;
        (!kept.components.is_empty()).then_some(&kept.components)
    }

    /// Sets the components the block entity at `pos` keeps.
    pub fn set_kept_components(&mut self, pos: BlockPos, components: Option<Compound>) {
        let chunk = pos.chunk();
        if let Some(e) = self.chunks.get_mut(&chunk).and_then(|c| c.get_mut(&pos)) {
            let mut kept = e.kept.take().map(|k| *k).unwrap_or_default();
            kept.components = components.unwrap_or_default();
            e.kept = Kept::pruned(kept);
            self.touched.insert(chunk);
        }
    }

    /// The foreign keys ([`foreign_key`]) the block entity at `pos` keeps.
    pub fn kept_foreign(&self, pos: BlockPos) -> Option<&Compound> {
        let kept = self.chunks.get(&pos.chunk())?.get(&pos)?.kept.as_deref()?;
        (!kept.foreign.is_empty()).then_some(&kept.foreign)
    }

    /// Sets the foreign keys the block entity at `pos` keeps.
    pub fn set_kept_foreign(&mut self, pos: BlockPos, foreign: Compound) {
        let chunk = pos.chunk();
        if let Some(e) = self.chunks.get_mut(&chunk).and_then(|c| c.get_mut(&pos)) {
            let mut kept = e.kept.take().map(|k| *k).unwrap_or_default();
            kept.foreign = foreign;
            e.kept = Kept::pruned(kept);
            self.touched.insert(chunk);
        }
    }

    /// Sets Paper's listener range of the sculk sensor at `pos` (`None`: Vanilla's) and
    /// registers its game event listener with the new radius; false for another block entity.
    pub fn set_listener_range(&mut self, pos: BlockPos, range: Option<i32>) -> bool {
        let Some(entry) = self
            .chunks
            .get_mut(&pos.chunk())
            .and_then(|c| c.get_mut(&pos))
        else {
            return false;
        };
        let old = listener_of(pos, &entry.entity);
        let BlockEntity::SculkSensor(sensor) = &mut entry.entity else {
            return false;
        };
        sensor.listener_range = range;
        let new = listener_of(pos, &entry.entity);
        if old != new {
            if let Some(l) = old {
                self.listeners.unregister(l);
            }
            if let Some(l) = new {
                self.listeners.register(l);
            }
        }
        self.set_foreign(
            pos,
            crate::block::sculk::LISTENER_RANGE_KEY,
            range.map(Tag::Int),
        );
        true
    }

    /// Sets one foreign key ([`foreign_key`]) the block entity at `pos` keeps and saves
    /// (a plugin's Paper state), `None` removes it.
    pub fn set_foreign(&mut self, pos: BlockPos, key: &str, value: Option<Tag>) {
        let mut foreign = self.kept_foreign(pos).cloned().unwrap_or_default();
        match value {
            Some(v) => {
                foreign.insert(key, v);
            }
            None => {
                foreign.remove(key);
            }
        }
        self.set_kept_foreign(pos, foreign);
    }

    /// Adds what the block entity at `pos` keeps (components, foreign keys) to its saved data.
    fn add_kept(&self, pos: BlockPos, nbt: &mut Compound) {
        let Some(kept) = self.entry(pos).and_then(|e| e.kept.as_deref()) else {
            return;
        };
        if !kept.components.is_empty() {
            nbt.insert("components", Tag::Compound(kept.components.clone()));
        }
        nbt.insert_all(&kept.foreign);
    }

    /// The number of block entities per chunk (`/hybrid chunks`).
    pub fn per_chunk(&self) -> impl Iterator<Item = (ChunkPos, usize)> + '_ {
        self.chunks.iter().map(|(pos, map)| (*pos, map.len()))
    }

    /// The block entities that tick.
    pub fn ticking(&self) -> usize {
        self.tickers.len()
    }

    /// Bytes of the block entities' entries (`/hybrid memory`; data behind them not
    /// counted).
    pub fn memory_bytes(&self) -> usize {
        self.len() * (size_of::<Entry>() + size_of::<BlockPos>() + 8)
            + self.tickers.capacity() * size_of::<(BlockPos, u32)>()
    }

    /// The block entities of a chunk.
    pub fn in_chunk(&self, chunk: ChunkPos) -> impl Iterator<Item = (BlockPos, &BlockEntity)> {
        self.chunks
            .get(&chunk)
            .into_iter()
            .flat_map(|entries| entries.iter().map(|(&pos, e)| (pos, &e.entity)))
    }

    /// Marks a chunk whose block entity data changed (written back on save).
    pub fn touch(&mut self, chunk: ChunkPos) {
        self.touched.insert(chunk);
    }

    /// Drops the block entities of an unloaded chunk.
    fn remove_chunk(&mut self, chunk: ChunkPos) {
        if let Some(entries) = self.chunks.remove(&chunk) {
            for (pos, entry) in entries {
                match entry.entity {
                    BlockEntity::EndGateway(_) => self.gateways -= 1,
                    BlockEntity::MovingPiston(_) => self.moving_pistons -= 1,
                    _ => {}
                }
                if let Some(listener) = listener_of(pos, &entry.entity) {
                    self.listeners.unregister(listener);
                }
            }
        }
        self.touched.remove(&chunk);
        self.written_seq.remove(&chunk);
    }

    /// The block entities of `chunk` are written into its stored list as they are now.
    fn mark_written(&mut self, chunk: ChunkPos) {
        if self.chunks.contains_key(&chunk) {
            self.written_seq.insert(chunk, self.change_seq);
        } else {
            self.written_seq.remove(&chunk);
        }
    }

    /// The chunks whose block entities changed since they were last written: a block entity
    /// added, removed or accessed mutably ([`Self::get_mut`], [`Self::mark_changed`]), or
    /// what one keeps set. Scans the change sequence of every block entity.
    pub(crate) fn cut_chunks(&self) -> Vec<ChunkPos> {
        let mut out: Vec<ChunkPos> = self.touched.iter().copied().collect();
        for (chunk, entries) in &self.chunks {
            let written = self.written_seq.get(chunk).copied().unwrap_or(0);
            if !self.touched.contains(chunk) && entries.values().any(|e| e.changed > written) {
                out.push(*chunk);
            }
        }
        out
    }
}

/// The ticker of a block entity kind (`EntityBlock.getTicker`).
fn ticker_of(entity: &BlockEntity) -> Option<TickerFn> {
    match entity {
        BlockEntity::Comparator { .. }
        | BlockEntity::Lectern(_)
        | BlockEntity::EnderChest { .. }
        | BlockEntity::EndPortal
        | BlockEntity::Skull(_)
        | BlockEntity::Banner(_)
        | BlockEntity::DecoratedPot(_)
        | BlockEntity::ChiseledBookshelf(_)
        | BlockEntity::Brushable(_)
        | BlockEntity::CommandBlock(_)
        | BlockEntity::StructureBlock(_)
        | BlockEntity::Jigsaw(_)
        | BlockEntity::TestBlock(_)
        | BlockEntity::TestInstance(_)
        | BlockEntity::EnchantingTable(_)
        | BlockEntity::Shelf(_)
        | BlockEntity::CopperGolemStatue(_) => None,
        // Only shulker boxes tick (their lid); chests, barrels, dispensers have no ticker.
        BlockEntity::Container(c) => c
            .lid
            .map(|_| crate::block::container::shulker_tick as TickerFn),
        BlockEntity::PotentSulfur { .. } => Some(crate::block::geyser::tick),
        BlockEntity::Campfire(_) => Some(crate::block::campfire::tick),
        BlockEntity::Beehive(_) => Some(crate::block::beehive::tick),
        BlockEntity::Crafter(_) => Some(crate::block::crafter::server_tick),
        BlockEntity::Beacon(_) => Some(crate::block::beacon::tick),
        BlockEntity::Conduit(_) => Some(crate::block::beacon::conduit_tick),
        BlockEntity::Furnace(_) => Some(crate::block::furnace::server_tick),
        BlockEntity::BrewingStand(_) => Some(crate::block::brewing::server_tick),
        BlockEntity::Sign(_) => Some(crate::block::sign::tick),
        BlockEntity::EndGateway(_) => Some(crate::block::portal::gateway_tick),
        BlockEntity::MovingPiston(_) => Some(crate::block::piston::moving_piston_tick),
        BlockEntity::Hopper(_) => Some(crate::block::hopper::push_items_tick),
        BlockEntity::DaylightDetector => Some(crate::block::sensor::daylight_detector_tick),
        BlockEntity::Bell(_) => Some(crate::block::bell::tick),
        BlockEntity::Jukebox(_) => Some(crate::block::jukebox::tick),
        BlockEntity::SculkSensor(_) => Some(crate::block::sculk::tick_block_entity),
        BlockEntity::Spawner(_) => Some(crate::block::spawner::tick),
        BlockEntity::TrialSpawner(_) => Some(crate::block::trial_spawner::tick),
        BlockEntity::Vault(_) => Some(crate::block::vault::tick),
        BlockEntity::SculkShrieker(_) => Some(crate::block::sculk_shrieker::tick_block_entity),
        BlockEntity::SculkCatalyst(_) => Some(crate::block::sculk_catalyst::tick_block_entity),
        BlockEntity::CreakingHeart(_) => Some(crate::block::creaking_heart::server_tick),
    }
}

/// The game event listener of a block entity kind (`EntityBlock.getListener`).
fn listener_of(pos: BlockPos, entity: &BlockEntity) -> Option<Listener> {
    match entity {
        BlockEntity::SculkSensor(sensor) => Some(Listener::Block {
            pos,
            radius: sensor.listener_radius(),
        }),
        BlockEntity::SculkShrieker(_) => Some(Listener::Block {
            pos,
            radius: crate::block::sculk_shrieker::LISTENER_RADIUS,
        }),
        BlockEntity::SculkCatalyst(_) => Some(Listener::Block {
            pos,
            radius: crate::block::sculk_catalyst::LISTENER_RADIUS,
        }),
        _ => None,
    }
}

/// `EntityBlock.newBlockEntity(pos, state)` for the kinds that exist.
pub fn new_block_entity(state: BlockState) -> Option<BlockEntity> {
    use hybrid_data::block::ids;
    let block = state.block();
    if block == ids::COMPARATOR {
        Some(BlockEntity::Comparator { output: 0 })
    } else if block == ids::DAYLIGHT_DETECTOR {
        Some(crate::block::sensor::new_daylight_detector())
    } else if block == ids::BELL {
        Some(BlockEntity::Bell(Bell::default()))
    } else if block == ids::LECTERN {
        Some(BlockEntity::Lectern(Lectern::default()))
    } else if block == ids::JUKEBOX {
        Some(BlockEntity::Jukebox(Box::default()))
    } else if block == ids::SCULK_SENSOR || block == ids::CALIBRATED_SCULK_SENSOR {
        Some(BlockEntity::SculkSensor(Box::new(SculkSensor::new(
            block == ids::CALIBRATED_SCULK_SENSOR,
        ))))
    } else if block == ids::HOPPER {
        Some(BlockEntity::Hopper(Box::default()))
    } else if block == ids::SPAWNER {
        Some(BlockEntity::Spawner(Box::default()))
    } else if block == ids::TRIAL_SPAWNER {
        Some(BlockEntity::TrialSpawner(Box::default()))
    } else if block == ids::VAULT {
        Some(BlockEntity::Vault(Box::default()))
    } else if block == ids::SCULK_SHRIEKER {
        Some(BlockEntity::SculkShrieker(Box::default()))
    } else if block == ids::SCULK_CATALYST {
        Some(BlockEntity::SculkCatalyst(Box::default()))
    } else if crate::block::sign::is_sign(block) {
        Some(BlockEntity::Sign(Box::default()))
    } else if let Some(entity) = crate::block::technical::new_block_entity(state) {
        Some(entity)
    } else if block == ids::END_PORTAL {
        Some(BlockEntity::EndPortal)
    } else if block == ids::END_GATEWAY {
        Some(BlockEntity::EndGateway(
            crate::block::portal::Gateway::default(),
        ))
    } else if block == ids::DECORATED_POT {
        Some(BlockEntity::DecoratedPot(Box::default()))
    } else if block == ids::ENCHANTING_TABLE {
        Some(BlockEntity::EnchantingTable(None))
    } else if block == ids::POTENT_SULFUR {
        Some(BlockEntity::PotentSulfur { countdown: -1 })
    } else if block.info().kind == hybrid_data::block::BlockKind::ShelfBlock {
        Some(BlockEntity::Shelf(Box::default()))
    } else if is_golem_statue(block) {
        Some(BlockEntity::CopperGolemStatue(None))
    } else if block == ids::CHISELED_BOOKSHELF {
        Some(BlockEntity::ChiseledBookshelf(Box::default()))
    } else if block == ids::BEACON {
        Some(BlockEntity::Beacon(Box::default()))
    } else if block == ids::CONDUIT {
        Some(BlockEntity::Conduit(Box::default()))
    } else if block == ids::CRAFTER {
        Some(BlockEntity::Crafter(Box::new(
            crate::block::crafter::Crafter {
                triggered: state.get(TRIGGERED) == Some(true),
                ..Default::default()
            },
        )))
    } else if crate::block::brushable::is_brushable(state) {
        Some(BlockEntity::Brushable(Box::default()))
    } else if crate::block::campfire::is_campfire(block) {
        Some(BlockEntity::Campfire(Box::default()))
    } else if crate::block::beehive::is_beehive(block) {
        Some(BlockEntity::Beehive(Box::default()))
    } else if crate::block::decor::is_skull(block) {
        Some(BlockEntity::Skull(Box::default()))
    } else if crate::block::decor::is_banner(block) {
        Some(BlockEntity::Banner(Box::default()))
    } else if block == ids::CREAKING_HEART {
        Some(BlockEntity::CreakingHeart(Box::default()))
    } else {
        crate::block::container::new_block_entity(block)
    }
}

/// The copper golem statue blocks (all weathering and waxed variants).
pub fn is_golem_statue(block: hybrid_data::block::BlockId) -> bool {
    use hybrid_data::block::BlockKind;
    matches!(
        block.info().kind,
        BlockKind::CopperGolemStatueBlock | BlockKind::WeatheringCopperGolemStatueBlock
    )
}

/// Whether `entity` belongs to a block of `state` (`BlockEntityType.isValid(state)`).
fn is_valid(entity: &BlockEntity, state: BlockState) -> bool {
    use hybrid_data::block::ids;
    match entity {
        BlockEntity::Comparator { .. } => state.block() == ids::COMPARATOR,
        BlockEntity::MovingPiston(_) => state.block() == ids::MOVING_PISTON,
        BlockEntity::DaylightDetector => state.block() == ids::DAYLIGHT_DETECTOR,
        BlockEntity::Bell(_) => state.block() == ids::BELL,
        BlockEntity::Lectern(_) => state.block() == ids::LECTERN,
        BlockEntity::Jukebox(_) => state.block() == ids::JUKEBOX,
        BlockEntity::SculkSensor(sensor) => {
            state.block()
                == if sensor.calibrated {
                    ids::CALIBRATED_SCULK_SENSOR
                } else {
                    ids::SCULK_SENSOR
                }
        }
        BlockEntity::Hopper(_) => state.block() == ids::HOPPER,
        BlockEntity::Spawner(_) => state.block() == ids::SPAWNER,
        BlockEntity::TrialSpawner(_) => state.block() == ids::TRIAL_SPAWNER,
        BlockEntity::Vault(_) => state.block() == ids::VAULT,
        BlockEntity::SculkShrieker(_) => state.block() == ids::SCULK_SHRIEKER,
        BlockEntity::SculkCatalyst(_) => state.block() == ids::SCULK_CATALYST,
        BlockEntity::Container(c) => {
            use crate::block::container::{Kind, kind_of, size_of};
            matches!(
                kind_of(state.block()),
                Some(
                    k @ (Kind::Chest
                    | Kind::TrappedChest
                    | Kind::Barrel
                    | Kind::ShulkerBox
                    | Kind::Dispenser
                    | Kind::Dropper)
                ) if size_of(k) == c.items.len()
            )
        }
        BlockEntity::EnderChest { .. } => state.block() == ids::ENDER_CHEST,
        BlockEntity::Furnace(f) => {
            crate::block::container::kind_of(state.block())
                == Some(crate::block::container::Kind::Furnace(f.kind))
        }
        BlockEntity::BrewingStand(_) => state.block() == ids::BREWING_STAND,
        BlockEntity::Sign(_) => crate::block::sign::is_sign(state.block()),
        BlockEntity::EndPortal => state.block() == ids::END_PORTAL,
        BlockEntity::EndGateway(_) => state.block() == ids::END_GATEWAY,
        BlockEntity::Skull(_) => crate::block::decor::is_skull(state.block()),
        BlockEntity::Banner(_) => crate::block::decor::is_banner(state.block()),
        BlockEntity::DecoratedPot(_) => state.block() == ids::DECORATED_POT,
        BlockEntity::ChiseledBookshelf(_) => state.block() == ids::CHISELED_BOOKSHELF,
        BlockEntity::Campfire(_) => crate::block::campfire::is_campfire(state.block()),
        BlockEntity::Beehive(_) => crate::block::beehive::is_beehive(state.block()),
        BlockEntity::Brushable(_) => crate::block::brushable::is_brushable(state),
        BlockEntity::Crafter(_) => state.block() == ids::CRAFTER,
        BlockEntity::Beacon(_) => state.block() == ids::BEACON,
        BlockEntity::Conduit(_) => state.block() == ids::CONDUIT,
        BlockEntity::CommandBlock(_) => {
            state.block().info().kind == hybrid_data::block::BlockKind::CommandBlock
        }
        BlockEntity::StructureBlock(_) => state.block() == ids::STRUCTURE_BLOCK,
        BlockEntity::Jigsaw(_) => state.block() == ids::JIGSAW,
        BlockEntity::TestBlock(_) => state.block() == ids::TEST_BLOCK,
        BlockEntity::TestInstance(_) => state.block() == ids::TEST_INSTANCE_BLOCK,
        BlockEntity::EnchantingTable(_) => state.block() == ids::ENCHANTING_TABLE,
        BlockEntity::PotentSulfur { .. } => state.block() == ids::POTENT_SULFUR,
        BlockEntity::Shelf(_) => {
            state.block().info().kind == hybrid_data::block::BlockKind::ShelfBlock
        }
        BlockEntity::CopperGolemStatue(_) => is_golem_statue(state.block()),
        BlockEntity::CreakingHeart(_) => state.block() == ids::CREAKING_HEART,
    }
}

/// `shouldChangedStateKeepBlockEntity`: copper chests and copper golem statues keep their block
/// entity (stacks, components) when they weather, get waxed or scraped.
fn keeps_block_entity(old: BlockState, new: BlockState) -> bool {
    let tags = &hybrid_block::tags().blocks;
    (tags.copper_chests.contains(old) && tags.copper_chests.contains(new))
        || (is_golem_statue(new.block()) && tags.copper_golem_statues.contains(old))
}

impl Level {
    /// `getBlockEntity(pos)`.
    #[inline]
    pub fn block_entity(&self, pos: BlockPos) -> Option<&BlockEntity> {
        self.block_entities.get(pos)
    }

    /// The identity of the block entity at `pos` ([`BlockEntities::identity`]).
    #[inline]
    pub fn block_entity_identity(&self, pos: BlockPos) -> Option<u32> {
        self.block_entities.identity(pos)
    }

    /// `getBlockEntity(pos)`, mutably.
    #[inline]
    pub fn block_entity_mut(&mut self, pos: BlockPos) -> Option<&mut BlockEntity> {
        self.block_entities.get_mut(pos)
    }

    /// `setBlockEntity(blockEntity)`: only where the block fits the block entity.
    pub fn set_block_entity(&mut self, pos: BlockPos, entity: BlockEntity) {
        if is_valid(&entity, self.block(pos)) {
            self.block_entities.insert(pos, entity);
        }
    }

    /// `removeBlockEntity(pos)`.
    pub fn remove_block_entity(&mut self, pos: BlockPos) -> Option<BlockEntity> {
        self.block_entities.remove(pos)
    }

    /// The block entity part of `LevelChunk.setBlockState` before `affectNeighborsAfterRemoval`:
    /// the old block's block entity goes when the block changes.
    pub(super) fn block_entity_removed(
        &mut self,
        old: BlockState,
        new: BlockState,
        pos: BlockPos,
        flags: u32,
        drops: Option<&mut crate::block::drops::BreakDrops>,
    ) {
        if old.block() != new.block()
            && old.block().info().block_entity != u16::MAX
            && !keeps_block_entity(old, new)
        {
            let side_effects = flags & super::update::SKIP_BLOCK_ENTITY_SIDEEFFECTS == 0;
            if side_effects {
                // `preRemoveSideEffects`, while the block entity is still there:
                // `Containers.dropContents` reads the stacks, which rolls a loot table first
                // (shulker boxes drop nothing here).
                if crate::block::container::kind_of(old.block())
                    != Some(crate::block::container::Kind::ShulkerBox)
                {
                    crate::block::chest_loot::unpack(self, pos, None);
                }
                if let Some(entity) = self.block_entities.get(pos).cloned() {
                    let mut immediate = crate::block::drops::BreakDrops::default();
                    let drops = drops.unwrap_or(&mut immediate);
                    crate::block::container::pre_remove_side_effects(
                        drops, self, pos, old, &entity,
                    );
                    if let BlockEntity::Lectern(lectern) = &entity {
                        crate::block::lectern::drop_book(drops, self, pos, old, lectern);
                    }
                    if let BlockEntity::Jukebox(_) = entity {
                        crate::block::jukebox::eject_into(drops, self, pos);
                    }
                    if let BlockEntity::SculkShrieker(_) = entity {
                        crate::block::sculk_shrieker::pre_remove(self, pos, old);
                    }
                    if let BlockEntity::CreakingHeart(_) = entity {
                        crate::block::creaking_heart::remove_protector(self, pos, None);
                    }
                    if let BlockEntity::Furnace(_) = entity {
                        let at = crate::block::furnace::center(pos);
                        let cause = crate::output::orb_cause(
                            crate::hooks::codes::xp_orb_reason::FURNACE,
                            0,
                            0,
                        );
                        self.with_orb_cause(cause, |level| {
                            crate::block::furnace::award_experience(level, pos, at);
                        });
                    }
                }
            }
            // `setRemoved`, also without the side effects.
            let removed = self.block_entities.remove(pos);
            self.finish_removal(pos, old, removed.as_ref());
        }
    }

    /// `ExperienceOrb.award(level, pos, amount)`: experience orbs at `pos`.
    pub fn award_experience(&mut self, pos: hybrid_base::Vec3, amount: i32) {
        Game::award(self, pos, amount);
    }

    /// The block entity part of `LevelChunk.setBlockState` after `onPlace`: a block with a
    /// block entity gets a fresh one unless a fitting one is there.
    pub(crate) fn block_entity_placed(&mut self, state: BlockState, pos: BlockPos) {
        if state.block().info().block_entity == u16::MAX {
            return;
        }
        if let Some(entity) = self.block_entities.get(pos) {
            if is_valid(entity, state) {
                return;
            }
            self.block_entities.remove(pos);
        }
        if let Some(entity) = new_block_entity(state) {
            // `ChunkHolder.broadcastBlockEntityIfNeeded`: a block entity with client data goes
            // out with the block change.
            if update_tag(&entity, state).is_some() {
                self.output().block_entity_updates.push(pos);
            }
            self.block_entities.insert(pos, entity);
        }
    }

    /// `tickBlockEntities`: pending tickers join, then every live ticker in a block ticking
    /// chunk runs if its block still fits its block entity; removed ones leave the list.
    pub fn tick_block_entities(&mut self) {
        match self.timings.take() {
            Some(mut timings) => {
                self.tick_block_entities_with(&mut *timings);
                self.timings = Some(timings);
            }
            None => self.tick_block_entities_with(&mut Untimed),
        }
    }

    /// The pass, with the chunk of each ticker asked once per run of tickers in it
    /// ([`pass::ChunkMemo`]): tickers of a chunk that does not tick are passed over without
    /// looking up their slot, so a dead one among them leaves the list only once its chunk
    /// ticks, unloads or the dead slots add up ([`BlockEntities::ticker_deaths`]). It never
    /// runs, so the tickers that run, their order and their checks are Vanilla's.
    fn tick_block_entities_with<T: Timer>(&mut self, timer: &mut T) {
        let store = &mut self.block_entities;
        let pending = std::mem::take(&mut store.pending);
        store.tickers.extend(pending);
        let sweep = store.ticker_deaths > store.tickers.len() / 16 + 64;
        if sweep {
            store.ticker_deaths = 0;
        }
        let mut memo = pass::ChunkMemo::default();
        let mut index = 0;
        let mut kept = 0;
        while index < self.block_entities.tickers.len() {
            let (pos, id) = self.block_entities.tickers[index];
            index += 1;
            let keep = match memo.of(self, pos.chunk()) {
                pass::Chunk::Gone => false,
                pass::Chunk::Idle if !sweep => true,
                pass::Chunk::Idle => self
                    .block_entities
                    .entry(pos)
                    .is_some_and(|entry| entry.ticker == Some(id)),
                pass::Chunk::Ticks => self.tick_ticker(timer, pos, id),
            };
            if keep {
                self.block_entities.tickers[kept] = (pos, id);
                kept += 1;
            }
        }
        self.block_entities.tickers.truncate(kept);
    }

    /// One ticker `(pos, id)` in a block ticking chunk: it runs if its slot is live, it is
    /// inside the world border and its block fits its block entity. Returns whether it stays
    /// in the list (its slot is live).
    #[inline]
    fn tick_ticker<T: Timer>(&mut self, timer: &mut T, pos: BlockPos, id: u32) -> bool {
        let ticker = match self.block_entities.entry(pos) {
            Some(entry) if entry.ticker == Some(id) => ticker_of(&entry.entity),
            _ => return false,
        };
        let Some(ticker) = ticker else {
            return true;
        };
        // `LevelChunk.isTicking`: inside the world border (the chunk ticks).
        if !self.border.is_block_within_bounds(pos) {
            return true;
        }
        let state = self.block(pos);
        if self
            .block_entities
            .get(pos)
            .is_some_and(|entity| is_valid(entity, state))
        {
            let mark = timer.start();
            ticker(self, pos, state);
            timer.record(pos, mark, || {
                BlockCost::BlockEntity(state.block().info().block_entity)
            });
            self.plugin_safe_point();
        }
        true
    }
}

// --- Persistence -----------------------------------------------------------------------------

/// Whether the live world models the block entity of `state` (its stored data is replaced by
/// the live one on save).
fn modelled(state: BlockState) -> bool {
    use hybrid_data::block::ids;
    state.is(ids::MOVING_PISTON) || new_block_entity(state).is_some()
}

impl Level {
    /// The `listener` of a saved sculk sensor or shrieker with the UUIDs of its vibrations'
    /// live entities (`VibrationInfo.CODEC`).
    fn listener_uuids(&self, entity: &BlockEntity, nbt: &mut Compound) {
        let uuid = |id| self.entities.store.get(id).map(|e| e.uuid());
        match entity {
            BlockEntity::SculkSensor(sensor) => nbt.insert(
                "listener",
                Tag::Compound(crate::block::sculk_vibration::save_block_listener(
                    &sensor.vibration,
                    sensor.loaded.as_deref(),
                    uuid,
                )),
            ),
            BlockEntity::SculkShrieker(shrieker) => shrieker.save_with(nbt, uuid),
            _ => {}
        }
    }

    /// `BlockEntity.saveWithFullMetadata` of the block entity at `pos` (`id`, `x`, `y`, `z`
    /// and its data): the live one, else the stored data of a kind the world does not model
    /// yet. `None` when the block has no block entity.
    pub fn block_entity_nbt(&self, pos: BlockPos) -> Option<Compound> {
        let state = self.block(pos);
        if let Some(entity) = self.block_entities.get(pos) {
            let mut nbt = save(entity, state, pos);
            self.listener_uuids(entity, &mut nbt);
            self.block_entities.add_kept(pos, &mut nbt);
            return Some(nbt);
        }
        let kind = state.block().info().block_entity;
        if kind == u16::MAX || modelled(state) {
            return None;
        }
        let mut nbt = self
            .chunks
            .chunk(pos.chunk())
            .and_then(|c| c.block_entities.iter().find(|d| d.pos == pos).cloned())
            .filter(|d| d.kind == Some(kind))
            .and_then(|d| {
                let mut input = &d.nbt[..];
                let mut budget = hybrid_nbt::Budget::record(input.len());
                match hybrid_nbt::read::read_network(&mut input, &mut budget) {
                    Ok(Some(Tag::Compound(c))) => Some(c),
                    _ => None,
                }
            })
            .unwrap_or_default();
        let id = hybrid_data::registry::BLOCK_ENTITY_TYPE
            .name(kind)
            .unwrap_or(names::fluid::EMPTY);
        nbt.insert("id", Tag::String(id.to_owned()));
        nbt.insert("x", Tag::Int(pos.x));
        nbt.insert("y", Tag::Int(pos.y));
        nbt.insert("z", Tag::Int(pos.z));
        Some(nbt)
    }

    /// `BlockEntity.loadWithComponents(nbt)`, `setChanged` and `sendBlockUpdated` of the block
    /// entity at `pos` (the data commands, `setblock` and `fill` with block entity data,
    /// `clone`): the live one is rebuilt from `nbt`, a kind the world does not model keeps
    /// `nbt` as its stored data. `id`, `x`, `y` and `z` in `nbt` are ignored. Returns whether
    /// the block has a block entity. Stacks next to a loot table are not read, as in Vanilla
    /// (`crate::block::chest_loot::without_stacks_next_to_table`).
    pub fn load_block_entity_nbt(&mut self, pos: BlockPos, nbt: &Compound) -> bool {
        let nbt = crate::block::chest_loot::without_stacks_next_to_table(nbt);
        self.load_block_entity_nbt_paper(pos, &nbt)
    }

    /// [`Self::load_block_entity_nbt`] for Paper's API (`BlockState.update`, data merges by a
    /// plugin): stacks next to a loot table are read too, as Paper does.
    pub fn load_block_entity_nbt_paper(&mut self, pos: BlockPos, nbt: &Compound) -> bool {
        let state = self.block(pos);
        let kind = state.block().info().block_entity;
        if kind == u16::MAX && !state.is(hybrid_data::block::ids::MOVING_PISTON) {
            return false;
        }
        if modelled(state) {
            let Some(mut entity) = load(self.game_data(), state, nbt) else {
                return false;
            };
            let live = self.block_entities.get(pos);
            if let Some(live) = live {
                runtime::keep(live, &mut entity, nbt);
            }
            // `JukeboxBlockEntity.loadAdditional` stops the song of a disc taken out.
            let stop = matches!((live, &entity), (Some(BlockEntity::Jukebox(o)), BlockEntity::Jukebox(n))
                if !o.item.is_empty() && !o.item.same_item_same_components(&n.item));
            if stop {
                crate::block::jukebox::stop_playing(self, pos);
            }
            self.install_entity(pos, entity, nbt, None, state);
        } else {
            let mut data = nbt.clone();
            for key in ["id", "x", "y", "z"] {
                data.remove(key);
            }
            let id = hybrid_data::registry::BLOCK_ENTITY_TYPE
                .name(kind)
                .unwrap_or(names::fluid::EMPTY);
            data.insert("id", Tag::String(id.to_owned()));
            data.insert("x", Tag::Int(pos.x));
            data.insert("y", Tag::Int(pos.y));
            data.insert("z", Tag::Int(pos.z));
            let mut bytes = Vec::new();
            if hybrid_nbt::write::write_stored_compound(&data, &mut bytes).is_err() {
                return false;
            }
            let Some(list) = self.chunks.block_entities_mut(pos.chunk()) else {
                return false;
            };
            let entry = BlockEntityData {
                pos,
                kind: Some(kind),
                nbt: bytes.into(),
            };
            match list.iter_mut().find(|d| d.pos == pos) {
                Some(old) => *old = entry,
                None => list.push(entry),
            }
        }
        self.block_entities.touch(pos.chunk());
        crate::block::technical::structure_block::loaded(self, pos);
        self.send_block_entity_updated(pos);
        true
    }

    /// Creates the live block entities of a chunk that became live from its stored data.
    ///
    /// `runPostLoad` puts them into the chunk's `Object2ObjectOpenHashMap<BlockPos,
    /// BlockEntity>` in stored order, then `registerAllBlockEntitiesAfterLevelLoad` adds their tickers in the map's
    /// iteration order: that is the order they tick in. A chunk stored before `Full` has them
    /// pending instead: `postProcessGeneration` creates them in the order of its
    /// `java.util.HashMap`.
    pub(super) fn load_block_entities(&mut self, chunk: ChunkPos) {
        let Some(stored) = self.chunks.chunk(chunk).map(|c| c.block_entities.clone()) else {
            return;
        };
        let positions = stored.iter().map(|d| d.pos).collect::<Vec<_>>();
        let order = if self.chunks.take_block_entities_pending(chunk) {
            pending_map_order(&positions)
        } else {
            fastutil_map_order(&positions)
        };
        for data in order.into_iter().map(|i| &stored[i]) {
            let state = self.block(data.pos);
            if data.kind != Some(state.block().info().block_entity)
                && !state.is(hybrid_data::block::ids::MOVING_PISTON)
            {
                continue;
            }
            let mut input = &data.nbt[..];
            let mut budget = hybrid_nbt::Budget::record(input.len());
            let Ok(Some(Tag::Compound(nbt))) =
                hybrid_nbt::read::read_network(&mut input, &mut budget)
            else {
                continue;
            };
            if let Some(entity) = load(self.game_data(), state, &nbt) {
                let statue = matches!(entity, BlockEntity::CopperGolemStatue(_));
                self.block_entities.insert(data.pos, entity);
                if !statue && let Some(kept) = saved_components(&nbt) {
                    self.block_entities
                        .set_kept_components(data.pos, Some(kept));
                }
                let foreign = foreign_of(&nbt);
                if !foreign.is_empty() {
                    self.block_entities.set_kept_foreign(data.pos, foreign);
                }
            }
        }
        // The load may change what a full write would write (legacy fields the upgrade
        // keeps, items a loot table replaces, data of another block): the stored list counts
        // as written only once a record round or a cut wrote it.
        if stored.is_empty() {
            self.block_entities.touched.remove(&chunk);
            self.block_entities.mark_written(chunk);
        } else {
            self.block_entities.touch(chunk);
        }
    }

    /// Writes the live block entities of a chunk into its stored list: live ones replace
    /// their stored data, stored data of modelled kinds without a live block entity and of
    /// blocks that no longer have that block entity goes.
    fn write_block_entities(&mut self, chunk: ChunkPos) {
        if let Some(list) = self.block_entity_list(chunk) {
            self.put_block_entities(chunk, list);
        }
    }

    /// The block entity list [`Level::write_block_entities`] writes into `chunk`: `None` if
    /// the chunk keeps none. Reads only, so a save point works it out on several threads.
    pub(super) fn block_entity_list(&self, chunk: ChunkPos) -> Option<Vec<BlockEntityData>> {
        let stored = self.chunks.stored_block_entities(chunk)?.to_vec();
        let mut list: Vec<BlockEntityData> = stored
            .into_iter()
            .filter(|data| {
                let state = self.block(data.pos);
                data.kind == Some(state.block().info().block_entity) && !modelled(state)
            })
            .collect();
        for (pos, entity) in self.block_entities.in_chunk(chunk) {
            let state = self.block(pos);
            let mut nbt = save(entity, state, pos);
            self.listener_uuids(entity, &mut nbt);
            self.block_entities.add_kept(pos, &mut nbt);
            let mut bytes = Vec::new();
            if let Err(e) = hybrid_nbt::write::write_stored_compound(&nbt, &mut bytes) {
                log::error!(
                    "Cannot save the block entity {:?} at {pos:?}: {e}",
                    nbt.get("id")
                );
                continue;
            }
            let kind = match nbt.get("id") {
                Some(Tag::String(id)) => hybrid_data::registry::BLOCK_ENTITY_TYPE.id(id),
                _ => None,
            };
            list.push(BlockEntityData {
                pos,
                kind,
                nbt: bytes.into(),
            });
        }
        Some(list)
    }

    /// Whether `list` is what `chunk` stores already.
    fn stores_block_entities(&self, chunk: ChunkPos, list: &[BlockEntityData]) -> bool {
        self.chunks.stored_block_entities(chunk).is_some_and(|c| {
            c.len() == list.len()
                && c.iter()
                    .zip(list)
                    .all(|(a, b)| a.pos == b.pos && a.kind == b.kind && a.nbt == b.nbt)
        })
    }

    pub(super) fn put_block_entities(&mut self, chunk: ChunkPos, list: Vec<BlockEntityData>) {
        let unchanged = self.stores_block_entities(chunk, &list);
        if !unchanged && let Some(target) = self.chunks.block_entities_mut(chunk) {
            *target = list;
        }
        self.block_entities.touched.remove(&chunk);
        self.block_entities.mark_written(chunk);
    }

    /// The chunk runtime's tick (`Chunks::tick`) with the block entities of chunks that unload
    /// written back first and those of chunks that became live loaded.
    pub fn tick_chunk_runtime(&mut self) {
        let mut chunks = std::mem::take(&mut self.chunk_scratch);
        chunks.clear();
        self.chunks.unloading_next_tick(&mut chunks);
        for &chunk in &chunks {
            self.write_block_entities(chunk);
        }
        hybrid_world::chunks::Chunks::tick_with_unloads(
            self,
            |level| &mut level.chunks,
            |level, ready| {
                if let Some(hooks) = level.hooks_for(crate::hooks::EventKind::ChunkUnload) {
                    for &chunk in ready {
                        let mut ev = crate::hooks::Event {
                            pos: BlockPos::new(chunk.x, 0, chunk.z),
                            ..crate::hooks::Event::new(crate::hooks::EventKind::ChunkUnload)
                        };
                        hooks.event(crate::hooks::HookWorld::of(level), &mut ev);
                    }
                }
            },
        );
        for &chunk in &chunks {
            if !self.chunks.is_loaded_full(chunk) {
                self.block_entities.remove_chunk(chunk);
            }
        }
        chunks.clear();
        self.finish_promotions(&mut chunks, crate::hooks::LentWrites::World);
        self.apply_visibility();
        self.chunk_scratch = chunks;
    }

    /// Lets chunks a player waits for go live between ticks ([`Chunks::promote_between_ticks`])
    /// with what [`Level::tick_chunk_runtime`] and [`Level::post_process`] do for chunks that
    /// became live, so they can be sent before the next tick. Only on the world's thread
    /// between ticks. Returns whether any chunk went live.
    ///
    /// [`Chunks::promote_between_ticks`]: hybrid_world::chunks::Chunks::promote_between_ticks
    pub fn promote_between_ticks(&mut self, chunks: &[ChunkPos]) -> bool {
        if !self.chunks.promote_between_ticks(chunks) {
            return false;
        }
        self.finish_promotions(&mut Vec::new(), crate::hooks::LentWrites::World);
        self.apply_visibility();
        self.post_process();
        true
    }

    /// Brings the chunks to the levels of the tickets moved since the last chunk tick and lets
    /// those that start ticking with them tick
    /// ([`Chunks::apply_tickets_between_ticks`]), with what [`Level::tick_chunk_runtime`] and
    /// [`Level::post_process`] do for chunks that became live. Only on the world's thread
    /// between ticks.
    ///
    /// [`Chunks::apply_tickets_between_ticks`]: hybrid_world::chunks::Chunks::apply_tickets_between_ticks
    pub fn apply_tickets_between_ticks(&mut self) {
        self.chunks.apply_tickets_between_ticks();
        self.finish_promotions(&mut Vec::new(), crate::hooks::LentWrites::World);
        self.apply_visibility();
        self.post_process();
    }

    /// Makes saved ticket chunks readable before the world opens. Preparation may run on a
    /// worker before the world is attached, so leave notifications to the usual owner.
    pub fn prepare_chunk_runtime(&mut self) {
        self.chunks.prepare_tick();
        self.prepare_promoted();
    }

    pub(super) fn activate_promoted(&mut self, chunks: &mut Vec<ChunkPos>) {
        let start = chunks.len();
        self.chunks.take_promoted(chunks);
        for &chunk in &chunks[start..] {
            self.take_generation_entities(chunk);
            self.load_block_entities(chunk);
        }
    }

    /// Fires `CHUNK_LOAD` for chunks that became live (`flags` 1: generated now); the
    /// handlers' writes within `writes` apply at once, as on Paper. The chunk runtime's tick,
    /// the promotions between ticks and the loads plugins ask for run no action that depends
    /// on the world and lend [`crate::hooks::LentWrites::World`]; a synchronous load inside a
    /// running game action ([`Level::load_chunk`]) lends the chunks' plugin data only.
    pub(super) fn finish_promotions(
        &mut self,
        chunks: &mut Vec<ChunkPos>,
        writes: crate::hooks::LentWrites,
    ) {
        if !self.prepared_chunks.is_empty() {
            std::mem::swap(chunks, &mut self.prepared_chunks);
        }
        self.activate_promoted(chunks);
        let Some(hooks) = self.hooks_for(crate::hooks::EventKind::ChunkLoad) else {
            return;
        };
        for &chunk in chunks.iter() {
            let mut ev = crate::hooks::Event {
                pos: BlockPos::new(chunk.x, 0, chunk.z),
                flags: u32::from(self.chunks.generated_now(chunk)),
                ..crate::hooks::Event::new(crate::hooks::EventKind::ChunkLoad)
            };
            let mut lent = crate::hooks::LentLevel {
                writes,
                ..crate::hooks::LentLevel::of(self)
            };
            hooks.event_level(&mut lent, &mut ev);
        }
    }

    /// The chunks that became live in the last [`Level::tick_chunk_runtime`].
    pub fn promoted_chunks(&self) -> &[ChunkPos] {
        &self.chunk_scratch
    }

    /// Saves the world's chunks with their live block entities written back. `flush` waits
    /// until everything is on disk and first completes the pending entity loads
    /// (`PersistentEntitySectionManager.saveAll`).
    pub fn save(&mut self, flush: bool) {
        self.save_on(flush, &super::tiles::inline_fork);
    }

    /// [`Level::save`] whose block entities and entities are serialized on `fork`'s threads
    /// (a joint save point between ticks); they are written back in the same order.
    pub fn save_on(&mut self, flush: bool, fork: &Fork<'_>) {
        if flush {
            self.load_pending_entities();
        }
        let mut chunks: Vec<ChunkPos> = self.block_entities.chunks.keys().copied().collect();
        chunks.extend(self.block_entities.touched.iter().copied());
        chunks.sort_unstable_by_key(|c| (c.x, c.z));
        chunks.dedup();
        // The comparison with the stored lists runs on the threads too.
        let lists = fork_map(fork, &chunks, |chunk| {
            self.block_entity_list(chunk)
                .map(|list| (self.stores_block_entities(chunk, &list), list))
        });
        for (chunk, list) in chunks.into_iter().zip(lists) {
            match list {
                Some((true, _)) => {
                    self.block_entities.touched.remove(&chunk);
                    self.block_entities.mark_written(chunk);
                }
                Some((false, list)) => self.put_block_entities(chunk, list),
                None => {}
            }
        }
        self.write_all_entities(fork);
        self.write_all_poi();
        self.chunks.save_all(flush);
    }

    /// The full ones of `chunks` as they are now, with their live block entities, entities and
    /// POI written back, for a checkpoint of a session recording (#392); the chunks are shared,
    /// not copied, and saving goes on as before.
    pub fn checkpoint(
        &mut self,
        chunks: &[ChunkPos],
    ) -> Vec<hybrid_world::chunks::CheckpointChunk> {
        self.flush_poi_changes();
        chunks
            .iter()
            .filter_map(|&chunk| {
                self.chunks.chunk(chunk)?;
                self.write_block_entities(chunk);
                self.write_loaded_entities(chunk);
                self.write_poi(chunk);
                self.chunks.checkpoint(chunk)
            })
            .collect()
    }
}

/// `BlockEntity.getUpdatePacket` of the block entity at `pos`: its client data, `None` without
/// a block entity there or for kinds whose client data is empty.
pub fn update_packet(
    level: &Level,
    pos: BlockPos,
) -> Option<hybrid_protocol::packets::play::clientbound::BlockEntityData> {
    let entity = level.block_entity(pos)?;
    let state = level.block(pos);
    let kind = state.block().info().block_entity;
    if kind == u16::MAX {
        return None;
    }
    let tag = update_tag(entity, state)?;
    let mut nbt = Vec::new();
    hybrid_nbt::write::write_network_compound(&tag, &mut nbt).ok()?;
    Some(
        hybrid_protocol::packets::play::clientbound::BlockEntityData {
            pos,
            kind: i32::from(kind),
            nbt,
        },
    )
}

/// `BlockEntity.getUpdateTag`: what clients see of a block entity, `None` for kinds whose
/// client data is empty.
pub fn update_tag(entity: &BlockEntity, state: BlockState) -> Option<Compound> {
    // Vanilla's tags are hash maps: their entries go out in hash order.
    let mut tag = update_tag_entries(entity, state)?;
    tag.sort_java_hash_order_deep();
    Some(tag)
}

/// The entries of [`update_tag`].
fn update_tag_entries(entity: &BlockEntity, state: BlockState) -> Option<Compound> {
    match entity {
        BlockEntity::Sign(sign) => {
            let mut nbt = Compound::new();
            sign.save(&mut nbt);
            nbt.sort_java_hash_order();
            Some(nbt)
        }
        BlockEntity::Skull(skull) => {
            let mut nbt = Compound::new();
            skull.save(&mut nbt);
            Some(nbt)
        }
        BlockEntity::Banner(banner) => {
            let mut nbt = Compound::new();
            banner.save(&mut nbt);
            Some(nbt)
        }
        BlockEntity::DecoratedPot(pot) => {
            let mut nbt = Compound::new();
            pot.save(&mut nbt);
            Some(nbt)
        }
        BlockEntity::Campfire(campfire) => Some(campfire.update_tag()),
        BlockEntity::Brushable(b) => Some(b.update_tag()),
        // `saveCustomOnly`.
        BlockEntity::Beacon(b) => {
            let mut nbt = Compound::new();
            b.save(&mut nbt);
            Some(nbt)
        }
        BlockEntity::Conduit(c) => {
            let mut nbt = Compound::new();
            c.save(&mut nbt);
            Some(nbt)
        }
        BlockEntity::Spawner(s) => Some(crate::block::spawner::update_tag(s)),
        BlockEntity::TrialSpawner(s) => {
            Some(s.update_tag(crate::block::trial_spawner::TrialState::of(state)))
        }
        BlockEntity::Vault(v) => Some(v.update_tag()),
        BlockEntity::Shelf(shelf) => {
            let mut nbt = Compound::new();
            shelf.save(&mut nbt);
            Some(nbt)
        }
        BlockEntity::CopperGolemStatue(_) => Some(Compound::new()),
        // `saveCustomOnly`: the creaking's UUID.
        BlockEntity::CreakingHeart(h) => {
            let mut nbt = Compound::new();
            h.save(&mut nbt);
            Some(nbt)
        }
        // `saveCustomOnly`: the age for the beam and the exit.
        BlockEntity::EndGateway(gateway) => {
            let mut nbt = Compound::new();
            gateway.save(&mut nbt);
            nbt.sort_java_hash_order();
            Some(nbt)
        }
        BlockEntity::StructureBlock(b) => b.update_tag(),
        BlockEntity::Jigsaw(j) => j.update_tag(),
        BlockEntity::TestBlock(t) => t.update_tag(),
        BlockEntity::TestInstance(t) => t.update_tag(),
        _ => None,
    }
}

// --- Components ------------------------------------------------------------------------------

/// `f` of every item, worked out on `fork`'s threads in parts of [`SAVE_PART`] items, in the
/// items' order.
pub(super) fn fork_map<T: Send>(
    fork: &Fork<'_>,
    items: &[ChunkPos],
    f: impl Fn(ChunkPos) -> T + Sync,
) -> Vec<T> {
    let parts: Vec<std::sync::Mutex<Vec<T>>> = items
        .chunks(SAVE_PART)
        .map(|_| std::sync::Mutex::default())
        .collect();
    fork(parts.len(), &|i| {
        let part: Vec<T> = items
            .iter()
            .skip(i * SAVE_PART)
            .take(SAVE_PART)
            .map(|&item| f(item))
            .collect();
        *parts[i]
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = part;
    });
    parts
        .into_iter()
        .flat_map(|part| {
            part.into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        })
        .collect()
}

/// Chunks per job of [`fork_map`].
pub(super) const SAVE_PART: usize = 64;
