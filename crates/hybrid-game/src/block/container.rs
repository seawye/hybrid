//! Container blocks and their block entities (`BaseContainerBlockEntity` and its users):
//! chests (single and double, trapped, copper), barrels, shulker boxes, ender chests,
//! dispensers, droppers and the inventory of hoppers; furnaces are in [`super::furnace`].
//!
//! The stacks of a container live in its block entity ([`Container`], [`BlockEntity::Hopper`],
//! [`BlockEntity::Furnace`]); [`items`] and [`items_mut`] reach them by position. Using a
//! container block asks the level to open a menu ([`Level::request_menu`]); the player side
//! ([`crate::menu::container`]) opens it and counts the viewers back here
//! ([`start_open`], [`stop_open`]): lid block events, sounds, the barrel's `open` state and the
//! trapped chest's signal follow the viewer count like Vanilla's `ContainerOpenersCounter`.

use crate::actions::{BlockNbt, Game, MobMount};

use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_block::PosExt;
use hybrid_data::block::property::{CHEST_TYPE, FACING, LEVEL, OPEN};
use hybrid_data::block::values::ChestType;
use hybrid_data::block::{BlockId, BlockKind, BlockState};
use hybrid_nbt::Compound;
use hybrid_protocol::text::Component;
use hybrid_world::entity::EntityId;

use super::{BlockBehaviour, Interaction, UseContext, sound_id};
use crate::item::ItemStack;
use crate::recipe::CookingKind;
use crate::state::level::Level;
use crate::state::level::block_entity::BlockEntity;
use crate::state::menu::container::MenuRequest;
use crate::state::menu::container::Storage;
use crate::state::menu::container::kind::MenuKind;

mod shulker;

pub use shulker::shulker_box_shape;
pub(crate) use shulker::shulker_tick;

mod access;
pub use access::*;
#[cfg(test)]
mod access_tests;

/// `SoundSource.BLOCKS`.
const BLOCKS: u8 = 4;

pub use crate::state::block::container::{Container, LidStatus, ShulkerLid};

impl Container {
    /// An empty container with `size` slots.
    pub fn new(size: usize) -> Container {
        Container {
            items: vec![ItemStack::EMPTY; size].into_boxed_slice(),
            custom_name: None,
            loot_table: None,
            loot_seed: 0,
            openers: 0,
            lock: None,
            lid: None,
            plugin_open: false,
            max_stack: None,
        }
    }
}

/// What kind of container a block is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Chests and copper chests.
    Chest,
    /// Trapped chests.
    TrappedChest,
    /// Barrels.
    Barrel,
    /// Shulker boxes.
    ShulkerBox,
    /// Dispensers.
    Dispenser,
    /// Droppers.
    Dropper,
    /// Hoppers.
    Hopper,
    /// Ender chests (the stacks are the player's).
    EnderChest,
    /// Furnaces, blast furnaces, smokers.
    Furnace(CookingKind),
    /// Crafting tables (no block entity).
    CraftingTable,
    /// Stonecutters.
    Stonecutter,
    /// Anvils (all damage stages).
    Anvil,
    /// Grindstones.
    Grindstone,
    /// Smithing tables.
    SmithingTable,
    /// Brewing stands.
    BrewingStand,
    /// Enchanting tables (their block entity only animates the book).
    EnchantingTable,
    /// Looms (no block entity).
    Loom,
    /// Cartography tables (no block entity).
    CartographyTable,
    Beacon,
}

/// The container kind of a block.
pub fn kind_of(block: BlockId) -> Option<Kind> {
    Some(match block.info().kind {
        BlockKind::ChestBlock
        | BlockKind::CopperChestBlock
        | BlockKind::WeatheringCopperChestBlock => Kind::Chest,
        BlockKind::TrappedChestBlock => Kind::TrappedChest,
        BlockKind::BarrelBlock => Kind::Barrel,
        BlockKind::ShulkerBoxBlock => Kind::ShulkerBox,
        BlockKind::DispenserBlock => Kind::Dispenser,
        BlockKind::DropperBlock => Kind::Dropper,
        BlockKind::HopperBlock => Kind::Hopper,
        BlockKind::EnderChestBlock => Kind::EnderChest,
        BlockKind::FurnaceBlock => Kind::Furnace(CookingKind::Smelting),
        BlockKind::BlastFurnaceBlock => Kind::Furnace(CookingKind::Blasting),
        BlockKind::SmokerBlock => Kind::Furnace(CookingKind::Smoking),
        BlockKind::CraftingTableBlock => Kind::CraftingTable,
        BlockKind::StonecutterBlock => Kind::Stonecutter,
        BlockKind::AnvilBlock => Kind::Anvil,
        BlockKind::GrindstoneBlock => Kind::Grindstone,
        BlockKind::SmithingTableBlock => Kind::SmithingTable,
        BlockKind::BrewingStandBlock => Kind::BrewingStand,
        BlockKind::EnchantingTableBlock => Kind::EnchantingTable,
        BlockKind::LoomBlock => Kind::Loom,
        BlockKind::CartographyTableBlock => Kind::CartographyTable,
        BlockKind::BeaconBlock => Kind::Beacon,
        _ => return None,
    })
}

/// Slots of a [`Container`] block entity kind.
pub fn size_of(kind: Kind) -> usize {
    match kind {
        Kind::Chest | Kind::TrappedChest | Kind::Barrel | Kind::ShulkerBox | Kind::EnderChest => 27,
        Kind::Dispenser | Kind::Dropper => 9,
        Kind::Hopper => 5,
        Kind::Furnace(_) => 3,
        Kind::BrewingStand => 5,
        Kind::CraftingTable
        | Kind::Stonecutter
        | Kind::Anvil
        | Kind::Grindstone
        | Kind::SmithingTable
        | Kind::EnchantingTable
        | Kind::Loom
        | Kind::CartographyTable
        | Kind::Beacon => 0,
    }
}

