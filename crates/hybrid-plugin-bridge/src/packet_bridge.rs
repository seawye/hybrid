//! The plugins' packet listeners in the network layer: the protocol facts the plugin host needs
//! ([`PacketProtocol`]) and the packet tap's way into the host ([`Bridge`]).

use std::sync::Arc;

use hybrid_abi::network as net;
use hybrid_abi::{Status, status};
use hybrid_plugin_host::{
    Around, PacketInterest, PacketProtocol, PacketStage, Peer, Verdict, WeakPluginHost,
};
use hybrid_protocol::tap::{self, Interceptor, Mask, PacketTap, Stage};
use hybrid_protocol::{Direction, State};

const STATES: [State; 5] = [
    State::Handshake,
    State::Status,
    State::Login,
    State::Configuration,
    State::Play,
];

#[inline]
fn state_of(state: u32) -> Option<State> {
    STATES.get(usize::try_from(state).ok()?).copied()
}

#[inline]
fn abi_state(state: State) -> u32 {
    match state {
        State::Handshake => net::packet_state::HANDSHAKE,
        State::Status => net::packet_state::STATUS,
        State::Login => net::packet_state::LOGIN,
        State::Configuration => net::packet_state::CONFIGURATION,
        State::Play => net::packet_state::PLAY,
    }
}

/// The packet names of a state and direction, by id.
fn names(state: State, direction: Direction) -> &'static [&'static str] {
    use hybrid_data::packets as p;
    match (state, direction) {
        (State::Handshake, Direction::Serverbound) => &p::handshake::serverbound::NAMES,
        (State::Handshake, Direction::Clientbound) => &[],
        (State::Status, Direction::Clientbound) => &p::status::clientbound::NAMES,
        (State::Status, Direction::Serverbound) => &p::status::serverbound::NAMES,
        (State::Login, Direction::Clientbound) => &p::login::clientbound::NAMES,
        (State::Login, Direction::Serverbound) => &p::login::serverbound::NAMES,
        (State::Configuration, Direction::Clientbound) => &p::configuration::clientbound::NAMES,
        (State::Configuration, Direction::Serverbound) => &p::configuration::serverbound::NAMES,
        (State::Play, Direction::Clientbound) => &p::play::clientbound::NAMES,
        (State::Play, Direction::Serverbound) => &p::play::serverbound::NAMES,
    }
}

/// Whether `body` starts with the id of a clientbound play packet and is not too long.
pub fn sendable(body: &[u8]) -> bool {
    body.len() <= net::network_limits::MAX_BODY as usize
        && tap::packet_id(body)
            .and_then(|id| usize::try_from(id).ok())
            .is_some_and(|id| id < names(State::Play, Direction::Clientbound).len())
}

/// Whether `body` is a serverbound play packet that decodes (the connection decodes it again
/// after the packet listeners).
pub fn receivable(body: &[u8]) -> bool {
    body.len() <= net::network_limits::MAX_BODY as usize
        && hybrid_protocol::sets::ServerboundPlay::decode(body).is_ok()
}

/// The protocol state and direction of ABI numbers.
fn state_direction(state: u32, direction: u32) -> Result<(State, Direction), (Status, String)> {
    let direction = match direction {
        net::packet_direction::CLIENTBOUND => Direction::Clientbound,
        net::packet_direction::SERVERBOUND => Direction::Serverbound,
        _ => return Err((status::INVALID_ARGUMENT, "no packet direction".into())),
    };
    let state = state_of(state).ok_or((status::INVALID_ARGUMENT, "no packet state".into()))?;
    Ok((state, direction))
}

/// The status of a failed conversion: a packet without a value form is unsupported.
fn value_error(e: hybrid_protocol::Error) -> (Status, String) {
    match e {
        hybrid_protocol::Error::UnknownPacket { .. } => {
            (status::UNSUPPORTED, "the packet has no value form".into())
        }
        e => (status::INVALID_ARGUMENT, e.to_string()),
    }
}

/// The protocol of this server, publishing the packets with listeners to its packet tap.
pub struct TapProtocol(pub Arc<PacketTap>);

