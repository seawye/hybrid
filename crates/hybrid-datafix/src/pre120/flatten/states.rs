//! The block states the flattening puts into palettes: the objects of `BlockStateData`'s table
//! and the constants and maps of `ChunkPalettedStorageFix.MappingConstants`. Vanilla's palette
//! tells states apart by identity, so a [`State`] is one Java object: two equal values are the
//! same object, two objects with the same name and properties stay two values.

use std::borrow::Cow;

use hybrid_data::registry::qualify;
use hybrid_nbt::Compound;

use super::super::tables;

/// Dye colors by id (`MappingConstants.DYE_COLOR_MAP`).
const COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

/// Horizontal facings in the order the maps list them (only the names matter).
const FACINGS: [&str; 4] = ["north", "east", "south", "west"];

/// The skulls of `mapSkull`: name and type by `SkullType`.
const SKULLS: [(&str, &str); 6] = [
    ("skeleton", "skull"),
    ("wither_skeleton", "skull"),
    ("zombie", "head"),
    ("player", "head"),
    ("creeper", "head"),
    ("dragon", "head"),
];

/// The doors of `DOOR_MAP`.
const DOORS: [&str; 7] = [
    "oak_door",
    "iron_door",
    "spruce_door",
    "birch_door",
    "jungle_door",
    "acacia_door",
    "dark_oak_door",
];

/// The upper halves of double plants (`UPPER_SUNFLOWER`, ...), by the name of the lower half.
pub(super) const UPPER_PLANTS: [&str; 6] = [
    "minecraft:sunflower",
    "minecraft:lilac",
    "minecraft:tall_grass",
    "minecraft:large_fern",
    "minecraft:rose_bush",
    "minecraft:peony",
];

/// `FLOWER_POT_MAP`: the key (`Item` and `Data` of the block entity) and the potted block.
const FLOWER_POTS: [(&str, &str); 22] = [
    ("minecraft:air0", "minecraft:flower_pot"),
    ("minecraft:red_flower0", "minecraft:potted_poppy"),
    ("minecraft:red_flower1", "minecraft:potted_blue_orchid"),
    ("minecraft:red_flower2", "minecraft:potted_allium"),
    ("minecraft:red_flower3", "minecraft:potted_azure_bluet"),
    ("minecraft:red_flower4", "minecraft:potted_red_tulip"),
    ("minecraft:red_flower5", "minecraft:potted_orange_tulip"),
    ("minecraft:red_flower6", "minecraft:potted_white_tulip"),
    ("minecraft:red_flower7", "minecraft:potted_pink_tulip"),
    ("minecraft:red_flower8", "minecraft:potted_oxeye_daisy"),
    ("minecraft:yellow_flower0", "minecraft:potted_dandelion"),
    ("minecraft:sapling0", "minecraft:potted_oak_sapling"),
    ("minecraft:sapling1", "minecraft:potted_spruce_sapling"),
    ("minecraft:sapling2", "minecraft:potted_birch_sapling"),
    ("minecraft:sapling3", "minecraft:potted_jungle_sapling"),
    ("minecraft:sapling4", "minecraft:potted_acacia_sapling"),
    ("minecraft:sapling5", "minecraft:potted_dark_oak_sapling"),
    ("minecraft:red_mushroom0", "minecraft:potted_red_mushroom"),
    (
        "minecraft:brown_mushroom0",
        "minecraft:potted_brown_mushroom",
    ),
    ("minecraft:deadbush0", "minecraft:potted_dead_bush"),
    ("minecraft:tallgrass2", "minecraft:potted_fern"),
    ("minecraft:cactus0", "minecraft:potted_cactus"),
];

/// The `(occupied, part)` pairs of `addBeds`.
const BED_PARTS: [(&str, &str); 3] = [("false", "foot"), ("false", "head"), ("true", "head")];

/// A block state object of the flattening.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum State {
    /// An object of `BlockStateData.MAP` (index of `tables::state`).
    Table(u16),
    /// `MappingConstants.AIR` (not the air of the table).
    Air,
    Pumpkin,
    SnowyPodzol,
    SnowyGrass,
    SnowyMycelium,
    /// An index of [`UPPER_PLANTS`].
    UpperPlant(u8),
    /// An index of [`FLOWER_POTS`].
    FlowerPot(u8),
    /// `SkullType` and the slot: 0..4 a wall facing of [`FACINGS`], 4..20 rotation + 4.
    Skull(u8, u8),
    Door(Door),
    /// `powered`, `note`.
    NoteBlock(bool, u8),
    /// Color id and an index of [`FACINGS`] × [`BED_PARTS`].
    Bed(u8, u8),
    /// Color id (`Base`) and the slot: 0..16 a rotation, 16..20 a wall facing of [`FACINGS`].
    Banner(u8, u8),
}

