//! The fixes of Minecraft 1.12 (data version 1139) up to 1.20 (3463): a record of those versions
//! becomes exactly the record Vanilla's fixers make of it at 3463, and then takes the path of
//! 1.20 records (the rest of this crate). Running all fixes below 3463 first and the others
//! after is what `DataFixerUpper` does too: it applies each fix to the whole record before the
//! next. The design is in `docs/architecture/world-upgrade.md`.
//!
//! The walkers follow the scheme of the crate: every kind of object runs its own fixes of every
//! version step newer than the record, then walks its nested objects at their 1.20 places,
//! starting from the same version. Nested objects are walked only where Vanilla's schema of that
//! version declares them. Fixes from 2567 on that structure templates need too are shared with
//! `legacy`.
//!
//! What cannot be converted safely is refused ([`Refusal`]) instead of guessed: data of a
//! version before 1139, records without the form of their version, block ids Vanilla does not
//! know (modded worlds), customized worlds.

mod block;
mod block_entity;
mod chunk;
mod entity;
mod flatten;
mod item;
mod level;
mod poi;
mod saved_data;
mod structures;
mod tables;
mod text;

pub use structures::LegacyStructures;

use std::fmt;

use hybrid_nbt::{Compound, Tag};

use super::{Ctx, data_version};

/// Oldest data version upgraded: 1.12 (1139).
pub const OLDEST: i32 = 1139;
/// The data version the records leave this stage with: 1.20 (3463).
pub const TARGET: i32 = super::OLDEST_DATA_VERSION;

/// Why a record is not upgraded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal(pub String);

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refusal {}

impl Refusal {
    /// The fixes would add more than [`ChunkContext::room`].
    const NO_ROOM: &'static str =
        "its ticks, sections or carving masks would take too much memory in the format of today";

    /// Whether the chunk is refused for what it would take, not for what it is.
    pub fn is_limit(&self) -> bool {
        self.0 == Self::NO_ROOM
    }
}

/// The result of a fix that may refuse.
pub type Fix = Result<(), Refusal>;

/// What Vanilla's chunk fixers know about a chunk besides its record (`ChunkMap`'s datafixing
/// context `__context`).
#[derive(Clone, Copy, Debug)]
pub struct ChunkContext<'a> {
    /// The dimension key, e.g. `minecraft:overworld`.
    pub dimension: &'a str,
    /// The generator type of the dimension (`ChunkGenerator.getTypeNameForDataFixer`):
    /// `minecraft:noise`, `minecraft:flat` or `minecraft:debug`.
    pub generator: &'a str,
    /// The memory in bytes the fixes may add to the chunk ([`WORLD_ROOM`] for one of a world).
    pub room: usize,
}

/// The [`ChunkContext::room`] of a world's chunks: several times what the largest chunk of the
/// game needs.
pub const WORLD_ROOM: usize = 256 << 20;

/// What the chunk fixes may still add. A few old fields are far shorter than what they become (two
/// bytes a tick of 600, a data array of 16 KiB a palette of a billion entries), so every fix
/// that makes more of a chunk than was there takes the memory here first.
struct Room(usize);

impl Room {
    /// Takes the memory of `count` values of `each` bytes.
    fn take(&mut self, count: usize, each: usize) -> Fix {
        self.0 = count
            .checked_mul(each)
            .and_then(|size| self.0.checked_sub(size))
            .ok_or_else(|| Refusal(Refusal::NO_ROOM.to_owned()))?;
        Ok(())
    }

    /// Takes the memory of a copy of `tag`.
    fn take_copy(&mut self, tag: &Tag) -> Fix {
        self.take(1, memory(tag))
    }
}

