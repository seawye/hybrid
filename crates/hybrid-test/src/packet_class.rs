//! Packet classes of the client stream (`"client_classes"`): the packets of one kind of
//! gesture every scenario player got, byte for byte and in the order sent, compared without
//! the rest of the stream.
//!
//! A full packet-exact comparison (`"client_packets"`, [`crate::packet_stream`]) shows every
//! known stream difference (chunk batching, tracking; `scenarios/packet-divergences`), so it
//! cannot run on recorded sessions without turning each of them red. A class picks the packets
//! that answer one gesture, which then must match Vanilla's exactly: session replays
//! ([`crate::session`]) compare the classes of [`crate::session::REPLAY_CLASSES`], and more
//! classes go in there as the known differences of their packets are fixed.
//!
//! Classes:
//! - `dig`: what a player's digging makes the server send: `block_changed_ack`, and at the
//!   blocks the scenario players dig at (the positions of their `player_action` packets with a
//!   dig action and of their `attack` actions) `block_destruction`, `block_update` and the
//!   level events 2001 (block broken), 2019 and 2020 (dig particles and sounds).
//! - `death`: the death messages: `player_combat_kill` (the death screen) and every
//!   `system_chat` (the message to all players).
//!
//! Both recorders hand the class packets over per player and tick (the Java recorder as
//! `"classes":{"<player>":["<id + body hex>", ...]}`, the scenario world from its players'
//! connections), as lines `<player> <packet>:<id + body hex>` in `classes` of the frame
//! ([`Streams`]); the tick a player joins in is left out (its join differs by harness, see
//! [`crate::packet_stream`]). [`Classes::retain`] then keeps the lines of the scenario's
//! classes and puts the block updates of a tick in chunk order, as Vanilla broadcasts the
//! changed chunks in identity hash order. [`crate::trace::Trace::diff`] compares them per
//! frame, in order.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use hybrid_base::BlockPos;
use hybrid_protocol::codec::Reader;
use hybrid_protocol::ids::play::clientbound as ids;

use crate::scenario::Op;

/// A class of packets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    /// What digging makes the server send (see the module documentation).
    Dig,
    /// The death messages (see the module documentation).
    Death,
}

impl Class {
    /// Every class.
    pub const ALL: [Class; 2] = [Class::Dig, Class::Death];

    /// The class's name in a scenario.
    pub fn name(self) -> &'static str {
        match self {
            Class::Dig => "dig",
            Class::Death => "death",
        }
    }

    /// The class named `name`.
    pub fn parse(name: &str) -> Result<Class, String> {
        Class::ALL
            .into_iter()
            .find(|c| c.name() == name)
            .ok_or_else(|| {
                let names: Vec<&str> = Class::ALL.iter().map(|c| c.name()).collect();
                format!("unknown client class `{name}`: one of {}", names.join(", "))
            })
    }

    /// The clientbound packets the class picks from (the Java recorder records the same
    /// ones, `ScenarioEntities.CLASS_PACKETS`).
    fn packets(self) -> &'static [i32] {
        match self {
            Class::Dig => &[
                ids::BLOCK_CHANGED_ACK,
                ids::BLOCK_DESTRUCTION,
                ids::BLOCK_UPDATE,
                ids::LEVEL_EVENT,
            ],
            Class::Death => &[ids::PLAYER_COMBAT_KILL, ids::SYSTEM_CHAT],
        }
    }
}

/// `LevelEvent` ids of the dig class: block broken, dig particles, dig particles and sound.
const DIG_EVENTS: [i32; 3] = [2001, 2019, 2020];

/// The dig actions of `ServerboundPlayerActionPacket.Action`: start, abort, stop and the
/// change of the dug face.
const DIG_ACTIONS: std::ops::RangeInclusive<i32> = 0..=3;

/// The classes a scenario compares, with what they need to know of its actions.
#[derive(Clone, Debug, Default)]
pub struct Classes {
    classes: BTreeSet<Class>,
    /// The blocks the scenario players dig at.
    dug: HashSet<(i32, i32, i32)>,
}

impl Classes {
    /// The classes named in `names` of a scenario with the actions `actions`.
    pub fn of(names: &[String], actions: &[Op]) -> Result<Classes, String> {
        let classes = names
            .iter()
            .map(|n| Class::parse(n))
            .collect::<Result<BTreeSet<_>, _>>()?;
        let mut dug = HashSet::new();
        if classes.contains(&Class::Dig) {
            for op in actions {
                if let Some(u) = op.player_use.as_ref().filter(|u| u.attack) {
                    dug.insert((u.pos.x, u.pos.y, u.pos.z));
                }
                if let Some(p) = op.packet.as_ref().filter(|p| p.packet == "player_action")
                    && let Some(pos) = dig_action_pos(&p.data)
                {
                    dug.insert(pos);
                }
            }
        }
        Ok(Classes { classes, dug })
    }

    /// Whether the scenario compares no class.
    pub fn is_empty(&self) -> bool {
        self.classes.is_empty()
    }