/// A state of `DOOR_MAP`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Door {
    kind: u8,
    facing: u8,
    upper: bool,
    right: bool,
    open: bool,
    powered: bool,
}

impl State {
    /// `ChunkPalettedStorageFix.getName`.
    pub(super) fn name(self) -> Cow<'static, str> {
        let owned = Cow::Owned;
        match self {
            State::Table(i) => Cow::Borrowed(tables::state(i).map_or("", |(name, _)| name)),
            State::Air => Cow::Borrowed("minecraft:air"),
            State::Pumpkin => Cow::Borrowed("minecraft:pumpkin"),
            State::SnowyPodzol => Cow::Borrowed("minecraft:podzol"),
            State::SnowyGrass => Cow::Borrowed("minecraft:grass_block"),
            State::SnowyMycelium => Cow::Borrowed("minecraft:mycelium"),
            State::UpperPlant(i) => Cow::Borrowed(UPPER_PLANTS[usize::from(i) % 6]),
            State::FlowerPot(i) => Cow::Borrowed(FLOWER_POTS[usize::from(i) % 22].1),
            State::Skull(kind, slot) => {
                let (name, ty) = SKULLS[usize::from(kind) % 6];
                if slot < 4 {
                    owned(format!("minecraft:{name}_wall_{ty}"))
                } else {
                    owned(format!("minecraft:{name}_{ty}"))
                }
            }
            State::Door(d) => qualify(DOORS[usize::from(d.kind) % 7]),
            State::NoteBlock(..) => Cow::Borrowed("minecraft:note_block"),
            State::Bed(color, _) => owned(format!("minecraft:{}_bed", color_name(color))),
            State::Banner(color, slot) if slot < 16 => {
                owned(format!("minecraft:{}_banner", color_name(color)))
            }
            State::Banner(color, _) => {
                owned(format!("minecraft:{}_wall_banner", color_name(color)))
            }
        }
    }

    /// The properties, in any order.
    fn properties(self) -> Vec<(&'static str, Cow<'static, str>)> {
        let b = |v: bool| Cow::Borrowed(if v { "true" } else { "false" });
        let s = Cow::<str>::Borrowed;
        match self {
            State::Table(i) => tables::state(i)
                .map(|(_, p)| p.iter().map(|(k, v)| (*k, s(v))).collect())
                .unwrap_or_default(),
            State::Air | State::Pumpkin | State::FlowerPot(_) => Vec::new(),
            State::SnowyPodzol | State::SnowyGrass | State::SnowyMycelium => {
                vec![("snowy", s("true"))]
            }
            State::UpperPlant(_) => vec![("half", s("upper"))],
            State::Skull(_, slot) if slot < 4 => {
                vec![("facing", s(FACINGS[usize::from(slot)]))]
            }
            State::Skull(_, slot) => vec![("rotation", Cow::Owned((slot - 4).to_string()))],
            State::Door(d) => vec![
                ("facing", s(FACINGS[usize::from(d.facing) % 4])),
                ("half", s(if d.upper { "upper" } else { "lower" })),
                ("hinge", s(if d.right { "right" } else { "left" })),
                ("open", b(d.open)),
                ("powered", b(d.powered)),
            ],
            State::NoteBlock(powered, note) => vec![
                ("powered", b(powered)),
                ("note", Cow::Owned(note.to_string())),
            ],
            State::Bed(_, slot) => {
                let (occupied, part) = BED_PARTS[usize::from(slot % 3)];
                vec![
                    ("facing", s(FACINGS[usize::from(slot / 3) % 4])),
                    ("occupied", s(occupied)),
                    ("part", s(part)),
                ]
            }
            State::Banner(_, slot) if slot < 16 => {
                vec![("rotation", Cow::Owned(slot.to_string()))]
            }
            State::Banner(_, slot) => vec![("facing", s(FACINGS[usize::from(slot - 16) % 4]))],
        }
    }

    /// `ChunkPalettedStorageFix.getProperty`: the value of `key`, empty without one.
    pub(super) fn property(self, key: &str) -> Cow<'static, str> {
        self.properties()
            .into_iter()
            .find(|(k, _)| *k == key)
            .map_or(Cow::Borrowed(""), |(_, v)| v)
    }

    /// The palette tag: `Name` and, if there are any, `Properties`.
    pub(super) fn tag(self) -> Compound {
        let mut tag = Compound::new();
        tag.insert("Name", self.name().into_owned());
        let properties = self.properties();
        if !properties.is_empty() {
            let mut p = Compound::new();
            for (key, value) in properties {
                p.insert(key, value.into_owned());
            }
            tag.insert("Properties", p);
        }
        tag
    }
}

