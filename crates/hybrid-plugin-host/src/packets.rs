//! Packet listeners: the plugins' side of the server's packet pipeline.
//!
//! The server tells which packets it can show to listeners through a [`PacketProtocol`] it
//! hands to [`crate::Settings::packet_protocol`]: the packet names by id, the protocol version
//! and where it publishes which packet types have listeners ([`PacketProtocol::interest`]).
//! Its network layer then passes those packets to [`PluginHost::packet_broadcast`],
//! [`PluginHost::packet_clientbound`] and [`PluginHost::packet_serverbound`] and acts on the
//! [`Verdict`]. Without a protocol plugins get [`status::UNSUPPORTED`] for packet listeners.
//!
//! The host keeps the listeners per protocol state and direction, sorted by priority, and
//! publishes the packet types that have one as the tap's bit mask. The network layer tests
//! that mask for every packet; only a packet with a listener comes here. Listeners run on
//! network threads (broadcast listeners also on the thread that encodes a packet for many
//! receivers) with a context that owns no world, so nothing here assumes a main thread or
//! one owner per world.
//!
//! What a listener can break is limited to the connection the packet belongs to: a replaced
//! serverbound packet is decoded and validated like any packet of the client, a cancelled one
//! still counts against the rate limits, and a clientbound body the client cannot read
//! disconnects that client only.

use crate::lockcheck::{CheckedMutex, CheckedRwLock};
use arc_swap::ArcSwap;
use hybrid_platform::time::Instant;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, PoisonError};

use hybrid_abi::network as net;
use hybrid_abi::{self as abi, Status, status};

use crate::context::CallCtx;
use crate::entity_views::{EntityView, EntityViews, ViewIds};
use crate::user::UserData;
use crate::{Inner, PluginHost};

/// Protocol facts the packet listeners need from the server, and where they report which
/// packets they want to see.
pub trait PacketProtocol: Send + Sync {
    /// The protocol version packet bodies are encoded for.
    fn version(&self) -> i32;
    /// The packet names of a state ([`net::packet_state`]) and direction
    /// ([`net::packet_direction`]) by id, e.g. `minecraft:set_entity_data`.
    fn names(&self, state: u32, direction: u32) -> &'static [&'static str];
    /// The packet types with listeners changed: from now on the network layer passes the
    /// packets of `wanted` to the host (an entry with id `None` means every packet of its
    /// state and stage), and no others.
    fn interest(&self, wanted: &[PacketInterest]);
    /// A packet body (`id` + fields) of a state and direction as its value form (`decode` of
    /// [`net`]); `Err` with a status and a message.
    fn decode_value(
        &self,
        _state: u32,
        _direction: u32,
        _body: &[u8],
    ) -> Result<hybrid_nbt::Compound, (Status, String)> {
        Err((
            status::UNSUPPORTED,
            "packets have no value form here".into(),
        ))
    }
    /// The body of packet `id` from its value form (`encode` of [`net`]).
    fn encode_value(
        &self,
        _state: u32,
        _direction: u32,
        _id: i32,
        _value: &hybrid_nbt::Compound,
    ) -> Result<Vec<u8>, (Status, String)> {
        Err((
            status::UNSUPPORTED,
            "packets have no value form here".into(),
        ))
    }
}

/// The server's [`PacketProtocol`] in [`crate::Settings`].
#[derive(Clone)]
pub struct Protocol(pub Arc<dyn PacketProtocol>);

impl std::fmt::Debug for Protocol {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Protocol")
    }
}

/// Where in the network layer listeners see a packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PacketStage {
    /// A clientbound packet built once for many receivers, before it is shared
    /// ([`PluginHost::packet_broadcast`]).
    Broadcast,
    /// A clientbound packet for one connection ([`PluginHost::packet_clientbound`]).
    Receiver,
    /// A serverbound packet ([`PluginHost::packet_serverbound`]).
    Serverbound,
}

/// A packet type listeners want to see.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PacketInterest {
    /// The stage.
    pub stage: PacketStage,
    /// The state ([`net::packet_state`]).
    pub state: u32,
    /// The packet id; `None` for every packet of the state.
    pub id: Option<i32>,
}

/// What becomes of a packet after the listeners.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Unchanged.
    Pass,
    /// Dropped.
    Drop,
    /// Replaced by this body (`id` + fields).
    Replace(Vec<u8>),
}

/// The connection a packet belongs to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Peer {
    /// A number unique to the connection in this process.
    pub connection: u64,
    /// The player's UUID; 0 until the login is finished.
    pub player: u128,
    /// The remote address; `None` for a virtual connection.
    pub address: Option<std::net::SocketAddr>,
}

/// Packet bodies listeners of the receiver stage send right before and after the packet they
/// saw: to that connection only, past the listeners, in order, also when the packet is
/// cancelled.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Around {
    /// Sent before the packet, in this order.
    pub before: Vec<Vec<u8>>,
    /// Sent after the packet, in this order.
    pub after: Vec<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Handshake,
    Status,
    Login,
    Configuration,
    Play,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Clientbound,
    Serverbound,
}

/// A `VarInt` at the start of `body` and its length.
pub(crate) fn varint(body: &[u8]) -> Option<(i32, usize)> {
    let mut value = 0u32;
    for (i, byte) in body.iter().take(5).enumerate() {
        value |= u32::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return Some((value.cast_signed(), i + 1));
        }
    }
    None
}

