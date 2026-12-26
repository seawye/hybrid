//! Pure Minecraft Java protocol library without I/O: primitives, framing, codecs, packet sets
//! and text components, plus a blocking test client.
//!
//! - [`codec`]: bounded reader, VarInt, strings, lists; [`types`]: identifiers, UUIDs, NBT,
//!   profiles.
//! - [`frame`]: length prefix, compression and encryption for both directions.
//! - [`packets`]: packet structs per state, defined with `#[derive(Packet)]`; [`sets`]: the
//!   per-state decoders that dispatch on packet ids.
//! - [`tap`]: the packet tap, where listeners observe, cancel and rewrite packets.
//! - [`text`]: text components; [`client`]: a test client over any `Read + Write`.

#![forbid(unsafe_code)]

// Lets `#[derive(Packet)]` refer to this crate by name from inside it.
extern crate self as hybrid_protocol;

pub mod chat;
pub mod cipher;
pub mod client;
pub mod codec;
pub mod commands;
pub mod components;
pub mod components_nbt;
pub mod compress;
pub mod entity_data_value;
pub mod frame;
pub mod ids;
pub mod item;
pub mod item_defaults;
pub mod packets;
pub mod recipe_display;
pub mod session;
pub mod sets;
pub mod shared;
pub mod tap;
pub mod text;
pub mod types;
pub mod value;
pub mod work;

pub use codec::{Decode, DecodeLimited, Encode, Error, Reader, Result};
pub use hybrid_data::version::{PROTOCOL_VERSION, VERSION_ID};
pub use hybrid_macros::Packet;
pub use shared::{
    Inbound, InboundPeek, InboundReceiver, InboundSender, Offer, SharedPacket, inbound_queue,
};

/// Connection state; each has its own packet set and limits (SEC-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum State {
    Handshake,
    Status,
    Login,
    Configuration,
    Play,
}

impl State {
    /// Frame limits of this state.
    pub const fn limits(self) -> frame::Limits {
        match self {
            Self::Handshake => frame::Limits::HANDSHAKE,
            Self::Status => frame::Limits::STATUS,
            Self::Login => frame::Limits::LOGIN,
            Self::Configuration => frame::Limits::CONFIGURATION,
            Self::Play => frame::Limits::PLAY,
        }
    }
}

/// Packet direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Serverbound,
    Clientbound,
}

/// Rate-limit bucket of a serverbound packet type (SEC-16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bucket {
    Default,
    KeepAlive,
    Movement,
    Chat,
    Command,
    Interact,
    Inventory,
    Payload,
}

impl Bucket {
    /// Number of buckets.
    pub const COUNT: usize = 8;

    /// Dense index for per-connection bucket arrays.
    pub const fn index(self) -> usize {
        match self {
            Self::Default => 0,
            Self::KeepAlive => 1,
            Self::Movement => 2,
            Self::Chat => 3,
            Self::Command => 4,
            Self::Interact => 5,
            Self::Inventory => 6,
            Self::Payload => 7,
        }
    }
}

/// A packet type with its generated metadata.
pub trait Packet: Encode + Decode {
    /// Packet id in its state and direction (from the generated table).
    const ID: i32;
    /// Vanilla name without namespace.
    const NAME: &'static str;
    /// State the packet belongs to.
    const STATE: State;
    /// Direction.
    const DIRECTION: Direction;
    /// Rate-limit cost.
    const COST: u16;
    /// Rate-limit bucket.
    const BUCKET: Bucket;
}

/// A boxed packet keeps rare large packets out of the size of a packet set.
impl<T: Packet> Packet for Box<T> {
    const ID: i32 = T::ID;
    const NAME: &'static str = T::NAME;
    const STATE: State = T::STATE;
    const DIRECTION: Direction = T::DIRECTION;
    const COST: u16 = T::COST;
    const BUCKET: Bucket = T::BUCKET;
}
