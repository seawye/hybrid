//! Versioned Bedrock data (see `data/README.md`): per palette version the Java -> Bedrock block
//! state table, the item tables and the pre-encoded registries sent on join; shared by all
//! versions the biome ids, sounds and entity identifiers.

use std::sync::OnceLock;

use rustc_hash::FxHashMap;

use crate::items::Items;
use crate::version::Version;

static BIOMES: &str = include_str!("../data/biomes.txt");
static SOUNDS: &str = include_str!("../data/sounds.txt");
static PARTICLES: &str = include_str!("../data/particles.txt");
/// Body of `biome_definition_list`.
pub static BIOME_DEFINITIONS: &[u8] = include_bytes!("../data/biome_definitions.bin");
/// Body of `available_actor_identifiers`.
pub static ENTITY_IDENTIFIERS: &[u8] = include_bytes!("../data/entity_identifiers.bin");

/// The generated data of one Bedrock palette version (`data/<name>/`), shared by the protocols
/// that use it. Tables are built on first use.
#[derive(Debug)]
pub struct Palette {
    /// Palette version (directory name).
    pub name: &'static str,
    blocks_bin: &'static [u8],
    items_bin: &'static [u8],
    creative_java: &'static [u8],
    /// `block properties` of `start_game` (count + entries).
    pub block_properties: &'static [u8],
    /// Body of `item_registry`.
    pub item_registry: &'static [u8],
    /// Body of `creative_content`.
    pub creative: &'static [u8],
    /// Runtime ids of the frame blocks (`frames.bin`).
    frames_bin: &'static [u8],
    /// Bedrock block states of potted plants (`pots.bin`).
    pots_bin: &'static [u8],
    pots: OnceLock<FxHashMap<u16, &'static [u8]>>,
    /// Bedrock block states by runtime id (`states.bin`, compressed).
    states_bin: &'static [u8],
    states: OnceLock<States>,
    blocks: OnceLock<Blocks>,
    items: OnceLock<Items>,
}

macro_rules! palette {
    ($name:literal) => {
        Palette {
            name: $name,
            blocks_bin: include_bytes!(concat!("../data/", $name, "/blocks.bin")),
            items_bin: include_bytes!(concat!("../data/", $name, "/items.bin")),
            creative_java: include_bytes!(concat!("../data/", $name, "/creative_java.bin")),
            block_properties: include_bytes!(concat!("../data/", $name, "/block_properties.bin")),
            item_registry: include_bytes!(concat!("../data/", $name, "/item_registry.bin")),
            creative: include_bytes!(concat!("../data/", $name, "/creative.bin")),
            frames_bin: include_bytes!(concat!("../data/", $name, "/frames.bin")),
            pots_bin: include_bytes!(concat!("../data/", $name, "/pots.bin")),
            pots: OnceLock::new(),
            states_bin: include_bytes!(concat!("../data/", $name, "/states.bin")),
            states: OnceLock::new(),
            blocks: OnceLock::new(),
            items: OnceLock::new(),
        }
    };
}

/// Bedrock 1.26.40-1.26.45.
pub static V26_40: Palette = palette!("26_40");
/// Bedrock 1.26.50-1.26.52.
pub static V26_50: Palette = palette!("26_50");
/// Bedrock 1.26.60-1.26.66.
pub static V26_60: Palette = palette!("26_60");
/// Bedrock 1.26.70.
pub static V26_70: Palette = palette!("26_70");

impl Palette {
    /// The block state table.
    pub fn blocks(&self) -> &Blocks {
        self.blocks.get_or_init(|| Blocks::parse(self.blocks_bin))
    }

    /// The runtime id of the `frame` (`glow`: `glow_frame`) block facing `facing` (a Java 3D
    /// direction id, Bedrock's `facing_direction`), with the map bit for framed maps.
    pub fn frame_block(&self, glow: bool, map: bool, facing: u8) -> u32 {
        let i = usize::from(u8::from(glow).wrapping_mul(12))
            .wrapping_add(usize::from(u8::from(map).wrapping_mul(6)))
            .wrapping_add(usize::from(facing.min(5)));
        let at = i.wrapping_mul(2);
        match self.frames_bin.get(at..at.wrapping_add(2)) {
            Some(&[a, b]) => u32::from(u16::from_le_bytes([a, b])),
            _ => 0,
        }
    }

