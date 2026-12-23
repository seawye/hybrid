//! Maps (`MapItemSavedData`, `MapIndex`, `MapItem`): map ids, scale, lock state, colours,
//! banner and frame markers, the decorations of the players carrying a map and the
//! `map_item_data` updates for them.
//!
//! All worlds share one [`Maps`] store (map ids are world-wide); the server loads entries from
//! `data/minecraft/maps/<id>.dat` on first use and writes the changed ones with every save. Each
//! map has its own lock, so worlds updating different maps never wait for each other.
//!
//! A map knows the players carrying it (`carriedBy`) by UUID with what other carriers need
//! of them (name, dimension, position, whether they still carry the map and whether they
//! wear map-invisibility equipment), refreshed by each player's own inventory tick: the
//! players may live on other world threads.

#[cfg(feature = "embedding")]
use hybrid_base::session;
#[cfg(not(feature = "embedding"))]
use hybrid_base::session::fixed as session;
use hybrid_data::names;

use hybrid_base::jcast;
use std::sync::{Arc, Mutex, PoisonError};

use hybrid_base::BlockPos;
use hybrid_chunk::HeightmapKind;
use hybrid_data::block::BlockState;
use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::codec::Reader;
use hybrid_protocol::components::ids as components;

mod data;
pub(crate) mod search;

use hybrid_protocol::text::Component;

use crate::item::ItemStack;
use crate::state::level::{Level, block_entity::BlockEntity};
pub use hybrid_item::components::{
    MAX_SCALE, PostProcessing, add_target_decoration, decorations_nbt, map_id, set_map_id,
    set_post_processing, take_exploration_map,
};

/// `TRACKED_DECORATION_LIMIT`.
const TRACKED_DECORATION_LIMIT: i32 = 256;

/// The saved data id of the map index (`maps/last_id`).
pub const INDEX_ID: &str = "minecraft:maps/last_id";

/// The saved data id of map `id`.
pub fn data_id(id: i32) -> String {
    format!("minecraft:maps/{id}")
}

/// `MapColor` ids the map renderer names.
mod color {
    pub const NONE: u8 = 0;
    pub const DIRT: u8 = 10;
    pub const STONE: u8 = 11;
    pub const WATER: u8 = 12;
    pub const COLOR_ORANGE: u8 = 15;
    pub const COLOR_BROWN: u8 = 26;
}

/// `MapColor.Brightness`.
#[derive(Clone, Copy)]
enum Brightness {
    Low = 0,
    Normal = 1,
    High = 2,
    Lowest = 3,
}

/// `MapColor.getPackedId(brightness)`.
fn packed(color: u8, brightness: Brightness) -> i8 {
    i8::from_ne_bytes([color.wrapping_shl(2) | brightness as u8])
}

/// The registry id of a map decoration type (`minecraft:map_decoration_type`).
fn decoration_type(name: &str) -> u16 {
    hybrid_data::registry::MAP_DECORATION_TYPE
        .id(name)
        .unwrap_or(0)
}

/// The ids of the player decorations: on the map, off the map, off limits.
fn player_types() -> [u16; 3] {
    static IDS: std::sync::OnceLock<[u16; 3]> = std::sync::OnceLock::new();
    *IDS.get_or_init(|| {
        [
            decoration_type(names::map_decoration_type::PLAYER),
            decoration_type(names::map_decoration_type::PLAYER_OFF_MAP),
            decoration_type(names::map_decoration_type::PLAYER_OFF_LIMITS),
        ]
    })
}

/// `MapDecorationType.trackCount`.
fn track_count(kind: u16) -> bool {
    let name = hybrid_data::registry::MAP_DECORATION_TYPE
        .name(kind)
        .unwrap_or("");
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    matches!(
        name,
        "player" | "frame" | "red_marker" | "blue_marker" | "player_off_map" | "player_off_limits"
    ) || name.starts_with("banner_")
}