/// The new block entity of a container block (`newBlockEntity`).
pub fn new_block_entity(block: BlockId) -> Option<BlockEntity> {
    Some(match kind_of(block)? {
        Kind::EnderChest => BlockEntity::EnderChest {
            openers: 0,
            plugin_open: false,
        },
        Kind::Furnace(kind) => BlockEntity::Furnace(Box::new(super::furnace::Furnace::new(kind))),
        Kind::BrewingStand => BlockEntity::BrewingStand(Box::default()),
        Kind::Hopper
        | Kind::CraftingTable
        | Kind::Stonecutter
        | Kind::Anvil
        | Kind::Grindstone
        | Kind::SmithingTable
        | Kind::EnchantingTable
        | Kind::Loom
        | Kind::CartographyTable
        | Kind::Beacon => return None,
        Kind::ShulkerBox => {
            let mut container = Container::new(size_of(Kind::ShulkerBox));
            container.lid = Some(ShulkerLid::default());
            BlockEntity::Container(Box::new(container))
        }
        kind => BlockEntity::Container(Box::new(Container::new(size_of(kind)))),
    })
}

/// Fills the behaviours of the container blocks.
pub(super) fn fill(block: BlockId, b: &mut BlockBehaviour) {
    let Some(kind) = kind_of(block) else {
        return;
    };
    b.use_without_item = Some(use_without_item);
    match kind {
        Kind::Chest | Kind::TrappedChest | Kind::EnderChest | Kind::ShulkerBox => {
            b.trigger_event = Some(trigger_event);
        }
        _ => {}
    }
    if matches!(
        kind,
        Kind::Chest | Kind::TrappedChest | Kind::EnderChest | Kind::Barrel
    ) {
        b.tick = Some(recheck_openers);
    }
    match kind {
        Kind::Chest
        | Kind::TrappedChest
        | Kind::Barrel
        | Kind::ShulkerBox
        | Kind::Furnace(_)
        | Kind::BrewingStand => {
            b.affect_neighbors_after_removal = Some(super::dispenser::container_removed);
            b.analog_output = Some(super::dispenser::container_signal);
        }
        _ => {}
    }
    if matches!(
        kind,
        Kind::Chest | Kind::TrappedChest | Kind::Barrel | Kind::EnderChest
    ) {
        b.tick = Some(recheck_open);
    }
    if kind == Kind::TrappedChest {
        b.signal = Some(trapped_chest_signal);
        b.direct_signal = Some(trapped_chest_direct_signal);
    }
}

/// `TrappedChestBlock.getSignal`: the number of viewers, at most 15.
fn trapped_chest_signal(level: &Level, _: BlockState, pos: BlockPos, _: Direction) -> i32 {
    match level.block_entity(pos) {
        Some(BlockEntity::Container(c)) => c.openers.clamp(0, 15),
        _ => 0,
    }
}

/// `TrappedChestBlock.getDirectSignal`: only up.
fn trapped_chest_direct_signal(
    level: &Level,
    state: BlockState,
    pos: BlockPos,
    d: Direction,
) -> i32 {
    if d == Direction::Up {
        trapped_chest_signal(level, state, pos, d)
    } else {
        0
    }
}

/// `triggerEvent(1, count)` of chests, ender chests and shulker boxes: the lid animation goes
/// to the clients.
fn trigger_event(level: &mut Level, _: BlockState, pos: BlockPos, a: i32, b: i32) -> bool {
    let Some(entity) = level.block_entity_mut(pos) else {
        return false;
    };
    // `ShulkerBoxBlockEntity.triggerEvent`: the viewer count starts the lid moving.
    if a == 1
        && let BlockEntity::Container(c) = entity
        && let Some(lid) = c.lid.as_mut()
    {
        match b {
            0 => lid.status = LidStatus::Closing,
            1 => lid.status = LidStatus::Opening,
            _ => {}
        }
    }
    a == 1
}

/// Whether the container at `pos` (or the other half of its double chest) still has a loot
/// table to roll: what [`unpack_for_signal`] would unpack.
pub fn has_pending_loot(level: &Level, pos: BlockPos) -> bool {
    if super::chest_loot::has_loot(level, pos) {
        return true;
    }
    let state = level.block(pos);
    if !matches!(
        kind_of(state.block()),
        Some(Kind::Chest | Kind::TrappedChest)
    ) {
        return false;
    }
    let side = match state.get(CHEST_TYPE) {
        Some(ChestType::Left) => hybrid_block::clockwise,
        Some(ChestType::Right) => hybrid_block::counter_clockwise,
        _ => return false,
    };
    let facing = state.get(FACING).unwrap_or(Direction::North);
    super::chest_loot::has_loot(level, pos.relative(side(facing)))
}

/// `getRedstoneSignalFromContainer` reads every slot through `getItem`, which rolls the loot
/// table of a `RandomizableContainer` first: the container a comparator reads at `pos` (both
/// halves of a double chest; nothing for a blocked chest, whose container is `null`) is
/// unpacked before its analog output, which only reads the level.
pub fn unpack_for_signal(level: &mut Level, pos: BlockPos) {
    if !has_pending_loot(level, pos) {
        return;
    }
    let state = level.block(pos);
    if !matches!(
        kind_of(state.block()),
        Some(Kind::Chest | Kind::TrappedChest)
    ) {
        super::chest_loot::unpack_when_ready(level, pos);
        return;
    }
    match menu_provider(level, state, pos).map(|r| r.storage) {
        Some(Storage::Double(a, b)) => {
            super::chest_loot::unpack_when_ready(level, a);
            super::chest_loot::unpack_when_ready(level, b);
        }
        Some(_) => {
            super::chest_loot::unpack_when_ready(level, pos);
        }
        None => {}
    }
}

/// `useWithoutItem` of every container block: the menu opens (`player.openMenu`).
fn use_without_item(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    context: &UseContext,
) -> Interaction {
    if let Some(request) = menu_provider(level, state, pos) {
        level.request_menu(MenuRequest {
            player: Some(context.player),
            ..request
        });
        // `PiglinAi.angerNearbyPiglins(level, player, true)` of chests, barrels, ender chests
        // and shulker boxes.
        if matches!(
            kind_of(state.block()),
            Some(
                Kind::Chest
                    | Kind::TrappedChest
                    | Kind::Barrel
                    | Kind::EnderChest
                    | Kind::ShulkerBox
            )
        ) {
            level.output().piglin_anger.push((context.player, true));
        }
    }
    Interaction::Success
}