    /// The Bedrock block state (network NBT compound payload) of the plant in a Java potted
    /// plant state.
    pub fn potted_plant(&self, java: u32) -> Option<&'static [u8]> {
        let pots = self.pots.get_or_init(|| {
            let bin = self.pots_bin;
            let mut map = FxHashMap::default();
            let n = bin
                .get(..4)
                .and_then(|b| b.try_into().ok())
                .map_or(0, u32::from_le_bytes);
            let mut at = 4usize;
            for _ in 0..n {
                let Some(&[a, b, c, d]) = bin.get(at..at.saturating_add(4)) else {
                    break;
                };
                let start = at.saturating_add(4);
                let end = start.saturating_add(usize::from(u16::from_le_bytes([c, d])));
                let Some(payload) = bin.get(start..end) else {
                    break;
                };
                map.insert(u16::from_le_bytes([a, b]), payload);
                at = end;
            }
            map
        });
        pots.get(&u16::try_from(java).ok()?).copied()
    }

    /// The Bedrock block states by runtime id (unpacked on first use: pistons moving blocks).
    pub fn states(&self) -> &States {
        self.states.get_or_init(|| States::parse(self.states_bin))
    }

    /// The item tables.
    pub fn items(&self) -> &Items {
        self.items.get_or_init(|| {
            Items::parse(
                self.items_bin,
                self.creative_java,
                self.item_registry,
                self.blocks(),
            )
        })
    }
}

/// The Bedrock block states (network NBT payloads of name, states and version) by runtime id.
#[derive(Debug, Default)]
pub struct States {
    bytes: Vec<u8>,
    /// Start and end in `bytes` per runtime id.
    ranges: Vec<(u32, u32)>,
    /// Runtime id of `minecraft:moving_block`.
    pub moving_block: Option<u32>,
}

impl States {
    fn parse(compressed: &[u8]) -> States {
        use std::io::Read;
        let mut bytes = Vec::new();
        if flate2::read::ZlibDecoder::new(compressed)
            .read_to_end(&mut bytes)
            .is_err()
        {
            return States::default();
        }
        let count = bytes
            .get(..4)
            .and_then(|b| b.try_into().ok())
            .map_or(0, u32::from_le_bytes);
        let mut ranges = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
        let mut at = 4usize;
        for _ in 0..count {
            let Some(&[a, b]) = bytes.get(at..at.saturating_add(2)) else {
                break;
            };
            let start = at.saturating_add(2);
            let end = start.saturating_add(usize::from(u16::from_le_bytes([a, b])));
            if end > bytes.len() {
                break;
            }
            ranges.push((
                u32::try_from(start).unwrap_or(0),
                u32::try_from(end).unwrap_or(0),
            ));
            at = end;
        }
        let mut states = States {
            bytes,
            ranges,
            moving_block: None,
        };
        // The payload starts with the `name` string tag: 8, 4, "name", then the value.
        let wanted = b"minecraft:moving_block";
        states.moving_block = (0..states.ranges.len()).find_map(|i| {
            let p = states.get(u32::try_from(i).ok()?)?;
            let value = p.get(6..)?;
            (value.first() == Some(&22) && value.get(1..23) == Some(wanted.as_slice()))
                .then(|| u32::try_from(i).ok())
                .flatten()
        });
        states
    }

    /// The network NBT payload (entries and end tag) of a runtime id's block state.
    pub fn get(&self, runtime: u32) -> Option<&[u8]> {
        let &(start, end) = self.ranges.get(usize::try_from(runtime).ok()?)?;
        self.bytes
            .get(usize::try_from(start).ok()?..usize::try_from(end).ok()?)
    }
}

/// Bit of a [`Blocks`] entry: the state holds water (second layer).
pub const WATERLOGGED: u16 = 0x8000;

/// The Java -> Bedrock block state table.
#[derive(Debug)]
pub struct Blocks {
    table: Vec<u16>,
    /// Runtime id of still water.
    pub water: u32,
    /// Runtime id of air.
    pub air: u32,
}

impl Blocks {
    fn parse(bin: &[u8]) -> Blocks {
        let word = |i: usize| -> u32 {
            bin.get(i..i.saturating_add(4))
                .and_then(|b| b.try_into().ok())
                .map_or(0, u32::from_le_bytes)
        };
        let count = usize::try_from(word(0)).unwrap_or(0);
        let water = word(4);
        let table: Vec<u16> = bin
            .get(8..)
            .unwrap_or_default()
            .as_chunks::<2>()
            .0
            .iter()
            .take(count)
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let air = u32::from(table.first().copied().unwrap_or(0) & !WATERLOGGED);
        Blocks { table, water, air }
    }