/// The packet id a body starts with.
pub fn packet_id(body: &[u8]) -> Option<i32> {
    varint(body).map(|(id, _)| id)
}

/// Listeners all plugins of a host may have at once.
const MAX_LISTENERS: usize = 4096;

const STATES: [State; 5] = [
    State::Handshake,
    State::Status,
    State::Login,
    State::Configuration,
    State::Play,
];

/// One packet listener of a plugin.
struct Listener {
    handle: u64,
    plugin: u32,
    /// The packet id, or [`net::packet_id::ANY`].
    id: i32,
    priority: i32,
    flags: u32,
    run: net::PacketFn,
    /// Freed once the listener is removed and the last dispatch that saw it has finished.
    user: UserData,
    /// The bytes a body must contain for the listener to see it ([`net::PacketSpec::filter`]),
    /// owned by the host.
    filter: Option<memchr::memmem::Finder<'static>>,
}

impl Listener {
    fn broadcast(&self) -> bool {
        self.flags & net::packet_listen::BROADCAST != 0
    }

    /// Whether the filter lets the listener see `body`.
    fn sees(&self, body: &[u8]) -> bool {
        self.filter.as_ref().is_none_or(|f| f.find(body).is_some())
    }
}

/// The filter of a listener record, copied; `None` for none (empty or a record before 1.6).
fn filter_of(spec: &net::PacketSpec) -> Result<Option<memchr::memmem::Finder<'static>>, Status> {
    let has_filter = (spec.size as usize)
        >= std::mem::offset_of!(net::PacketSpec, filter) + size_of::<abi::Bytes>();
    if !has_filter || spec.filter.len == 0 {
        return Ok(None);
    }
    plugin_bytes(&spec.filter, net::network_limits::MAX_FILTER as usize)
        .map(|bytes| Some(memchr::memmem::Finder::new(bytes).into_owned()))
        .ok_or(status::INVALID_ARGUMENT)
}

type List = Arc<[Arc<Listener>]>;

/// One transaction handler of a plugin.
struct TxHandler {
    handle: u64,
    plugin: u32,
    run: net::TransactionFn,
    /// Freed once the handler is removed and the last call that saw it has finished.
    user: UserData,
}

/// A transaction on its way to the client and back.
#[derive(Clone, Copy, Debug)]
struct Pending {
    plugin: u32,
    /// When the connection wrote it (until then: when it was queued).
    sent: Instant,
}

/// The host's transactions: `ping` packets with ids from [`net::transaction_id::FIRST`] up,
/// whose `pong` answers go to the handlers of the plugin that sent them. Without a handler
/// nothing here runs: the packet tap does not even look at `ping` and `pong` packets.
#[derive(Default)]
pub(crate) struct Transactions {
    /// Whether any plugin has a handler: one load per `ping` or `pong` the tap shows.
    active: AtomicBool,
    handlers: CheckedRwLock<Vec<Arc<TxHandler>>>,
    /// By player, oldest first.
    pending: CheckedMutex<PendingTable>,
    next: AtomicU32,
}

/// Transactions a player's client may owe an answer for at once; older ones of that player are
/// forgotten (never answered) to make room, so one player's backlog never evicts another's.
const MAX_PENDING_PER_PLAYER: usize = 2048;

/// The transactions on their way, per player in the order they were opened: answers come back
/// in that order, so finding one looks at the front of a short queue.
#[derive(Default)]
struct PendingTable {
    players: HashMap<u128, VecDeque<(i32, Pending)>>,
    total: usize,
}

impl PendingTable {
    fn insert(&mut self, player: u128, id: i32, pending: Pending) {
        if self.total >= net::network_limits::MAX_PENDING_TRANSACTIONS as usize {
            // Full over all players: the longest queue gives up its oldest.
            let longest = self
                .players
                .iter()
                .max_by_key(|(_, q)| q.len())
                .map(|(p, _)| *p);
            if let Some(longest) = longest {
                self.pop_oldest(longest);
            }
        }
        let queue = self.players.entry(player).or_default();
        if queue.len() >= MAX_PENDING_PER_PLAYER && queue.pop_front().is_some() {
            self.total -= 1;
        }
        queue.push_back((id, pending));
        self.total += 1;
    }

    fn pop_oldest(&mut self, player: u128) {
        if let Some(queue) = self.players.get_mut(&player)
            && queue.pop_front().is_some()
        {
            self.total -= 1;
            if queue.is_empty() {
                self.players.remove(&player);
            }
        }
    }

    fn remove(&mut self, player: u128, id: i32) -> Option<Pending> {
        let queue = self.players.get_mut(&player)?;
        let at = queue.iter().position(|(i, _)| *i == id)?;
        let (_, pending) = queue.remove(at)?;
        self.total -= 1;
        if queue.is_empty() {
            self.players.remove(&player);
        }
        Some(pending)
    }

    fn get_mut(&mut self, player: u128, id: i32) -> Option<&mut Pending> {
        // A transaction is written soon after it was opened: look from the newest.
        let queue = self.players.get_mut(&player)?;
        queue
            .iter_mut()
            .rev()
            .find(|(i, _)| *i == id)
            .map(|(_, p)| p)
    }

    fn forget_player(&mut self, player: u128) {
        if let Some(queue) = self.players.remove(&player) {
            self.total -= queue.len();
        }
    }