/// The text component of a translation key.
fn title(key: &str) -> Component {
    Component::translatable(key, vec![])
}

/// `getMenuProvider(state, level, pos)`: the menu a block opens, `None` if it cannot open
/// now (blocked chests and shulker boxes). Spectators open menus through this directly.
pub fn menu_provider(level: &Level, state: BlockState, pos: BlockPos) -> Option<MenuRequest> {
    menu_provider_for(level, state, pos, false)
}

/// `state.getMenuProvider(level, pos)` as a spectator's click asks for it: ender chests have
/// none (their block entity is no `MenuProvider`), a shulker box has one whatever its lid
/// (the lid test is `useWithoutItem`'s).
pub fn spectator_menu_provider(
    level: &Level,
    state: BlockState,
    pos: BlockPos,
) -> Option<MenuRequest> {
    menu_provider_for(level, state, pos, true)
}

fn menu_provider_for(
    level: &Level,
    state: BlockState,
    pos: BlockPos,
    spectator: bool,
) -> Option<MenuRequest> {
    let kind = kind_of(state.block())?;
    let named = |default: &str| custom_title(level, pos, default);
    let request = |menu: MenuKind, storage: Storage, title: Component| {
        menu_request(state, pos, menu, storage, title)
    };
    match kind {
        Kind::Chest | Kind::TrappedChest => {
            if !matches!(level.block_entity(pos), Some(BlockEntity::Container(_)))
                || chest_blocked(level, pos)
            {
                return None;
            }
            match double_chest_partner(level, state, pos) {
                Some(other) => {
                    if chest_blocked(level, other) {
                        return None;
                    }
                    // `FIRST` (the right half) holds slots 0–26.
                    let right_first = state.get(CHEST_TYPE) == Some(ChestType::Right);
                    let (first, second) = if right_first {
                        (pos, other)
                    } else {
                        (other, pos)
                    };
                    let name = |p: BlockPos| match level.block_entity(p) {
                        Some(BlockEntity::Container(c)) => c.custom_name.clone(),
                        _ => None,
                    };
                    let title = name(first)
                        .or_else(|| name(second))
                        .unwrap_or_else(|| self::title("container.chestDouble"));
                    Some(request(
                        MenuKind::Generic { rows: 6 },
                        Storage::Double(first, second),
                        title,
                    ))
                }
                // `ChestBlockEntity.createMenu`: a jukebox below makes it the playlist menu.
                None => Some(request(
                    if matches!(
                        level.block_entity(pos.below()),
                        Some(BlockEntity::Jukebox(_))
                    ) {
                        MenuKind::Jukebox
                    } else {
                        MenuKind::Generic { rows: 3 }
                    },
                    Storage::Block(pos),
                    named("container.chest"),
                )),
            }
        }
        Kind::Barrel => Some(request(
            MenuKind::Generic { rows: 3 },
            Storage::Block(pos),
            named("container.barrel"),
        )),
        Kind::ShulkerBox => {
            let Some(BlockEntity::Container(c)) = level.block_entity(pos) else {
                return None;
            };
            // `ShulkerBoxBlock.canOpen`: only a closed lid can be blocked.
            let closed = c.lid.is_none_or(|lid| lid.status == LidStatus::Closed);
            if !spectator && closed && shulker_lid_blocked(level, state, pos) {
                return None;
            }
            Some(request(
                MenuKind::ShulkerBox,
                Storage::Block(pos),
                named("container.shulkerBox"),
            ))
        }
        Kind::Dispenser => Some(request(
            MenuKind::Dispenser,
            Storage::Block(pos),
            named("container.dispenser"),
        )),
        Kind::Dropper => Some(request(
            MenuKind::Dispenser,
            Storage::Block(pos),
            named("container.dropper"),
        )),
        Kind::Hopper => Some(request(
            MenuKind::Hopper,
            Storage::Block(pos),
            named("container.hopper"),
        )),
        Kind::EnderChest => {
            if spectator
                || !matches!(
                    level.block_entity(pos),
                    Some(BlockEntity::EnderChest { .. })
                )
            {
                return None;
            }
            let above = pos.above();
            if Level::is_redstone_conductor(level.block(above)) {
                return None;
            }
            Some(request(
                MenuKind::Generic { rows: 3 },
                Storage::Ender(pos),
                title("container.enderchest"),
            ))
        }
        _ => local_menu_provider(level, state, pos, kind),
    }
}

/// `menu_provider_for` for furnaces and the blocks with a menu of their own (crafting table,
/// enchanting table, brewing stand, stonecutter, anvil, grindstone, smithing table, loom,
/// beacon, cartography table).
fn local_menu_provider(
    level: &Level,
    state: BlockState,
    pos: BlockPos,
    kind: Kind,
) -> Option<MenuRequest> {
    let named = |default: &str| custom_title(level, pos, default);
    let request = |menu: MenuKind, storage: Storage, title: Component| {
        menu_request(state, pos, menu, storage, title)
    };
    match kind {
        Kind::Furnace(cooking) => {
            let key = match cooking {
                CookingKind::Blasting => "container.blast_furnace",
                CookingKind::Smoking => "container.smoker",
                _ => "container.furnace",
            };
            Some(request(
                MenuKind::Furnace(cooking),
                Storage::Block(pos),
                named(key),
            ))
        }
        Kind::CraftingTable => Some(request(
            MenuKind::Crafting,
            Storage::Local,
            title("container.crafting"),
        )),
        Kind::EnchantingTable => Some(request(
            MenuKind::Enchantment,
            Storage::Local,
            named("container.enchant"),
        )),
        Kind::BrewingStand => Some(request(
            MenuKind::BrewingStand,
            Storage::Block(pos),
            named("container.brewing"),
        )),
        Kind::Stonecutter => Some(request(
            MenuKind::Stonecutter,
            Storage::Local,
            title("container.stonecutter"),
        )),
        Kind::Anvil => Some(request(
            MenuKind::Anvil,
            Storage::Local,
            title("container.repair"),
        )),
        Kind::Grindstone => Some(request(
            MenuKind::Grindstone,
            Storage::Local,
            title("container.grindstone_title"),
        )),
        Kind::SmithingTable => Some(request(
            MenuKind::Smithing,
            Storage::Local,
            title("container.upgrade"),
        )),
        Kind::Loom => Some(request(
            MenuKind::Loom,
            Storage::Local,
            title("container.loom"),
        )),
        Kind::Beacon => Some(request(
            MenuKind::Beacon,
            Storage::Block(pos),
            named("container.beacon"),
        )),
        Kind::CartographyTable => Some(request(
            MenuKind::CartographyTable,
            Storage::Local,
            title("container.cartography_table"),
        )),
        // The others are handled by `menu_provider_for`.
        Kind::Chest | Kind::TrappedChest | Kind::Barrel | Kind::ShulkerBox => None,
        Kind::Dispenser | Kind::Dropper | Kind::Hopper | Kind::EnderChest => None,
    }
}

