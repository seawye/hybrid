//! The Vanilla block class of every block, as far as its generation behaviour goes.
//!
//! Derived from `Blocks.java` (26.3): each block maps to the most derived class in its class
//! hierarchy that overrides `canSurvive`, `mayPlaceOn`, `updateShape`, `rotate`, `mirror` or a
//! helper they call (`canAttachTo`, `getBodyBlock`, …). Blocks whose classes override none of
//! them behave like `Block` ([`Class::Plain`]).

use std::sync::OnceLock;

use hybrid_data::block::{BLOCK_COUNT, BlockId, BlockState};

mod blocks;
#[cfg(test)]
mod kinds;
#[allow(
    unused_imports,
    reason = "re-exports the split-off items to the sibling modules"
)]
pub use blocks::*;

/// A Vanilla block class with generation relevant behaviour (variants are named after the class
/// without the `Block` suffix).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// `Block`: no behaviour of its own.
    Plain,
    /// `AbstractBedBlock`.
    AbstractBed,
    /// `AbstractFurnaceBlock`.
    AbstractFurnace,
    /// `AmethystClusterBlock`.
    AmethystCluster,
    /// `AnvilBlock`.
    Anvil,
    /// `AttachedStemBlock`.
    AttachedStem,
    /// `AzaleaBlock`.
    Azalea,
    /// `BambooSaplingBlock`.
    BambooSapling,
    /// `BambooStalkBlock`.
    BambooStalk,
    /// `BannerBlock`.
    Banner,
    /// `BarrelBlock`.
    Barrel,
    /// `BarrierBlock`.
    Barrier,
    /// `BaseCoralPlantTypeBlock`.
    BaseCoralPlantType,
    /// `BaseCoralWallFanBlock`.
    BaseCoralWallFan,
    /// `BasePressurePlateBlock`.
    BasePressurePlate,
    /// `BaseTorchBlock`.
    BaseTorch,
    /// `BeehiveBlock`.
    Beehive,
    /// `BellBlock`.
    Bell,
    /// `BigDripleafBlock`.
    BigDripleaf,
    /// `BigDripleafStemBlock`.
    BigDripleafStem,
    /// `BrushableBlock`.
    Brushable,
    /// `BubbleColumnBlock`.
    BubbleColumn,
    /// `CactusBlock`.
    Cactus,
    /// `CactusFlowerBlock`.
    CactusFlower,
    /// `CakeBlock`.
    Cake,
    /// `CalibratedSculkSensorBlock`.
    CalibratedSculkSensor,
    /// `CampfireBlock`.
    Campfire,
    /// `CandleBlock`.
    Candle,
    /// `CandleCakeBlock`.
    CandleCake,
    /// `CarpetBlock`.
    Carpet,
    /// `CaveVinesBlock`.
    CaveVines,
    /// `CaveVinesPlantBlock`.
    CaveVinesPlant,
    /// `CeilingHangingSignBlock`.
    CeilingHangingSign,
    /// `ChainBlock`.
    Chain,
    /// `ChestBlock`.
    Chest,
    /// `ChiseledBookShelfBlock`.
    ChiseledBookShelf,
    /// `ChorusFlowerBlock`.
    ChorusFlower,
    /// `ChorusPlantBlock`.
    ChorusPlant,
    /// `CocoaBlock`.
    Cocoa,
    /// `CommandBlock`.
    Command,
    /// `ComparatorBlock`.
    Comparator,
    /// `ConcretePowderBlock`.
    ConcretePowder,
    /// `ConduitBlock`.
    Conduit,
    /// `CopperChestBlock`.
    CopperChest,
    /// `CopperGolemStatueBlock`.
    CopperGolemStatue,
    /// `CoralBlock`.
    Coral,
    /// `CoralFanBlock`.
    CoralFan,
    /// `CoralPlantBlock`.
    CoralPlant,
    /// `CoralWallFanBlock`.
    CoralWallFan,
    /// `CrafterBlock`.
    Crafter,
    /// `CreakingHeartBlock`.
    CreakingHeart,
    /// `CropBlock`.
    Crop,
    /// `DecoratedPotBlock`.
    DecoratedPot,
    /// `DetectorRailBlock`.
    DetectorRail,
    /// `DispenserBlock`.
    Dispenser,
    /// `DoorBlock`.
    Door,
    /// `DoublePlantBlock`.
    DoublePlant,
    /// `DriedGhastBlock`.
    DriedGhast,
    /// `DryVegetationBlock`.
    DryVegetation,
    /// `EndPortalFrameBlock`.
    EndPortalFrame,
    /// `EnderChestBlock`.
    EnderChest,
    /// `FaceAttachedHorizontalDirectionalBlock`.
    FaceAttachedHorizontalDirectional,
    /// `FallingBlock`.
    Falling,
    /// `FarmlandBlock`.
    Farmland,
    /// `FenceBlock`.
    Fence,
    /// `FenceGateBlock`.
    FenceGate,
    /// `FireBlock`.
    Fire,
    /// `FlowerBedBlock`.
    FlowerBed,
    /// `FlowerPotBlock`.
    FlowerPot,
    /// `FrogspawnBlock`.
    Frogspawn,
    /// `GrindstoneBlock`.
    Grindstone,
    /// `HangingMossBlock`.
    HangingMoss,
    /// `HangingRootsBlock`.
    HangingRoots,
    /// `HeavyCoreBlock`.
    HeavyCore,
    /// `HopperBlock`.
    Hopper,
    /// `HorizontalDirectionalBlock`.
    HorizontalDirectional,
    /// `HugeMushroomBlock`.
    HugeMushroom,
    /// `InfestedRotatedPillarBlock`.
    InfestedRotatedPillar,
    /// `IronBarsBlock`.
    IronBars,
    /// `JigsawBlock`.
    Jigsaw,
    /// `JukeboxBlock`.
    Jukebox,
    /// `KelpBlock`.
    Kelp,
    /// `KelpPlantBlock`.
    KelpPlant,
    /// `LadderBlock`.
    Ladder,
    /// `LanternBlock`.
    Lantern,
    /// `LeafLitterBlock`.
    LeafLitter,
    /// `LeavesBlock`.
    Leaves,
    /// `LecternBlock`.
    Lectern,
    /// `LightBlock`.
    Light,
    /// `LightningRodBlock`.
    LightningRod,
    /// `LilyPadBlock`.
    LilyPad,
    /// `LiquidBlock`.
    Liquid,
    /// `MangrovePropaguleBlock`.
    MangrovePropagule,
    /// `MangroveRootsBlock`.
    MangroveRoots,
    /// `MossyCarpetBlock`.
    MossyCarpet,
    /// `MovingPistonBlock`.
    MovingPiston,
    /// `MultifaceBlock`.
    Multiface,
    /// `MushroomBlock`.
    Mushroom,
    /// `NetherFungusBlock`.
    NetherFungus,
    /// `NetherPortalBlock`.
    NetherPortal,
    /// `NetherRootsBlock`.
    NetherRoots,
    /// `NetherSproutsBlock`.
    NetherSprouts,
    /// `NetherWartBlock`.
    NetherWart,
    /// `NoteBlock`.
    NoteBlock,
    /// `ObserverBlock`.
    Observer,
    /// `PathBlock`.
    Path,
    /// `PistonBaseBlock`.
    PistonBase,
    /// `PistonHeadBlock`.
    PistonHead,
    /// `PitcherCropBlock`.
    PitcherCrop,
    /// `PotentSulfurBlock`.
    PotentSulfur,
    /// `PoweredRailBlock`.
    PoweredRail,
    /// `RailBlock`.
    Rail,
    /// `RedstoneWallTorchBlock`.
    RedstoneWallTorch,
    /// `RedstoneWireBlock`.
    RedstoneWire,
    /// `RepeaterBlock`.
    Repeater,
    /// `RodBlock`.
    Rod,
    /// `RotatedPillarBlock`.
    RotatedPillar,
    /// `ScaffoldingBlock`.
    Scaffolding,
    /// `SculkSensorBlock`.
    SculkSensor,
    /// `SculkShriekerBlock`.
    SculkShrieker,
    /// `SeaPickleBlock`.
    SeaPickle,
    /// `SeagrassBlock`.
    Seagrass,
    /// `ShelfBlock`.
    Shelf,
    /// `ShelfMushroomBlock`.
    ShelfMushroom,
    /// `ShulkerBoxBlock`.
    ShulkerBox,
    /// `SkullBlock`.
    Skull,
    /// `SlabBlock`.
    Slab,
    /// `SmallDripleafBlock`.
    SmallDripleaf,
    /// `SnowLayerBlock`.
    SnowLayer,
    /// `SnowyBlock`.
    Snowy,
    /// `SoulFireBlock`.
    SoulFire,
    /// `SpeleothemBlock`.
    Speleothem,
    /// `SporeBlossomBlock`.
    SporeBlossom,
    /// `StairBlock`.
    Stair,
    /// `StandingSignBlock`.
    StandingSign,
    /// `StemBlock`.
    Stem,
    /// `StonecutterBlock`.
    Stonecutter,
    /// `SugarCaneBlock`.
    SugarCane,
    /// `TallSeagrassBlock`.
    TallSeagrass,
    /// `TrapDoorBlock`.
    TrapDoor,
    /// `TripWireBlock`.
    TripWire,
    /// `TripWireHookBlock`.
    TripWireHook,
    /// `TwistingVinesBlock`.
    TwistingVines,
    /// `TwistingVinesPlantBlock`.
    TwistingVinesPlant,
    /// `VaultBlock`.
    Vault,
    /// `VegetationBlock`.
    Vegetation,
    /// `VineBlock`.
    Vine,
    /// `WallBannerBlock`.
    WallBanner,
    /// `WallBlock`.
    Wall,
    /// `WallHangingSignBlock`.
    WallHangingSign,
    /// `WallSignBlock`.
    WallSign,
    /// `WallSkullBlock`.
    WallSkull,
    /// `WallTorchBlock`.
    WallTorch,
    /// `WaterloggedTransparentBlock`.
    WaterloggedTransparent,
    /// `WeepingVinesBlock`.
    WeepingVines,
    /// `WeepingVinesPlantBlock`.
    WeepingVinesPlant,
    /// `WitherRoseBlock`.
    WitherRose,
}

