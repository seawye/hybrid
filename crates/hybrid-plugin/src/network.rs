//! Packets: listeners that observe, cancel or rewrite packets, sending packets, plugin channels
//! and transactions (a ping the client answers in order with its other packets).
//!
//! Bodies are raw (the id as a `VarInt`, then the fields) in the server's protocol version;
//! clients of other versions are translated behind the listeners. [`decode`] and [`encode`]
//! turn bodies into values with field names that stay the same across Minecraft versions, and
//! [`packets`] builds the common packets.

use std::ffi::c_void;

use hybrid_abi::network::{
    PacketEvent, PacketSpec, TransactionEvent, TransactionSpec, packet_direction, packet_place,
};
use hybrid_abi::{self as abi, Status, Uuid, status};

use crate::ctx::Ctx;
use crate::entry::{Handover, drop_box, guard, report};
use crate::error::Result;
use crate::nbt::Compound;
use crate::raw;

/// A packet a listener sees.
#[derive(Debug)]
pub struct Packet<'a> {
    raw: &'a mut PacketEvent,
}

impl Packet<'_> {
    /// Whether it goes to the client.
    pub fn is_clientbound(&self) -> bool {
        self.raw.direction == packet_direction::CLIENTBOUND
    }

    /// Its id.
    pub fn id(&self) -> i32 {
        self.raw.id
    }

    /// The player it goes to or comes from (nil before login and in a broadcast call).
    pub fn player(&self) -> Uuid {
        self.raw.player
    }

    /// The connection, unique in this server run (0 in a broadcast call).
    pub fn connection(&self) -> u64 {
        self.raw.connection
    }

    /// Whether this is one call for a packet sent to many players.
    pub fn is_broadcast(&self) -> bool {
        self.raw.flags & abi::network::packet_event::BROADCAST != 0
    }

    /// The body: the id as a `VarInt`, then the fields.
    pub fn body(&self) -> &[u8] {
        // SAFETY: the host's body is valid during the listener.
        unsafe { self.raw.body.as_slice() }
    }

    /// Whether it is cancelled.
    pub fn is_cancelled(&self) -> bool {
        self.raw.cancelled != 0
    }

    /// Cancels it: a clientbound packet is not sent, a serverbound one not handled.
    pub fn cancel(&mut self) {
        self.raw.cancelled = 1;
    }

    fn out(&self) -> Result<&abi::network::PacketOut> {
        // SAFETY: the host's out record is valid during the listener, or null.
        unsafe { self.raw.out.as_ref() }.ok_or_else(|| {
            crate::Error::new(
                crate::ErrorCode::Unsupported,
                "this packet cannot be changed",
            )
        })
    }

    /// Replaces the body (not in monitors).
    pub fn set_body(&mut self, body: &[u8]) -> Result<()> {
        let out = self.out()?;
        // SAFETY: the function takes its own state and the bytes for the call.
        crate::error::check(unsafe { (out.set)(out.state, abi::Bytes::new(body)) })
    }

    /// Sends another packet to the same connection before or after this one.
    pub fn insert(&mut self, after: bool, body: &[u8]) -> Result<()> {
        let out = self.out()?;
        let place = if after {
            packet_place::AFTER
        } else {
            packet_place::BEFORE
        };
        // SAFETY: as above.
        crate::error::check(unsafe { (out.insert)(out.state, place, abi::Bytes::new(body)) })
    }

    /// The body as its value ([`decode`]).
    pub fn value(&self) -> Result<Compound> {
        decode(self.raw.state, self.is_clientbound(), self.body())
    }

    /// Replaces the body with a packet of the same id from its value ([`encode`]).
    pub fn set_value(&mut self, value: &Compound) -> Result<()> {
        let body = raw::network::encode(
            self.raw.state,
            self.raw.direction,
            self.raw.id,
            &value.to_bytes(),
            0,
        )?;
        self.set_body(&body)
    }

    /// Puts a transaction before or after this packet; its id.
    pub fn transaction(&mut self, after: bool) -> Result<i32> {
        let out = self.out()?;
        let place = if after {
            packet_place::AFTER
        } else {
            packet_place::BEFORE
        };
        let mut id = 0;
        // SAFETY: as above.
        crate::error::check(unsafe { (out.transaction)(out.state, place, &raw mut id) })?;
        Ok(id)
    }
}