/// The custom name of the block entity at `pos`, else the title `default`.
fn custom_title(level: &Level, pos: BlockPos, default: &str) -> Component {
    match level.block_entity(pos) {
        Some(BlockEntity::Container(c)) => c.custom_name.clone(),
        Some(BlockEntity::Hopper(h)) => h.custom_name.clone(),
        Some(BlockEntity::Furnace(f)) => f.custom_name.clone(),
        Some(BlockEntity::BrewingStand(b)) => b.custom_name.clone(),
        Some(BlockEntity::Beacon(b)) => b.custom_name.clone(),
        Some(BlockEntity::EnchantingTable(name)) => name.as_deref().cloned(),
        _ => None,
    }
    .unwrap_or_else(|| title(default))
}

/// The menu request of the block `state` at `pos`.
fn menu_request(
    state: BlockState,
    pos: BlockPos,
    menu: MenuKind,
    storage: Storage,
    title: Component,
) -> MenuRequest {
    MenuRequest {
        player: None,
        menu,
        storage,
        title,
        pos,
        block: state.block(),
    }
}

/// `Direction.getClockWise` (around Y).
fn clockwise(d: Direction) -> Direction {
    match d {
        Direction::North => Direction::East,
        Direction::East => Direction::South,
        Direction::South => Direction::West,
        Direction::West => Direction::North,
        other => other,
    }
}

/// `ChestBlock.isChestBlockedAt`: a redstone conductor or a sitting cat above.
pub fn chest_blocked(level: &Level, pos: BlockPos) -> bool {
    chest_blocked_with(level, &level.entities, pos)
}

/// [`chest_blocked`] with the entities `ents` (a mob's tick holds them).
pub(crate) fn chest_blocked_with(
    level: &Level,
    ents: &crate::state::Entities,
    pos: BlockPos,
) -> bool {
    let above = pos.above();
    Level::is_redstone_conductor(level.block(above)) || cat_sitting_on(ents, pos)
}

/// `isCatSittingOnChest`: a cat in its sitting pose in the block above.
fn cat_sitting_on(ents: &crate::state::Entities, pos: BlockPos) -> bool {
    let (x, y, z) = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
    let above = hybrid_base::Aabb::new(x, y + 1.0, z, x + 1.0, y + 2.0, z + 1.0);
    let mut sitting = false;
    ents.store.for_each_in(&above, false, |id| {
        sitting |= ents
            .mob(id)
            .is_some_and(|m| m.kind == crate::mob_kind::Kind::Cat && m.in_sitting_pose);
    });
    sitting
}

/// The other half of a double chest (`ChestBlock.getConnectedBlockPos`), if it is there.
pub fn double_chest_partner(level: &Level, state: BlockState, pos: BlockPos) -> Option<BlockPos> {
    let kind = state.get(CHEST_TYPE)?;
    if kind == ChestType::Single {
        return None;
    }
    let facing = state.get(FACING)?;
    let connected = if kind == ChestType::Left {
        clockwise(facing)
    } else {
        clockwise(facing).opposite()
    };
    let other = pos.relative(connected);
    let other_state = level.block(other);
    (other_state.block() == state.block()
        && other_state.get(CHEST_TYPE) != Some(ChestType::Single)
        && other_state.get(CHEST_TYPE) != Some(kind)
        && other_state.get(FACING) == state.get(FACING)
        && matches!(level.block_entity(other), Some(BlockEntity::Container(_))))
    .then_some(other)
}

/// `ShulkerBoxBlock.canOpen` for a closed box: the half block the lid opens into must be
/// free of block collisions.
fn shulker_lid_blocked(level: &Level, state: BlockState, pos: BlockPos) -> bool {
    let facing = state.get(FACING).unwrap_or(Direction::Up);
    let [dx, dy, dz] = facing.normal();
    let (x, y, z) = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
    // `Shulker.getProgressDeltaAabb(1, facing, 0, 0.5)`: the block box moved 0–0.5 blocks
    // in `facing`, minus the box itself, deflated by 1e-6.
    let e = 1.0e-6;
    let span = |d: i32| match d {
        1 => (1.0, 1.5),
        -1 => (-0.5, 0.0),
        _ => (0.0, 1.0),
    };
    let (x0, x1) = span(dx);
    let (y0, y1) = span(dy);
    let (z0, z1) = span(dz);
    let min = (x0, y0, z0);
    let max = (x1, y1, z1);
    let lid = Aabb::new(
        x + min.0 + e,
        y + min.1 + e,
        z + min.2 + e,
        x + max.0 - e,
        y + max.1 - e,
        z + max.2 - e,
    );
    let other = pos.relative(facing);
    let other_state = level.block(other);
    let (ox, oy, oz) = (f64::from(other.x), f64::from(other.y), f64::from(other.z));
    other_state.collision_shape().iter().any(|b| {
        Aabb::new(
            b[0] + ox,
            b[1] + oy,
            b[2] + oz,
            b[3] + ox,
            b[4] + oy,
            b[5] + oz,
        )
        .intersects(&lid)
    })
}