    fn forget_plugin(&mut self, plugin: u32) {
        let mut total = 0;
        self.players.retain(|_, queue| {
            queue.retain(|(_, p)| p.plugin != plugin);
            total += queue.len();
            !queue.is_empty()
        });
        self.total = total;
    }
}

/// The id a `ping` or `pong` body carries when it is one of the host's transactions.
fn transaction_of(body: &[u8]) -> Option<i32> {
    let (_, len) = varint(body)?;
    let id = i32::from_be_bytes(body.get(len..len + 4)?.try_into().ok()?);
    (id >= net::transaction_id::FIRST).then_some(id)
}

impl Transactions {
    /// Whether a plugin has a handler.
    pub(crate) fn has_handler(&self, plugin: u32) -> bool {
        self.active.load(Ordering::Relaxed)
            && self
                .handlers
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .any(|h| h.plugin == plugin)
    }

    /// A new transaction of `plugin` to `player`: its id, or `None` without a handler.
    pub(crate) fn open(&self, plugin: u32, player: u128) -> Option<i32> {
        if !self.has_handler(plugin) {
            return None;
        }
        let span = u32::try_from(i32::MAX - net::transaction_id::FIRST).unwrap_or(0) + 1;
        let offset = self.next.fetch_add(1, Ordering::Relaxed) % span;
        let id = net::transaction_id::FIRST.saturating_add(i32::try_from(offset).unwrap_or(0));
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                player,
                id,
                Pending {
                    plugin,
                    sent: hybrid_platform::time::now(),
                },
            );
        Some(id)
    }

    /// Forgets a transaction that was not sent.
    pub(crate) fn cancel(&self, player: u128, id: i32) {
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(player, id);
    }

    /// Forgets the transactions of a player whose connection closed.
    pub(crate) fn forget_player(&self, player: u128) {
        if self.active.load(Ordering::Relaxed) {
            self.pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .forget_player(player);
        }
    }

    /// The connection writes a transaction now: its round trip starts.
    fn written(&self, player: u128, id: i32) {
        if let Some(p) = self
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(player, id)
        {
            p.sent = hybrid_platform::time::now();
        }
    }
}

/// The packet listeners of a host.
pub(crate) struct Packets {
    /// The listeners per state and direction ([`table`]), sorted by priority, then plugin
    /// and age. Published via [`ArcSwap`] so packet dispatch on network threads takes no lock.
    tables: ArcSwap<[List; 10]>,
    /// Serializes mutations and interest publications of `tables`.
    writer: CheckedMutex<()>,
    next: AtomicU64,
    /// The server's protocol; `None` refuses listeners.
    protocol: Option<Arc<dyn PacketProtocol>>,
    /// The ids of the play `ping` (clientbound) and `pong` (serverbound) packets transactions
    /// use; `None` without them.
    ping: Option<(i32, i32)>,
    /// The transaction handlers and the transactions on their way.
    pub(crate) transactions: Transactions,
    /// The ids of `add_entity` and `set_entity_data`; `None` without them.
    view_ids: Option<ViewIds>,
    /// How single viewers see real entities.
    pub(crate) entity_views: EntityViews,
    /// The HTTP handlers of the game port.
    pub(crate) http: crate::http::HttpHandlers,
    /// The plugins' translations, rendered into the texts players get.
    pub(crate) translations: translations::Translations,
}

impl Packets {
    pub(crate) fn new(
        protocol: Option<Arc<dyn PacketProtocol>>,
        http: Option<Arc<dyn crate::http::HttpPort>>,
    ) -> Self {
        let id = |direction, name| {
            protocol
                .as_ref()
                .and_then(|p| position(p.names(net::packet_state::PLAY, direction), name))
        };
        let ping = id(net::packet_direction::CLIENTBOUND, "ping")
            .zip(id(net::packet_direction::SERVERBOUND, "pong"));
        let view_ids = id(net::packet_direction::CLIENTBOUND, "add_entity")
            .zip(id(net::packet_direction::CLIENTBOUND, "set_entity_data"))
            .map(|(add_entity, set_entity_data)| ViewIds {
                add_entity,
                set_entity_data,
            });
        let translations =
            translations::Translations::new(protocol.as_ref().map_or(&[][..], |p| {
                p.names(net::packet_state::PLAY, net::packet_direction::CLIENTBOUND)
            }));
        Self {
            tables: ArcSwap::from_pointee(std::array::from_fn(|_| Arc::from([]))),
            writer: CheckedMutex::new("packets.tables", ()),
            next: AtomicU64::new(0),
            protocol,
            ping,
            transactions: Transactions::default(),
            view_ids,
            entity_views: EntityViews::default(),
            http: crate::http::HttpHandlers::new(http),
            translations,
        }
    }

    /// Removes the packet listeners, transaction and HTTP handlers of an unloaded plugin and
    /// closes its HTTP connections.
    pub(crate) fn forget_plugin(&self, plugin: u32) {
        if self.translations.forget_plugin(plugin) {
            self.republish();
        }
        self.remove(plugin, None);
        self.remove_transactions(plugin, None);
        self.http.forget_plugin(plugin);
    }