/// A packet listener being built.
#[derive(Debug)]
#[must_use = "a listener does nothing until `handle` registers it"]
pub struct Listen {
    spec_direction: u32,
    state: u32,
    id: i32,
    priority: i32,
    flags: u32,
}

/// Listens to packets of one id (or every id with [`abi::network::packet_id::ANY`]) in one
/// direction and connection state ([`abi::network::packet_state`]).
pub fn listen(clientbound: bool, state: u32, id: i32) -> Listen {
    Listen {
        spec_direction: if clientbound {
            packet_direction::CLIENTBOUND
        } else {
            packet_direction::SERVERBOUND
        },
        state,
        id,
        priority: abi::priority::NORMAL,
        flags: 0,
    }
}

/// The id of a packet by its name in the server's protocol (`minecraft:system_chat`).
pub fn packet_id(state: u32, clientbound: bool, name: &str) -> Result<i32> {
    let direction = if clientbound {
        packet_direction::CLIENTBOUND
    } else {
        packet_direction::SERVERBOUND
    };
    raw::network::packet_id(state, direction, name)
}

fn direction(clientbound: bool) -> u32 {
    if clientbound {
        packet_direction::CLIENTBOUND
    } else {
        packet_direction::SERVERBOUND
    }
}

/// A packet body (`id` + fields) of a state ([`abi::network::packet_state`]) as its value: a
/// compound with one entry per field, named as in the server's protocol definition and the same
/// across Minecraft versions. Works anywhere, also in listeners; costs only when called.
pub fn decode(state: u32, clientbound: bool, body: &[u8]) -> Result<Compound> {
    let bytes = raw::network::decode(state, direction(clientbound), body, 0)?;
    Compound::from_bytes(&bytes)
}

/// The body of the packet `name` (`minecraft:set_title_text`) from its value, checked with the
/// server's own decoder.
pub fn encode(state: u32, clientbound: bool, name: &str, value: &Compound) -> Result<Vec<u8>> {
    let id = packet_id(state, clientbound, name)?;
    raw::network::encode(state, direction(clientbound), id, &value.to_bytes(), 0)
}

