//! Older client layouts: legacy play packets, player info, chat and teams.
#![allow(
    clippy::cast_possible_truncation,
    reason = "wire format conversion: values are clamped to the target type's range first"
)]

use super::{Cx, V1_21, V1_21_2, V1_21_4, V1_21_5, V26_1, V26_2, angle, json_slice, nbt_slice};
use crate::Result;
use crate::generated::Cb;
use crate::io;
use crate::legacy::{self, V1_20_2, V1_20_3, V1_20_5};
use hybrid_protocol::codec::{Reader, write_str, write_varint};

impl Cx<'_, '_> {
    /// The play packets that changed below 1.20.5 and that the shared code does not handle.
    /// `None`: not one of them.
    pub(super) fn legacy_play(
        &mut self,
        kind: Cb,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<Option<bool>> {
        let json = self.json();
        match kind {
            Cb::Login if self.at(V1_20_2) => {
                legacy::login_1_20_1(self.legacy, r, out, self.ctx)?;
            }
            Cb::Respawn if self.at(V1_20_2) => legacy::respawn_1_20_1(r, out)?,
            // `LEVEL_CHUNKS_LOAD_START` (13) came with 1.20.3.
            Cb::GameEvent if self.at(V1_20_3) => {
                let event = r.u8()?;
                if event == 13 {
                    return Ok(Some(false));
                }
                out.push(event);
                out.extend_from_slice(r.take_rest());
            }
            Cb::ForgetLevelChunk if self.at(V1_20_2) => {
                // A chunk position (z, x as one long) → x, z.
                let z = r.take(4)?;
                let x = r.take(4)?;
                out.extend_from_slice(x);
                out.extend_from_slice(z);
            }
            Cb::SetDisplayObjective if self.at(V1_20_2) => {
                out.push(u8::try_from(r.varint()?).unwrap_or(0));
                io::string(r, out)?;
            }
            Cb::TagQuery if self.at(V1_20_2) => {
                io::varint(r, out)?;
                legacy::nbt(r, out, true)?;
            }
            Cb::ServerData if self.at(V1_20_5) => {
                io::nbt(r, out)?;
                if io::boolean(r, out)? {
                    let n = io::len(r, 1 << 20, 1)?;
                    io::write_len(out, n);
                    io::bytes(r, out, n)?;
                }
                out.push(u8::from(self.legacy.secure_chat));
            }
            Cb::ServerData if json => {
                legacy::component(r, out, true)?;
                out.extend_from_slice(r.take_rest());
            }
            Cb::SystemChat
            | Cb::SetTitleText
            | Cb::SetSubtitleText
            | Cb::SetActionBarText
            | Cb::Disconnect
                if json =>
            {
                legacy::component(r, out, true)?;
                out.extend_from_slice(r.take_rest());
            }
            Cb::TabList if json => {
                legacy::component(r, out, true)?;
                legacy::component(r, out, true)?;
            }
            Cb::PlayerCombatKill if json => {
                io::varint(r, out)?;
                legacy::component(r, out, true)?;
            }
            Cb::BossEvent if json => legacy::boss_event_1_20_2(r, out)?,
            Cb::SetObjective if json => legacy::set_objective_1_20_2(r, out)?,
            Cb::SetScore if json => legacy::set_score_1_20_2(r, out)?,
            Cb::CommandSuggestions if json => legacy::suggestions_1_20_2(r, out)?,
            Cb::MapItemData if json => legacy::map_data_1_20_2(r, out)?,
            _ => return Ok(None),
        }
        Ok(Some(true))
    }

    /// `set_time`: game time and day time (with a negative day time for a stopped clock until
    /// 1.21.1, a tick flag from 1.21.2 on, world clocks from 26.1 on).
    pub(super) fn set_time(&mut self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<bool> {
        let game = r.i64()?;
        out.extend_from_slice(&game.to_be_bytes());
        let (day, ticking) = if self.next() >= V26_1 {
            if self.old() >= V26_1 {
                out.extend_from_slice(r.take_rest());
                return Ok(true);
            }
            // The overworld clock, else the first.
            let clocks = self.regs.dropped("minecraft:world_clock").unwrap_or(&[]);
            let n = io::len(r, 64, 7)?;
            let mut found = None;
            for _ in 0..n {
                let clock = r.varint()?;
                let ticks = r.varlong()?;
                r.skip(4)?;
                let rate = r.f32()?;
                let overworld = usize::try_from(clock)
                    .ok()
                    .and_then(|c| clocks.get(c))
                    .is_some_and(|c| c == "minecraft:overworld");
                if found.is_none() || overworld {
                    found = Some((ticks, rate > 0.0));
                }
            }
            match (found, *self.clock) {
                (Some((day, ticking)), _) => {
                    *self.clock = Some(super::DayClock { game, day, ticking });
                    (day, ticking)
                }
                // The time synchronisation of every second carries no clocks: the day time
                // follows from the last clock (an older client counts it on by the tick).
                (None, Some(c)) => {
                    let day = if c.ticking {
                        c.day.saturating_add(game.saturating_sub(c.game))
                    } else {
                        c.day
                    };
                    (day, c.ticking)
                }
                (None, None) => return Ok(false),
            }
        } else {
            let day = r.i64()?;
            let ticking = if self.next() >= V1_21_2 {
                r.u8()? != 0
            } else {
                day >= 0
            };
            (day, ticking)
        };
        if self.old() >= V1_21_2 {
            out.extend_from_slice(&day.to_be_bytes());
            out.push(u8::from(ticking));
        } else {
            let day = match (ticking, day) {
                (true, d) => d.saturating_abs(),
                (false, 0) => -1,
                (false, d) => d.saturating_abs().saturating_neg(),
            };
            out.extend_from_slice(&day.to_be_bytes());
        }
        Ok(true)
    }

    /// `player_info_update`: the actions the older version lacks (list order 1.21.2, hat
    /// 1.21.4) are left out of the set and the entries.
    pub(super) fn player_info(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        const LIST_ORDER: u8 = 1 << 6;
        const HAT: u8 = 1 << 7;
        let actions = r.u8()?;
        let mut drop = 0u8;
        if self.old() < V1_21_2 {
            drop |= LIST_ORDER;
        }
        if self.old() < V1_21_4 {
            drop |= HAT;
        }
        out.push(actions & !drop);
        let n = io::len(r, 4096, 16)?;
        io::write_len(out, n);
        for _ in 0..n {
            io::bytes(r, out, 16)?;
            for bit in 0..8u8 {
                if actions & (1 << bit) == 0 {
                    continue;
                }
                let mut sink = Vec::new();
                let o: &mut Vec<u8> = if drop & (1 << bit) != 0 {
                    &mut sink
                } else {
                    out
                };
                match bit {
                    // Add player: name, properties.
                    0 => {
                        io::string(r, o)?;
                        let p = io::len(r, 16, 2)?;
                        io::write_len(o, p);
                        for _ in 0..p {
                            io::string(r, o)?;
                            io::string(r, o)?;
                            if io::boolean(r, o)? {
                                io::string(r, o)?;
                            }
                        }
                    }
                    // Initialize chat: optional session (id, expiry, key, signature).
                    1 => {
                        if io::boolean(r, o)? {
                            io::bytes(r, o, 24)?;
                            for _ in 0..2 {
                                let len = io::len(r, 4096, 1)?;
                                io::write_len(o, len);
                                io::bytes(r, o, len)?;
                            }
                        }
                    }
                    // Game mode, latency, list order.
                    2 | 4 | 6 => {
                        io::varint(r, o)?;
                    }
                    // Listed, hat.
                    3 | 7 => io::bytes(r, o, 1)?,
                    // Display name.
                    _ => {
                        if io::boolean(r, o)? {
                            legacy::component(r, o, self.at(V1_20_3))?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// A chat type: a registry id until 1.20.5, a holder (id + 1, 0 inline) from 1.21 on.
    pub(super) fn chat_type(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<bool> {
        let raw = r.varint()?;
        let id = if self.next() >= V1_21 {
            if raw == 0 {
                return Ok(false);
            }
            raw.saturating_sub(1)
        } else {
            raw
        };
        let Some(old) = self.regs.older("minecraft:chat_type", id) else {
            return Ok(false);
        };
        write_varint(
            out,
            if self.old() >= V1_21 {
                old.saturating_add(1)
            } else {
                old
            },
        );
        Ok(true)
    }

    /// `teleport_entity` for a client before 1.21.2 (absolute position and angles, no relative
    /// flags): relative moves of all three axes become a `move_entity_pos(_rot)` when they are
    /// short enough, and only other relative teleports are left out.
    pub(super) fn teleport_entity(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<bool> {
        let entity = r.varint()?;
        let pos = [r.f64()?, r.f64()?, r.f64()?];
        r.skip(24)?;
        let rot = [r.f32()?, r.f32()?];
        let relatives = r.i32()?;
        let on_ground = r.u8()?;
        if relatives.trailing_zeros() >= 3 {
            write_varint(out, self.old_id(Cb::TeleportEntity)?);
            write_varint(out, entity);
            for c in pos {
                out.extend_from_slice(&c.to_be_bytes());
            }
            out.push(angle(rot[0]));
            out.push(angle(rot[1]));
            out.push(on_ground);
            return Ok(true);
        }
        let mut delta = [0i16; 3];
        for (d, c) in delta.iter_mut().zip(pos) {
            let scaled = (c * 4096.0).round();
            if relatives & 7 != 7 || !(-32768.0..=32767.0).contains(&scaled) {
                return Ok(false);
            }
            #[allow(clippy::as_conversions, reason = "in range, checked above")]
            let v = scaled as i16;
            *d = v;
        }
        let rotation = match relatives & 0x18 {
            0 => true,
            0x18 if rot == [0.0, 0.0] => false,
            _ => return Ok(false),
        };
        write_varint(
            out,
            self.old_id(if rotation {
                Cb::MoveEntityPosRot
            } else {
                Cb::MoveEntityPos
            })?,
        );
        write_varint(out, entity);
        for d in delta {
            out.extend_from_slice(&d.to_be_bytes());
        }
        if rotation {
            out.push(angle(rot[0]));
            out.push(angle(rot[1]));
        }
        out.push(on_ground);
        Ok(true)
    }

    /// `player_chat`: 1.21.5 added the global index in front; the chat type follows the
    /// synchronised registry.
    pub(super) fn player_chat(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<bool> {
        if self.at(V1_21_5) {
            r.varint()?;
        } else if self.next() >= V1_21_5 {
            io::varint(r, out)?;
        }
        io::bytes(r, out, 16)?;
        io::varint(r, out)?;
        if io::boolean(r, out)? {
            io::bytes(r, out, 256)?;
        }
        // Body: content, timestamp, salt, last seen (id + 1, signature if id is 0).
        io::string(r, out)?;
        io::bytes(r, out, 16)?;
        let n = io::len(r, 20, 1)?;
        io::write_len(out, n);
        for _ in 0..n {
            if io::varint(r, out)? == 0 {
                io::bytes(r, out, 256)?;
            }
        }
        if io::boolean(r, out)? {
            self.component(r, out)?;
        }
        // Filter mask: type, and a bit set for partially filtered.
        if io::varint(r, out)? == 2 {
            let longs = io::len(r, 1024, 8)?;
            io::write_len(out, longs);
            io::bytes(r, out, longs.saturating_mul(8))?;
        }
        if !self.chat_type(r, out)? {
            return Ok(false);
        }
        self.chat_names(r, out)?;
        Ok(true)
    }

    /// The sender name and optional target name of a chat type binding; their hover and click
    /// events change shape in 1.21.5.
    pub(super) fn chat_names(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        if !self.at(V1_21_5) && !self.json() {
            out.extend_from_slice(r.take_rest());
            return Ok(());
        }
        self.component(r, out)?;
        if io::boolean(r, out)? {
            self.component(r, out)?;
        }
        Ok(())
    }

    /// `set_player_team`: parameters changed in 1.21.5 (visibility and collision as enums
    /// instead of names) and 26.2 (new order, optional team colour).
    pub(super) fn team(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        const VISIBILITY: [&str; 4] = ["always", "never", "hideForOtherTeams", "hideForOwnTeam"];
        const COLLISION: [&str; 4] = ["always", "never", "pushOtherTeams", "pushOwnTeam"];
        io::string(r, out)?;
        let method = r.u8()?;
        out.push(method);
        // 0 create and 2 update carry parameters.
        if method == 0 || method == 2 {
            let (name, options, visibility, collision, color, prefix, suffix);
            let mut nr = Vec::new();
            if self.next() >= V26_2 {
                name = nbt_slice(r)?;
                prefix = nbt_slice(r)?;
                suffix = nbt_slice(r)?;
                visibility = Some(r.varint()?);
                collision = Some(r.varint()?);
                color = if r.u8()? != 0 { r.varint()? } else { 21 };
                options = r.u8()?;
            } else {
                name = nbt_slice(r)?;
                options = r.u8()?;
                if self.next() >= V1_21_5 {
                    visibility = Some(r.varint()?);
                    collision = Some(r.varint()?);
                } else {
                    io::string(r, &mut nr)?;
                    io::string(r, &mut nr)?;
                    visibility = None;
                    collision = None;
                }
                color = r.varint()?;
                prefix = nbt_slice(r)?;
                suffix = nbt_slice(r)?;
            }
            let enum_name = |names: &[&'static str; 4], v: i32| {
                usize::try_from(v)
                    .ok()
                    .and_then(|i| names.get(i))
                    .copied()
                    .unwrap_or("always")
            };
            // Text as JSON before 1.20.3.
            let texts = if self.json() {
                [json_slice(name)?, json_slice(prefix)?, json_slice(suffix)?]
            } else {
                [name.to_vec(), prefix.to_vec(), suffix.to_vec()]
            };
            let [name, prefix, suffix] = &texts;
            out.extend_from_slice(name);
            if self.old() >= V26_2 {
                out.extend_from_slice(prefix);
                out.extend_from_slice(suffix);
                write_varint(out, visibility.unwrap_or(0));
                write_varint(out, collision.unwrap_or(0));
                if (0..16).contains(&color) {
                    out.push(1);
                    write_varint(out, color);
                } else {
                    out.push(0);
                }
                out.push(options);
            } else {
                out.push(options);
                match (visibility, collision) {
                    (Some(v), Some(c)) if self.old() >= V1_21_5 => {
                        write_varint(out, v);
                        write_varint(out, c);
                    }
                    (Some(v), Some(c)) => {
                        write_str(out, enum_name(&VISIBILITY, v));
                        write_str(out, enum_name(&COLLISION, c));
                    }
                    _ => out.extend_from_slice(&nr),
                }
                write_varint(out, color);
                out.extend_from_slice(prefix);
                out.extend_from_slice(suffix);
            }
        }
        out.extend_from_slice(r.take_rest());
        Ok(())
    }
}