/// The class of every block id, built on first use.
fn table() -> &'static [Class] {
    static TABLE: OnceLock<Vec<Class>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = vec![Class::Plain; BLOCK_COUNT];
        let mut name = String::new();
        for &(class, blocks) in CLASSES {
            for block in blocks {
                name.clear();
                name.push_str("minecraft:");
                name.push_str(block);
                if let Some(id) = BlockId::by_name(&name) {
                    table[usize::from(id.0)] = class;
                }
            }
        }
        table
    })
}

/// The class of a block.
#[inline]
pub fn class_of_block(block: BlockId) -> Class {
    table()
        .get(usize::from(block.0))
        .copied()
        .unwrap_or(Class::Plain)
}

/// The class of a state's block.
#[inline]
pub fn class_of(state: BlockState) -> Class {
    class_of_block(state.block())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_block_exists() {
        for &(_, blocks) in CLASSES {
            for block in blocks {
                assert!(
                    BlockId::by_name(&format!("minecraft:{block}")).is_some(),
                    "unknown block {block}"
                );
            }
        }
    }

    /// Blocks of one Vanilla block class share a behaviour class: a block left out of
    /// [`CLASSES`] (as new blocks of a version update are) falls back to [`Class::Plain`].
    #[test]
    fn blocks_of_one_vanilla_class_share_the_class() {
        let mut by_kind = std::collections::HashMap::new();
        for id in 0..BLOCK_COUNT {
            let block = BlockId(u16::try_from(id).expect("block id"));
            let class = class_of_block(block);
            if class != Class::Plain {
                by_kind.entry(block.info().kind).or_insert(class);
            }
        }
        let missing: Vec<_> = (0..BLOCK_COUNT)
            .map(|id| BlockId(u16::try_from(id).expect("block id")))
            .filter(|&b| class_of_block(b) == Class::Plain)
            .filter_map(|b| Some((b.name(), *by_kind.get(&b.info().kind)?)))
            .collect();
        assert!(
            missing.is_empty(),
            "blocks missing from CLASSES: {missing:?}"
        );
    }
}
