//! `hybrid.maps`: the server's maps (`MapItemSavedData`) by their ids.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Flags of [`MapInfo`].
        pub mod map_flag: u32 {
            /// Shows the positions of the players carrying it (`trackingPosition`).
            TRACKING_POSITION = 1,
            /// Shows players far outside it at its edge (`unlimitedTracking`).
            UNLIMITED_TRACKING = 2,
            /// Locked in a cartography table: the world no longer draws it.
            LOCKED = 4,
        }
        /// Limits of maps.
        pub mod map_limits: u32 {
            /// The colours of a map: 128 by 128, row by row.
            COLORS = 16384,
            /// The largest scale.
            MAX_SCALE = 4,
        }
    }
    structs {
        /// The state of a map.
        pub struct MapInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// Flags from [`map_flag`].
            pub flags: u32,
            /// Its scale, 0 (1:1) to [`map_limits::MAX_SCALE`] (1:16).
            pub scale: u32,
            /// The block X of its centre.
            pub center_x: i32,
            /// The block Z of its centre.
            pub center_z: i32,
            /// The dimension it shows (`minecraft:overworld`).
            pub dimension: Key,
        }
    }
}

output_by_pointer!(MapInfo);

interface! {
    /// The server's maps (`filled_map` items name them by their `map_id`).
    pub interface Maps = "hybrid.maps" (1, 0), export hybrid_maps {
        /// The state of a map; [`status::NOT_FOUND`] for an id without map data.
        fn info(plugin: PluginId, id: i32) -> MapInfo [global];
        /// Changes a map's state; its holders get the whole map again.
        fn set_info(plugin: PluginId, id: i32, info: In<MapInfo>) [global];
        /// A new map of a dimension around a block position as `MapItem.createNewSavedData`
        /// (the centre snaps to the scale's grid; `flags`: [`map_flag::TRACKING_POSITION`],
        /// [`map_flag::UNLIMITED_TRACKING`]); writes its id.
        fn create(plugin: PluginId, dimension: Key, x: i32, z: i32, scale: u32, flags: u32) -> i32 [global];
        /// The map's colours ([`map_limits::COLORS`] map colour ids, row by row) into `out`.
        fn colors(plugin: PluginId, id: i32, out: ItemsMut<u8>) [global];
        /// The players the map's updates go to now (carrying it or seeing it in a frame).
        fn holders(plugin: PluginId, id: i32) -> Each<Uuid> [global];
        /// Whether a plugin draws the map (Bukkit's `MapRenderer`s): the server then sends its
        /// holders no colours of its own (markers still), the plugin sends its pixels.
        fn set_plugin_drawn(plugin: PluginId, id: i32, drawn: Bool) [global];
    }
}

unit!(Maps);