    /// Entry of a Java state: runtime id and [`WATERLOGGED`]; unknown states become air.
    #[inline]
    pub fn entry(&self, java: u32) -> u16 {
        usize::try_from(java)
            .ok()
            .and_then(|i| self.table.get(i))
            .copied()
            .unwrap_or(0)
    }

    /// Number of Java states.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.table.len()
    }
}

/// Bedrock biome id of a Java biome name (plains for unknown biomes).
pub fn biome_id(java: &str) -> u32 {
    static MAP: OnceLock<FxHashMap<&'static str, u32>> = OnceLock::new();
    MAP.get_or_init(|| {
        BIOMES
            .lines()
            .filter_map(|l| {
                let (name, id) = l.split_once(' ')?;
                Some((name, id.parse().ok()?))
            })
            .collect()
    })
    .get(java)
    .copied()
    .unwrap_or(1)
}

/// Blocks with Java sounds of their own that Bedrock plays as another block's (ice as glass,
/// as Java did before ice got its own sounds).
const SOUND_LIKE_BLOCK: &[(&str, &str)] = &[
    ("ice", "glass"),
    ("packed_ice", "glass"),
    ("blue_ice", "glass"),
    ("frosted_ice", "glass"),
    ("brittle_ice", "glass"),
    ("ice_crystal", "glass"),
    ("icicle", "glass"),
    ("chiseled_hybrid", "stone"),
];

/// Block sound actions: Java's and the one of the other block played for it.
const BLOCK_SOUND_ACTIONS: &[(&str, &str)] = &[
    ("break", "break"),
    ("fall", "fall"),
    ("hit", "hit"),
    ("place", "place"),
    ("step", "step"),
    ("land", "fall"),
    ("crack", "hit"),
];

/// Java sound events without a Bedrock sound, by the Java sound event whose Bedrock sound is the
/// closest.
const CLOSEST_SOUNDS: &[(&str, &str)] = &[
    ("minecraft:block.bell.resonate", "minecraft:block.bell.use"),
    ("minecraft:block.fungus.fall", "minecraft:block.fungus.step"),
    ("minecraft:block.fungus.hit", "minecraft:block.fungus.step"),
    (
        "minecraft:block.lily_pad.place",
        "minecraft:block.grass.place",
    ),
    (
        "minecraft:entity.boat.paddle_water",
        "minecraft:entity.generic.swim",
    ),
    ("minecraft:entity.cod.ambient", "minecraft:entity.fish.swim"),
    (
        "minecraft:entity.drowned.converted_to_zombie",
        "minecraft:entity.zombie.converted_to_drowned",
    ),
    (
        "minecraft:entity.zombie.converted_to_frostbite",
        "minecraft:entity.zombie.converted_to_drowned",
    ),
    (
        "minecraft:entity.frostbite.converted_to_zombie",
        "minecraft:entity.zombie.converted_to_drowned",
    ),
    (
        "minecraft:entity.frostbite.ambient",
        "minecraft:entity.stray.ambient",
    ),
    (
        "minecraft:entity.frostbite.death",
        "minecraft:entity.stray.death",
    ),
    (
        "minecraft:entity.frostbite.hurt",
        "minecraft:entity.stray.hurt",
    ),
    (
        "minecraft:entity.frostbite.step",
        "minecraft:entity.stray.step",
    ),
    (
        "minecraft:entity.parrot.imitate.frostbite",
        "minecraft:entity.parrot.imitate.stray",
    ),
    (
        "minecraft:entity.ice_ball.break",
        "minecraft:block.glass.break",
    ),
    (
        "minecraft:entity.ice_ball.throw",
        "minecraft:entity.snowball.throw",
    ),
    (
        "minecraft:entity.salmon.ambient",
        "minecraft:entity.fish.swim",
    ),
    (
        "minecraft:entity.tropical_fish.ambient",
        "minecraft:entity.fish.swim",
    ),
    (
        "minecraft:entity.illusioner.mirror_move",
        "minecraft:entity.illusioner.cast_spell",
    ),
    (
        "minecraft:entity.illusioner.prepare_blindness",
        "minecraft:entity.illusioner.cast_spell",
    ),
    (
        "minecraft:entity.illusioner.prepare_mirror",
        "minecraft:entity.illusioner.cast_spell",
    ),
    (
        "minecraft:entity.player.attack.knockback",
        "minecraft:entity.player.attack.strong",
    ),
    (
        "minecraft:entity.player.attack.sweep",
        "minecraft:entity.player.attack.strong",
    ),
    (
        "minecraft:entity.player.splash.high_speed",
        "minecraft:entity.player.splash",
    ),
    // `game_event` `PUFFER_FISH_STING`: a sting.
    (
        "minecraft:entity.puffer_fish.sting",
        "minecraft:entity.bee.sting",
    ),
    (
        "minecraft:entity.skeleton_horse.ambient_water",
        "minecraft:entity.skeleton_horse.ambient",
    ),
    (
        "minecraft:entity.skeleton_horse.gallop_water",
        "minecraft:entity.horse.gallop",
    ),
    (
        "minecraft:entity.skeleton_horse.jump_water",
        "minecraft:entity.horse.jump",
    ),
    (
        "minecraft:entity.skeleton_horse.step_water",
        "minecraft:entity.horse.step",
    ),
    (
        "minecraft:entity.small_sulfur_cube.eat",
        "minecraft:entity.generic.eat",
    ),
    (
        "minecraft:entity.zombie.attack_iron_door",
        "minecraft:entity.zombie.attack_wooden_door",
    ),
    (
        "minecraft:entity.zombie.infect",
        "minecraft:entity.zombie_villager.converted",
    ),
    (
        "minecraft:event.mob_effect.freezing",
        "minecraft:entity.player.hurt_freeze",
    ),
    (
        "minecraft:item.armor.equip_turtle",
        "minecraft:item.armor.equip_generic",
    ),
    ("minecraft:item.crop.plant", "minecraft:block.grass.place"),
    (
        "minecraft:music.nether.warped_forest",
        "minecraft:music.nether.crimson_forest",
    ),
    (
        "minecraft:ui.toast.challenge_complete",
        "minecraft:entity.player.levelup",
    ),
];

