//! Path types of block states and floor levels, cached per state.

use super::super::physics::Blocks;
use super::PathType;
use hybrid_base::BlockPos;
use hybrid_block::{Class, class_of_block};
use hybrid_data::block::property::{LAYERS, LIT, OPEN, WATERLOGGED};
use hybrid_data::block::{BlockState, STATE_COUNT, flags, ids};
use hybrid_data::names;
use std::sync::OnceLock;

/// Blocks that are never pathfindable (`isPathfindable` returns `false` for every type).
fn never_pathfindable(state: BlockState) -> bool {
    let block = state.block();
    match class_of_block(block) {
        Class::AbstractBed
        | Class::BambooStalk
        | Class::Skull
        | Class::WallSkull
        | Class::Anvil
        | Class::CandleCake
        | Class::Cake
        | Class::Azalea
        | Class::Cocoa
        | Class::Campfire
        | Class::EndPortalFrame
        | Class::Bell
        | Class::Cactus
        | Class::EnderChest
        | Class::Farmland
        | Class::FlowerPot
        | Class::Grindstone
        | Class::ChorusPlant
        | Class::Chest
        | Class::CopperChest
        | Class::Lantern
        | Class::Fence
        | Class::IronBars
        | Class::Chain
        | Class::Conduit
        | Class::Hopper
        | Class::DecoratedPot
        | Class::Path
        | Class::HeavyCore
        | Class::Rod
        | Class::LightningRod
        | Class::SculkSensor
        | Class::CalibratedSculkSensor
        | Class::SeaPickle
        | Class::Stonecutter
        | Class::Lectern
        | Class::Wall
        | Class::ShelfMushroom
        | Class::WallHangingSign
        | Class::Stair
        | Class::Speleothem => true,
        _ => matches!(
            block.name(),
            names::block::BREWING_STAND
                | names::block::ENCHANTING_TABLE
                | names::block::CAULDRON
                | names::block::WATER_CAULDRON
                | names::block::LAVA_CAULDRON
                | names::block::POWDER_SNOW_CAULDRON
                | names::block::COMPOSTER
                | names::block::DRAGON_EGG
                | names::block::MUD
                | names::block::SOUL_SAND
                | names::block::RESPAWN_ANCHOR
                | names::block::DRIED_GHAST
                | names::block::SNIFFER_EGG
        ),
    }
}

/// `BlockBehaviour.isPathfindable(state, LAND)`.
pub fn is_pathfindable_land(state: BlockState) -> bool {
    is_pathfindable(state, Computation::Land)
}

/// `PathComputationType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Computation {
    Land,
    Water,
    Air,
}

/// `BlockBehaviour.isPathfindable(state, type)`, uncached.
fn compute_pathfindable(state: BlockState, ty: Computation) -> bool {
    if never_pathfindable(state) {
        return false;
    }
    let block = state.block();
    let open = state.get(OPEN) == Some(true);
    let water = super::super::is_water(state);
    let full = state.has(flags::COLLISION_FULL_BLOCK);
    match class_of_block(block) {
        Class::Door | Class::FenceGate => ty != Computation::Water && open,
        Class::TrapDoor => match ty {
            Computation::Water => state.get(WATERLOGGED) == Some(true),
            _ => open,
        },
        Class::Liquid => !block.name().ends_with("lava"),
        Class::Slab | Class::Shelf | Class::CopperGolemStatue => ty == Computation::Water && water,
        Class::SnowLayer => ty == Computation::Land && state.get(LAYERS).is_some_and(|l| l < 5),
        _ if block == ids::POWDER_SNOW => true,
        _ => match ty {
            Computation::Water => water,
            // `VegetationBlock`: without collision it is pathfindable through the air.
            Computation::Air => state.collision_shape().is_empty() || !full,
            Computation::Land => !full,
        },
    }
}

