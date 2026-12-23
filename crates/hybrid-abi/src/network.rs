//! `hybrid.network`: packets (listeners, sending, feeding), plugin channels and
//! transactions (pings that tell when a client has handled the packets before them).

use super::prelude::*;

decl! {
    types {
        /// A packet listener; the event is valid for the call.
        pub type PacketFn =
            unsafe extern "C" fn(user: *mut c_void, ctx: Ctx, event: *mut PacketEvent) -> Status;
        /// Replaces a packet's body (copied by the host before it returns);
        /// [`status::INVALID_ARGUMENT`] for an empty or oversized body.
        pub type PacketSetFn = unsafe extern "C" fn(state: *mut c_void, body: Bytes) -> Status;
        /// Puts a packet body before or after the packet a listener sees ([`packet_place`]).
        pub type PacketInsertFn =
            unsafe extern "C" fn(state: *mut c_void, place: u32, body: Bytes) -> Status;
        /// Puts a transaction before or after the packet a listener sees ([`packet_place`]) and
        /// writes its id.
        pub type PacketTransactionFn =
            unsafe extern "C" fn(state: *mut c_void, place: u32, id: *mut i32) -> Status;
        /// A transaction handler: a client answered a transaction of the plugin.
        pub type TransactionFn = unsafe extern "C" fn(
            user: *mut c_void,
            ctx: Ctx,
            event: *const TransactionEvent,
        ) -> Status;
        /// Since 1.5. An HTTP handler of the game port; the event is valid for the call.
        pub type HttpFn =
            unsafe extern "C" fn(user: *mut c_void, ctx: Ctx, event: *const HttpEvent) -> Status;
    }
    consts {
        /// Protocol states of packets.
        pub mod packet_state: u32 {
            /// The first packet of a connection.
            HANDSHAKE = 0,
            /// The server list ping.
            STATUS = 1,
            /// Login, up to the client's acknowledgement.
            LOGIN = 2,
            /// Configuration (registries, resource packs).
            CONFIGURATION = 3,
            /// In a world.
            PLAY = 4,
        }
        /// Packet directions.
        pub mod packet_direction: u32 {
            /// From the server to a client.
            CLIENTBOUND = 0,
            /// From a client to the server.
            SERVERBOUND = 1,
        }
        /// Special packet ids.
        pub mod packet_id: i32 {
            /// [`PacketSpec::id`]: every packet of the state and direction.
            ANY = -1,
        }
        /// Flags of a packet listener ([`PacketSpec::flags`]).
        pub mod packet_listen: u32 {
            /// Clientbound only: the listener does not depend on the receiver. The host calls it
            /// once per encoded packet where the packet is encoded once for many receivers (then
            /// without a player, [`packet_event::BROADCAST`]); its decision holds for all of
            /// them. Broadcast listeners run before the listeners per receiver.
            BROADCAST = 1,
            /// The listener is skipped while the packet is cancelled.
            IGNORE_CANCELLED = 2,
            /// For a `serialized` plugin: the listener runs without the plugin's lock, on the
            /// network threads, at the same time as the plugin's other calls. The packets of one
            /// connection and direction still come one at a time and in order. The listener and
            /// what it touches must be thread-safe. No effect for a `concurrent` plugin.
            CONCURRENT = 4,
        }
        /// Flags of a packet event ([`PacketEvent::flags`]).
        pub mod packet_event: u32 {
            /// The packet is encoded once for many receivers and this call decides for all of
            /// them: [`PacketEvent::player`] is nil and [`PacketEvent::connection`] 0.
            BROADCAST = 1,
            /// An earlier listener replaced the body.
            REPLACED = 2,
        }
        /// Flags of `send` and `receive`.
        pub mod packet_send: u32 {
            /// The packet passes no packet listener.
            SKIP_LISTENERS = 1,
        }
        /// Since 1.4. Flags of `decode` and `encode`.
        pub mod packet_value: u32 {
            /// The value is SNBT text instead of binary NBT.
            SNBT = 1,
        }
        /// Where [`PacketOut::insert`] and [`PacketOut::transaction`] put a packet.
        pub mod packet_place: u32 {
            /// Right before the packet the listener sees.
            BEFORE = 0,
            /// Right after it.
            AFTER = 1,
        }
        /// Transaction ids.
        pub mod transaction_id: i32 {
            /// The host's transactions use ids from here up (a `ping` packet's id); plugins that
            /// send their own `ping` packets keep below it.
            FIRST = 0x4000_0000,
        }
        /// Limits of the network interface.
        pub mod network_limits: u32 {
            /// The longest packet body in bytes (Vanilla's limit of an uncompressed packet).
            MAX_BODY = 1 << 23,
            /// The longest plugin message in bytes (Vanilla's limit of client payloads).
            MAX_PLUGIN_MESSAGE = 32767,
            /// The most channels a plugin registers.
            MAX_CHANNELS = 128,
            /// Transactions that may wait for their answer at once, over all players; older
            /// ones are forgotten (never answered) to make room.
            MAX_PENDING_TRANSACTIONS = 65536,
            /// Since 1.6. The longest [`PacketSpec::filter`] in bytes.
            MAX_FILTER = 256,
        }
        /// Since 1.5. Kinds of [`HttpEvent`].
        pub mod http_event: u32 {
            /// A connection to the game port started with an HTTP request: [`HttpEvent::data`]
            /// is its head (the request line and headers up to and with the empty line). The
            /// handler answers [`status::OK`] to take the connection; any other status
            /// declines it and leaves it to the next handler (after the last one the server
            /// goes on as without handlers: Bedrock's `NetherNet` signaling when it shares the
            /// port, else the connection is closed). Writes and closes of the handler during
            /// this call are kept when it takes the connection and dropped when it declines.
            REQUEST = 0,
            /// More bytes of a taken connection (a request body, the next request of a
            /// keep-alive connection); bytes that came right after the head are the first.
            DATA = 1,
            /// The write buffer has room again after `http_write` answered [`status::LIMIT`].
            WRITABLE = 2,
            /// The connection is closed (by the peer, the idle timeout or `http_close`); the
            /// last event of a connection.
            CLOSED = 3,
        }
        /// Since 1.5. Limits of HTTP connections on the game port.
        pub mod http_limits: u32 {
            /// Bytes of a request head; a longer head is answered with 431 and closed before
            /// any handler sees it. So is a head that takes longer than the handshake may.
            MAX_HEAD = 8192,
            /// Bytes `http_write` buffers per connection before it answers
            /// [`status::LIMIT`]; one write may not be longer.
            MAX_BUFFERED = 4194304,
            /// Seconds a taken connection may go without reading or writing before it is
            /// closed.
            IDLE_SECONDS = 30,
        }
    }
    structs {
        /// A packet listener for `subscribe`.
        pub struct PacketSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`packet_direction`].
            pub direction: u32,
            /// One of [`packet_state`].
            pub state: u32,
            /// The packet id in that state and direction (`packet_id` resolves a name), or
            /// [`packet_id::ANY`].
            pub id: i32,
            /// One of [`priority`], or any value between.
            pub priority: i32,
            /// [`packet_listen`] bits.
            pub flags: u32,
            /// The listener. It runs where packets are written and read: on network threads, for
            /// many connections at once, with a context that owns no world. The packets of one
            /// connection arrive in order.
            pub run: PacketFn,
            /// Frees `user` once the listener is removed and no call is running.
            pub drop: Option<DropFn>,
            /// Passed to `run` and `drop`.
            pub user: *mut c_void,
            /// Since 1.6. The listener only sees packets whose body (as it would see it: after
            /// the replacements of earlier listeners) contains these bytes, e.g. a string tag
            /// named `translate`; the host tests that before it calls the plugin. Empty (or a
            /// smaller record): every packet. At most [`network_limits::MAX_FILTER`] bytes,
            /// copied by the host.
            pub filter: Bytes,
        }
        /// Where a packet listener writes a replacement body or extra packets.
        pub struct PacketOut {
            /// Size of this record in bytes.
            pub size: u32,
            /// Passed to the functions.
            pub state: *mut c_void,
            /// Replaces the body (`id` + fields; the id may differ); the last call wins.
            pub set: PacketSetFn,
            /// Sends another play packet body right before or after this packet, to this
            /// connection only and past the packet listeners; in call order, also when the
            /// packet is cancelled. Only in the receiver stage of a clientbound play packet:
            /// [`status::WRONG_PHASE`] in a broadcast or serverbound call.
            pub insert: PacketInsertFn,
            /// Puts a transaction right before or after this packet and writes its id. The same
            /// rules as `insert`; [`status::WRONG_PHASE`] without a transaction handler.
            pub transaction: PacketTransactionFn,
        }
        /// What a packet listener sees.
        pub struct PacketEvent {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`packet_direction`].
            pub direction: u32,
            /// One of [`packet_state`].
            pub state: u32,
            /// The packet id the body starts with.
            pub id: i32,
            /// Non-zero when cancelled: a clientbound packet is not sent, a serverbound one not
            /// handled. Listeners may set or clear it.
            pub cancelled: Bool,
            /// [`packet_event`] bits.
            pub flags: u32,
            /// The protocol version the body is encoded for (the server's own; clients of other
            /// versions are translated behind the listeners).
            pub protocol: i32,
            /// The connection, a number unique in this server run (0 in a broadcast call).
            pub connection: u64,
            /// The player the packet goes to or comes from; nil before its login finished and in
            /// a broadcast call.
            pub player: Uuid,
            /// The packet body: the id as a `VarInt`, then the fields.
            pub body: Bytes,
            /// Replaces the body. Monitors must not use it.
            pub out: *const PacketOut,
            /// The connection's remote address; empty in a broadcast call.
            pub address: Str,
        }
        /// A transaction handler for `subscribe_transactions`.
        pub struct TransactionSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The handler. It runs on the network thread that reads the answer, before the
            /// client's packets after it are handled, with a context that owns no world.
            pub run: TransactionFn,
            /// Frees `user` once the handler is removed and no call is running.
            pub drop: Option<DropFn>,
            /// Passed to `run` and `drop`.
            pub user: *mut c_void,
        }
        /// A client answered a transaction.
        pub struct TransactionEvent {
            /// Size of this record in bytes.
            pub size: u32,
            /// The transaction's id.
            pub id: i32,
            /// The connection, as [`PacketEvent::connection`].
            pub connection: u64,
            /// The player.
            pub player: Uuid,
            /// Nanoseconds from when the server wrote the transaction to the connection until
            /// the answer arrived.
            pub round_trip: u64,
        }
        /// Since 1.5. An HTTP handler for `subscribe_http`.
        pub struct HttpSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The handler. It runs on network threads, for many connections at once, with a
            /// context that owns no world; the events of one connection come one at a time and
            /// in order. It may block: other connections go on meanwhile. Like a packet listener
            /// with [`packet_listen::CONCURRENT`] it runs without a `serialized` plugin's lock:
            /// the handler and what it touches must be thread-safe.
            pub run: HttpFn,
            /// Frees `user` once the handler is removed and no call is running; no event
            /// follows.
            pub drop: Option<DropFn>,
            /// Passed to `run` and `drop`.
            pub user: *mut c_void,
        }
        /// Since 1.5. What an HTTP handler sees.
        pub struct HttpEvent {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`http_event`].
            pub kind: u32,
            /// The connection, a number unique in this server run.
            pub connection: u64,
            /// The connection's remote address, as [`PacketEvent::address`].
            pub address: Str,
            /// [`http_event::REQUEST`]: the head; [`http_event::DATA`]: the bytes; else empty.
            pub data: Bytes,
        }
    }
}