/// Java particle types without a Bedrock particle effect, by the Java particle type whose
/// effect is the closest. Particles that need their options (block, item, dust colour, potion
/// colour, a moving target) have none.
const CLOSEST_PARTICLES: &[(&str, &str)] = &[
    ("minecraft:ash", "minecraft:mycelium"),
    ("minecraft:white_ash", "minecraft:mycelium"),
    ("minecraft:crimson_spore", "minecraft:mycelium"),
    ("minecraft:warped_spore", "minecraft:mycelium"),
    ("minecraft:enchanted_hit", "minecraft:crit"),
    ("minecraft:damage_indicator", "minecraft:crit"),
    ("minecraft:sweep_attack", "minecraft:crit"),
    ("minecraft:freezing", "minecraft:snowflake"),
    ("minecraft:landing_honey", "minecraft:falling_honey"),
    ("minecraft:landing_lava", "minecraft:falling_lava"),
    (
        "minecraft:landing_obsidian_tear",
        "minecraft:falling_obsidian_tear",
    ),
    ("minecraft:underwater", "minecraft:bubble"),
    ("minecraft:nautilus", "minecraft:enchant"),
    ("minecraft:sculk_charge", "minecraft:sculk_soul"),
    ("minecraft:sculk_charge_pop", "minecraft:sculk_soul"),
    ("minecraft:tinted_leaves", "minecraft:pale_oak_leaves"),
    ("minecraft:geyser", "minecraft:cloud"),
    ("minecraft:geyser_base", "minecraft:cloud"),
    ("minecraft:geyser_plume", "minecraft:cloud"),
    ("minecraft:geyser_poof", "minecraft:poof"),
    ("minecraft:noxious_gas_cloud", "minecraft:noxious_gas"),
];

/// Bedrock sounds and particle effects (name prefixes) that came with 1.26.70: older releases
/// play nothing for them and get the closest older one ([`CLOSEST_SOUNDS`], [`SOUND_LIKE_BLOCK`],
/// [`CLOSEST_PARTICLES`]) instead.
const SINCE_26_70: &[&str] = &[
    "block.ice.",
    "block.packed_ice.",
    "block.blue_ice.",
    "block.frosted_ice.",
    "block.brittle_ice.",
    "block.ice_crystal.",
    "block.icicle.",
    "block.chiseled_hybrid.",
    "entity.ice_ball.",
    "mob.frostbite.",
    "mob.drowned.converted_to_zombie",
    "mob.zombie.converted_to_frostbite",
    "mob.imitate.frostbite",
    "record.flurry",
    "minecraft:freezing_ambient",
];