// --- Stacks ----------------------------------------------------------------------------------

/// The stacks of the container block entity at `pos`.
pub fn items(level: &Level, pos: BlockPos) -> Option<&[ItemStack]> {
    match level.block_entity(pos)? {
        BlockEntity::Container(c) => Some(&c.items),
        BlockEntity::Hopper(h) => Some(&h.items),
        BlockEntity::Furnace(f) => Some(&f.items),
        BlockEntity::BrewingStand(b) => Some(&b.items),
        BlockEntity::DecoratedPot(p) => Some(std::slice::from_ref(&p.item)),
        BlockEntity::ChiseledBookshelf(b) => Some(&b.items),
        BlockEntity::Crafter(c) => Some(&c.items),
        BlockEntity::Jukebox(j) => Some(std::slice::from_ref(&j.item)),
        BlockEntity::Shelf(s) => Some(&s.items),
        _ => None,
    }
}

/// The stacks of the container block entity at `pos`, mutably.
pub fn items_mut(level: &mut Level, pos: BlockPos) -> Option<&mut [ItemStack]> {
    match level.block_entity_mut(pos)? {
        BlockEntity::Container(c) => Some(&mut c.items),
        BlockEntity::Hopper(h) => Some(&mut h.items),
        BlockEntity::Furnace(f) => Some(&mut f.items),
        BlockEntity::BrewingStand(b) => Some(&mut b.items),
        BlockEntity::DecoratedPot(p) => Some(std::slice::from_mut(&mut p.item)),
        BlockEntity::ChiseledBookshelf(b) => Some(&mut b.items),
        BlockEntity::Crafter(c) => Some(&mut c.items),
        BlockEntity::Jukebox(j) => Some(std::slice::from_mut(&mut j.item)),
        BlockEntity::Shelf(s) => Some(&mut s.items),
        _ => None,
    }
}

/// `BlockEntity.setChanged`: comparators next to the container read it again.
pub fn set_changed(level: &mut Level, pos: BlockPos) {
    let state = level.block(pos);
    if !state.is_air() {
        level.update_neighbour_for_output_signal(pos, state.block());
    }
}

/// `BlockEntity.preRemoveSideEffects` of containers: the stacks drop (`Containers
/// .dropContents`); shulker boxes keep theirs (their item carries them); furnaces also pop
/// the experience of their recipes.
pub(crate) fn pre_remove_side_effects(
    drops: &mut super::drops::BreakDrops,
    level: &mut Level,
    pos: BlockPos,
    old: BlockState,
    entity: &BlockEntity,
) {
    let items: &[ItemStack] = match entity {
        BlockEntity::Container(c) => {
            // The removed block: the level may hold its replacement already.
            if kind_of(old.block()) == Some(Kind::ShulkerBox) {
                return;
            }
            &c.items
        }
        BlockEntity::Hopper(h) => &h.items,
        BlockEntity::Furnace(f) => &f.items,
        BlockEntity::BrewingStand(b) => &b.items,
        BlockEntity::Crafter(c) => &c.items,
        // `CampfireBlockEntity.preRemoveSideEffects`; bookshelves and pots are containers.
        BlockEntity::Campfire(c) => &c.items,
        BlockEntity::ChiseledBookshelf(b) => &b.items,
        BlockEntity::DecoratedPot(p) => std::slice::from_ref(&p.item),
        BlockEntity::Shelf(s) => &s.items,
        _ => return,
    };
    // Every slot draws its drop position, empty ones too.
    let items: Vec<ItemStack> = items.to_vec();
    for stack in items {
        drop_into(level, pos, stack, drops);
    }
}

/// `Containers.dropItemStack` at the block: the stack splits into item entities of 10–30
/// items.
pub fn drop_item_stack(level: &mut Level, pos: BlockPos, stack: ItemStack) {
    drop_into(level, pos, stack, &mut super::drops::BreakDrops::default());
}

fn drop_into(
    level: &mut Level,
    pos: BlockPos,
    mut stack: ItemStack,
    drops: &mut super::drops::BreakDrops,
) {
    // `EntityTypes.ITEM` is 0.25 wide.
    let size = 0.25;
    let center_range = 1.0 - size;
    let half = size / 2.0;
    let xo = f64::from(pos.x) + level.random().next_double() * center_range + half;
    let yo = f64::from(pos.y) + level.random().next_double() * center_range;
    let zo = f64::from(pos.z) + level.random().next_double() * center_range + half;
    while !stack.is_empty() {
        let n = level.random().next_int_bounded(21) + 10;
        let part = stack.split(n);
        // `new ItemEntity(level, x, y, z, stack)` draws its first velocity from the entity's
        // own random, not the level's; it is replaced right after.
        let triangle = |level: &mut Level, mode: f64| {
            let a = level.random().next_double();
            let b = level.random().next_double();
            mode + 0.114_850_001_711_398_36 * (a - b)
        };
        let vx = triangle(level, 0.0);
        let vy = triangle(level, 0.2);
        let vz = triangle(level, 0.0);
        drops.spawn(
            level,
            Vec3::new(xo, yo, zo),
            part,
            Some(Vec3::new(vx, vy, vz)),
            0,
        );
    }
}

// --- Container access (hoppers, droppers) ---------------------------------------------------

/// The `level` of a composter state.
fn composter_level(state: BlockState) -> i32 {
    state.get(LEVEL).unwrap_or(0)
}

// --- Viewers ---------------------------------------------------------------------------------

/// `startOpen(player)`: one more viewer (spectators are not counted); `source` is the opening
/// entity of the `container_open` game event.
pub fn start_open(level: &mut Level, pos: BlockPos, spectator: bool, source: Option<EntityId>) {
    if spectator {
        return;
    }
    let state = level.block(pos);
    if !counts_viewers(state) {
        return;
    }
    match level.block_entity_mut(pos) {
        Some(BlockEntity::Container(c)) => {
            let previous = c.openers;
            c.openers += 1;
            let current = c.openers;
            openers_changed(level, state, pos, previous, current, source);
            if previous == 0 {
                schedule_recheck(level, state, pos);
            }
        }
        Some(BlockEntity::EnderChest { openers, .. }) => {
            let previous = *openers;
            *openers += 1;
            let current = *openers;
            openers_changed(level, state, pos, previous, current, source);
            if previous == 0 {
                schedule_recheck(level, state, pos);
            }
        }
        _ => {}
    }
}