/// About the memory `tag` takes, with what the allocator adds to each part.
fn memory(tag: &Tag) -> usize {
    const ALLOCATION: usize = 16;
    let inside = match tag {
        // A compound that fixes write to has room for four entries.
        Tag::Compound(c) => c.iter().fold(
            c.len()
                .max(4)
                .saturating_mul(size_of::<(String, Tag)>())
                .saturating_add(ALLOCATION),
            |sum, (name, value)| {
                sum.saturating_add(name.len())
                    .saturating_add(ALLOCATION)
                    // Its place is in the entry already.
                    .saturating_add(memory(value).saturating_sub(size_of::<Tag>()))
            },
        ),
        Tag::List(list) => list
            .0
            .iter()
            .fold(ALLOCATION, |sum, tag| sum.saturating_add(memory(tag))),
        Tag::String(text) => text.len().saturating_add(ALLOCATION),
        Tag::ByteArray(v) => v.len().saturating_add(ALLOCATION),
        Tag::IntArray(v) => v.len().saturating_mul(4).saturating_add(ALLOCATION),
        Tag::LongArray(v) => v.len().saturating_mul(8).saturating_add(ALLOCATION),
        _ => 0,
    };
    size_of::<Tag>().saturating_add(inside)
}

/// Whether a record of `data_version` is upgraded by this stage (1139 to 3462).
pub fn is_pre_1_20(data_version: i64) -> bool {
    (i64::from(OLDEST)..i64::from(TARGET)).contains(&data_version)
}

/// Every version key of a fix between 1.12 and 1.20, in order.
const STEPS: &[i32] = &[
    1344_0, 1446_0, 1450_0, 1451_0, 1451_1, 1451_2, 1451_3, 1451_4, 1451_5, 1451_6, 1451_7, 1456_0,
    1458_0, 1460_0, 1466_0, 1470_0, 1474_0, 1475_0, 1480_0, 1481_0, 1483_0, 1484_0, 1486_0, 1487_0,
    1488_0, 1490_0, 1492_0, 1494_0, 1496_0, 1500_0, 1501_0, 1502_0, 1506_0, 1510_0, 1514_0, 1515_0,
    1624_0, 1800_0, 1801_0, 1802_0, 1803_0, 1904_0, 1905_0, 1906_0, 1909_0, 1911_0, 1914_0, 1917_0,
    1918_0, 1920_0, 1925_0, 1928_0, 1929_0, 1931_0, 1936_0, 1946_0, 1948_0, 1953_0, 1955_0, 1961_0,
    1963_0, 2100_0, 2202_0, 2209_0, 2211_0, 2218_0, 2501_0, 2502_0, 2503_0, 2505_0, 2508_0, 2509_0,
    2511_0, 2511_1, 2514_0, 2516_0, 2518_0, 2519_0, 2522_0, 2523_0, 2527_0, 2528_0, 2529_0, 2531_0,
    2533_0, 2535_0, 2537_0, 2538_0, 2550_0, 2551_0, 2552_0, 2553_0, 2556_0, 2558_0, 2568_0, 2571_0,
    2679_0, 2680_0, 2684_0, 2686_0, 2688_0, 2690_0, 2691_0, 2693_0, 2696_0, 2700_0, 2701_0, 2702_0,
    2704_0, 2707_0, 2710_0, 2717_0, 2825_0, 2831_0, 2832_0, 2833_0, 2838_0, 2841_0, 2842_0, 2843_0,
    2846_0, 2852_0, 2967_0, 2970_0, 3076_0, 3077_0, 3078_0, 3081_0, 3082_0, 3083_0, 3084_0, 3086_0,
    3087_0, 3090_0, 3093_0, 3094_0, 3097_0, 3108_0, 3201_0, 3202_0, 3203_0, 3204_0, 3209_0, 3214_0,
    3319_0, 3322_0, 3325_0, 3326_0, 3327_0, 3328_0, 3438_0, 3439_0, 3439_1, 3440_0, 3447_0, 3448_0,
    3450_0, 3451_0, 3459_0,
];