type Listener = dyn Fn(&mut Packet<'_>) -> Result<()> + Send + Sync;

unsafe extern "C" fn run_listener(
    user: *mut c_void,
    _ctx: abi::Ctx,
    event: *mut PacketEvent,
) -> Status {
    guard(|| {
        // SAFETY: `user` is the listener; the event is valid and exclusive for the call.
        let (f, event) = unsafe { (&*user.cast::<Box<Listener>>(), event.as_mut()) };
        let Some(raw) = event else {
            return status::INVALID_ARGUMENT;
        };
        report("a packet listener", Some(f(&mut Packet { raw })))
    })
}

impl Listen {
    /// Sets the priority.
    pub fn priority(mut self, priority: i32) -> Self {
        self.priority = priority;
        self
    }

    /// Receives a packet sent to many players once, before it is encoded per player.
    pub fn broadcast(mut self) -> Self {
        self.flags |= abi::network::packet_listen::BROADCAST;
        self
    }

    /// Skips cancelled packets.
    pub fn ignore_cancelled(mut self) -> Self {
        self.flags |= abi::network::packet_listen::IGNORE_CANCELLED;
        self
    }

    /// Registers the listener. It runs on the connection's network thread, without the
    /// plugin's state and without a world; keep it short.
    pub fn handle(
        self,
        f: impl Fn(&mut Packet<'_>) -> Result<()> + Send + Sync + 'static,
    ) -> Result<u64> {
        let user: Handover<Box<Listener>> = Handover::new(Box::new(f));
        let spec = PacketSpec {
            size: hybrid_abi::size_of::<PacketSpec>(),
            direction: self.spec_direction,
            state: self.state,
            id: self.id,
            priority: self.priority,
            flags: self.flags | abi::network::packet_listen::CONCURRENT,
            run: run_listener,
            drop: Some(drop_box::<Box<Listener>>),
            user: user.user(),
        };
        user.settle(raw::network::subscribe(&spec))
    }
}

/// Sends a packet body to a player (`flags` from [`abi::network::packet_send`]).
pub fn send(player: Uuid, body: &[u8], flags: u32) -> Result<()> {
    raw::network::send(player, body, flags)
}

/// Handles a packet body as if the player had sent it.
pub fn receive(player: Uuid, body: &[u8], flags: u32) -> Result<()> {
    raw::network::receive(player, body, flags)
}

/// Sends a raw packet body to an open connection by its id (`flags` from [`abi::network::packet_send`]).
pub fn send_connection(connection: u64, body: &[u8], flags: u32) -> Result<()> {
    raw::network::send_connection(connection, body, flags)
}

/// Feeds a raw packet body into an open connection as if the client sent it.
pub fn receive_connection(connection: u64, body: &[u8], flags: u32) -> Result<()> {
    raw::network::receive_connection(connection, body, flags)
}

/// Holds `connection` in the configuration phase until [`release_configuration`] is called.
pub fn hold_configuration(connection: u64) -> Result<()> {
    raw::network::hold_configuration(connection)
}

/// Releases this plugin's configuration hold on `connection`.
pub fn release_configuration(connection: u64) -> Result<()> {
    raw::network::release_configuration(connection)
}

/// Sends a configuration-phase plugin message on `channel` to `connection`.
pub fn send_config_plugin_message(connection: u64, channel: &str, data: &[u8]) -> Result<()> {
    raw::network::send_config_plugin_message(connection, channel, data)
}

/// Disconnects an open connection (such as in configuration) with `reason`.
pub fn disconnect_connection(connection: u64, reason: impl Into<crate::text::Text>) -> Result<()> {
    raw::network::disconnect_connection(connection, &reason.into())
}

/// The server's protocol version.
pub fn protocol_version() -> Result<i32> {
    raw::network::protocol_version()
}

type TransactionHandler = dyn Fn(&Ctx<'_>, &TransactionEvent) -> Result<()> + Send + Sync;

unsafe extern "C" fn run_transaction(
    user: *mut c_void,
    ctx: abi::Ctx,
    event: *const TransactionEvent,
) -> Status {
    guard(|| {
        // SAFETY: `user` is the handler; the event is valid for the call.
        let (f, event) = unsafe { (&*user.cast::<Box<TransactionHandler>>(), event.as_ref()) };
        let Some(event) = event else {
            return status::INVALID_ARGUMENT;
        };
        let ctx = Ctx::new(ctx);
        report("a transaction handler", Some(f(&ctx, event)))
    })
}

/// Registers a handler for answered transactions; it runs on the network thread that reads
/// the answer, in order with the client's other packets.
pub fn on_transaction(
    f: impl Fn(&Ctx<'_>, &TransactionEvent) -> Result<()> + Send + Sync + 'static,
) -> Result<u64> {
    let user: Handover<Box<TransactionHandler>> = Handover::new(Box::new(f));
    let spec = TransactionSpec {
        size: hybrid_abi::size_of::<TransactionSpec>(),
        run: run_transaction,
        drop: Some(drop_box::<Box<TransactionHandler>>),
        user: user.user(),
    };
    user.settle(raw::network::subscribe_transactions(&spec))
}

/// Sends a player a transaction now; its id.
pub fn send_transaction(player: Uuid) -> Result<i32> {
    raw::network::send_transaction(player)
}