/// `ContainerOpenersCounter.scheduleRecheck`: chests, barrels and ender chests count their
/// viewers again in 5 ticks.
fn schedule_recheck(level: &mut Level, state: BlockState, pos: BlockPos) {
    if matches!(
        kind_of(state.block()),
        Some(Kind::Chest | Kind::TrappedChest | Kind::Barrel | Kind::EnderChest)
    ) {
        level.schedule_block_tick(pos, state.block(), 5);
    }
}

/// `tick` of chests, barrels and ender chests: `recheckOpen` (`recheckOpeners`): the viewers
/// are counted again from the players and copper golems that have the container open near it
/// (a viewer that left without closing no longer counts); while any remain, again in 5 ticks.
fn recheck_open(level: &mut Level, state: BlockState, pos: BlockPos) {
    let (previous, plugin_open) = match level.block_entity(pos) {
        Some(BlockEntity::Container(c)) => (c.openers, c.plugin_open),
        Some(BlockEntity::EnderChest {
            openers,
            plugin_open,
        }) => (*openers, *plugin_open),
        _ => return,
    };
    // `getEntitiesWithContainerOpen`: the box of the block inflated by the interaction range
    // (a player's 4.5) plus 4.
    let range = 4.5 + 4.0;
    let (min, max) = (
        Vec3::new(
            f64::from(pos.x) - range,
            f64::from(pos.y) - range,
            f64::from(pos.z) - range,
        ),
        Vec3::new(
            f64::from(pos.x) + 1.0 + range,
            f64::from(pos.y) + 1.0 + range,
            f64::from(pos.z) + 1.0 + range,
        ),
    );
    let near = |level: &Level, id: EntityId| {
        level.entities.store.get(id).is_some_and(|e| {
            let b = e.aabb();
            b.max_x > min.x
                && b.min_x < max.x
                && b.max_y > min.y
                && b.min_y < max.y
                && b.max_z > min.z
                && b.min_z < max.z
        })
    };
    let mut count = i32::from(plugin_open);
    for (id, p) in level.entities.all_players() {
        if p.unseen() || !near(level, id) {
            continue;
        }
        let viewing = p.inventory.container.as_ref().is_some_and(|m| {
            m.storage_positions()
                .into_iter()
                .flatten()
                .any(|v| v == pos)
        });
        if viewing {
            count += 1;
        }
    }
    for (id, m) in level.entities.all_mobs() {
        if m.kind != crate::mob_kind::Kind::CopperGolem || !near(level, id) {
            continue;
        }
        let golem = Game::golem(m);
        let open = golem.opened_chest.is_some_and(|(opened, c)| {
            opened == pos || matches!(c, ContainerRef::Double(a, b) if a == pos || b == pos)
        });
        if open {
            count += 1;
        }
    }
    match level.block_entity_mut(pos) {
        Some(BlockEntity::Container(c)) => c.openers = count,
        Some(BlockEntity::EnderChest { openers, .. }) => *openers = count,
        _ => return,
    }
    openers_changed(level, state, pos, previous, count, None);
    if count > 0 {
        schedule_recheck(level, state, pos);
    }
}

/// `stopOpen(player)`: one viewer less; `source` is the closing entity of the
/// `container_close` game event.
pub fn stop_open(level: &mut Level, pos: BlockPos, spectator: bool, source: Option<EntityId>) {
    if spectator {
        return;
    }
    let state = level.block(pos);
    if !counts_viewers(state) {
        return;
    }
    match level.block_entity_mut(pos) {
        Some(BlockEntity::Container(c)) if c.openers > 0 => {
            let previous = c.openers;
            c.openers -= 1;
            let current = c.openers;
            openers_changed(level, state, pos, previous, current, source);
        }
        Some(BlockEntity::EnderChest { openers, .. }) if *openers > 0 => {
            let previous = *openers;
            *openers -= 1;
            let current = *openers;
            openers_changed(level, state, pos, previous, current, source);
        }
        _ => {}
    }
}

/// Whether a plugin keeps the lid at `pos` open (Paper's `Lidded.isOpen`); `None` where no
/// lidded container is.
pub fn plugin_open(level: &Level, pos: BlockPos) -> Option<bool> {
    match level.block_entity(pos) {
        Some(BlockEntity::Container(c)) if counts_viewers(level.block(pos)) => Some(c.plugin_open),
        Some(BlockEntity::EnderChest { plugin_open, .. }) => Some(*plugin_open),
        _ => None,
    }
}

/// Paper's `Lidded.open` (true) and `close` (false): the plugin's lid counts as one viewer
/// more, so the lid, its sound and the game events follow as for a player. False where no
/// lidded container is.
pub fn set_plugin_open(level: &mut Level, pos: BlockPos, open: bool) -> bool {
    let state = level.block(pos);
    if !counts_viewers(state) {
        return false;
    }
    let change = |openers: &mut i32, plugin_open: &mut bool| {
        let previous = *openers;
        if *plugin_open != open {
            *plugin_open = open;
            *openers = (*openers + if open { 1 } else { -1 }).max(0);
        }
        (previous, *openers)
    };
    let (previous, current) = match level.block_entity_mut(pos) {
        Some(BlockEntity::Container(c)) => {
            let c = &mut **c;
            change(&mut c.openers, &mut c.plugin_open)
        }
        Some(BlockEntity::EnderChest {
            openers,
            plugin_open,
        }) => change(openers, plugin_open),
        _ => return false,
    };
    if previous != current {
        openers_changed(level, state, pos, previous, current, None);
        if previous == 0 {
            schedule_recheck(level, state, pos);
        }
    }
    true
}