/// A generated `<java> <bedrock>` table (without the Bedrock names `older` releases lack) with
/// the closest counterparts of `closest` added for Java names it lacks.
fn table_with_closest(
    table: &'static str,
    older: bool,
    closest: impl Iterator<Item = (String, String)>,
) -> FxHashMap<Box<str>, &'static str> {
    let mut map: FxHashMap<Box<str>, &'static str> = table
        .lines()
        .filter_map(|l| l.split_once(' '))
        .filter(|(_, bedrock)| !older || !SINCE_26_70.iter().any(|p| bedrock.starts_with(p)))
        .map(|(java, bedrock)| (java.into(), bedrock))
        .collect();
    for (java, like) in closest {
        if let Some(&bedrock) = map.get(like.as_str()) {
            map.entry(java.into_boxed_str()).or_insert(bedrock);
        }
    }
    map
}

/// Bedrock sound name of a Java sound event (the closest one where Bedrock lacks it).
pub fn sound_name(java: &str, v: &Version) -> Option<&'static str> {
    static NEWEST: OnceLock<FxHashMap<Box<str>, &'static str>> = OnceLock::new();
    static OLDER: OnceLock<FxHashMap<Box<str>, &'static str>> = OnceLock::new();
    let older = v.before_26_70();
    if older { &OLDER } else { &NEWEST }
        .get_or_init(|| {
            let blocks = SOUND_LIKE_BLOCK.iter().flat_map(|(block, like)| {
                BLOCK_SOUND_ACTIONS.iter().map(move |(action, as_action)| {
                    (
                        format!("minecraft:block.{block}.{action}"),
                        format!("minecraft:block.{like}.{as_action}"),
                    )
                })
            });
            let named = CLOSEST_SOUNDS
                .iter()
                .map(|(java, like)| ((*java).to_owned(), (*like).to_owned()));
            table_with_closest(SOUNDS, older, blocks.chain(named))
        })
        .get(java)
        .copied()
}