    /// The `ping` body of a transaction; `None` when the protocol has no `ping`.
    pub(crate) fn transaction_body(&self, id: i32) -> Option<Vec<u8>> {
        let (ping, _) = self.ping?;
        let mut body = Vec::with_capacity(9);
        let mut v = ping.cast_unsigned();
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                body.push(byte);
                break;
            }
            body.push(byte | 0x80);
        }
        body.extend_from_slice(&id.to_be_bytes());
        Some(body)
    }

    /// The server's protocol; [`status::UNSUPPORTED`] without one.
    pub(crate) fn protocol(&self) -> Result<&dyn PacketProtocol, Status> {
        self.protocol.as_deref().ok_or(status::UNSUPPORTED)
    }

    /// The protocol version packet bodies are encoded for.
    pub(crate) fn protocol_version(&self) -> Result<i32, Status> {
        self.protocol
            .as_ref()
            .map(|p| p.version())
            .ok_or(status::UNSUPPORTED)
    }
}

/// The index of `name` (with or without `minecraft:`) in `names`.
fn position(names: &[&str], name: &str) -> Option<i32> {
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    names
        .iter()
        .position(|n| n.strip_prefix("minecraft:").unwrap_or(n) == name)
        .and_then(|i| i32::try_from(i).ok())
}

impl std::fmt::Debug for Packets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Packets").finish_non_exhaustive()
    }
}

fn state_index(state: State) -> usize {
    match state {
        State::Handshake => 0,
        State::Status => 1,
        State::Login => 2,
        State::Configuration => 3,
        State::Play => 4,
    }
}

fn table(direction: Direction, state: State) -> usize {
    match direction {
        Direction::Clientbound => state_index(state),
        Direction::Serverbound => state_index(state) + STATES.len(),
    }
}

fn direction_of(direction: u32) -> Option<Direction> {
    match direction {
        net::packet_direction::CLIENTBOUND => Some(Direction::Clientbound),
        net::packet_direction::SERVERBOUND => Some(Direction::Serverbound),
        _ => None,
    }
}

fn state_of(state: u32) -> Option<State> {
    STATES.get(usize::try_from(state).ok()?).copied()
}

fn abi_state(state: State) -> u32 {
    u32::try_from(state_index(state)).unwrap_or(0)
}

fn abi_direction(direction: Direction) -> u32 {
    match direction {
        Direction::Clientbound => net::packet_direction::CLIENTBOUND,
        Direction::Serverbound => net::packet_direction::SERVERBOUND,
    }
}

impl Packets {
    /// The packet names of a state and direction, by id; none without a protocol.
    fn names(&self, direction: Direction, state: State) -> &'static [&'static str] {
        self.protocol
            .as_ref()
            .map_or(&[], |p| p.names(abi_state(state), abi_direction(direction)))
    }

    /// The id of a packet name (`set_entity_data` or `minecraft:set_entity_data`).
    pub(crate) fn id_of(&self, direction: u32, state: u32, name: &str) -> Result<i32, Status> {
        let (Some(direction), Some(state)) = (direction_of(direction), state_of(state)) else {
            return Err(status::INVALID_ARGUMENT);
        };
        if self.protocol.is_none() {
            return Err(status::UNSUPPORTED);
        }
        position(self.names(direction, state), name).ok_or(status::NOT_FOUND)
    }

    /// The name of a packet id, e.g. `minecraft:set_entity_data`.
    pub(crate) fn name_of(
        &self,
        direction: u32,
        state: u32,
        id: i32,
    ) -> Result<&'static str, Status> {
        let (Some(direction), Some(state)) = (direction_of(direction), state_of(state)) else {
            return Err(status::INVALID_ARGUMENT);
        };
        if self.protocol.is_none() {
            return Err(status::UNSUPPORTED);
        }
        usize::try_from(id)
            .ok()
            .and_then(|i| self.names(direction, state).get(i))
            .copied()
            .ok_or(status::NOT_FOUND)
    }

    /// Whether `body` starts with the id of a clientbound play packet and is not too long.
    pub(crate) fn sendable(&self, body: &[u8]) -> bool {
        body.len() <= net::network_limits::MAX_BODY as usize
            && packet_id(body)
                .and_then(|id| usize::try_from(id).ok())
                .is_some_and(|id| id < self.names(Direction::Clientbound, State::Play).len())
    }
}

impl Packets {
    /// Publishes the packet types with listeners to the server.
    fn publish(&self, tables: &[List; 10]) {
        let Some(protocol) = &self.protocol else {
            return;
        };
        let mut wanted = Vec::new();
        for direction in [Direction::Clientbound, Direction::Serverbound] {
            for state in STATES {
                let Some(list) = tables.get(table(direction, state)) else {
                    continue;
                };
                for listener in list.iter() {
                    let stage = match direction {
                        Direction::Serverbound => PacketStage::Serverbound,
                        Direction::Clientbound if listener.broadcast() => PacketStage::Broadcast,
                        Direction::Clientbound => PacketStage::Receiver,
                    };
                    let interest = PacketInterest {
                        stage,
                        state: abi_state(state),
                        id: (listener.id != net::packet_id::ANY).then_some(listener.id),
                    };
                    if !wanted.contains(&interest) {
                        wanted.push(interest);
                    }
                }
            }
        }
        // Transactions: their `ping` is timed when its connection writes it, their `pong`
        // answers the plugin.
        if self.transactions.active.load(Ordering::Relaxed)
            && let Some((ping, pong)) = self.ping
        {
            for (stage, id) in [
                (PacketStage::Receiver, ping),
                (PacketStage::Serverbound, pong),
            ] {
                wanted.push(PacketInterest {
                    stage,
                    state: net::packet_state::PLAY,
                    id: Some(id),
                });
            }
        }
        // Entity views: the packets that spawn an entity or carry its data, per receiver.
        if self.entity_views.active.load(Ordering::Acquire)
            && let Some(ids) = self.view_ids
        {
            for id in [ids.add_entity, ids.set_entity_data] {
                let interest = PacketInterest {
                    stage: PacketStage::Receiver,
                    state: net::packet_state::PLAY,
                    id: Some(id),
                };
                if !wanted.contains(&interest) {
                    wanted.push(interest);
                }
            }
        }
        // Plugin translations: the packets with texts, per receiver.
        if self.translations.active() {
            for &id in self.translations.ids() {
                let interest = PacketInterest {
                    stage: PacketStage::Receiver,
                    state: net::packet_state::PLAY,
                    id: Some(id),
                };
                if !wanted.contains(&interest) {
                    wanted.push(interest);
                }
            }
        }
        protocol.interest(&wanted);
    }

