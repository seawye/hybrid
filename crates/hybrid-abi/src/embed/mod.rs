//! Independent, append-only ABI for applications hosting the server.
//! Only the scalar and string conventions are shared with plugins.

use crate::macros::{decl, interface};
use crate::{Bool, In, InOut, Items, Status, Str, StrBuf, Uuid};
use core::ffi::c_void;

decl! {
    types {
        /// Opaque generation. Zero is never valid.
        pub type Instance = u64;
        /// Opaque connection generation, invalid after close or instance shutdown.
        pub type Conn = u64;
        /// The only exported symbol. Returns null for unsupported major versions.
        pub type EmbedAbiFn = unsafe extern "C" fn(major: u16) -> *const EmbedRoot;
        /// Log level, target and message. Strings are borrowed for this call only.
        pub type LogFn = Option<unsafe extern "C" fn(user: *mut c_void, level: u32, target: Str, text: Str)>;
        /// State transition and optional diagnostic, borrowed for this call only.
        pub type EventFn = Option<unsafe extern "C" fn(user: *mut c_void, state: u32, text: Str)>;
        /// Schedule a read. Never block or call back into the library.
        pub type WakeFn = Option<unsafe extern "C" fn(user: *mut c_void)>;
        pub type UserData = *mut c_void;
    }
    consts {
        pub mod embed_abi: u16 { MAJOR = 1, MINOR = 0, }
        pub mod embed_state: u32 {
            STARTING = 1, READY = 2, STOPPING = 3, STOPPED = 4, CRASHED = 5,
        }
        pub mod status: Status {
            OK = crate::status::OK,
            ERROR = crate::status::ERROR,
            UNSUPPORTED = crate::status::UNSUPPORTED,
            NOT_FOUND = crate::status::NOT_FOUND,
            INVALID_ARGUMENT = crate::status::INVALID_ARGUMENT,
            PANICKED = crate::status::PANICKED,
            WRONG_PHASE = crate::status::WRONG_PHASE,
            LIMIT = crate::status::LIMIT,
            BUFFER_TOO_SMALL = crate::status::BUFFER_TOO_SMALL,
            DENIED = crate::status::DENIED,
            CRASHED = 100, TIMEOUT = 101, WOULD_BLOCK = 102, CLOSED = 103, BUSY = 104,
        }
    }
    structs {
        /// Immortal read-only table. Load once, never unload. Abort, OOM, stack overflow
        /// and native faults can terminate the host. Check size before using extensions.
        pub struct EmbedRoot {
            pub size: u32,
            pub abi_major: u16,
            pub abi_minor: u16,
            pub version: Str,
            pub minecraft: Str,
            pub protocol: u32,
            /// Null for unknown names, incompatible majors or insufficient minor versions.
            pub interface: unsafe extern "C" fn(name: Str, major: u16, min_minor: u16) -> *const c_void,
            /// Last failed call on this thread. Retry with len bytes on `BUFFER_TOO_SMALL`.
            pub last_error: unsafe extern "C" fn(out: *mut StrBuf) -> Status,
        }
        /// Array element. Advance by size bytes, including any unknown trailing fields.
        pub struct KeyValue {
            pub size: u32,
            pub key: Str,
            pub value: Str,
            /// Optional profile property signature. Empty for configuration.
            pub signature: Str,
        }
        /// Zero initialize, then set size to sizeof the record. Inputs are copied during start.
        /// Callbacks and user pointers must remain valid until release returns. Callbacks may
        /// run concurrently on library threads. Never block, unwind or reenter the library.
        pub struct StartOptions {
            pub size: u32,
            /// Required UTF-8 path. Use a dedicated directory for each world.
            pub server_dir: Str,
            /// Empty selects `server_dir/cache`.
            pub cache_dir: Str,
            /// Must be 1. The host obtains acceptance before calling start.
            pub eula_accepted: Bool,
            /// Also accept TCP clients under the normal server authentication rules.
            pub tcp: Bool,
            /// Zero selects the configured port.
            pub tcp_port: u16,
            /// Budget for server caches, not a process memory limit. Zero uses defaults.
            pub memory_limit_mib: u32,
            /// Zero uses configured worker counts.
            pub worker_threads: u32,
            /// Allow process environment configuration overrides.
            pub env_overrides: Bool,
            /// Configuration overrides using environment variable names.
            pub properties: Items<KeyValue>,
            pub log: LogFn,
            pub log_user: UserData,
            pub event: EventFn,
            pub event_user: UserData,
            /// Optional path to the pinned server jar. Empty downloads on demand.
            pub server_jar: Str,
        }
        /// Only for local players authenticated by the host. No session verification.
        pub struct ConnOptions {
            pub size: u32,
            pub uuid: Uuid,
            pub name: Str,
            pub properties: Items<KeyValue>,
            /// Numeric socket address. Empty selects loopback.
            pub address: Str,
            /// Pace chunks as on TCP.
            pub paced: Bool,
            /// Reserved, must be zero.
            pub reserved: u32,
        }
    }
}