/// The dye colours in id order (`DyeColor`).
const DYE_COLORS: [&str; 16] = [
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

pub use crate::state::map::{Banner, Carrier, Decoration, Frame, Loader, MapData, Maps};
use crate::state::map::{Holder, Inner};

impl Banner {
    /// `getId()`.
    fn id(&self) -> String {
        format!("banner-{},{},{}", self.pos.x, self.pos.y, self.pos.z)
    }

    /// `getDecoration()`.
    fn decoration(&self) -> u16 {
        let color = DYE_COLORS
            .get(usize::from(self.color))
            .copied()
            .unwrap_or("white");
        decoration_type(&format!("minecraft:banner_{color}"))
    }

    /// `MapBanner.fromWorld`: the banner block entity at `pos`, if any.
    pub fn from_world(level: &Level, pos: BlockPos) -> Option<Banner> {
        let Some(BlockEntity::Banner(banner)) = level.block_entity(pos) else {
            return None;
        };
        let name = level.block(pos).block().name();
        let name = name.strip_prefix("minecraft:").unwrap_or(name);
        let base = name
            .strip_suffix("_wall_banner")
            .or_else(|| name.strip_suffix("_banner"))
            .unwrap_or("white");
        let color = DYE_COLORS
            .iter()
            .position(|c| *c == base)
            .and_then(|i| u8::try_from(i).ok())
            .unwrap_or(0);
        Some(Banner {
            pos,
            color,
            name: banner.custom_name.clone(),
        })
    }

    fn load(c: &Compound) -> Option<Banner> {
        let pos = match c.get("pos") {
            Some(Tag::IntArray(v)) if v.len() == 3 => BlockPos::new(v[0], v[1], v[2]),
            _ => return None,
        };
        let color = match c.get("color") {
            Some(Tag::String(s)) => DYE_COLORS
                .iter()
                .position(|d| d == s)
                .and_then(|i| u8::try_from(i).ok())
                .unwrap_or(0),
            _ => 0,
        };
        let name = c.get("name").map(Component::from_nbt);
        Some(Banner { pos, color, name })
    }

    fn save(&self) -> Tag {
        let mut c = Compound::new();
        c.insert(
            "pos",
            Tag::IntArray(vec![self.pos.x, self.pos.y, self.pos.z]),
        );
        let color = DYE_COLORS
            .get(usize::from(self.color))
            .copied()
            .unwrap_or("white");
        c.insert("color", Tag::String(color.to_owned()));
        if let Some(name) = &self.name {
            c.insert("name", name.to_nbt());
        }
        Tag::Compound(c)
    }
}

impl Frame {
    fn load(c: &Compound) -> Option<Frame> {
        let pos = match c.get("pos") {
            Some(Tag::IntArray(v)) if v.len() == 3 => BlockPos::new(v[0], v[1], v[2]),
            _ => return None,
        };
        let int = |k| match c.get(k) {
            Some(Tag::Int(v)) => Some(*v),
            _ => None,
        };
        Some(Frame {
            pos,
            rotation: int("rotation")?,
            entity_id: int("entity_id")?,
        })
    }

    fn save(&self) -> Tag {
        let mut c = Compound::new();
        c.insert(
            "pos",
            Tag::IntArray(vec![self.pos.x, self.pos.y, self.pos.z]),
        );
        c.insert("rotation", Tag::Int(self.rotation));
        c.insert("entity_id", Tag::Int(self.entity_id));
        Tag::Compound(c)
    }
}

impl Holder {
    fn new(carrier: Carrier) -> Holder {
        Holder {
            carrier,
            dirty_data: true,
            min_x: 0,
            min_y: 0,
            max_x: 127,
            max_y: 127,
            dirty_decorations: true,
            tick: 0,
            step: 0,
        }
    }

    fn mark_colors_dirty(&mut self, x: i32, y: i32) {
        if self.dirty_data {
            self.min_x = self.min_x.min(x);
            self.min_y = self.min_y.min(y);
            self.max_x = self.max_x.max(x);
            self.max_y = self.max_y.max(y);
        } else {
            self.dirty_data = true;
            self.min_x = x;
            self.min_y = y;
            self.max_x = x;
            self.max_y = y;
        }
    }
}

fn frame_key(entity_id: i32) -> String {
    format!("frame-{entity_id}")
}

impl std::fmt::Debug for Maps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Maps").finish_non_exhaustive()
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Maps {
    /// A store that reads stored data with `loader`.
    pub fn new(loader: Loader) -> Maps {
        Maps {
            loader,
            inner: Mutex::new(Inner::default()),
        }
    }

    fn entry(&self, id: i32) -> Option<Arc<Mutex<MapData>>> {
        let mut inner = lock(&self.inner);
        if let Some(entry) = inner.maps.get(&id) {
            return entry.clone();
        }
        let data = (self.loader)(&data_id(id))
            .and_then(|c| MapData::load(&c))
            .map(|d| Arc::new(Mutex::new(d)));
        inner.maps.insert(id, data.clone());
        data
    }

    /// `getMapData(id)`: a copy.
    pub fn get(&self, id: i32) -> Option<MapData> {
        self.entry(id).map(|e| lock(&e).clone())
    }

    /// Runs `f` on map `id`.
    pub fn with<R>(&self, id: i32, f: impl FnOnce(&mut MapData) -> R) -> Option<R> {
        let entry = self.entry(id)?;
        let mut data = lock(&entry);
        Some(f(&mut data))
    }

    /// `setMapData(id, data)`.
    pub fn set(&self, id: i32, mut data: MapData) {
        data.dirty = true;
        lock(&self.inner)
            .maps
            .insert(id, Some(Arc::new(Mutex::new(data))));
    }

    /// `getFreeMapId()`.
    pub fn free_id(&self) -> i32 {
        let mut inner = lock(&self.inner);
        let last = match inner.last_id {
            Some(v) => v,
            None => (self.loader)(INDEX_ID)
                .and_then(|c| match c.get("map") {
                    Some(Tag::Int(v)) => Some(*v),
                    _ => None,
                })
                .unwrap_or(-1),
        };
        let id = last.saturating_add(1);
        inner.last_id = Some(id);
        inner.index_dirty = true;
        id
    }

    /// The saved data to write: changed maps and the index.
    pub fn take_dirty(&self) -> Vec<(String, Compound)> {
        let mut inner = lock(&self.inner);
        let mut out = Vec::new();
        let mut ids: Vec<i32> = inner.maps.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            if let Some(Some(entry)) = inner.maps.get(&id) {
                let mut data = lock(entry);
                if std::mem::take(&mut data.dirty) {
                    out.push((data_id(id), data.save()));
                }
            }
        }
        if std::mem::take(&mut inner.index_dirty)
            && let Some(last) = inner.last_id
        {
            let mut c = Compound::new();
            c.insert("map", Tag::Int(last));
            out.push((INDEX_ID.to_owned(), c));
        }
        out
    }
}