    /// Publishes again after the host's own interest changed.
    pub(crate) fn republish(&self) {
        let _writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let tables = self.tables.load();
        self.publish(&tables);
    }

    /// Adds a transaction handler.
    pub(crate) fn add_transactions(
        &self,
        plugin: &crate::Plugin,
        spec: &net::TransactionSpec,
    ) -> Result<u64, Status> {
        if self.ping.is_none() {
            return Err(status::UNSUPPORTED);
        }
        let _writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let mut handlers = self
            .transactions
            .handlers
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if handlers.len() >= MAX_LISTENERS {
            return Err(status::ERROR);
        }
        let handle = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        handlers.push(Arc::new(TxHandler {
            handle,
            plugin: plugin.local,
            run: spec.run,
            user: UserData::contained(plugin, spec.user, spec.drop),
        }));
        self.transactions.active.store(true, Ordering::Relaxed);
        drop(handlers);
        let tables = self.tables.load();
        self.publish(&tables);
        Ok(handle)
    }

    /// Removes one transaction handler of a plugin (`Some(handle)`) or all of them.
    pub(crate) fn remove_transactions(&self, plugin: u32, handle: Option<u64>) -> Status {
        let removed: Vec<Arc<TxHandler>>;
        {
            let _writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
            let mut handlers = self
                .transactions
                .handlers
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            let gone = |h: &TxHandler| h.plugin == plugin && handle.is_none_or(|x| x == h.handle);
            removed = handlers.iter().filter(|h| gone(h)).cloned().collect();
            handlers.retain(|h| !gone(h));
            if !removed.is_empty() {
                self.transactions
                    .active
                    .store(!handlers.is_empty(), Ordering::Relaxed);
                drop(handlers);
                let tables = self.tables.load();
                self.publish(&tables);
            }
        }
        if !self.transactions.has_handler(plugin) {
            self.transactions
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .forget_plugin(plugin);
        }
        // The user data is freed here, outside the locks, or by the last running call.
        if removed.is_empty() && handle.is_some() {
            status::NOT_FOUND
        } else {
            status::OK
        }
    }

    pub(crate) fn add(
        &self,
        plugin: &crate::Plugin,
        spec: &net::PacketSpec,
    ) -> Result<u64, Status> {
        let (Some(direction), Some(state)) = (direction_of(spec.direction), state_of(spec.state))
        else {
            return Err(status::INVALID_ARGUMENT);
        };
        if self.protocol.is_none() {
            return Err(status::UNSUPPORTED);
        }
        let known = net::packet_listen::BROADCAST
            | net::packet_listen::IGNORE_CANCELLED
            | net::packet_listen::CONCURRENT;
        if spec.flags & !known != 0 {
            return Err(status::UNSUPPORTED);
        }
        // Serverbound packets come from one client: there is no broadcast stage.
        if spec.flags & net::packet_listen::BROADCAST != 0 && direction == Direction::Serverbound {
            return Err(status::INVALID_ARGUMENT);
        }
        let count = self.names(direction, state).len();
        let valid =
            spec.id == net::packet_id::ANY || usize::try_from(spec.id).is_ok_and(|id| id < count);
        if !valid {
            return Err(status::INVALID_ARGUMENT);
        }
        let filter = filter_of(spec)?;
        let _writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let mut tables: [List; 10] = (**self.tables.load()).clone();
        if tables.iter().map(|t| t.len()).sum::<usize>() >= MAX_LISTENERS {
            return Err(status::ERROR);
        }
        // Every refusal comes before the data is taken over.
        let Some(slot) = tables.get_mut(table(direction, state)) else {
            return Err(status::ERROR);
        };
        let handle = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let listener = Arc::new(Listener {
            handle,
            plugin: plugin.local,
            id: spec.id,
            priority: spec.priority,
            flags: spec.flags,
            run: spec.run,
            user: UserData::contained(plugin, spec.user, spec.drop),
            filter,
        });
        let mut list = slot.to_vec();
        // After every listener with a lower or equal priority, and among equal priorities
        // after earlier plugins and earlier listeners.
        let at = list
            .iter()
            .position(|l| (l.priority, l.plugin) > (spec.priority, plugin.local))
            .unwrap_or(list.len());
        list.insert(at, listener);
        *slot = list.into();
        let tables = Arc::new(tables);
        self.tables.store(Arc::clone(&tables));
        self.publish(&tables);
        Ok(handle)
    }