fn color_name(color: u8) -> &'static str {
    COLORS[usize::from(color) % 16]
}

/// `NOTE_BLOCK_MAP` for `powered` and the clamped `note` (always an entry).
pub(super) fn note_block(powered: bool, note: i32) -> State {
    State::NoteBlock(powered, u8::try_from(note.clamp(0, 24)).unwrap_or(0))
}

/// `FLOWER_POT_MAP.getOrDefault(key, <empty pot>)`.
pub(super) fn flower_pot(key: &str) -> State {
    let i = FLOWER_POTS.iter().position(|(k, _)| *k == key).unwrap_or(0);
    State::FlowerPot(u8::try_from(i).unwrap_or(0))
}

/// `SKULL_MAP.getOrDefault(key, <skeleton skull facing north>)`. The keys are `SkullType`
/// followed by a facing or a rotation, so a key like `115` is type 1 with rotation 15 also when
/// it came from type 11 and rotation 5, like in Vanilla.
pub(super) fn skull(key: &str) -> State {
    let parsed = (|| {
        let kind = key.get(..1)?.parse::<u8>().ok().filter(|&k| k < 6)?;
        let rest = key.get(1..)?;
        if let Some(f) = FACINGS.iter().position(|f| *f == rest) {
            return Some(State::Skull(kind, u8::try_from(f).ok()?));
        }
        let rotation = (0..16u8).find(|r| r.to_string() == rest)?;
        Some(State::Skull(kind, rotation + 4))
    })();
    parsed.unwrap_or(State::Skull(0, 0))
}

/// `DOOR_MAP.get(name + facing + half + hinge + open + powered)`, `None` without an entry.
pub(super) fn door(
    name: &str,
    facing: &str,
    upper: bool,
    hinge: &str,
    open: &str,
    powered: &str,
) -> Option<State> {
    let kind = DOORS
        .iter()
        .position(|d| name.strip_prefix("minecraft:") == Some(*d))?;
    let flag = |v: &str| match v {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    };
    Some(State::Door(Door {
        kind: u8::try_from(kind).ok()?,
        facing: u8::try_from(FACINGS.iter().position(|f| *f == facing)?).ok()?,
        upper,
        right: match hinge {
            "left" => false,
            "right" => true,
            _ => return None,
        },
        open: flag(open)?,
        powered: flag(powered)?,
    }))
}

/// `BED_BLOCK_MAP.get(facing + occupied + part + color)`, `None` without an entry (the red bed,
/// an occupied foot).
pub(super) fn bed(facing: &str, occupied: &str, part: &str, color: i32) -> Option<State> {
    let color = u8::try_from(color).ok().filter(|&c| c < 16 && c != 14)?;
    let facing = FACINGS.iter().position(|f| *f == facing)?;
    let part = BED_PARTS.iter().position(|p| *p == (occupied, part))?;
    Some(State::Bed(color, u8::try_from(facing * 3 + part).ok()?))
}

/// `BANNER_BLOCK_MAP.get(rotation or facing + "_" + base)`, `None` without an entry (white).
pub(super) fn banner(rotation_or_facing: &str, base: i32) -> Option<State> {
    let base = u8::try_from(base).ok().filter(|&b| b < 15)?;
    // The map is keyed by 15 - dye id: base 0 is black.
    let color = 15 - base;
    if let Some(r) = (0..16u8).find(|r| r.to_string() == rotation_or_facing) {
        return Some(State::Banner(color, r));
    }
    let facing = FACINGS.iter().position(|f| *f == rotation_or_facing)?;
    Some(State::Banner(color, 16 + u8::try_from(facing).ok()?))
}
