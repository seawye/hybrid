//! The Axiom client mod of scripted bots (`--log-chat`): `!axiom` makes the bot answer the
//! handshake of the server's Axiom plugin as the mod does, after which the plugin takes its other
//! packets (`!payload axiom:<channel> <hex>`); `!axiom report` prints the channels the plugin
//! used since then, `!axiom log` every message it sends from then on, with its data in hex. The
//! plugin's answers are `axiom` lines of the chat log. `!noclip` moves the bot like the mod's No
//! Clip: through blocks, without a collision of its own.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use hybrid_protocol::codec::write_varint;
use hybrid_protocol::packets::play::serverbound::{
    CustomPayload, MoveFlags, MovePlayerPos, PlayerAbilitiesServerbound,
};
use hybrid_protocol::types::{Identifier, RawBytes};

use crate::bot::{BotResult, Conn};

/// The version of Axiom's plugin messages (`AxiomConstants.API_VERSION`).
const API_VERSION: i32 = 10;
/// `flying` in the abilities a client sends.
const FLYING: u8 = 2;
/// Blocks per tick of a `!noclip` without a speed: creative flight.
const FLY_SPEED: f64 = 0.5;

/// The Axiom client of one bot.
#[derive(Default)]
pub(crate) struct Axiom {
    /// `!axiom` was said: only then the bot is a client with the mod.
    wanted: bool,
    /// The handshake id of the server's `axiom:hello` the bot did not answer yet.
    hello: Option<[u8; 8]>,
    channels: BTreeSet<String>,
    /// `!axiom log` was said: every message of the plugin is printed.
    logs: bool,
    flying: bool,
    flight: Option<Flight>,
}

/// A running `!noclip`: the step of each tick and the ticks left.
struct Flight {
    step: [f64; 3],
    ticks: u32,
}

impl Axiom {
    /// `!axiom [report | log]`.
    pub(crate) fn command(&mut self, what: &str, name: &str, conn: &mut Conn) -> BotResult<()> {
        if what == "report" {
            let channels: Vec<&str> = self.channels.iter().map(String::as_str).collect();
            log(name, &format!("channels {}", channels.join(" ")));
            return Ok(());
        }
        self.logs |= what == "log";
        self.wanted = true;
        self.answer(conn)
    }

    /// A plugin message of the server on an `axiom:` channel.
    pub(crate) fn payload(
        &mut self,
        name: &str,
        conn: &mut Conn,
        channel: &str,
        data: &[u8],
    ) -> BotResult<()> {
        if self.logs && channel != "hello" {
            let hex = data.iter().fold(String::new(), |mut hex, b| {
                let _ = write!(hex, "{b:02x}");
                hex
            });
            log(name, &format!("received {channel} {hex}"));
        }
        match channel {
            "hello" => {
                self.hello = data.get(..8).and_then(|id| id.try_into().ok());
                return self.answer(conn);
            }
            "enable" if self.wanted => log(
                name,
                if data.first() == Some(&1) {
                    "enabled"
                } else {
                    "disabled"
                },
            ),
            "goodbye" if self.wanted => {
                // The reason, after its length.
                let text = String::from_utf8_lossy(data.get(1..).unwrap_or_default());
                log(name, &format!("goodbye {text}"));
            }
            _ => {}
        }
        if self.wanted {
            self.channels.insert(channel.to_owned());
        }
        Ok(())
    }

    /// Answers the server's `axiom:hello` once the bot has the mod.
    fn answer(&mut self, conn: &mut Conn) -> BotResult<()> {
        if !self.wanted {
            return Ok(());
        }
        let Some(id) = self.hello.take() else {
            return Ok(());
        };
        let mut data = Vec::new();
        write_varint(&mut data, API_VERSION);
        write_varint(&mut data, hybrid_data::version::DATA_VERSION);
        write_varint(&mut data, hybrid_protocol::PROTOCOL_VERSION);
        data.extend_from_slice(&id);
        conn.queue(&CustomPayload {
            channel: Identifier::new("axiom:hello").map_err(|e| format!("{e:?}"))?,
            data: RawBytes(data),
        })
    }

    /// `!fly` and `!unfly`: the player starts or stops flying (a double jump in creative mode).
    pub(crate) fn fly(&mut self, flying: bool, conn: &mut Conn) -> BotResult<()> {
        self.flying = flying;
        conn.queue(&PlayerAbilitiesServerbound {
            flags: if flying { FLYING } else { 0 },
        })
    }

    /// `!noclip <dx> <dy> <dz> [blocks per tick]`: as many ticks towards there as the way
    /// takes without a setback. A bot the server sets back goes on from there, like a client
    /// whose key stays pressed.
    pub(crate) fn no_clip(&mut self, args: &str) {
        let n: Vec<f64> = args
            .split_whitespace()
            .filter_map(|w| w.parse().ok())
            .collect();
        let [dx, dy, dz, ref speed @ ..] = n[..] else {
            return;
        };
        let way = dx.hypot(dy).hypot(dz);
        let ticks = (way / speed.first().unwrap_or(&FLY_SPEED)).ceil().max(1.0);
        self.flight = Some(Flight {
            step: [dx / ticks, dy / ticks, dz / ticks],
            ticks: ticks as u32,
        });
    }

    /// One tick of a running `!noclip`: moves the bot and queues the move; `false` when none runs.
    pub(crate) fn step(
        &mut self,
        conn: &mut Conn,
        (x, y, z): (&mut f64, &mut f64, &mut f64),
    ) -> BotResult<bool> {
        let Some(flight) = &mut self.flight else {
            return Ok(false);
        };
        *x += flight.step[0];
        *y += flight.step[1];
        *z += flight.step[2];
        flight.ticks = flight.ticks.saturating_sub(1);
        if flight.ticks == 0 {
            self.flight = None;
        }
        conn.queue(&MovePlayerPos {
            x: *x,
            y: *y,
            z: *z,
            flags: MoveFlags {
                on_ground: !self.flying,
                horizontal_collision: false,
            },
        })?;
        Ok(true)
    }
}

/// An `axiom` line of the chat log.
fn log(name: &str, text: &str) {
    let json = serde_json::Value::from(text).to_string();
    crate::control::log_text(name, "axiom", &json, None);
}