/// `isPathfindable(state, type)`, from a table of every state.
pub fn is_pathfindable(state: BlockState, ty: Computation) -> bool {
    static TABLE: OnceLock<Vec<u8>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        (0..STATE_COUNT)
            .map(|s| {
                let state = BlockState(u16::try_from(s).unwrap_or(0));
                u8::from(compute_pathfindable(state, Computation::Land))
                    | (u8::from(compute_pathfindable(state, Computation::Water)) << 1)
                    | (u8::from(compute_pathfindable(state, Computation::Air)) << 2)
            })
            .collect()
    });
    let bits = table.get(usize::from(state.0)).copied().unwrap_or(0);
    let bit = match ty {
        Computation::Land => 1,
        Computation::Water => 2,
        Computation::Air => 4,
    };
    bits & bit != 0
}

/// `WalkNodeEvaluator.getPathTypeFromState`, uncached.
fn compute_state_type(state: BlockState) -> PathType {
    if state.is_air() {
        return PathType::Open;
    }
    let block = state.block();
    let class = class_of_block(block);
    let name = block.name();
    if class == Class::TrapDoor || class == Class::LilyPad || class == Class::BigDripleaf {
        return PathType::DropDown;
    }
    if block == ids::POWDER_SNOW {
        return PathType::PowderSnow;
    }
    if block == ids::CACTUS || block == ids::SWEET_BERRY_BUSH {
        return PathType::Damaging;
    }
    if block == ids::HONEY_BLOCK {
        return PathType::Sticky;
    }
    if block == ids::COCOA {
        return PathType::AvoidInAir;
    }
    if block == ids::WITHER_ROSE || class == Class::Speleothem {
        return PathType::DamageCautious;
    }
    if super::super::is_lava(state) {
        return PathType::Lava;
    }
    let burning = block == ids::FIRE
        || block == ids::SOUL_FIRE
        || block == ids::MAGMA_BLOCK
        || block == ids::LAVA_CAULDRON
        || (class == Class::Campfire && state.get(LIT) == Some(true));
    if burning {
        return PathType::Fire;
    }
    if class == Class::Door {
        if state.get(OPEN) == Some(true) {
            return PathType::DoorOpen;
        }
        return if name == names::block::IRON_DOOR {
            PathType::DoorIronClosed
        } else {
            PathType::DoorWoodClosed
        };
    }
    if matches!(
        class,
        Class::Rail | Class::PoweredRail | Class::DetectorRail
    ) {
        return PathType::Rail;
    }
    if class == Class::Leaves {
        return PathType::Leaves;
    }
    if class == Class::Fence
        || class == Class::Wall
        || (class == Class::FenceGate && state.get(OPEN) != Some(true))
    {
        return PathType::Fence;
    }
    if !compute_pathfindable(state, Computation::Land) {
        return PathType::Blocked;
    }
    if super::super::is_water(state) {
        PathType::Water
    } else {
        PathType::Open
    }
}

/// The path type of every block state, computed once.
fn state_table() -> &'static [u8] {
    static TABLE: OnceLock<Vec<u8>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..STATE_COUNT)
            .map(|s| {
                let state = BlockState(u16::try_from(s).unwrap_or(0));
                compute_state_type(state) as u8
            })
            .collect()
    })
}

/// `getPathTypeFromState` (Vanilla caches it in `PathTypeCache`; this table holds every state).
#[inline]
pub fn state_type(state: BlockState) -> PathType {
    state_table()
        .get(usize::from(state.0))
        .map_or(PathType::Blocked, |&v| PathType::from_u8(v))
}

/// `WalkNodeEvaluator.getPathTypeStatic`.
pub fn path_type_static(blocks: &dyn Blocks, min_y: i32, x: i32, y: i32, z: i32) -> PathType {
    path_type_static_hinted(blocks, min_y, x, y, z, || false)
}