/// The steps of this stage that run for data of `cx`.
fn steps(cx: Ctx) -> impl Iterator<Item = i32> {
    STEPS.iter().copied().filter(move |&key| cx.runs(key))
}

/// The context of a record of `data_version`, or why it is refused.
fn context(what: &str, data_version: i64) -> Result<Ctx, Refusal> {
    if data_version < i64::from(OLDEST) {
        return Err(Refusal(format!(
            "{what} has data version {data_version}, older than Minecraft 1.12 ({OLDEST})"
        )));
    }
    Ok(Ctx::new(data_version))
}

/// Sets the data version this stage leaves records with.
fn finish(root: &mut Compound) {
    root.insert("DataVersion", TARGET);
}

/// Upgrades a chunk record (`region/`) of 1.12 to 1.19 in place to 1.20 (data version 3463).
/// A record of 1.20 or later is not touched.
pub fn upgrade_chunk(root: &mut Compound, context_: ChunkContext<'_>) -> Fix {
    let version = data_version(root);
    if version >= i64::from(TARGET) {
        return Ok(());
    }
    let cx = context("the chunk", version)?;
    chunk::chunk(root, context_, cx)?;
    finish(root);
    Ok(())
}

/// Upgrades an entity chunk record (`entities/`, from 1.17 on) in place to 1.20.
pub fn upgrade_entity_chunk(root: &mut Compound) -> Fix {
    let version = data_version(root);
    if version >= i64::from(TARGET) {
        return Ok(());
    }
    let cx = context("the entity chunk", version)?;
    if let Some(entities) = super::list_mut(root, "Entities") {
        for entity in entities {
            entity::entity_tree(entity, cx);
        }
    }
    finish(root);
    Ok(())
}

/// Upgrades a POI chunk record (`poi/`, from 1.14 on; without a `DataVersion` it is 1945, like
/// Vanilla's world upgrade assumes) in place to 1.20.
pub fn upgrade_poi_chunk(root: &mut Compound) -> Fix {
    let version = root
        .get("DataVersion")
        .and_then(hybrid_nbt::Tag::as_i64)
        .unwrap_or(1945);
    if version >= i64::from(TARGET) {
        return Ok(());
    }
    let cx = context("the POI chunk", version)?;
    poi::poi(root, cx);
    finish(root);
    Ok(())
}

/// Upgrades the `Data` compound of a `level.dat` of 1.12 to 1.19 in place to 1.20. Customized
/// worlds are refused, like Vanilla refuses them.
pub fn upgrade_level(data: &mut Compound) -> Fix {
    let version = data_version(data);
    if version >= i64::from(TARGET) {
        return Ok(());
    }
    let cx = context("level.dat", version)?;
    level::level(data, cx)?;
    finish(data);
    Ok(())
}

/// Upgrades a player data file (`playerdata/<uuid>.dat`, also the `Player` of a singleplayer
/// `level.dat`) in place to 1.20.
pub fn upgrade_player(root: &mut Compound) -> Fix {
    let version = data_version(root);
    if version >= i64::from(TARGET) {
        return Ok(());
    }
    let cx = context("the player data", version)?;
    entity::player(root, cx);
    finish(root);
    Ok(())
}

/// Upgrades a saved data file (`data/<id>.dat`, its root with `data` and `DataVersion`) in
/// place to 1.20. `id` is the file name without `.dat` (`map_0`, `raids`, `scoreboard`, ...).
pub fn upgrade_saved_data(id: &str, root: &mut Compound) -> Fix {
    // `DimensionDataStorage` reads a file without `DataVersion` as 1.12.2's.
    let version = if root.get("DataVersion").is_none() {
        1343
    } else {
        data_version(root)
    };
    if version >= i64::from(TARGET) {
        return Ok(());
    }
    let cx = context(&format!("data/{id}.dat"), version)?;
    saved_data::saved_data(id, root, cx);
    finish(root);
    Ok(())
}
