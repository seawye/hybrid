//! The class table against Vanilla's block classes: a new Minecraft version fails here when it
//! brings a block class that nobody has classified yet, or a block of a known class that
//! [`CLASSES`](super::CLASSES) leaves out.

use hybrid_data::block::{BLOCK_COUNT, BlockId};

use super::{Class, class_of_block};

/// Vanilla block classes (`BlockInfo::kind`) without a [`Class`] of their own name, with the
/// class their blocks have here: [`Class::Plain`] or the class of the superclass whose
/// generation behaviour (`canSurvive`, `updateShape`, `rotate`, `mirror`, `mayPlaceOn`) they
/// inherit.
const INHERITING_KINDS: &[(&str, Class)] = &[
    ("AirBlock", Class::Plain),
    ("AmethystBlock", Class::Plain),
    ("BaseCoralFanBlock", Class::BaseCoralPlantType),
    ("BaseCoralPlantBlock", Class::BaseCoralPlantType),
    ("BeaconBlock", Class::Plain),
    ("BedBlock", Class::AbstractBed),
    ("BeetrootBlock", Class::Crop),
    ("BlastFurnaceBlock", Class::AbstractFurnace),
    ("Block", Class::Plain),
    ("BonemealableFeaturePlacerBlock", Class::Plain),
    ("BrewingStandBlock", Class::Plain),
    ("BrittleIceBlock", Class::Plain),
    ("BuddingAmethystBlock", Class::Plain),
    ("BushBlock", Class::Vegetation),
    ("ButtonBlock", Class::FaceAttachedHorizontalDirectional),
    ("CarrotBlock", Class::Crop),
    ("CartographyTableBlock", Class::Plain),
    ("CarvedPumpkinBlock", Class::HorizontalDirectional),
    ("CauldronBlock", Class::Plain),
    ("ColoredFallingBlock", Class::Falling),
    ("ComposterBlock", Class::Plain),
    ("CopperBulbBlock", Class::Plain),
    ("CraftingTableBlock", Class::Plain),
    ("CryingObsidianBlock", Class::Plain),
    ("DaylightDetectorBlock", Class::Plain),
    ("DragonEggBlock", Class::Falling),
    ("DropExperienceBlock", Class::Plain),
    ("DropperBlock", Class::Dispenser),
    ("EnchantingTableBlock", Class::Plain),
    ("EndGatewayBlock", Class::Plain),
    ("EndPortalBlock", Class::Plain),
    ("EndRodBlock", Class::Rod),
    ("EyeblossomBlock", Class::Vegetation),
    ("FireflyBushBlock", Class::Vegetation),
    ("FlowerBlock", Class::Vegetation),
    ("FrostedIceBlock", Class::Plain),
    ("FurnaceBlock", Class::AbstractFurnace),
    ("GlazedTerracottaBlock", Class::HorizontalDirectional),
    ("GlowLichenBlock", Class::Multiface),
    ("GrassBlock", Class::Snowy),
    ("HalfTransparentBlock", Class::Plain),
    ("HayBlock", Class::RotatedPillar),
    ("HoneyBlock", Class::Plain),
    ("IceBlock", Class::Plain),
    ("IceCrystalBlock", Class::AmethystCluster),
    ("IcicleBlock", Class::Speleothem),
    ("InfestedBlock", Class::Plain),
    ("LavaCauldronBlock", Class::Plain),
    ("LayeredCauldronBlock", Class::Plain),
    ("LeverBlock", Class::FaceAttachedHorizontalDirectional),
    ("LoomBlock", Class::HorizontalDirectional),
    ("MagmaBlock", Class::Plain),
    ("MangroveLeavesBlock", Class::Leaves),
    ("MudBlock", Class::Plain),
    ("MyceliumBlock", Class::Snowy),
    ("NetherrackBlock", Class::Plain),
    ("NoteBlock", Class::NoteBlock),
    ("NyliumBlock", Class::Plain),
    ("PiglinWallSkullBlock", Class::WallSkull),
    ("PlayerHeadBlock", Class::Skull),
    ("PlayerWallHeadBlock", Class::WallSkull),
    ("PointedDripstoneBlock", Class::Speleothem),
    ("PotatoBlock", Class::Crop),
    ("PowderSnowBlock", Class::Plain),
    ("PoweredBlock", Class::Plain),
    ("PressurePlateBlock", Class::BasePressurePlate),
    ("PumpkinBlock", Class::Plain),
    ("RedStoneOreBlock", Class::Plain),
    ("RedstoneLampBlock", Class::Plain),
    ("RedstoneTorchBlock", Class::BaseTorch),
    ("RespawnAnchorBlock", Class::Plain),
    ("RootedDirtBlock", Class::Plain),
    ("SandBlock", Class::Falling),
    ("SaplingBlock", Class::Vegetation),
    ("SculkBlock", Class::Plain),
    ("SculkCatalystBlock", Class::Plain),
    ("SculkVeinBlock", Class::Multiface),
    ("ShortDryGrassBlock", Class::DryVegetation),
    ("SlimeBlock", Class::Plain),
    ("SmithingTableBlock", Class::Plain),
    ("SmokerBlock", Class::AbstractFurnace),
    ("SnifferEggBlock", Class::Plain),
    ("SoulSandBlock", Class::Plain),
    ("SpawnerBlock", Class::Plain),
    ("SpongeBlock", Class::Plain),
    ("StainedGlassBlock", Class::Plain),
    ("StainedGlassPaneBlock", Class::IronBars),
    ("StrawBedBlock", Class::AbstractBed),
    ("StructureBlock", Class::Plain),
    ("StructureVoidBlock", Class::Plain),
    ("SulfurSpikeBlock", Class::Speleothem),
    ("SweetBerryBushBlock", Class::Vegetation),
    ("TallDryGrassBlock", Class::DryVegetation),
    ("TallFlowerBlock", Class::DoublePlant),
    ("TallGrassBlock", Class::Vegetation),
    ("TargetBlock", Class::Plain),
    ("TestBlock", Class::Plain),
    ("TestInstanceBlock", Class::Plain),
    ("TintedGlassBlock", Class::Plain),
    ("TintedParticleLeavesBlock", Class::Leaves),
    ("TntBlock", Class::Plain),
    ("TorchBlock", Class::BaseTorch),
    ("TorchflowerCropBlock", Class::Crop),
    ("TransparentBlock", Class::Plain),
    ("TrappedChestBlock", Class::Chest),
    ("TrialSpawnerBlock", Class::Plain),
    ("TurtleEggBlock", Class::Plain),
    ("UntintedParticleLeavesBlock", Class::Leaves),
    ("WeatheringCopperBarsBlock", Class::IronBars),
    ("WeatheringCopperBulbBlock", Class::Plain),
    ("WeatheringCopperChainBlock", Class::Chain),
    ("WeatheringCopperChestBlock", Class::CopperChest),
    ("WeatheringCopperDoorBlock", Class::Door),
    ("WeatheringCopperFullBlock", Class::Plain),
    ("WeatheringCopperGolemStatueBlock", Class::CopperGolemStatue),
    ("WeatheringCopperGrateBlock", Class::WaterloggedTransparent),
    ("WeatheringCopperSlabBlock", Class::Slab),
    ("WeatheringCopperStairBlock", Class::Stair),
    ("WeatheringCopperTrapDoorBlock", Class::TrapDoor),
    ("WeatheringLanternBlock", Class::Lantern),
    ("WeatheringLightningRodBlock", Class::LightningRod),
    ("WebBlock", Class::Plain),
    ("WeightedPressurePlateBlock", Class::BasePressurePlate),
    ("WetSpongeBlock", Class::Plain),
    ("WitherSkullBlock", Class::Skull),
    ("WitherWallSkullBlock", Class::WallSkull),
    ("WoolCarpetBlock", Class::Carpet),
];