    /// Removes one listener of a plugin (`Some(handle)`) or all of them.
    pub(crate) fn remove(&self, plugin: u32, handle: Option<u64>) -> Status {
        let mut removed = Vec::new();
        {
            let _writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
            let mut tables: [List; 10] = (**self.tables.load()).clone();
            for slot in tables.iter_mut() {
                let gone =
                    |l: &Listener| l.plugin == plugin && handle.is_none_or(|h| h == l.handle);
                if slot.iter().any(|l| gone(l)) {
                    removed.extend(slot.iter().filter(|l| gone(l)).cloned());
                    *slot = slot.iter().filter(|l| !gone(l)).cloned().collect();
                }
            }
            if !removed.is_empty() {
                let tables = Arc::new(tables);
                self.tables.store(Arc::clone(&tables));
                self.publish(&tables);
            }
        }
        // The user data is freed here, outside the lock, or by the last running dispatch.
        if removed.is_empty() && handle.is_some() {
            status::NOT_FOUND
        } else {
            status::OK
        }
    }

    #[inline]
    fn with_list<R>(
        &self,
        direction: Direction,
        state: State,
        f: impl FnOnce(&[Arc<Listener>]) -> R,
    ) -> Option<R> {
        let tables = self.tables.load();
        tables.get(table(direction, state)).map(|list| f(list))
    }
}

thread_local! {
    /// The replacement body a listener wrote during the current call.
    static REPLACEMENT: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

/// The longest address text: an IPv6 address with a scope id and a port.
pub(crate) const ADDRESS_MAX: usize = 64;

thread_local! {
    /// The last address [`address_text`] wrote on this thread, with its text: a network thread
    /// passes a connection's packets one after another, so most packets reuse it.
    static LAST_ADDRESS: Cell<Option<(std::net::SocketAddr, [u8; ADDRESS_MAX], usize)>> =
        const { Cell::new(None) };
}

/// `address` as `ip:port` in `buf`, without allocating; empty without one.
pub(crate) fn address_text(
    address: Option<std::net::SocketAddr>,
    buf: &mut [u8; ADDRESS_MAX],
) -> &str {
    use std::io::Write;
    let Some(address) = address else {
        return "";
    };
    let len = match LAST_ADDRESS.get() {
        Some((last, text, len)) if last == address => {
            *buf = text;
            len
        }
        _ => {
            let mut cursor = std::io::Cursor::new(&mut buf[..]);
            if write!(cursor, "{address}").is_err() {
                return "";
            }
            let len = usize::try_from(cursor.position()).unwrap_or(0);
            LAST_ADDRESS.set(Some((address, *buf, len)));
            len
        }
    };
    let buf: &[u8] = buf;
    buf.get(..len)
        .and_then(|b| std::str::from_utf8(b).ok())
        .unwrap_or("")
}

/// [`net::PacketOut::set`].
unsafe extern "C" fn packet_set(_state: *mut c_void, body: abi::Bytes) -> Status {
    let Some(body) = packet_body(&body) else {
        return status::INVALID_ARGUMENT;
    };
    let body = body.to_vec();
    REPLACEMENT.with(|slot| *slot.borrow_mut() = Some(body));
    status::OK
}

/// The bytes of a packet body a plugin passed, `None` if empty or too long.
fn packet_body(body: &abi::Bytes) -> Option<&[u8]> {
    plugin_bytes(body, net::network_limits::MAX_BODY as usize)
}

/// The bytes a plugin passed, `None` if empty or longer than `max`.
fn plugin_bytes(bytes: &abi::Bytes, max: usize) -> Option<&[u8]> {
    if bytes.ptr.is_null() || bytes.len == 0 || bytes.len > max {
        return None;
    }
    // SAFETY: the plugin passes bytes valid for the call.
    Some(unsafe { bytes.as_slice() })
}

/// What [`net::PacketOut::insert`] and [`net::PacketOut::transaction`] work on: the packets
/// around the packet of a receiver-stage call (`None` in other calls) and the listener's
/// plugin.
struct OutState<'a> {
    around: Option<RefCell<&'a mut Around>>,
    packets: &'a Packets,
    player: u128,
    plugin: Cell<u32>,
}