/// The Bedrock particle effect of a Java particle type, if Bedrock has a vanilla one (or a
/// close one).
pub fn particle_name(java: &str, v: &Version) -> Option<&'static str> {
    static NEWEST: OnceLock<FxHashMap<Box<str>, &'static str>> = OnceLock::new();
    static OLDER: OnceLock<FxHashMap<Box<str>, &'static str>> = OnceLock::new();
    let older = v.before_26_70();
    if older { &OLDER } else { &NEWEST }
        .get_or_init(|| {
            table_with_closest(
                PARTICLES,
                older,
                CLOSEST_PARTICLES
                    .iter()
                    .map(|(java, like)| ((*java).to_owned(), (*like).to_owned())),
            )
        })
        .get(java)
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_and_particles_without_counterpart_take_the_closest() {
        let (old, new) = (Version::oldest(), Version::latest());
        let sound = |java: &str| sound_name(java, new);
        for (java, like) in CLOSEST_SOUNDS {
            assert!(
                sound_name(like, old).is_some(),
                "{java}: {like} has no Bedrock sound"
            );
            assert_eq!(sound_name(java, old), sound_name(like, old), "{java}");
        }
        for (java, like) in CLOSEST_PARTICLES {
            assert!(
                particle_name(like, old).is_some(),
                "{java}: {like} has no Bedrock effect"
            );
            assert_eq!(particle_name(java, old), particle_name(like, old), "{java}");
        }
        assert_eq!(
            sound("minecraft:entity.puffer_fish.sting"),
            Some("mob.bee.sting")
        );
        // Bedrock has ice sounds of its own since 1.26.70; older releases play glass.
        assert_eq!(
            sound("minecraft:block.packed_ice.break"),
            Some("block.packed_ice.break")
        );
        assert_eq!(
            sound_name("minecraft:block.packed_ice.break", old),
            Some("random.glass")
        );
        assert_eq!(
            sound("minecraft:block.icicle.land"),
            Some("block.icicle.land")
        );
        assert_eq!(
            sound_name("minecraft:block.icicle.land", old),
            sound_name("minecraft:block.glass.fall", old)
        );
        assert_eq!(
            sound_name("minecraft:entity.frostbite.hurt", old),
            sound_name("minecraft:entity.stray.hurt", old)
        );
        assert_eq!(
            particle_name("minecraft:freezing", new),
            Some("minecraft:freezing_ambient")
        );
        // Older releases have no Bedrock name of 1.26.70.
        for (java, _) in SOUNDS.lines().filter_map(|l| l.split_once(' ')) {
            if let Some(name) = sound_name(java, old) {
                assert!(!SINCE_26_70.iter().any(|p| name.starts_with(p)), "{java}");
            }
        }
        // The generated table wins.
        assert_eq!(sound("minecraft:block.stone.break"), Some("dig.stone"));
    }

    /// The tables are generated per Java version (`tools/bedrock-data/generate.py`): after a
    /// switch to a new Java version this fails until they are generated again.
    #[test]
    fn tables_cover_every_java_block_state_and_item() {
        use hybrid_data::block::{BlockId, STATE_COUNT};
        for p in [&V26_40, &V26_50, &V26_60, &V26_70] {
            assert_eq!(
                p.blocks().len(),
                STATE_COUNT,
                "{}: Bedrock block table of another Java version",
                p.name
            );
            assert_eq!(
                p.items().len(),
                hybrid_data::item::ITEMS.len(),
                "{}: Bedrock item table of another Java version",
                p.name
            );
        }
        let b = V26_70.blocks();
        let state = |block: &str| BlockId::by_name(block).expect(block).default_state();
        // Java water maps to Bedrock water, oak stairs waterlogged carry the flag.
        assert_eq!(
            u32::from(b.entry(u32::from(state("minecraft:water").0)) & !WATERLOGGED),
            b.water
        );
        let stairs = state("minecraft:oak_stairs");
        let wet = stairs
            .with(hybrid_data::block::property::WATERLOGGED, true)
            .expect("waterlogged");
        let dry = stairs
            .with(hybrid_data::block::property::WATERLOGGED, false)
            .expect("waterlogged");
        assert_ne!(b.entry(u32::from(wet.0)) & WATERLOGGED, 0);
        assert_eq!(b.entry(u32::from(dry.0)) & WATERLOGGED, 0);
        assert_eq!(biome_id("minecraft:plains"), 1);
        assert!(sound_name("minecraft:block.stone.break", Version::latest()).is_some());
        assert_eq!(
            biome_id("minecraft:the_void"),
            biome_id("minecraft:the_void")
        );
    }

    /// `creative_content` parses to its end; the shield's user data carries its blocking tick
    /// (the client fails to decode the packet otherwise, #182).
    #[test]
    fn creative_content_parses() {
        use crate::io::Reader;
        let shield_java = hybrid_data::registry::ITEM
            .id("minecraft:shield")
            .unwrap();
        for p in [&V26_40, &V26_50, &V26_60, &V26_70] {
            let shield = p.items().bedrock(shield_java).0;
            let mut r = Reader::new(p.creative);
            let mut shields = 0;
            let mut item = |r: &mut Reader<'_>| {
                let id = r.vari32().unwrap();
                if id == 0 {
                    return;
                }
                r.take(2).unwrap();
                r.varu32().unwrap();
                r.vari32().unwrap();
                let user = r.bytes("user data", 1 << 16).unwrap();
                let expected = if id == i32::from(shield) { 18 } else { 10 };
                shields += usize::from(id == i32::from(shield));
                if user.starts_with(&[0xff, 0xff, 1]) {
                    // NBT (enchanted books, fireworks), then no place/destroy lists.
                    assert!(user.ends_with(&[0; 8]), "{} item {id}", p.name);
                    return;
                }
                assert_eq!(user.len(), expected, "{} item {id}", p.name);
            };
            for _ in 0..r.varu32().unwrap() {
                r.u8().unwrap();
                r.string("group", 1 << 16).unwrap();
                item(&mut r);
            }
            for _ in 0..r.varu32().unwrap() {
                r.varu32().unwrap();
                item(&mut r);
                r.varu32().unwrap();
            }
            assert_eq!(r.remaining(), 0, "{}", p.name);
            assert!(shields > 0, "{}", p.name);
        }
    }
}