/// Whether the block entity overrides `startOpen`/`stopOpen` (chests, copper chests, barrels,
/// shulker boxes, ender chests). Dispensers, droppers and hoppers keep the empty default: no
/// viewer count, no `container_open`/`container_close` game events.
fn counts_viewers(state: BlockState) -> bool {
    matches!(
        kind_of(state.block()),
        Some(Kind::Chest | Kind::TrappedChest | Kind::Barrel | Kind::ShulkerBox | Kind::EnderChest)
    )
}

/// The delay of `ContainerOpenersCounter.scheduleRecheck`.
const OPENERS_RECHECK_DELAY: i32 = 5;

/// The scheduled tick of chests, ender chests and barrels (`recheckOpen`): an open container
/// checks its viewers again every five ticks. The viewer count here is kept exact by
/// [`start_open`] and [`stop_open`], so only the next check is scheduled.
fn recheck_openers(level: &mut Level, state: BlockState, pos: BlockPos) {
    let open = match level.block_entity(pos) {
        Some(BlockEntity::Container(c)) => c.openers > 0,
        Some(BlockEntity::EnderChest { openers, .. }) => *openers > 0,
        _ => false,
    };
    if open {
        level.schedule_block_tick(pos, state.block(), OPENERS_RECHECK_DELAY);
    }
}

/// `onOpen` / `onClose` / `openerCountChanged` of the kinds that count viewers.
fn openers_changed(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    previous: i32,
    current: i32,
    source: Option<EntityId>,
) {
    let Some(kind) = kind_of(state.block()) else {
        return;
    };
    let opened = previous == 0 && current > 0;
    let closed = previous > 0 && current == 0;
    let events = crate::game_events::events();
    if opened {
        level.game_event_at(source, events.container_open, pos);
        // `ContainerOpenersCounter.scheduleRecheck`.
        if matches!(
            kind,
            Kind::Chest | Kind::TrappedChest | Kind::EnderChest | Kind::Barrel
        ) {
            level.schedule_block_tick(pos, state.block(), OPENERS_RECHECK_DELAY);
        }
    } else if closed {
        level.game_event_at(source, events.container_close, pos);
    }
    match kind {
        Kind::Chest | Kind::TrappedChest => {
            if opened || closed {
                chest_sound(level, state, pos, opened);
            }
            level.block_event(pos, state.block(), 1, current);
            if kind == Kind::TrappedChest && previous != current {
                level.update_neighbors_at(pos, state.block());
                level.update_neighbors_at(pos.below(), state.block());
            }
        }
        Kind::EnderChest => {
            if opened || closed {
                let sound = if opened {
                    "block.ender_chest.open"
                } else {
                    "block.ender_chest.close"
                };
                let pitch = level.random().next_float() * 0.1 + 0.9;
                level.play_block_sound(None, pos, sound_id(sound), BLOCKS, 0.5, pitch);
            }
            level.block_event(pos, state.block(), 1, current);
        }
        Kind::Barrel => {
            if opened || closed {
                let facing = state.get(FACING).unwrap_or(Direction::North);
                let [dx, dy, dz] = facing.normal();
                let sound = if opened {
                    "block.barrel.open"
                } else {
                    "block.barrel.close"
                };
                let pitch = level.random().next_float() * 0.1 + 0.9;
                level.play_sound(
                    None,
                    f64::from(pos.x) + 0.5 + f64::from(dx) / 2.0,
                    f64::from(pos.y) + 0.5 + f64::from(dy) / 2.0,
                    f64::from(pos.z) + 0.5 + f64::from(dz) / 2.0,
                    sound_id(sound),
                    BLOCKS,
                    0.5,
                    pitch,
                );
                level.set_block_and_update(pos, state.set(OPEN, opened));
            }
        }
        Kind::ShulkerBox => {
            level.block_event(pos, state.block(), 1, current);
            if opened || closed {
                let sound = if opened {
                    "block.shulker_box.open"
                } else {
                    "block.shulker_box.close"
                };
                let pitch = level.random().next_float() * 0.1 + 0.9;
                level.play_block_sound(None, pos, sound_id(sound), BLOCKS, 0.5, pitch);
            }
        }
        _ => {}
    }
}

/// `ChestBlockEntity.playSound`: once per double chest, between the halves.
fn chest_sound(level: &mut Level, state: BlockState, pos: BlockPos, open: bool) {
    let kind = state.get(CHEST_TYPE).unwrap_or(ChestType::Single);
    if kind == ChestType::Left {
        return;
    }
    let mut x = f64::from(pos.x) + 0.5;
    let y = f64::from(pos.y) + 0.5;
    let mut z = f64::from(pos.z) + 0.5;
    if kind == ChestType::Right
        && let Some(facing) = state.get(FACING)
    {
        let [dx, _, dz] = clockwise(facing).opposite().normal();
        x += f64::from(dx) * 0.5;
        z += f64::from(dz) * 0.5;
    }
    let name = state.block().name();
    let base = if name.contains("copper_chest") {
        if name.contains("weathered") {
            "block.copper_chest_weathered"
        } else if name.contains("oxidized") {
            "block.copper_chest_oxidized"
        } else {
            "block.copper_chest"
        }
    } else {
        "block.chest"
    };
    let sound = format!("{base}.{}", if open { "open" } else { "close" });
    let pitch = level.random().next_float() * 0.1 + 0.9;
    level.play_sound(None, x, y, z, sound_id(&sound), BLOCKS, 0.5, pitch);
}

// --- Components ----------------------------------------------------------------------------