    /// Whether a clientbound packet (id and body) is one a class picks from.
    pub fn records(&self, packet: &[u8]) -> bool {
        let mut r = Reader::new(packet);
        r.varint()
            .is_ok_and(|id| self.classes.iter().any(|c| c.packets().contains(&id)))
    }

    /// Keeps the lines of the frames' `classes` that belong to a class of the scenario and puts
    /// each player's block updates of a tick in chunk order.
    pub fn retain(&self, trace: &mut crate::trace::Trace) {
        for frame in &mut trace.frames {
            self.retain_lines(&mut frame.classes);
        }
    }

    /// [`Classes::retain`] for the `classes` lines of one frame.
    pub fn retain_lines(&self, lines: &mut Vec<String>) {
        lines.retain(|line| self.keeps(line));
        sort_block_updates(lines);
    }

    /// Whether the line `<player> <packet>:<hex>` belongs to a class of the scenario.
    fn keeps(&self, line: &str) -> bool {
        let Some(bytes) = line
            .split_once(':')
            .and_then(|(_, hex)| crate::trace::unhex(hex))
        else {
            return false;
        };
        let mut r = Reader::new(&bytes);
        let Ok(id) = r.varint() else {
            return false;
        };
        self.classes.iter().any(|class| match class {
            Class::Dig => match id {
                ids::BLOCK_CHANGED_ACK => true,
                ids::BLOCK_DESTRUCTION => r.varint().is_ok() && self.dug_at(&mut r),
                ids::BLOCK_UPDATE => self.dug_at(&mut r),
                ids::LEVEL_EVENT => {
                    r.array::<4>()
                        .is_ok_and(|t| DIG_EVENTS.contains(&i32::from_be_bytes(t)))
                        && self.dug_at(&mut r)
                }
                _ => false,
            },
            Class::Death => class.packets().contains(&id),
        })
    }

    /// Whether the block position next in `r` is one the players dig at.
    fn dug_at(&self, r: &mut Reader<'_>) -> bool {
        r.array::<8>()
            .is_ok_and(|b| self.dug.contains(&block_pos(i64::from_be_bytes(b))))
    }
}

/// The block of a `player_action` body (without id) with a dig action.
fn dig_action_pos(body: &[u8]) -> Option<(i32, i32, i32)> {
    let mut r = Reader::new(body);
    let action = r.varint().ok()?;
    if !DIG_ACTIONS.contains(&action) {
        return None;
    }
    Some(block_pos(i64::from_be_bytes(r.array::<8>().ok()?)))
}

/// `BlockPos.of(long)`.
fn block_pos(long: i64) -> (i32, i32, i32) {
    let BlockPos { x, y, z } = BlockPos::from_long(long);
    (x, y, z)
}

/// Each player's runs of consecutive `block_update` lines in chunk order (each chunk's in the
/// order sent): Vanilla broadcasts the changed chunks of a tick in identity hash order.
fn sort_block_updates(lines: &mut [String]) {
    let chunk = |line: &str| {
        let bytes = line
            .split_once(':')
            .and_then(|(_, hex)| crate::trace::unhex(hex))?;
        let mut r = Reader::new(&bytes);
        r.varint().ok()?;
        let (x, _, z) = block_pos(i64::from_be_bytes(r.array::<8>().ok()?));
        Some((x >> 4, z >> 4))
    };
    let is_update = |line: &str| {
        line.split_once(' ')
            .is_some_and(|(_, l)| l.starts_with("block_update:"))
    };
    let player = |line: &str| line.split_once(' ').map(|(p, _)| p.to_owned());
    let mut i = 0;
    while i < lines.len() {
        let start = i;
        while i < lines.len() && is_update(&lines[i]) && player(&lines[i]) == player(&lines[start])
        {
            i += 1;
        }
        if i == start {
            i += 1;
            continue;
        }
        let mut by_chunk: BTreeMap<Option<(i32, i32)>, Vec<String>> = BTreeMap::new();
        for line in &lines[start..i] {
            by_chunk.entry(chunk(line)).or_default().push(line.clone());
        }
        for (slot, line) in lines[start..i]
            .iter_mut()
            .zip(by_chunk.into_values().flatten())
        {
            *slot = line;
        }
    }
}

/// The class packets of the scenario players, frame by frame.
#[derive(Clone, Debug, Default)]
pub struct Streams {
    /// The players whose join tick is behind them.
    joined: HashSet<String>,
}

impl Streams {
    /// The lines of one tick from every player's class packets (id and body), by player name,
    /// each player's in the order sent; nothing of a player's first tick.
    pub fn frame<'a>(
        &mut self,
        players: impl IntoIterator<Item = (&'a str, Vec<&'a [u8]>)>,
    ) -> Vec<String> {
        let players: BTreeMap<&str, Vec<&[u8]>> = players.into_iter().collect();
        let mut out = Vec::new();
        for (name, packets) in players {
            if self.joined.insert(name.to_owned()) {
                continue;
            }
            for p in packets {
                out.push(format!("{name} {}", crate::packet_stream::line(p)));
            }
        }
        out
    }
}