interface! {
    /// Thread safe. All buffers belong to the caller. Strings are UTF-8 without terminators.
    pub interface EmbedServer = "hybrid.embed.server" (1, 0), export hybrid_embed_server {
        /// Start asynchronously. BUSY until the previous handle is released.
        fn start(options: In<StartOptions>, out: InOut<Instance>) [host];
        /// Wait for world loading. TIMEOUT leaves the instance running.
        fn wait_ready(instance: Instance, timeout_ms: u32) [host];
        /// Query `HYBRID_EMBED_STATE_*`.
        fn state(instance: Instance, out: InOut<u32>) [host];
        /// Enqueue a console command.
        fn command(instance: Instance, line: Str) [host];
        /// Request shutdown and join. Retry after TIMEOUT. Forbidden from callbacks.
        fn stop(instance: Instance, timeout_ms: u32) [host];
        /// Release a finished instance, including after failed startup.
        fn release(instance: Instance) [host];
        /// Bound TCP port. `NOT_FOUND` when disabled.
        fn local_port(instance: Instance, out: InOut<u16>) [host];
    }
}
interface! {
    /// Uncompressed, unencrypted Java frames, starting at handshake. Serialize each stream.
    pub interface EmbedConnections = "hybrid.embed.connections" (1, 0), export hybrid_embed_connections {
        /// Open with a trusted profile. Options are copied during this call.
        fn open(instance: Instance, options: In<ConnOptions>, out: InOut<Conn>) [host];
        /// Complete frames only. Retry the unconsumed suffix. `WOULD_BLOCK` consumes zero.
        fn write(conn: Conn, data: In<u8>, len: usize, taken: InOut<usize>) [host];
        /// Drain whole frames. `BUFFER_TOO_SMALL` returns the first required size without consuming.
        /// `WOULD_BLOCK` means empty, CLOSED means end of stream.
        fn read(conn: Conn, buf: InOut<u8>, cap: usize, len: InOut<usize>) [host];
        /// Notify once until read. Null disables. Keep user data alive until release.
        fn set_wakeup(conn: Conn, wake: WakeFn, user: UserData) [host];
        /// Disconnect and invalidate the handle.
        fn close(conn: Conn, reason: Str) [host];
    }
}

#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
pub(crate) const SNAPSHOTS: [&str; 3] = ["embed-core", "embed-server", "embed-connections"];

/// Embedding-specific records, before inclusion of the shared primitives.
pub const CORE: crate::layout::Abi = crate::layout::Abi {
    major: embed_abi::MAJOR,
    minor: embed_abi::MINOR,
    types: declared::TYPES,
    groups: declared::GROUPS,
    consts: declared::CONSTS,
    structs: declared::STRUCTS,
    interfaces: &[],
};