/// Whether the item is a `MapItem`: `filled_map` and the explorer map items
/// (`buried_treasure_map`, `woodland_mansion_map`, ...), not the empty `map`.
pub fn is_map_item(item: u16) -> bool {
    static IDS: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
    IDS.get_or_init(|| {
        hybrid_data::registry::ITEM
            .entries
            .iter()
            .enumerate()
            .filter(|(_, name)| name.ends_with("_map") && **name != names::item::MAP)
            .filter_map(|(id, _)| u16::try_from(id).ok())
            .collect()
    })
    .contains(&item)
}

/// `MapItem.create`: a `filled_map` with a new map around the origin.
pub fn create(
    maps: &Maps,
    origin_x: i32,
    origin_z: i32,
    scale: i8,
    tracking_position: bool,
    unlimited_tracking: bool,
    dimension: String,
) -> ItemStack {
    stored(
        maps,
        MapData::fresh(
            f64::from(origin_x),
            f64::from(origin_z),
            scale,
            tracking_position,
            unlimited_tracking,
            dimension,
        ),
    )
}

/// A `filled_map` of `data` under a new id.
fn stored(maps: &Maps, data: MapData) -> ItemStack {
    let id = maps.free_id();
    maps.set(id, data);
    let mut stack = ItemStack::new(hybrid_data::item::ids::FILLED_MAP.0, 1);
    set_map_id(&mut stack, id);
    stack
}