/// `BlockEntity.collectComponents` of containers: the component `id` the block entity puts on
/// its item (`custom_name`, `container`), as a wire value.
pub fn component(entity: &BlockEntity, id: u16) -> Option<Box<[u8]>> {
    use hybrid_protocol::codec::Encode;
    use hybrid_protocol::components::ids;
    let (name, items): (&Option<Component>, &[ItemStack]) = match entity {
        BlockEntity::Container(c) => (&c.custom_name, &c.items),
        BlockEntity::Hopper(h) => (&h.custom_name, &h.items),
        BlockEntity::Furnace(f) => (&f.custom_name, &f.items),
        BlockEntity::BrewingStand(b) => (&b.custom_name, &b.items),
        // `BeaconBlockEntity.collectImplicitComponents`: its custom name.
        BlockEntity::Beacon(b) => (&b.custom_name, &[]),
        _ => return None,
    };
    if id == ids::CONTAINER_LOOT {
        // `RandomizableContainerBlockEntity.collectImplicitComponents`.
        let (table, seed) = match entity {
            BlockEntity::Container(c) => (c.loot_table.as_deref(), c.loot_seed),
            BlockEntity::Hopper(h) => (h.loot_table.as_deref(), h.loot_seed),
            _ => (None, 0),
        };
        return Some(super::chest_loot::component(table?, seed));
    }
    if id == ids::CUSTOM_NAME {
        let mut out = Vec::new();
        name.as_ref()?.encode(&mut out);
        return Some(out.into_boxed_slice());
    }
    if id == ids::CONTAINER {
        // `ItemContainerContents.fromItems`: up to the last non-empty slot; nothing if empty
        // (the item's default).
        return hybrid_protocol::item::encode_container_contents(items);
    }
    None
}

/// `BlockEntity.applyComponentsFromItemStack` of containers (a placed block item): its
/// `custom_name` and `container`.
pub fn apply_item_components(level: &mut Level, pos: BlockPos, stack: &ItemStack) {
    use hybrid_protocol::components::ids;
    let name = stack.component(ids::CUSTOM_NAME).and_then(|bytes| {
        let mut r = hybrid_protocol::codec::Reader::new(bytes);
        <Component as hybrid_protocol::codec::DecodeLimited>::decode_limited(&mut r, 2_097_152).ok()
    });
    let contents: Option<Vec<ItemStack>> = stack
        .component(ids::CONTAINER)
        .and_then(|bytes| hybrid_protocol::item::decode_container_contents(bytes).ok());
    let loot = stack
        .component(ids::CONTAINER_LOOT)
        .and_then(super::chest_loot::read_component);
    if let Some((table, seed)) = loot {
        // `RandomizableContainerBlockEntity.applyImplicitComponents`.
        match level.block_entity_mut(pos) {
            Some(BlockEntity::Container(c)) => (c.loot_table, c.loot_seed) = (Some(table), seed),
            Some(BlockEntity::Hopper(h)) => (h.loot_table, h.loot_seed) = (Some(table), seed),
            _ => {}
        }
    }
    let (target_name, target_items): (&mut Option<Component>, &mut [ItemStack]) =
        match level.block_entity_mut(pos) {
            Some(BlockEntity::Container(c)) => (&mut c.custom_name, &mut c.items),
            Some(BlockEntity::Hopper(h)) => (&mut h.custom_name, &mut h.items),
            Some(BlockEntity::Furnace(f)) => (&mut f.custom_name, &mut f.items),
            Some(BlockEntity::BrewingStand(b)) => (&mut b.custom_name, &mut b.items),
            Some(BlockEntity::Beacon(b)) => (&mut b.custom_name, &mut []),
            _ => return,
        };
    if name.is_some() {
        *target_name = name;
    }
    if let Some(contents) = contents {
        for (slot, stack) in target_items.iter_mut().zip(contents) {
            *slot = stack;
        }
    }
}

/// `ShulkerBoxBlock.playerWillDestroy` for a creative player: a box with contents drops as
/// an item with them.
pub(crate) fn creative_shulker_drop(
    drops: &mut super::drops::BreakDrops,
    level: &mut Level,
    pos: BlockPos,
    state: BlockState,
    entity: &BlockEntity,
) {
    use hybrid_protocol::components::ids;
    let BlockEntity::Container(c) = entity else {
        return;
    };
    if kind_of(state.block()) != Some(Kind::ShulkerBox) || c.items.iter().all(ItemStack::is_empty) {
        return;
    }
    let item = state.block().info().item;
    if item == u16::MAX {
        return;
    }
    let mut stack = ItemStack::new(item, 1);
    // `collectComponents`: the kept components, then the implicit ones.
    if let Some(kept) = level.block_entities.kept_components(pos) {
        let patch = hybrid_item::item_nbt::patch_from_nbt(kept);
        for (id, value) in patch.added {
            stack.set_component(id, value);
        }
    }
    for id in [ids::CUSTOM_NAME, ids::LOCK, ids::CONTAINER] {
        if let Some(value) = Game::collect_component(entity, id) {
            stack.set_component(id, value);
        }
    }
    drops.spawn(level, super::furnace::center(pos), stack, None, 10);
}

// --- Persistence -----------------------------------------------------------------------------

pub use crate::inventory::{load_items, save_items, save_items_always};
/// Reads `CustomName`.
pub fn load_name(nbt: &Compound) -> Option<Component> {
    nbt.get("CustomName").map(Component::from_nbt)
}

/// Writes `CustomName`.
pub fn save_name(name: &Option<Component>, out: &mut Compound) {
    if let Some(name) = name {
        out.insert("CustomName", name.to_nbt());
    }
}

impl Container {
    /// Loads the stored fields: the loot table and the stacks, also those next to a table
    /// (Paper's `tryLoadLootTable`, see [`super::chest_loot::load`]).
    pub fn load(&mut self, nbt: &Compound) {
        self.custom_name = load_name(nbt);
        self.lock = super::lock::load(nbt);
        (self.loot_table, self.loot_seed) = super::chest_loot::load(nbt);
        load_items(nbt, &mut self.items);
    }

    /// Saves the stored fields (`trySaveLootTable`, `saveAllItems`): `Items` also when empty,
    /// except for shulker boxes (`also_when_empty` false) and next to a loot table.
    pub fn save(&self, out: &mut Compound, also_when_empty: bool) {
        super::lock::save(&self.lock, out);
        save_name(&self.custom_name, out);
        let table = super::chest_loot::save(self.loot_table.as_deref(), self.loot_seed, out);
        if also_when_empty && !table {
            save_items_always(&self.items, out);
        } else {
            save_items(&self.items, out);
        }
    }
}