/// [`net::PacketOut::insert`].
unsafe extern "C" fn packet_insert(state: *mut c_void, place: u32, body: abi::Bytes) -> Status {
    // SAFETY: the host's own state of the running call.
    let Some(state) = (unsafe { state.cast::<OutState<'_>>().as_ref() }) else {
        return status::WRONG_PHASE;
    };
    let Some(body) = packet_body(&body) else {
        return status::INVALID_ARGUMENT;
    };
    if !state.packets.sendable(body) {
        return status::INVALID_ARGUMENT;
    }
    insert(state, place, body.to_vec())
}

fn insert(state: &OutState<'_>, place: u32, body: Vec<u8>) -> Status {
    let Some(around) = &state.around else {
        return status::WRONG_PHASE;
    };
    let mut around = around.borrow_mut();
    match place {
        net::packet_place::BEFORE => around.before.push(body),
        net::packet_place::AFTER => around.after.push(body),
        _ => return status::INVALID_ARGUMENT,
    }
    status::OK
}

/// [`net::PacketOut::transaction`].
unsafe extern "C" fn packet_transaction(state: *mut c_void, place: u32, out: *mut i32) -> Status {
    // SAFETY: as in `packet_insert`.
    let Some(state) = (unsafe { state.cast::<OutState<'_>>().as_ref() }) else {
        return status::WRONG_PHASE;
    };
    if out.is_null() || place > net::packet_place::AFTER {
        return status::INVALID_ARGUMENT;
    }
    if state.around.is_none() || state.player == 0 {
        return status::WRONG_PHASE;
    }
    let transactions = &state.packets.transactions;
    let Some(id) = transactions.open(state.plugin.get(), state.player) else {
        return status::WRONG_PHASE;
    };
    let s = state
        .packets
        .transaction_body(id)
        .map_or(status::UNSUPPORTED, |body| insert(state, place, body));
    if s == status::OK {
        // SAFETY: non-null; the plugin passes a valid output for the call.
        unsafe { out.write(id) };
    } else {
        transactions.cancel(state.player, id);
    }
    s
}

impl Inner {
    /// A `ping` or `pong` of a transaction: a `ping` is timed, a `pong` answers its plugin
    /// and goes no further (`Some(Drop)`).
    #[cold]
    fn transaction(&self, direction: Direction, peer: Peer, body: &[u8]) -> Option<Verdict> {
        let id = transaction_of(body)?;
        let transactions = &self.packets.transactions;
        if direction == Direction::Clientbound {
            transactions.written(peer.player, id);
            return None;
        }
        let pending = transactions
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(peer.player, id);
        if let Some(pending) = pending {
            let round_trip = u64::try_from(pending.sent.elapsed().as_nanos()).unwrap_or(u64::MAX);
            let handlers: Vec<Arc<TxHandler>> = transactions
                .handlers
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .filter(|h| h.plugin == pending.plugin)
                .cloned()
                .collect();
            let event = net::TransactionEvent {
                size: abi::size_of::<net::TransactionEvent>(),
                id,
                connection: peer.connection,
                player: abi::Uuid::from_u128(peer.player),
                round_trip,
            };
            for handler in &handlers {
                let Some(plugin) = self.plugin(handler.plugin) else {
                    continue;
                };
                let mut ctx = CallCtx::new(None, &plugin);
                plugin.call("a transaction handler", || {
                    // SAFETY: the handler and its user data live as long as this call holds
                    // it; the event and context are valid for the call.
                    unsafe { (handler.run)(handler.user.ptr(), ctx.as_raw(), &raw const event) }
                });
            }
        }
        Some(Verdict::Drop)
    }

    /// Runs the listeners of one stage on a packet. `peer` is `None` in the broadcast stage;
    /// `around` is there in the receiver stage.
    fn packet(
        &self,
        direction: Direction,
        state: State,
        id: i32,
        peer: Option<Peer>,
        body: &[u8],
        around: Option<&mut Around>,
    ) -> Verdict {
        if state == State::Play
            && let Some(peer) = peer
            && let Some((ping, pong)) = self.packets.ping
            && ((direction == Direction::Clientbound && id == ping)
                || (direction == Direction::Serverbound && id == pong))
            && self.packets.transactions.active.load(Ordering::Relaxed)
            && let Some(verdict) = self.transaction(direction, peer, body)
        {
            return verdict;
        }
        let tables = self.packets.tables.load();
        let Some(list) = tables.get(table(direction, state)) else {
            return Verdict::Pass;
        };
        let broadcast = peer.is_none();
        let peer = peer.unwrap_or_default();
        let mut text = [0u8; ADDRESS_MAX];
        let address = address_text(peer.address, &mut text);
        let protocol = self.packets.protocol_version().unwrap_or(0);
        let out_state = OutState {
            around: around.filter(|_| state == State::Play).map(RefCell::new),
            packets: &self.packets,
            player: peer.player,
            plugin: Cell::new(0),
        };
        let out = net::PacketOut {
            size: abi::size_of::<net::PacketOut>(),
            state: std::ptr::from_ref(&out_state).cast_mut().cast(),
            set: packet_set,
            insert: packet_insert,
            transaction: packet_transaction,
        };
        let mut cancelled = 0u32;
        let mut replaced: Option<Vec<u8>> = None;
        for listener in list.iter() {
            if (listener.id != net::packet_id::ANY && listener.id != id)
                || (direction == Direction::Clientbound && listener.broadcast() != broadcast)
                || (cancelled != 0 && listener.flags & net::packet_listen::IGNORE_CANCELLED != 0)
            {
                continue;
            }
            let current = replaced.as_deref().unwrap_or(body);
            if !listener.sees(current) {
                continue;
            }
            let Some(plugin) = self.plugin(listener.plugin) else {
                continue;
            };
            let mut flags = 0;
            if broadcast {
                flags |= net::packet_event::BROADCAST;
            }
            if replaced.is_some() {
                flags |= net::packet_event::REPLACED;
            }
            let mut event = net::PacketEvent {
                size: abi::size_of::<net::PacketEvent>(),
                direction: abi_direction(direction),
                state: abi_state(state),
                id: packet_id(current).unwrap_or(id),
                cancelled,
                flags,
                protocol,
                connection: peer.connection,
                player: abi::Uuid::from_u128(peer.player),
                body: abi::Bytes {
                    ptr: current.as_ptr(),
                    len: current.len(),
                },
                out: &raw const out,
                address: abi::Str::new(address),
            };
            REPLACEMENT.with(|slot| slot.borrow_mut().take());
            out_state.plugin.set(listener.plugin);
            let mut ctx = CallCtx::new(None, &plugin);
            let run = || {
                // SAFETY: the plugin's listener and user data live as long as the listener,
                // which this dispatch holds; the event and context are valid for the call.
                unsafe { (listener.run)(listener.user.ptr(), ctx.as_raw(), &raw mut event) }
            };
            if listener.flags & net::packet_listen::CONCURRENT != 0 {
                plugin.call_unlocked("a packet listener", run);
            } else {
                plugin.call("a packet listener", run);
            }
            let replacement = REPLACEMENT.with(|slot| slot.borrow_mut().take());
            // Monitors observe the outcome; they cannot change it.
            if listener.priority < abi::priority::MONITOR {
                cancelled = event.cancelled;
                if replacement.is_some() {
                    replaced = replacement;
                }
            }
        }
        if cancelled != 0 {
            return Verdict::Drop;
        }
        if state == State::Play
            && !broadcast
            && self.packets.entity_views.active.load(Ordering::Acquire)
            && let Some(ids) = self.packets.view_ids
            && let Some(around) = &out_state.around
        {
            let current = replaced.as_deref().unwrap_or(body);
            let viewed = self.packets.entity_views.apply(
                ids,
                peer.player,
                current,
                &mut around.borrow_mut().after,
            );
            if viewed.is_some() {
                replaced = viewed;
            }
        }
        if state == State::Play
            && !broadcast
            && direction == Direction::Clientbound
            && self.packets.translations.active()
            && let Some(protocol) = &self.packets.protocol
        {
            let current = replaced.as_deref().unwrap_or(body);
            let id = packet_id(current).unwrap_or(id);
            if let Some(rendered) =
                self.packets
                    .translations
                    .apply(protocol.as_ref(), peer.player, id, current)
            {
                replaced = Some(rendered);
            }
        }
        match replaced {
            Some(body) => Verdict::Replace(body),
            None => Verdict::Pass,
        }
    }
}

impl PluginHost {
    /// Runs the broadcast-stage listeners on a clientbound packet built once for many
    /// receivers (`state` from [`net::packet_state`]).
    pub fn packet_broadcast(&self, state: u32, id: i32, body: &[u8]) -> Verdict {
        match state_of(state) {
            Some(state) => self
                .inner
                .packet(Direction::Clientbound, state, id, None, body, None),
            None => Verdict::Pass,
        }
    }

    /// Runs the receiver-stage listeners on a clientbound packet for one connection; they may
    /// add packets around it.
    pub fn packet_clientbound(
        &self,
        peer: Peer,
        state: u32,
        id: i32,
        body: &[u8],
        around: &mut Around,
    ) -> Verdict {
        match state_of(state) {
            Some(state) => self.inner.packet(
                Direction::Clientbound,
                state,
                id,
                Some(peer),
                body,
                Some(around),
            ),
            None => Verdict::Pass,
        }
    }

    /// Whether a plugin listens to the clientbound play packet `id` sent to one player (not
    /// as a broadcast): the server may then send it at the time the plugins' API sends it.
    pub fn listens_clientbound_play(&self, id: i32) -> bool {
        self.inner
            .packets
            .with_list(Direction::Clientbound, State::Play, |list| {
                list.iter()
                    .any(|l| (l.id == net::packet_id::ANY || l.id == id) && !l.broadcast())
            })
            .unwrap_or(false)
    }

    /// Runs the listeners on a serverbound packet.
    pub fn packet_serverbound(&self, peer: Peer, state: u32, id: i32, body: &[u8]) -> Verdict {
        match state_of(state) {
            Some(state) => {
                self.inner
                    .packet(Direction::Serverbound, state, id, Some(peer), body, None)
            }
            None => Verdict::Pass,
        }
    }

    /// A player left: its transactions will not be answered. One load without a handler.
    pub fn player_gone(&self, player: u128) {
        self.inner.packets.transactions.forget_player(player);
        self.inner.packets.translations.forget_player(player);
    }

    /// Sets (`Some`) or removes (`None`) how `viewer` sees the entity with network id `entity`
    /// for `plugin` (`client.entity_view`). The caller sends the entity's data to the viewer
    /// again afterwards: the host applies the view to it.
    pub fn set_entity_view(
        &self,
        plugin: &str,
        viewer: u128,
        entity: i32,
        view: Option<EntityView>,
    ) -> Result<(), Status> {
        let packets = &self.inner.packets;
        if packets.view_ids.is_none() {
            return Err(status::UNSUPPORTED);
        }
        if packets.entity_views.set(plugin, viewer, entity, view)? {
            packets.republish();
        }
        Ok(())
    }

    /// A viewer left for good (not to reconfigure): its entity views go. One load without any.
    pub fn forget_entity_views(&self, viewer: u128) {
        let packets = &self.inner.packets;
        if packets.entity_views.forget_viewer(viewer) {
            packets.republish();
        }
    }

    /// Entities left for good (their network ids are not used again): their views go. One
    /// load without any view.
    pub fn forget_viewed_entities(&self, entities: &[i32]) {
        let packets = &self.inner.packets;
        if packets.entity_views.forget_entities(entities) {
            packets.republish();
        }
    }

    /// A plugin was disabled: its entity views go; returns the viewers and entities that had
    /// one, whose data the caller sends again. One load without any.
    pub fn drop_entity_views(&self, plugin: &str) -> Vec<(u128, i32)> {
        let packets = &self.inner.packets;
        let (gone, changed) = packets.entity_views.forget_plugin(plugin);
        if changed {
            packets.republish();
        }
        gone
    }
}

#[path = "translations.rs"]
pub(crate) mod translations;

#[cfg(test)]
#[path = "packets_tests.rs"]
mod tests;