/// The `map_decorations` of a stack: key, type, x, z and rotation.
pub fn static_decorations(stack: &ItemStack) -> Vec<(String, u16, f64, f64, f32)> {
    use hybrid_protocol::codec::DecodeLimited;
    let Some(value) = stack.component(components::MAP_DECORATIONS) else {
        return Vec::new();
    };
    let Ok(hybrid_protocol::types::Nbt(Some(Tag::Compound(c)))) =
        hybrid_protocol::types::Nbt::decode_limited(&mut Reader::new(value), 1 << 21)
    else {
        return Vec::new();
    };
    let number = |t: Option<&Tag>| -> f64 {
        match t {
            Some(Tag::Double(v)) => *v,
            Some(Tag::Float(v)) => f64::from(*v),
            Some(Tag::Int(v)) => f64::from(*v),
            _ => 0.0,
        }
    };
    c.iter()
        .filter_map(|(key, entry)| {
            let Tag::Compound(e) = entry else {
                return None;
            };
            let Some(Tag::String(kind)) = e.get("type") else {
                return None;
            };
            let kind = hybrid_data::registry::MAP_DECORATION_TYPE.id(kind)?;
            Some((
                key.to_string(),
                kind,
                number(e.get("x")),
                number(e.get("z")),
                jcast::d2f(number(e.get("rotation"))),
            ))
        })
        .collect()
}

/// Scale and lock state of a map (what the cartography table reads).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapInfo {
    /// `scale`.
    pub scale: i8,
    /// `locked`.
    pub locked: bool,
}

/// `MapItem.getSavedData(stack, level)` as [`MapInfo`].
pub fn info(level: &Level, stack: &ItemStack) -> Option<MapInfo> {
    level.maps()?.with(map_id(stack)?, |data| MapInfo {
        scale: data.scale,
        locked: data.locked,
    })
}

/// `MapItem.onCraftedPostProcess`: a stack with `map_post_processing` becomes a scaled or
/// locked copy of its map under a new id.
pub fn on_crafted(level: &mut Level, stack: &mut ItemStack) {
    let Some(value) = stack
        .component(components::MAP_POST_PROCESSING)
        .map(<[u8]>::to_vec)
    else {
        return;
    };
    stack.patch_mut().unset(components::MAP_POST_PROCESSING);
    let Some(maps) = level.maps() else {
        return;
    };
    let Some(id) = map_id(stack) else {
        return;
    };
    let Some(data) = maps.with(id, |original| match value.first() {
        Some(0) => Some(original.locked()),
        Some(1) => Some(original.scaled()),
        _ => None,
    }) else {
        return;
    };
    let Some(data) = data else {
        return;
    };
    let id = maps.free_id();
    maps.set(id, data);
    set_map_id(stack, id);
}

/// `MapItem.useOn` on a banner: toggles its marker. `None` when the block is no banner (the
/// default use goes on), else whether it succeeded.
pub fn use_on_banner(level: &Level, stack: &ItemStack, pos: BlockPos) -> Option<bool> {
    if !crate::block_types::is_banner(level.block(pos).block()) {
        return None;
    }
    let Some(id) = map_id(stack) else {
        return Some(true);
    };
    let Some(maps) = level.maps() else {
        return Some(true);
    };
    Some(
        maps.with(id, |data| data.toggle_banner(level, pos))
            .unwrap_or(true),
    )
}

/// The map colour of a state (`getMapColor`).
fn map_color(state: BlockState) -> u8 {
    state.misc().map_color
}

