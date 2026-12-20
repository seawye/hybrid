//! Step 26.4 (protocol 778) ↔ 26.4.1 (protocol 779).
//!
//! Both versions have the same packets, registries, block states, entity data and item
//! components (the generated tables of [`crate::generated::v26_4`] keep every id). 26.4.1 names
//! itself in `select_known_packs` and sends the rules of `set_game_rule` as `minecraft:game_rule`
//! registry ids instead of their keys, with at most 256 entries and values of at most 64
//! characters; everything else passes unchanged.
//!
//! Login: a 26.4 client already has the key exchange login of 26.4.1; the server runs it with
//! the client's protocol number ([`crate::Version::has_key_exchange`]).

use crate::chain::{ClientboundStep, Ctx, ServerboundStep};
use crate::generated::v26_4 as g;
use crate::table::PacketTable;
use crate::{Result, State, common, io};
use g::new_configuration_clientbound as ncc;
use g::old_configuration_serverbound as ocs;
use g::old_play_serverbound as ops;
use hybrid_protocol::Error;
use hybrid_protocol::codec::{Reader, write_str, write_varint};

/// The most entries of 26.4.1's `set_game_rule` (`ByteBufCodecs.list(256)`).
const MAX_GAME_RULES: usize = 256;
/// The longest value of a 26.4.1 `set_game_rule` entry (`stringUtf8(64)`).
const MAX_GAME_RULE_VALUE: usize = 64;

/// Opens both halves of the step for one connection.
pub(crate) fn open() -> (Box<dyn ClientboundStep>, Box<dyn ServerboundStep>) {
    (Box::new(Clientbound), Box::new(Serverbound))
}

/// The packet table of a state and direction; `None` before login.
fn packets(state: State, clientbound: bool) -> Option<&'static PacketTable> {
    Some(match (state, clientbound) {
        (State::Login, true) => &g::LOGIN_CLIENTBOUND,
        (State::Login, false) => &g::LOGIN_SERVERBOUND,
        (State::Configuration, true) => &g::CONFIGURATION_CLIENTBOUND,
        (State::Configuration, false) => &g::CONFIGURATION_SERVERBOUND,
        (State::Play, true) => &g::PLAY_CLIENTBOUND,
        (State::Play, false) => &g::PLAY_SERVERBOUND,
        (State::Handshake | State::Status, _) => return None,
    })
}

#[derive(Debug)]
struct Clientbound;

impl ClientboundStep for Clientbound {
    fn translate(
        &mut self,
        state: State,
        body: &[u8],
        out: &mut Vec<u8>,
        _ctx: &Ctx<'_>,
    ) -> Result<bool> {
        let Some(table) = packets(state, true) else {
            out.extend_from_slice(body);
            return Ok(true);
        };
        let mut r = Reader::new(body);
        let id = r.varint()?;
        let Some(old_id) = table.older(id) else {
            // A packet the older version does not have.
            return Ok(false);
        };
        write_varint(out, old_id);
        if state == State::Configuration && id == ncc::SELECT_KNOWN_PACKS {
            common::known_packs(&mut r, out, g::NEXT_PROTOCOL, g::PROTOCOL)?;
        } else {
            out.extend_from_slice(r.take_rest());
        }
        Ok(true)
    }

    fn stateless(&self, state: State, _id: i32) -> bool {
        state == State::Play
    }

    fn entity_type_older(&self, new: i32) -> Option<i32> {
        g::TABLES.older("minecraft:entity_type", new)
    }
}

#[derive(Debug)]
struct Serverbound;

impl ServerboundStep for Serverbound {
    fn translate(
        &mut self,
        state: State,
        body: &[u8],
        out: &mut Vec<u8>,
        _extra: &mut Vec<Vec<u8>>,
    ) -> Result<bool> {
        let Some(table) = packets(state, false) else {
            out.extend_from_slice(body);
            return Ok(true);
        };
        let mut r = Reader::new(body);
        let id = r.varint()?;
        let new_id = table
            .newer(id)
            .ok_or(Error::Invalid("packet unknown to the server's version"))?;
        write_varint(out, new_id);
        match state {
            State::Configuration if id == ocs::SELECT_KNOWN_PACKS => {
                common::known_packs(&mut r, out, g::PROTOCOL, g::NEXT_PROTOCOL)?;
            }
            State::Play if id == ops::SET_GAME_RULE => {
                set_game_rule(&mut r, out)?;
                r.finish(id)?;
            }
            _ => out.extend_from_slice(r.take_rest()),
        }
        Ok(true)
    }
}

/// `set_game_rule`: 26.4 sends each rule as its key (`ResourceKey.streamCodec`), 26.4.1 as its
/// registry id. Keys that name no rule are left out, as 26.4's `handleSetGameRule` skips them;
/// values longer than 26.4.1 allows are left out too (no rule value is that long).
fn set_game_rule(r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    let n = io::len(r, MAX_GAME_RULES, 2)?;
    let mut body = Vec::new();
    let mut count = 0usize;
    for _ in 0..n {
        let key = r.string(io::MAX_STRING)?;
        let value = r.string(io::MAX_STRING)?;
        // `Identifier.parse`: a malformed key fails the packet.
        let key = hybrid_protocol::types::Identifier::new(key)?;
        let Some(rule) = hybrid_data::registry::GAME_RULE.id(key.as_str()) else {
            continue;
        };
        if value.encode_utf16().count() > MAX_GAME_RULE_VALUE {
            continue;
        }
        write_varint(&mut body, i32::from(rule));
        write_str(&mut body, value);
        count = count.saturating_add(1);
    }
    io::write_len(out, count);
    out.extend_from_slice(&body);
    Ok(())
}
