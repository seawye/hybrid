//! `hybrid.lifecycle`: the plugin's own folder, the other plugins and the services plugins
//! offer each other.

use super::prelude::*;

decl! {
    types {}
    consts {}
    structs {
        /// An enabled plugin (`plugins`).
        pub struct PluginEntry {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its id.
            pub id: Str,
            /// Its version.
            pub version: Str,
        }
        /// A service another plugin offers (`find_service`).
        pub struct ServiceInfo {
            /// Size of this record in bytes.
            pub size: u32,
            /// The version it was offered with.
            pub version: u32,
            /// The table (any `repr(C)` record the plugins agree on).
            pub table: Ptr,
        }
    }
}

output_by_pointer!(ServiceInfo);

interface! {
    /// The plugin's folder, the other plugins and services.
    pub interface Lifecycle = "hybrid.lifecycle" (1, 1), export hybrid_lifecycle {
        /// The plugin's data folder (`plugins/<id>/`), created by the host.
        fn data_dir(plugin: PluginId) -> Str [host];
        /// The enabled plugins in load order.
        fn plugins(plugin: PluginId) -> Each<PluginEntry> [host];
        /// Offers a service to other plugins: a table of functions (any `repr(C)` record,
        /// static or alive until withdrawn) under a name and version; replaces the plugin's
        /// earlier offer of that name.
        fn provide_service(plugin: PluginId, name: Str, version: u32, table: Ptr) [host];
        /// Withdraws a service of the plugin.
        fn withdraw_service(plugin: PluginId, name: Str) [host];
        /// The newest table offered under a name; [`status::NOT_FOUND`] when nobody offers it.
        fn find_service(plugin: PluginId, name: Str) -> ServiceInfo [host];
        /// Since 1.1. Holds an empty server awake (`performance.sleep`) while `awake` is true:
        /// for work of a plugin that a sleep would interrupt (a running job), also of a plugin
        /// that is otherwise `sleep-safe`. A disabled plugin holds nothing.
        fn keep_awake(plugin: PluginId, awake: Bool) [host];
    }
}

unit!(Lifecycle);