/// `getCorrectStateForFluidBlock`: a fluid without a sturdy top shows as its fluid.
fn fluid_corrected(state: BlockState) -> BlockState {
    let fluid = state.fluid_state();
    if !fluid.is_empty()
        && !hybrid_block::is_face_sturdy(
            state,
            hybrid_base::Direction::Up,
            hybrid_block::SupportType::Full,
        )
    {
        fluid.block_state()
    } else {
        state
    }
}

/// `MapItem.update`: the carrier's surroundings are drawn, one column of 16 per tick. A chunk
/// that is not accessible is loaded or generated synchronously (`level.getChunk`).
pub fn update(
    data: &mut MapData,
    level: &mut Level,
    dimension: &str,
    carrier: &Carrier,
    has_ceiling: bool,
) {
    if dimension != data.dimension {
        return;
    }
    let scale = 1i32 << data.scale;
    let center_x = data.x_center;
    let center_z = data.z_center;
    let player_x = (hybrid_base::math::floor(carrier.x) - center_x) / scale + 64;
    let player_y = (hybrid_base::math::floor(carrier.z) - center_z) / scale + 64;
    let mut radius = 128 / scale;
    if has_ceiling {
        radius /= 2;
    }
    let Some(hi) = data
        .holders
        .iter()
        .position(|h| h.carrier.uuid == carrier.uuid)
    else {
        return;
    };
    data.holders[hi].step += 1;
    let step = data.holders[hi].step;
    let min_y = level.min_y();
    let mut found_changes = false;
    for img_x in (player_x - radius + 1)..(player_x + radius) {
        if (img_x & 15) != (step & 15) && !found_changes {
            continue;
        }
        found_changes = false;
        let mut previous_height = 0.0f64;
        for img_y in (player_y - radius - 1)..(player_y + radius) {
            if !(img_x >= 0 && img_y >= -1 && img_x < 128 && img_y < 128) {
                continue;
            }
            let dist =
                (img_x - player_x) * (img_x - player_x) + (img_y - player_y) * (img_y - player_y);
            let dither_black = dist > (radius - 2) * (radius - 2);
            let min_x = (center_x / scale + img_x - 64) * scale;
            let min_z = (center_z / scale + img_y - 64) * scale;
            let chunk = hybrid_base::ChunkPos::new(min_x >> 4, min_z >> 4);
            level.load_chunk(chunk);
            if !level.chunks.is_loaded_full(chunk) {
                continue;
            }
            // `Multiset` in insertion order; the first with the highest count wins.
            let mut counts = [0i32; 64];
            let mut order = [0u8; 64];
            let mut distinct = 0usize;
            let mut add = |c: u8, n: i32| {
                let c = c & 63;
                if counts[usize::from(c)] == 0 {
                    order[distinct] = c;
                    distinct += 1;
                }
                counts[usize::from(c)] += n;
            };
            let mut water_depth = 0i32;
            let mut height = 0.0f64;
            if has_ceiling {
                let mut noise = min_x.wrapping_add(min_z.wrapping_mul(231_871));
                noise = noise
                    .wrapping_mul(noise)
                    .wrapping_mul(31_287_121)
                    .wrapping_add(noise.wrapping_mul(11));
                if (noise >> 20 & 1) == 0 {
                    add(color::DIRT, 10);
                } else {
                    add(color::STONE, 100);
                }
                height = 100.0;
            } else {
                for dx in 0..scale {
                    for dz in 0..scale {
                        let (x, z) = (min_x + dx, min_z + dz);
                        let mut y =
                            level.heightmap_y(HeightmapKind::WorldSurface, BlockPos::new(x, 0, z));
                        let mut state;
                        if y <= min_y {
                            state = hybrid_data::block::ids::BEDROCK.default_state();
                        } else {
                            loop {
                                y -= 1;
                                state = level.block(BlockPos::new(x, y, z));
                                if map_color(state) != color::NONE || y <= min_y {
                                    break;
                                }
                            }
                            if y > min_y && !state.fluid_state().is_empty() {
                                let mut solid_y = y - 1;
                                loop {
                                    let below = level.block(BlockPos::new(x, solid_y, z));
                                    solid_y -= 1;
                                    water_depth += 1;
                                    if !(solid_y > min_y && !below.fluid_state().is_empty()) {
                                        break;
                                    }
                                }
                                state = fluid_corrected(state);
                            }
                        }
                        data.check_banners(level, x, z);
                        height += f64::from(y) / f64::from(scale * scale);
                        add(map_color(state), 1);
                    }
                }
            }
            water_depth /= scale * scale;
            let mut best = color::NONE;
            let mut best_n = 0;
            for &c in &order[..distinct] {
                let n = counts[usize::from(c)];
                if n > best_n {
                    best = c;
                    best_n = n;
                }
            }
            let parity = f64::from((img_x + img_y) & 1);
            let brightness = if best == color::WATER {
                let diff = f64::from(water_depth) * 0.1 + parity * 0.2;
                if diff < 0.5 {
                    Brightness::High
                } else if diff > 0.9 {
                    Brightness::Low
                } else {
                    Brightness::Normal
                }
            } else {
                let diff =
                    (height - previous_height) * 4.0 / f64::from(scale + 4) + (parity - 0.5) * 0.4;
                if diff > 0.6 {
                    Brightness::High
                } else if diff < -0.6 {
                    Brightness::Low
                } else {
                    Brightness::Normal
                }
            };
            previous_height = height;
            if img_y >= 0 && dist < radius * radius && (!dither_black || (img_x + img_y) & 1 != 0) {
                found_changes |= data.update_color(img_x, img_y, packed(best, brightness));
            }
        }
    }
}