#[test]
fn every_vanilla_block_class_is_classified() {
    use std::collections::BTreeMap;
    let mut by_kind: BTreeMap<String, Vec<(&str, Class)>> = BTreeMap::new();
    for id in 0..BLOCK_COUNT {
        let block = BlockId(u16::try_from(id).expect("block id"));
        by_kind
            .entry(format!("{:?}", block.info().kind))
            .or_default()
            .push((block.name(), class_of_block(block)));
    }
    let mut wrong = Vec::new();
    let mut inheriting = Vec::new();
    for (kind, blocks) in &by_kind {
        let own = blocks
            .iter()
            .find(|(_, c)| format!("{c:?}Block") == *kind)
            .map(|(_, c)| *c);
        if let Some(own) = own {
            for (name, class) in blocks.iter().filter(|(_, c)| *c != own) {
                wrong.push(format!(
                    "{name} (Vanilla {kind}) has class {class:?}: list it under Class::{own:?}"
                ));
            }
            continue;
        }
        // Without a class of its own name: the class most of its blocks have.
        let most = |c: Class| blocks.iter().filter(|(_, b)| *b == c).count();
        let class = blocks
            .iter()
            .map(|(_, c)| *c)
            .max_by_key(|c| most(*c))
            .unwrap_or(Class::Plain);
        inheriting.push(format!("(\"{kind}\", Class::{class:?}),"));
        if !INHERITING_KINDS.contains(&(kind.as_str(), class)) {
            let names: Vec<&str> = blocks.iter().map(|(n, _)| *n).collect();
            wrong.push(format!(
                "Vanilla block class {kind} ({}) is not classified: give its blocks their \
                 generation behaviour in CLASSES, or list it in INHERITING_KINDS (as {class:?} \
                 now) when it has none of its own",
                names.join(", ")
            ));
        }
    }
    for (kind, class) in INHERITING_KINDS {
        if !inheriting.contains(&format!("(\"{kind}\", Class::{class:?}),")) {
            wrong.push(format!(
                "INHERITING_KINDS: {kind} is gone or no longer inherits {class:?}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{}\n\nINHERITING_KINDS now:\n{}",
        wrong.join("\n"),
        inheriting.join("\n")
    );
}
