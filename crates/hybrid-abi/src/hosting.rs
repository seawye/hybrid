//! `hybrid.hosting`: for plugins that host other plugins (a layer for plugins of other
//! server software). Ordinary plugins have no use for it.

use super::prelude::*;

decl! {
    types {
        /// Since 1.2. Writes a plugin's report about a hang into `sink` (see
        /// `set_hang_report`).
        pub type HangReportFn = unsafe extern "C" fn(user: *mut c_void, sink: *const ByteSink);
    }
    consts {
        /// Limits of hosting.
        pub mod hosting_limits: u32 {
            /// The most entries one `set_hosted` call reports.
            MAX_HOSTED_PLUGINS = 4096,
        }
        /// Since 1.1. States of a child plugin (`set_child_state`).
        pub mod child_state: u32 {
            /// Added and loading: it may register commands, handlers, permissions and the
            /// other things a plugin registers in `load`.
            LOADING = 0,
            /// Running: as a native plugin after `load`.
            ENABLED = 1,
            /// Disabled: its handlers, tasks and commands are skipped, its calls refused with
            /// [`status::DISABLED`]; `/plugins` lists it as disabled.
            DISABLED = 2,
            /// Since 1.3. Crashed, but its event handlers are still called, because its hosting
            /// plugin answers them in its place (it cancels the events the child guards). It
            /// counts as not running: `/plugins` lists it as disabled, and `plugins.required`
            /// lets only operators join.
            CRASHED = 3,
        }
    }
    structs {
        /// A plugin another plugin hosts, for `/plugins`, `/version <plugin>` and Query. The host
        /// copies every string; names, versions, groups and websites are at most 256 bytes,
        /// descriptions and authors 4 KiB.
        pub struct HostedPlugin {
            /// Size of this record in bytes.
            pub size: u32,
            /// 1 when the hosted plugin is enabled.
            pub enabled: Bool,
            /// The section `/plugins` lists it under.
            pub group: Str,
            /// Its name.
            pub name: Str,
            /// Its version.
            pub version: Str,
            /// Its description; may be empty.
            pub description: Str,
            /// Its authors, separated by `, `; may be empty.
            pub authors: Str,
            /// Its website; may be empty.
            pub website: Str,
        }
        /// Since 1.1. A plugin a plugin runs inside itself (`add_child`). The host copies
        /// every string, with the limits of [`HostedPlugin`].
        pub struct ChildPlugin {
            /// Size of this record in bytes.
            pub size: u32,
            /// Its id: unique among all plugins, `a-z`, `0-9`, `_` and `-`, at most 64 bytes.
            pub id: Str,
            /// Its name.
            pub name: Str,
            /// Its version.
            pub version: Str,
            /// Its description; may be empty.
            pub description: Str,
            /// Its authors, separated by `, `; may be empty.
            pub authors: Str,
            /// Its website; may be empty.
            pub website: Str,
            /// The section `/plugins` lists it under (`WASM`); empty: with the native plugins.
            pub group: Str,
            /// Bits of [`plugin_flag`](crate::plugin_flag) for its calls (`REGION_SAFE`).
            pub flags: u32,
            /// The SHA-256 of its code as lowercase hex, for crash reports; may be empty.
            pub sha256: Str,
        }
        /// Since 1.2. What a plugin tells when the server hangs (`set_hang_report`).
        pub struct HangReport {
            /// Size of this record in bytes.
            pub size: u32,
            /// Writes the report as UTF-8 text into the sink.
            pub write: HangReportFn,
            /// Frees `user` when the report is replaced, cleared or the plugin removed.
            pub drop: Option<DropFn>,
            /// Passed to `write` and `drop`.
            pub user: *mut c_void,
        }
    }
}

interface! {
    /// For plugins that host other plugins.
    ///
    /// Since 1.1 a plugin can run plugins inside itself as **child plugins** of their own
    /// identity: the host treats a child as a plugin for everything it attributes (time in
    /// `/hybrid profile`, crash and error state, `/plugins`, the registrations it makes with
    /// its id) and drops what it registered when it is removed. The hosting plugin calls into
    /// the host with the child's id and passes the contexts the host hands to the child's
    /// callbacks; it runs the child's lifecycle itself.
    pub interface Hosting = "hybrid.hosting" (1, 3), export hybrid_hosting {
        /// Replaces the plugins this plugin hosts (at most
        /// [`hosting_limits::MAX_HOSTED_PLUGINS`]; none clears them), from any thread. On
        /// [`status::INVALID_ARGUMENT`] (bad UTF-8, too long, too many) the previous list stays.
        fn set_hosted(plugin: PluginId, plugins: Items<HostedPlugin>) [host];
        /// The path of Mojang's server jar of this Minecraft version, checked against the
        /// pinned SHA-1; downloaded into the server's cache first when needed, which blocks
        /// (call it from `load` or a background thread, never from a tick).
        /// [`status::ERROR`] when the jar cannot be had.
        fn vanilla_server_jar(plugin: PluginId) -> Str [host];
        /// Reserves `count` (1 to 2^20) consecutive network entity ids from the server's
        /// counter and writes the first: ids for entities that exist only in packets a plugin
        /// sends, so they never collide with the server's own. From any thread.
        fn reserve_entity_ids(plugin: PluginId, count: u32) -> i32 [global];
        /// Since 1.1. Adds a child plugin in the state [`child_state::LOADING`] and writes its
        /// id; at most [`hosting_limits::MAX_HOSTED_PLUGINS`] per plugin, from any thread. Its
        /// data folder is `<data_dir>/<id>/` of the hosting plugin. [`status::INVALID_ARGUMENT`]
        /// for a bad or used id.
        fn add_child(plugin: PluginId, child: In<ChildPlugin>) -> PluginId [host];
        /// Since 1.1. Removes a child: calls that are running finish first, then its handlers,
        /// tasks, packet listeners, services and commands are dropped as at an unload (queued
        /// tasks never run) and its id is refused from then on. The hosting plugin's removal
        /// removes its children.
        fn remove_child(plugin: PluginId, child: PluginId) [host];
        /// Since 1.1. Changes the state of a child ([`child_state`]).
        fn set_child_state(plugin: PluginId, child: PluginId, state: u32) [host];
        /// Since 1.2. Sets the plugin's hang report, which replaces its earlier one (whose
        /// `drop` runs); null clears it. From any thread. When the server stops responding, the
        /// watchdog asks every report on a thread of its own at each early warning and at the
        /// hard limit (`max-tick-time`) and logs the text (also into the crash details at the
        /// hard limit): e.g. the thread dump of a runtime the plugin hosts.
        ///
        /// `write` runs while the server's threads may hang with locks held: it may only write
        /// into `sink`, which is valid during the call; every host function called from it
        /// fails with [`status::WRONG_OWNER`]. The host waits at most 3 seconds for all reports
        /// and keeps the first MiB of each; a report still running when the next is due is not
        /// asked again meanwhile. `drop` may run on any thread, after the last `write` returned.
        fn set_hang_report(plugin: PluginId, report: Opt<HangReport>) [host];
    }
}

unit!(Hosting);