/// `MapItem.renderBiomePreviewMap`: water biomes (`#water_on_map_outlines` at `watery`)
/// outlined on an exploration map.
pub fn render_biome_preview(
    data: &mut MapData,
    sample_y: i32,
    watery: &mut dyn FnMut(BlockPos) -> bool,
) {
    let scale = 1i32 << data.scale;
    let start_x = data.x_center / scale - 64;
    let start_z = data.z_center / scale - 64;
    let mut is_watery = vec![false; 16384];
    for row in 0..128 {
        for column in 0..128 {
            let pos = BlockPos::new(
                (start_x + column) * scale,
                sample_y,
                (start_z + row) * scale,
            );
            is_watery[jcast::index(row * 128 + column)] = watery(pos);
        }
    }
    let at = |x: i32, z: i32| is_watery[jcast::index(z * 128 + x)];
    for mx in 1..127 {
        for mz in 1..127 {
            let mut water = 0;
            for dx in -1..2 {
                for dz in -1..2 {
                    if (dx != 0 || dz != 0) && at(mx + dx, mz + dz) {
                        water += 1;
                    }
                }
            }
            let mut brightness = Brightness::Lowest;
            let mut new = color::NONE;
            if at(mx, mz) {
                new = color::COLOR_ORANGE;
                if water > 7 && mz % 2 == 0 {
                    let wave =
                        (mx + jcast::f2i(hybrid_base::math::sin(f64::from(mz)) * 7.0)) / 8 % 5;
                    match wave {
                        0 | 4 => brightness = Brightness::Low,
                        1 | 3 => brightness = Brightness::Normal,
                        2 => brightness = Brightness::High,
                        _ => {}
                    }
                } else if water > 7 {
                    new = color::NONE;
                } else if water > 5 {
                    brightness = Brightness::Normal;
                } else if water > 1 {
                    brightness = Brightness::Low;
                }
            } else if water > 0 {
                new = color::COLOR_BROWN;
                brightness = if water > 3 {
                    Brightness::Normal
                } else {
                    Brightness::Lowest
                };
            }
            if new != color::NONE {
                data.set_color(mx, mz, packed(new, brightness));
            }
        }
    }
}