impl PacketProtocol for TapProtocol {
    fn version(&self) -> i32 {
        hybrid_protocol::PROTOCOL_VERSION
    }

    fn names(&self, state: u32, direction: u32) -> &'static [&'static str] {
        let direction = match direction {
            net::packet_direction::CLIENTBOUND => Direction::Clientbound,
            net::packet_direction::SERVERBOUND => Direction::Serverbound,
            _ => return &[],
        };
        state_of(state).map_or(&[], |state| names(state, direction))
    }

    fn interest(&self, wanted: &[PacketInterest]) {
        let mut mask = Mask::default();
        for interest in wanted {
            let Some(protocol_state) = state_of(interest.state) else {
                continue;
            };
            let stage = match interest.stage {
                PacketStage::Broadcast => Stage::Broadcast,
                PacketStage::Receiver => Stage::Receiver,
                PacketStage::Serverbound => Stage::Serverbound,
            };
            match interest.id {
                Some(id) => mask.set(stage, protocol_state, id),
                None => mask.set_all(stage, protocol_state),
            }
        }
        self.0.store(&mask);
    }

    fn decode_value(
        &self,
        state: u32,
        direction: u32,
        body: &[u8],
    ) -> Result<hybrid_nbt::Compound, (Status, String)> {
        let (state, direction) = state_direction(state, direction)?;
        let names = &hybrid_protocol::item::InstalledRegistries;
        hybrid_protocol::value::decode_body(state, direction, body, names).map_err(value_error)
    }

    fn encode_value(
        &self,
        state: u32,
        direction: u32,
        id: i32,
        value: &hybrid_nbt::Compound,
    ) -> Result<Vec<u8>, (Status, String)> {
        let (state, direction) = state_direction(state, direction)?;
        let names = &hybrid_protocol::item::InstalledRegistries;
        hybrid_protocol::value::encode_body(state, direction, id, value, names).map_err(value_error)
    }
}

/// The tap's way into the plugin host.
pub struct Bridge(pub WeakPluginHost);

#[inline]
fn verdict(v: Verdict) -> tap::Verdict<Vec<u8>> {
    match v {
        Verdict::Pass => tap::Verdict::Pass,
        Verdict::Drop => tap::Verdict::Drop,
        Verdict::Replace(body) => tap::Verdict::Replace(body),
    }
}

#[inline]
fn peer(p: tap::Peer) -> Peer {
    Peer {
        connection: p.connection,
        player: p.player,
        address: p.address,
    }
}

impl Interceptor for Bridge {
    fn broadcast(&self, state: State, id: i32, body: &[u8]) -> tap::Verdict<Vec<u8>> {
        match self.0.upgrade() {
            Some(host) => verdict(host.packet_broadcast(abi_state(state), id, body)),
            None => tap::Verdict::Pass,
        }
    }

    fn clientbound(
        &self,
        p: tap::Peer,
        state: State,
        id: i32,
        body: &[u8],
    ) -> tap::Verdict<Vec<u8>> {
        self.clientbound_around(p, state, id, body, &mut tap::Around::default())
    }

    fn clientbound_around(
        &self,
        p: tap::Peer,
        state: State,
        id: i32,
        body: &[u8],
        around: &mut tap::Around,
    ) -> tap::Verdict<Vec<u8>> {
        let Some(host) = self.0.upgrade() else {
            return tap::Verdict::Pass;
        };
        let mut out = Around {
            before: std::mem::take(&mut around.before),
            after: std::mem::take(&mut around.after),
        };
        let v = host.packet_clientbound(peer(p), abi_state(state), id, body, &mut out);
        around.before = out.before;
        around.after = out.after;
        verdict(v)
    }

    fn serverbound(
        &self,
        p: tap::Peer,
        state: State,
        id: i32,
        body: &[u8],
    ) -> tap::Verdict<Vec<u8>> {
        match self.0.upgrade() {
            Some(host) => verdict(host.packet_serverbound(peer(p), abi_state(state), id, body)),
            None => tap::Verdict::Pass,
        }
    }
}