interface! {
    /// Packets, plugin channels and transactions.
    pub interface Network = "hybrid.network" (1, 6), export hybrid_network {
        /// Adds a packet listener; writes its handle. At any time and from any thread. Packet
        /// types without a listener cost the server nothing. Since 1.6
        /// [`status::INVALID_ARGUMENT`] for a filter longer than [`network_limits::MAX_FILTER`].
        fn subscribe(plugin: PluginId, spec: In<PacketSpec>) -> u64 [host];
        /// Removes a packet listener by its handle; calls that are running finish first.
        fn unsubscribe(plugin: PluginId, listener: u64) [host];
        /// The id of a packet by its name in a state ([`packet_state`]) and direction
        /// ([`packet_direction`]), e.g. `set_entity_data`. Ids change between Minecraft
        /// versions, names rarely.
        fn packet_id(plugin: PluginId, state: u32, direction: u32, name: Str) -> i32 [host];
        /// The name of a packet by its id.
        fn packet_name(plugin: PluginId, state: u32, direction: u32, id: i32) -> Str [host];
        /// The protocol version packet bodies are encoded for.
        fn protocol_version(plugin: PluginId) -> i32 [host];
        /// Sends a play packet body (`id` + fields, the server's protocol version) to a player,
        /// in order with the server's packets from this thread; flags from [`packet_send`].
        fn send(plugin: PluginId, player: Uuid, body: Bytes, flags: u32) [global];
        /// Feeds a serverbound play packet body into a player's connection as if the client
        /// sent it: it passes the packet listeners (unless [`packet_send::SKIP_LISTENERS`]),
        /// the validating decoder and the player's rate limits. [`status::INVALID_ARGUMENT`]
        /// for a body that does not decode, [`status::LIMIT`] while too many fed packets wait.
        fn receive(plugin: PluginId, player: Uuid, body: Bytes, flags: u32) [global];
        /// Registers a channel the plugin receives plugin messages on, e.g. `myplugin:sync`
        /// (at most [`network_limits::MAX_CHANNELS`]).
        fn register_channel(plugin: PluginId, channel: Str) [host];
        /// Sends a plugin message (custom payload) to a player (at most 1 MiB).
        fn send_plugin_message(plugin: PluginId, player: Uuid, channel: Str, data: Bytes) [global];
        /// Adds a transaction handler; writes its handle. A transaction is a `ping` with an id
        /// from [`transaction_id::FIRST`] up; its answer reaches the handlers of the plugin that
        /// sent it, never the packet listeners or the server.
        fn subscribe_transactions(plugin: PluginId, spec: In<TransactionSpec>) -> u64 [host];
        /// Removes a transaction handler by its handle; calls that are running finish first.
        fn unsubscribe_transactions(plugin: PluginId, handler: u64) [host];
        /// Sends a transaction to a player, in order with the packets sent from this thread, and
        /// writes its id. [`status::WRONG_PHASE`] without a transaction handler.
        fn send_transaction(plugin: PluginId, player: Uuid) -> i32 [host];
        /// Since 1.1. Sends a packet body (`id` + fields, the server's protocol version, of the
        /// connection's current [`packet_state`]) to a connection ([`PacketEvent::connection`])
        /// in any state from the handshake on, in order with the connection's packets and past
        /// the packet listeners: a plugin that answers in the server's place before the login
        /// (a protocol translator). [`status::NOT_FOUND`] for a closed connection,
        /// [`status::INVALID_ARGUMENT`] for an empty or oversized body.
        fn send_connection(plugin: PluginId, connection: u64, body: Bytes, flags: u32) [global];
        /// Since 1.1. Feeds a serverbound packet body into a connection as if the client sent
        /// it, in the connection's current state (login and configuration included): the server
        /// handles it like the client's own, after the packets read before it; past the packet
        /// listeners. [`status::NOT_FOUND`] for a closed connection, [`status::LIMIT`] while too
        /// many fed packets wait.
        fn receive_connection(plugin: PluginId, connection: u64, body: Bytes, flags: u32) [global];
        /// Since 1.1. Keeps a connection in the configuration state: the server sends
        /// `finish_configuration` only once every hold on it is released (Paper's
        /// configuration tasks), at the latest when the configuration times out. A plugin holds
        /// a connection at most once. [`status::WRONG_PHASE`] once the connection has left
        /// configuration, [`status::NOT_FOUND`] for a closed connection.
        fn hold_configuration(plugin: PluginId, connection: u64) [global];
        /// Since 1.1. Releases the plugin's hold on a connection; nothing when it holds none.
        fn release_configuration(plugin: PluginId, connection: u64) [global];
        /// Since 1.2. Sends a player in play back to configuration (`start_configuration`,
        /// as Paper's `reenterConfiguration`); the plugin holds the connection there as with
        /// `hold_configuration` until it releases it. [`status::WRONG_PHASE`] for a player not
        /// in play, [`status::NOT_FOUND`] for one not online.
        fn reconfigure(plugin: PluginId, player: Uuid) [global];
        /// Since 1.3. Gives a logging-in connection the profile it joins with (an identity
        /// plugin such as Floodgate, from a serverbound handshake or login packet listener):
        /// the server takes `uuid`, `name` (1 to 16 characters) and `properties` (a JSON array
        /// of objects with `name`, `value` and optionally `signature`; empty for none) and
        /// sends no encryption request. The profile bypasses Mojang's authentication: the
        /// plugin is responsible for checking whom it vouches for. Whitelist, bans and the
        /// login event apply as usual. A second call replaces the first.
        /// [`status::WRONG_PHASE`] once the server has handled the login hello, and always
        /// while proxy forwarding (Velocity, `BungeeCord`) gives identities;
        /// [`status::INVALID_ARGUMENT`] for a bad name or properties; [`status::NOT_FOUND`]
        /// for a closed connection.
        fn set_login_profile(plugin: PluginId, connection: u64, uuid: Uuid, name: Str, properties: Str) [global];
        /// Since 1.4. A packet body (`id` + fields, the server's protocol version) of a state
        /// ([`packet_state`]) and direction ([`packet_direction`]) as its value: a compound
        /// with one entry per field, named as in the server's protocol definition (see
        /// `docs/plugins-packets.md`). The names stay the same across Minecraft versions;
        /// registry ids are entry names, block states `name[property=value]`, items and texts
        /// as Vanilla saves them. Binary NBT (a compound with an empty name, as Vanilla saves
        /// stacks) or SNBT with [`packet_value::SNBT`]. Runs on the calling thread without
        /// world access, also in packet listeners. [`status::UNSUPPORTED`] for a packet
        /// without a value form, [`status::INVALID_ARGUMENT`] for a body that does not decode.
        fn decode(plugin: PluginId, state: u32, direction: u32, body: Bytes, flags: u32) -> Bytes [host];
        /// Since 1.4. The body (`id` + fields) of packet `id` of a state and direction from its
        /// value (the form of `decode`; fields a packet may leave out can be left out),
        /// checked with the server's own decoder. [`status::UNSUPPORTED`] for a packet without
        /// a value form, [`status::INVALID_ARGUMENT`] for a value that does not fit it.
        fn encode(plugin: PluginId, state: u32, direction: u32, id: i32, value: Bytes, flags: u32) -> Bytes [host];
        /// Since 1.5. Adds a handler for HTTP requests on the game port (a plugin that serves
        /// its resource pack there); writes its handle. From then on the game port tells HTTP
        /// apart from Minecraft by the first bytes of a connection; without a handler it does
        /// not wait for them. A connection a handler took belongs to its plugin: it stays open
        /// when the handler is removed (without further events) and is closed when the plugin
        /// is unloaded.
        fn subscribe_http(plugin: PluginId, spec: In<HttpSpec>) -> u64 [host];
        /// Since 1.5. Removes an HTTP handler by its handle; calls that are running finish
        /// first.
        fn unsubscribe_http(plugin: PluginId, handler: u64) [host];
        /// Since 1.5. Writes bytes to a connection the plugin took (or is asked about in a
        /// [`http_event::REQUEST`] call), in call order, from any thread.
        /// [`status::LIMIT`] when [`http_limits::MAX_BUFFERED`] would be exceeded
        /// ([`http_event::WRITABLE`] follows), [`status::NOT_FOUND`] once it is closed or
        /// closing, [`status::INVALID_ARGUMENT`] for more than `MAX_BUFFERED` bytes at once.
        fn http_write(plugin: PluginId, connection: u64, data: Bytes) [host];
        /// Since 1.5. Closes a connection the plugin took once what was written is sent.
        /// [`status::NOT_FOUND`] once it is closed or closing.
        fn http_close(plugin: PluginId, connection: u64) [host];
    }
}

unit!(Network);
