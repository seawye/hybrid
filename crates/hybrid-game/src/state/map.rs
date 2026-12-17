use hybrid_base::BlockPos;
use hybrid_nbt::Compound;
use hybrid_protocol::text::Component;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A banner marker (`MapBanner`).
#[derive(Clone, Debug, PartialEq)]
pub struct Banner {
    pub pos: BlockPos,
    /// `DyeColor` id.
    pub color: u8,
    pub name: Option<Component>,
}

/// An item frame marker (`MapFrame`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub pos: BlockPos,
    pub rotation: i32,
    pub entity_id: i32,
}

/// A decoration on a map (`MapDecoration`).
#[derive(Clone, Debug, PartialEq)]
pub struct Decoration {
    /// `minecraft:map_decoration_type` id.
    pub kind: u16,
    pub x: i8,
    pub y: i8,
    /// 0–15.
    pub rot: i8,
    pub name: Option<Component>,
}

/// What a map knows of a player carrying it (`HoldingPlayer` and the player fields
/// `tickCarriedBy` reads).
#[derive(Clone, Debug, PartialEq)]
pub struct Carrier {
    pub uuid: u128,
    /// `getPlainTextName`.
    pub name: String,
    pub dimension: String,
    pub x: f64,
    pub z: f64,
    pub y_rot: f32,
    /// `getInventory().contains(mapMatcher)`, and not removed from the world.
    pub has_map: bool,
    /// `hasMapInvisibilityItemEquipped`.
    pub invisible: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Holder {
    pub(crate) carrier: Carrier,
    pub(crate) dirty_data: bool,
    pub(crate) min_x: i32,
    pub(crate) min_y: i32,
    pub(crate) max_x: i32,
    pub(crate) max_y: i32,
    pub(crate) dirty_decorations: bool,
    pub(crate) tick: i32,
    pub(crate) step: i32,
}

/// One map (`MapItemSavedData`).
#[derive(Clone, Debug, PartialEq)]
pub struct MapData {
    /// `dimension`.
    pub dimension: String,
    /// `xCenter`.
    pub x_center: i32,
    /// `zCenter`.
    pub z_center: i32,
    /// `scale` (0–4).
    pub scale: i8,
    /// `trackingPosition`.
    pub tracking_position: bool,
    /// `unlimitedTracking`.
    pub unlimited_tracking: bool,
    /// `locked`.
    pub locked: bool,
    /// `colors` (128 × 128).
    pub colors: Vec<i8>,
    /// `bannerMarkers`.
    pub banners: Vec<Banner>,
    /// `frameMarkers`.
    pub frames: Vec<Frame>,
    /// `decorations`, in insertion order.
    pub(crate) decorations: Vec<(String, Decoration)>,
    pub(crate) tracked_count: i32,
    /// `carriedBy`.
    pub(crate) holders: Vec<Holder>,
    /// `setDirty`: the map is saved with the next save.
    pub dirty: bool,
    /// A plugin draws the map (Bukkit's renderers): no colour patches go out. Not saved.
    pub plugin_drawn: bool,
}

/// Loads the stored `data` compound of a saved data id.
pub type Loader = Box<dyn Fn(&str) -> Option<Compound> + Send + Sync>;

#[derive(Default)]
pub(crate) struct Inner {
    /// Loaded maps (`None`: no data for that id).
    pub(crate) maps: HashMap<i32, Option<Arc<Mutex<MapData>>>>,
    /// `MapIndex.lastMapId` once read.
    pub(crate) last_id: Option<i32>,
    pub(crate) index_dirty: bool,
}

/// The maps of the server.
pub struct Maps {
    pub(crate) loader: Loader,
    pub(crate) inner: Mutex<Inner>,
}