/// What exploration maps need of the server: the structures of a destination and the biome
/// tags.
pub trait Explorer: Send + Sync {
    /// The structures of a destination (structure ids and `#tag`s), as
    /// `findNearestMapStructure` searches them.
    fn structures(
        &self,
        terrain: &hybrid_worldgen::generator::TerrainGenerator,
        destination: &[String],
    ) -> Vec<hybrid_worldgen::structure::StructureId>;
    /// A test whether the biome at a position is in `#water_on_map_outlines`.
    fn water_on_map_outlines<'a>(
        &'a self,
        terrain: &'a hybrid_worldgen::generator::TerrainGenerator,
    ) -> Box<dyn FnMut(BlockPos) -> bool + 'a>;
}

static EXPLORER: session::Table<Box<dyn Explorer>> = session::Table::new();

/// Installs the structure search of exploration maps; later calls are ignored.
pub fn install_explorer(explorer: Box<dyn Explorer>) {
    let _ = EXPLORER.set(explorer);
}

/// `ExplorationMapFunction.run` with level access: a map around the nearest structure of the
/// destination tag with its biome preview and target decoration, if one is found. `skip_known`
/// is the request's `skip_existing_chunks` after the server's switches
/// ([`crate::level::StructureSearchSettings::skip_known`]); `hooks` are the world's for the
/// search's plugin event ([`crate::locate::search_with_event`]), whose handlers read
/// nothing of the world.
#[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
pub fn exploration_map(
    generation: &crate::state::level::generation::Generation,
    maps: &Maps,
    min_y: i32,
    height: i32,
    sea_level: i32,
    request: &hybrid_gamedata::loot::ExplorationMap,
    origin: hybrid_base::Vec3,
    refs: &crate::state::level::structure_refs::StructureReferences,
    skip_known: bool,
    hooks: Option<std::sync::Arc<dyn crate::hooks::GameHooks + Send>>,
) -> Option<ItemStack> {
    let explorer = EXPLORER.get()?;
    if !generation.structures {
        return None;
    }
    let at = BlockPos::new(
        hybrid_base::math::floor(origin.x),
        hybrid_base::math::floor(origin.y),
        hybrid_base::math::floor(origin.z),
    );
    let terrain = generation.terrain();
    let wanted = explorer.structures(&terrain, &request.destination);
    if wanted.is_empty() {
        return None;
    }
    let level = hybrid_worldgen::structure::LevelHeight { min_y, height };
    if skip_known {
        crate::locate::claim_structure_at(&terrain, &wanted, at, level, refs);
    }
    let search = crate::locate::Search {
        wanted,
        origin: at,
        radius: request.search_radius,
        find_unexplored: skip_known,
    };
    let (found, _) = crate::locate::search_with_event(
        hooks,
        crate::hooks::HookWorld::NONE,
        generation,
        search,
        level,
        refs,
    )
    .ok()
    .flatten()?;
    let mut data = explorer_map(found, request, generation);
    let mut watery = explorer.water_on_map_outlines(&terrain);
    render_biome_preview(&mut data, sea_level, &mut *watery);
    Some(finished(maps, data, found, request))
}

/// The empty map around the structure at `found`.
fn explorer_map(
    found: BlockPos,
    request: &hybrid_gamedata::loot::ExplorationMap,
    generation: &crate::state::level::generation::Generation,
) -> MapData {
    MapData::fresh(
        f64::from(found.x),
        f64::from(found.z),
        request.zoom,
        true,
        true,
        generation.dimension.clone(),
    )
}

/// The item of the drawn map `data` that leads to `found`.
fn finished(
    maps: &Maps,
    data: MapData,
    found: BlockPos,
    request: &hybrid_gamedata::loot::ExplorationMap,
) -> ItemStack {
    let mut map = stored(maps, data);
    add_target_decoration(&mut map, found, "+", &request.decoration);
    map
}

/// Retire the loaded packs after the server and its workers have stopped.
#[cfg(feature = "embedding")]
pub fn retire() {
    EXPLORER.clear();
}

#[cfg(test)]
mod tests;