/// [`path_type_static`]; `calm` says whether no block next to the position can be one that
/// [`check_neighbour_blocks`] looks for (`true` only if certain), which saves reading them.
pub(super) fn path_type_static_hinted(
    blocks: &dyn Blocks,
    min_y: i32,
    x: i32,
    y: i32,
    z: i32,
    calm: impl FnOnce() -> bool,
) -> PathType {
    let here = state_type(blocks.state(BlockPos::new(x, y, z)));
    if here == PathType::Open && y > min_y {
        match state_type(blocks.state(BlockPos::new(x, y - 1, z))) {
            PathType::Open | PathType::Water | PathType::Lava | PathType::Walkable => {
                PathType::Open
            }
            PathType::Fire => PathType::Fire,
            PathType::Damaging => PathType::Damaging,
            PathType::Sticky => PathType::Sticky,
            PathType::PowderSnow => PathType::OnTopOfPowderSnow,
            PathType::DamageCautious => PathType::DamageCautious,
            PathType::DropDown => PathType::OnTopOfDropDown,
            _ if calm() => PathType::Walkable,
            _ => check_neighbour_blocks(blocks, x, y, z, PathType::Walkable),
        }
    } else {
        here
    }
}

/// Whether [`check_neighbour_blocks`] stops at a block in `state`.
pub(super) fn alarms_neighbours(state: BlockState) -> bool {
    matches!(
        state_type(state),
        PathType::Damaging
            | PathType::Fire
            | PathType::Lava
            | PathType::Water
            | PathType::DamageCautious
    )
}

/// `WalkNodeEvaluator.checkNeighbourBlocks`.
pub(super) fn check_neighbour_blocks(
    blocks: &dyn Blocks,
    x: i32,
    y: i32,
    z: i32,
    fallback: PathType,
) -> PathType {
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                match state_type(blocks.state(BlockPos::new(x + dx, y + dy, z + dz))) {
                    PathType::Damaging => return PathType::DamagingInNeighbor,
                    PathType::Fire | PathType::Lava => return PathType::FireInNeighbor,
                    PathType::Water => return PathType::WaterBorder,
                    PathType::DamageCautious => return PathType::DamageCautious,
                    _ => {}
                }
            }
        }
    }
    fallback
}

/// `WalkNodeEvaluator.getFloorLevel(level, pos)`.
pub fn floor_level(blocks: &dyn Blocks, pos: BlockPos) -> f64 {
    let below = BlockPos::new(pos.x, pos.y - 1, pos.z);
    f64::from(below.y) + shape_top(blocks.state(below))
}

/// The top of the collision shape of `state` (0 without one).
fn compute_shape_top(state: BlockState) -> f64 {
    state
        .collision_shape()
        .iter()
        .map(|b| b[4])
        .fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))))
        .unwrap_or(0.0)
}

/// [`compute_shape_top`] of every block state, computed once: an index per state into the
/// distinct tops (`u8::MAX` = computed each time, if there were ever that many).
pub(super) fn shape_tops() -> &'static (Vec<u8>, Vec<f64>) {
    static TABLE: OnceLock<(Vec<u8>, Vec<f64>)> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut tops: Vec<f64> = Vec::new();
        let index = (0..STATE_COUNT)
            .map(|s| {
                let top = compute_shape_top(BlockState(u16::try_from(s).unwrap_or(0)));
                match tops.iter().position(|&t| t.to_bits() == top.to_bits()) {
                    Some(i) => u8::try_from(i).unwrap_or(u8::MAX),
                    None if tops.len() < usize::from(u8::MAX) => {
                        tops.push(top);
                        u8::try_from(tops.len() - 1).unwrap_or(u8::MAX)
                    }
                    None => u8::MAX,
                }
            })
            .collect();
        (index, tops)
    })
}

/// [`compute_shape_top`] from the table.
#[inline]
fn shape_top(state: BlockState) -> f64 {
    let (index, tops) = shape_tops();
    match index.get(usize::from(state.0)) {
        Some(&i) if i != u8::MAX => tops[usize::from(i)],
        _ => compute_shape_top(state),
    }
}
