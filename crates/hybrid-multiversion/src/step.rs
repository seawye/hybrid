//! The step code shared by every step below the newest one (1.20 … 26.1 ↔ their successor);
//! the formats before 1.20.5 that need more than a few lines are in [`crate::legacy`].
//!
//! Ids come from the step's generated [`Tables`]. The wire formats are this module's knowledge:
//! each packet whose format changed somewhere between 1.20 and 26.2 is read in the format of
//! the step's newer version and written in the format of its older version (the `V*` protocol
//! numbers mark where a format changed). Packets that only carry registry ids get them
//! rewritten; everything else only gets its packet id rewritten. Packets whose Java shape
//! changed in the step ([`Tables::changed`]) and that are not handled here are dropped rather
//! than sent in a form the client cannot read.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "wire format conversion: values are clamped to the target type's range first"
)]

use std::sync::{Arc, Mutex, PoisonError};

use crate::chain::{ClientboundStep, Ctx, ServerboundStep};
use crate::chunk::{self, Kind};
use crate::common::{self, Registries};
use crate::generated::{Cb, Sb};
use crate::io;
use crate::legacy::{self, V1_20_2, V1_20_3, V1_20_5};
use crate::portable::Items;
use crate::recipe::{self, OldBook};
use crate::table::{PacketTable, Tables};
use crate::{Result, State};
use hybrid_protocol::Error;
use hybrid_protocol::codec::{Reader, write_varint};

mod entity;
mod older;
mod play;

/// 1.21 (enchantments, paintings and chat types synchronised; attribute modifiers by id).
pub(crate) const V1_21: i32 = 767;
/// 1.21.2 (container ids as VarInt, new player positions and input, recipe book, sea level).
pub(crate) const V1_21_2: i32 = 768;
/// 1.21.4 (particles always shown, held slot as VarInt, player loaded, model data lists).
pub(crate) const V1_21_4: i32 = 769;
/// 1.21.5 (hashed stacks, heightmap lists, palettes without length, team enums, chat index).
pub(crate) const V1_21_5: i32 = 770;
/// 1.21.6 (difficulty as VarInt, shift through player input only).
pub(crate) const V1_21_6: i32 = 771;
/// 1.21.9 (velocities as `LpVec3`, respawn data, explosion particles).
pub(crate) const V1_21_9: i32 = 773;
/// 26.1 (fluid counts in sections, world clocks, attack packet, item templates).
pub(crate) const V26_1: i32 = 775;
/// 26.2 (online mode, session id, team colours).
pub(crate) const V26_2: i32 = 776;
/// 26.3 (pot decorations as stack templates).
pub(crate) const V26_3: i32 = 777;
/// 26.4 (optional equip and consume sounds, lines of a tooltip).
pub(crate) const V26_4: i32 = 778;

/// Longest JSON text component a client before 1.20.3 reads (`Component.Serializer`).
pub(crate) const JSON_TEXT_MAX: usize = 262_144;

/// Teleport id of the teleports a step makes up for rotations (`player_rotation` before 1.21.2,
/// relative ones before 1.21.9). Vanilla counts its ids up from 0, so this one is never the
/// server's; the client's acceptance of it is not passed on.
const SYNTHETIC_TELEPORT: i32 = -0x564c;

/// The steps between the version of protocol `protocol` and the newest one, oldest first.
fn steps_above(protocol: i32) -> impl DoubleEndedIterator<Item = &'static Tables> {
    use crate::generated::{v26_2, v26_3, v26_4};
    crate::LEGACY_STEPS
        .iter()
        .chain(crate::STEPS)
        .copied()
        .chain([&v26_2::TABLES, &v26_3::TABLES, &v26_4::TABLES])
        .filter(move |t| t.protocol >= protocol)
}

/// The id of the newest version's item `name` in the version of protocol `protocol`, through
/// every step's item table.
pub(crate) fn newest_item_to(protocol: i32, name: &str) -> Option<i32> {
    let mut id = i32::from(hybrid_data::registry::ITEM.id(name)?);
    for t in steps_above(protocol).rev() {
        id = t.older("minecraft:item", id)?;
    }
    Some(id)
}

/// The name entry `name` of static registry `registry` (or what stands in for it) has in the
/// version of protocol `protocol`.
pub(crate) fn name_in(registry: &str, protocol: i32, name: &str) -> Option<&'static str> {
    let newest = hybrid_data::registry::Registry::by_name(registry)?;
    let mut id = i32::from(newest.id(name)?);
    for t in steps_above(protocol).rev() {
        id = t.older(registry, id)?;
    }
    // Up again until a step whose newer version lacks the name: it is the name since.
    for t in steps_above(protocol) {
        if let Some(name) = t.old_only_name(registry, id) {
            return Some(name);
        }
        id = t.newer(registry, id)?;
    }
    newest.name(u16::try_from(id).ok()?)
}

/// The enchantments the version of protocol `protocol` has built in.
pub(crate) fn old_enchantments(protocol: i32) -> &'static [&'static str] {
    steps_above(protocol)
        .next()
        .and_then(|t| {
            let mut lists = t.synchronized.iter();
            lists.find(|(registry, _)| *registry == "minecraft:enchantment")
        })
        .map_or(&[], |(_, names)| names)
}

/// The newest version's id of entry `id` of static registry `registry` in the numbering of the
/// version of protocol `protocol`.
pub(crate) fn to_newest(registry: &str, protocol: i32, id: i32) -> Option<u16> {
    let mut id = id;
    for t in steps_above(protocol) {
        id = t.newer(registry, id)?;
    }
    u16::try_from(id).ok()
}

/// Opens both halves of a step for one connection.
pub(crate) fn open(t: &'static Tables) -> (Box<dyn ClientboundStep>, Box<dyn ServerboundStep>) {
    let shared = Arc::new(Mutex::new(Registries::default()));
    (
        Box::new(Clientbound {
            t,
            regs: Arc::clone(&shared),
            book: OldBook::default(),
            legacy: legacy::State1::default(),
            clock: None,
        }),
        Box::new(Serverbound {
            t,
            regs: shared,
            rot: [0.0; 2],
            input: 0,
            interact_at: None,
        }),
    )
}

fn packets(t: &Tables, state: State, clientbound: bool) -> Option<&'static PacketTable> {
    let i: usize = match state {
        State::Login => 0,
        State::Configuration => 2,
        State::Play => 4,
        State::Handshake | State::Status => return None,
    };
    t.packets
        .get(i.saturating_add(usize::from(!clientbound)))
        .copied()
}

fn changed(t: &Tables, state: State, clientbound: bool) -> &'static [i32] {
    let i: usize = match state {
        State::Login => 0,
        State::Configuration => 2,
        State::Play => 4,
        State::Handshake | State::Status => return &[],
    };
    t.changed
        .get(i.saturating_add(usize::from(!clientbound)))
        .copied()
        .unwrap_or(&[])
}

/// Block state sizes of both versions.
fn block_kind(t: &Tables) -> Kind {
    Kind {
        entries: 4096,
        max_indirect: 8,
        global_new: chunk::global_bits(t.block_state.to_old.len()),
        global_old: chunk::global_bits(t.block_state.to_new.len()),
    }
}

#[derive(Debug)]
struct Clientbound {
    t: &'static Tables,
    /// Shared with the serverbound half (creative items name synchronised entries).
    regs: Arc<Mutex<Registries>>,
    /// The recipes of a client before 1.21.2 (step 1.21.1 ↔ 1.21.2 only).
    book: OldBook,
    /// What the steps below 1.20.5 keep.
    legacy: legacy::State1,
    /// The day clock of the last `set_time` that had one (steps from 26.1 to older).
    clock: Option<DayClock>,
}

impl Clientbound {
    /// The recipe unlocks waiting in the book of a client before 1.21.2: the old
    /// `update_recipes` with every recipe, then the `recipe` packets that unlock the new ones.
    fn unlocks(&mut self) -> Result<Vec<Vec<u8>>> {
        let old = |kind| {
            self.t
                .old_clientbound(State::Play, kind)
                .ok_or(Error::Invalid("packet the older version lacks"))
        };
        let (update_id, recipe_id) = (old(Cb::UpdateRecipes)?, old(Cb::Recipe)?);
        let mut update = Vec::new();
        write_varint(&mut update, update_id);
        let bodies = self.book.flush(&mut update);
        let mut packets = Vec::with_capacity(bodies.len().saturating_add(1));
        packets.push(update);
        for body in bodies {
            let mut unlock = Vec::with_capacity(body.len().saturating_add(1));
            write_varint(&mut unlock, recipe_id);
            unlock.extend_from_slice(&body);
            packets.push(unlock);
        }
        Ok(packets)
    }
}

/// The overworld's day time as of a game time (`set_time` with world clocks, 26.1 and later).
#[derive(Debug, Clone, Copy)]
struct DayClock {
    game: i64,
    day: i64,
    ticking: bool,
}

impl ClientboundStep for Clientbound {
    fn translate(
        &mut self,
        state: State,
        body: &[u8],
        out: &mut Vec<u8>,
        ctx: &Ctx<'_>,
    ) -> Result<bool> {
        let t = self.t;
        let Some(table) = packets(t, state, true) else {
            out.extend_from_slice(body);
            return Ok(true);
        };
        let mut r = Reader::new(body);
        let id = r.varint()?;
        // Unlocks waiting for the end of the tick go before the packets they must precede.
        let unlocks = if state == State::Play
            && self.book.dirty()
            && matches!(
                t.clientbound(state, id),
                Some(
                    Cb::UpdateRecipes
                        | Cb::RecipeBookRemove
                        | Cb::RecipeBookSettings
                        | Cb::PlaceGhostRecipe
                        | Cb::StartConfiguration
                )
            ) {
            Some(self.unlocks()?)
        } else {
            None
        };
        let mut regs = self.regs.lock().unwrap_or_else(PoisonError::into_inner);
        let mut c = Cx {
            t,
            regs: &mut regs,
            ctx,
            state,
            book: &mut self.book,
            legacy: &mut self.legacy,
            clock: &mut self.clock,
        };
        if state == State::Login {
            let Some(old) = table.older(id) else {
                return Ok(false);
            };
            write_varint(out, old);
            return c.login(id, &mut r, out);
        }
        let kind = t
            .clientbound(state, id)
            .ok_or(Error::Invalid("packet id"))?;
        if state == State::Configuration {
            // A client before 1.20.2 has no configuration phase.
            if c.at(V1_20_2) {
                return legacy::configuration_1_20_1(t, c.legacy, c.regs, kind, &mut r, out, ctx);
            }
            if c.at(V1_20_5) {
                if let Some(keep) = legacy::configuration_1_20_4(t, c.legacy, kind, &mut r, ctx)? {
                    return Ok(keep);
                }
                // The registries collected so far go first, in one codec.
                if let Some(codec) = legacy::registry_codec(t, c.legacy, c.regs)? {
                    let mut packet = Vec::new();
                    let keep = c.translate(table, id, kind, &mut r, &mut packet)?;
                    out.extend_from_slice(&codec);
                    if keep {
                        ctx.emit(packet);
                    }
                    return Ok(true);
                }
            }
        }
        if let Some(mut unlocks) = unlocks {
            let mut current = Vec::new();
            let keep = c.translate(table, id, kind, &mut r, &mut current)?;
            let mut held = unlocks.drain(..);
            out.extend(held.next().unwrap_or_default());
            held.for_each(|u| ctx.emit(u));
            if keep {
                ctx.emit(current);
            }
            return Ok(true);
        }
        c.translate(table, id, kind, &mut r, out)
    }

    fn flush(&mut self, out: &mut Vec<Vec<u8>>) {
        if !self.book.dirty() {
            return;
        }
        match self.unlocks() {
            Ok(packets) => out.extend(packets),
            Err(e) => log::debug!("multiversion: dropped recipe unlocks: {e}"),
        }
    }

    fn stateless(&self, state: State, id: i32) -> bool {
        // Only packets that change the connection's registries depend on more than the body.
        state == State::Play
            && !matches!(
                self.t.clientbound(state, id),
                Some(
                    Cb::Login
                        | Cb::Respawn
                        | Cb::UpdateTags
                        | Cb::StartConfiguration
                        | Cb::UpdateRecipes
                        | Cb::RecipeBookAdd
                        | Cb::RecipeBookRemove
                        | Cb::RecipeBookSettings
                        | Cb::PlaceGhostRecipe
                        | Cb::ServerData
                        | Cb::ChunkBatchStart
                        | Cb::ChunkBatchFinished
                        | Cb::ResourcePackPush
                ) | None
            )
    }

    fn entity_type_older(&self, new: i32) -> Option<i32> {
        self.t.older("minecraft:entity_type", new)
    }
}

/// One clientbound translation.
struct Cx<'a, 'c> {
    t: &'static Tables,
    regs: &'a mut Registries,
    ctx: &'a Ctx<'c>,
    state: State,
    book: &'a mut OldBook,
    legacy: &'a mut legacy::State1,
    clock: &'a mut Option<DayClock>,
}

impl Cx<'_, '_> {
    /// Translates a configuration or play packet `kind` (newer id `id`) after its id.
    fn translate(
        &mut self,
        table: &PacketTable,
        id: i32,
        kind: Cb,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<bool> {
        // Packets the older version only has in another form.
        if let Some(done) = self.legacy_converted(kind, r, out)? {
            return Ok(done);
        }
        if self.state == State::Play
            && let Some(done) = self.converted(kind, r, out)?
        {
            return Ok(done);
        }
        let Some(old) = table.older(id) else {
            return Ok(false);
        };
        write_varint(out, old);
        let handled = match self.state {
            State::Configuration => self.configuration(kind, r, out)?,
            _ => self.play(kind, r, out)?,
        };
        match handled {
            Some(keep) => Ok(keep),
            None if changed(self.t, self.state, true).contains(&id) => Ok(false),
            None => {
                out.extend_from_slice(r.take_rest());
                Ok(true)
            }
        }
    }

    /// Whether text components are JSON in the older version (before 1.20.3) but not in the
    /// newer one.
    fn json(&self) -> bool {
        self.at(V1_20_3)
    }

    /// Packets of versions before 1.20.5 that the older one has in another form or not at all.
    fn legacy_converted(
        &mut self,
        kind: Cb,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<Option<bool>> {
        if self.t.next_protocol > V1_20_3 {
            return Ok(None);
        }
        match kind {
            Cb::ResourcePackPush if self.at(V1_20_3) => {
                write_varint(out, self.old_id(Cb::ResourcePack)?);
                legacy::resource_pack_1_20_2(&mut self.regs.legacy, r, out)?;
            }
            Cb::ResourcePackPop if self.at(V1_20_3) => return Ok(Some(false)),
            Cb::ResetScore if self.at(V1_20_3) => {
                write_varint(out, self.old_id(Cb::SetScore)?);
                legacy::reset_score_1_20_2(r, out)?;
            }
            Cb::StartConfiguration if self.at(V1_20_2) => {
                legacy::configuration_acknowledged(self.t, self.ctx)?;
                return Ok(Some(false));
            }
            Cb::ChunkBatchStart if self.at(V1_20_2) => return Ok(Some(false)),
            Cb::ChunkBatchFinished if self.at(V1_20_2) => {
                legacy::chunk_batch_received(self.t, self.ctx)?;
                return Ok(Some(false));
            }
            Cb::AddEntity if self.at(V1_20_2) => {
                // Players had their own packet before 1.20.2.
                let mut peek = r.clone();
                peek.varint()?;
                peek.skip(16)?;
                let kind = peek.varint()?;
                let player = usize::try_from(kind)
                    .ok()
                    .and_then(|k| self.t.new_entity_types.get(k))
                    == Some(&"minecraft:player");
                if !player {
                    return Ok(None);
                }
                write_varint(out, self.old_id(Cb::AddPlayer)?);
                io::varint(r, out)?;
                io::bytes(r, out, 16)?;
                r.varint()?;
                io::bytes(r, out, 24)?;
                let pitch = r.u8()?;
                let yaw = r.u8()?;
                out.push(yaw);
                out.push(pitch);
            }
            _ => return Ok(None),
        }
        Ok(Some(true))
    }

    fn next(&self) -> i32 {
        self.t.next_protocol
    }

    fn old(&self) -> i32 {
        self.t.protocol
    }

    /// Whether the format changed at `v` in this step.
    fn at(&self, v: i32) -> bool {
        self.t.next_protocol >= v && self.t.protocol < v
    }

    fn items(&self) -> Items<'_> {
        Items {
            t: self.t,
            regs: self.regs,
            clientbound: true,
            depth: 0,
        }
    }

    fn old_id(&self, kind: Cb) -> Result<i32> {
        self.t
            .old_clientbound(self.state, kind)
            .ok_or(Error::Invalid("packet the older version lacks"))
    }

    fn block_state(&self, id: i32) -> i32 {
        self.t.block_state.older(id).unwrap_or(0)
    }

    fn login(&mut self, id: i32, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<bool> {
        // 2: `login_finished` (`game_profile` before 1.21.2): profile, then a strict error
        // handling flag (1.20.5–1.21.1) and the session id (26.2).
        if id == 2 {
            io::bytes(r, out, 16)?;
            io::string(r, out)?;
            let n = io::len(r, 16, 2)?;
            io::write_len(out, n);
            for _ in 0..n {
                io::string(r, out)?;
                io::string(r, out)?;
                if io::boolean(r, out)? {
                    io::string(r, out)?;
                }
            }
            // The strict error handling flag (1.20.5–1.21.1).
            if self.next() < V1_21_2 && self.next() >= V1_20_5 {
                let flag = r.take(1)?;
                if self.old() >= V1_20_5 {
                    out.extend_from_slice(flag);
                }
            } else if self.old() < V1_21_2 && self.old() >= V1_20_5 {
                out.push(0);
            }
            if self.at(V26_2) {
                r.skip(16)?;
            }
            out.extend_from_slice(r.take_rest());
            // A client before 1.20.2 is in play now: the step acknowledges the login for it.
            if self.at(V1_20_2) {
                legacy::login_acknowledged(self.ctx);
            }
            return Ok(true);
        }
        // 1: `hello` (encryption request); 1.20.5 added whether to authenticate.
        if id == 1 && self.at(V1_20_5) {
            let rest = r.take_rest();
            out.extend_from_slice(rest.get(..rest.len().saturating_sub(1)).unwrap_or_default());
            return Ok(true);
        }
        out.extend_from_slice(r.take_rest());
        Ok(true)
    }

    fn configuration(
        &mut self,
        kind: Cb,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<Option<bool>> {
        match kind {
            Cb::SelectKnownPacks => {
                common::known_packs(r, out, self.t.next_protocol, self.t.protocol)?;
            }
            Cb::RegistryData if self.old() >= V1_20_5 => {
                return self.regs.registry_data(self.t, r, out).map(Some);
            }
            Cb::UpdateTags => self.regs.update_tags(self.t, r, out)?,
            Cb::Disconnect if self.json() => legacy::component(r, out, true)?,
            _ => return Ok(None),
        }
        Ok(Some(true))
    }

    /// Packets of the newer version that the older one receives as another packet. `None`:
    /// not one of them.
    fn converted(
        &mut self,
        kind: Cb,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<Option<bool>> {
        match kind {
            Cb::UpdateRecipes if self.at(V1_21_2) => {
                write_varint(out, self.old_id(Cb::UpdateRecipes)?);
                let items = Items {
                    t: self.t,
                    regs: self.regs,
                    clientbound: true,
                    depth: 0,
                };
                self.book.update_recipes(&items, r, out)?;
                self.regs.cutter.recipes = std::mem::take(&mut self.book.cutter);
            }
            Cb::RecipeBookAdd if self.at(V1_21_2) => {
                let items = Items {
                    t: self.t,
                    regs: self.regs,
                    clientbound: true,
                    depth: 0,
                };
                // Sent by `flush`: once for all unlocks of a tick.
                self.book.add(&items, r)?;
                return Ok(Some(false));
            }
            Cb::RecipeBookRemove if self.at(V1_21_2) => {
                write_varint(out, self.old_id(Cb::Recipe)?);
                self.book.remove(r, out)?;
            }
            Cb::RecipeBookSettings if self.at(V1_21_2) => {
                write_varint(out, self.old_id(Cb::Recipe)?);
                self.book.settings(r, out)?;
            }
            Cb::PlaceGhostRecipe if self.at(V1_21_2) => {
                write_varint(out, self.old_id(Cb::PlaceGhostRecipe)?);
                return self.book.ghost(r, out).map(Some);
            }
            Cb::SetCursorItem if self.old() < V1_21_2 => {
                // `container_set_slot` of container -1, slot -1.
                write_varint(out, self.old_id(Cb::ContainerSetSlot)?);
                out.push(0xff);
                write_varint(out, 0);
                out.extend_from_slice(&(-1i16).to_be_bytes());
                self.items().stack(r, out)?;
            }
            Cb::SetPlayerInventory if self.old() < V1_21_2 => {
                // `container_set_slot` of container -2: a player inventory slot.
                write_varint(out, self.old_id(Cb::ContainerSetSlot)?);
                let slot = r.varint()?;
                out.push(0xfe);
                write_varint(out, 0);
                let slot = i16::try_from(slot).map_err(|_| Error::Invalid("slot"))?;
                out.extend_from_slice(&slot.to_be_bytes());
                self.items().stack(r, out)?;
            }
            Cb::TeleportEntity if self.at(V1_21_2) => {
                return self.teleport_entity(r, out).map(Some);
            }
            Cb::PlayerRotation if self.at(V1_21_2) => {
                // No such packet before 1.21.2: a teleport by zero blocks with the rotation.
                write_varint(out, self.old_id(Cb::PlayerPosition)?);
                out.extend_from_slice(&[0; 24]);
                io::bytes(r, out, 8)?;
                out.push(7);
                write_varint(out, SYNTHETIC_TELEPORT);
            }
            Cb::PlayerRotation if self.at(V1_21_9) => {
                let rot = r.take(8)?;
                let relative = [r.u8()? != 0, r.u8()? != 0];
                if relative == [false, false] {
                    write_varint(out, self.old_id(Cb::PlayerRotation)?);
                    out.extend_from_slice(rot);
                    return Ok(Some(true));
                }
                // Relative rotations (1.21.9): a teleport by zero blocks and zero velocity.
                write_varint(out, self.old_id(Cb::PlayerPosition)?);
                write_varint(out, SYNTHETIC_TELEPORT);
                out.extend_from_slice(&[0; 48]);
                out.extend_from_slice(rot);
                let flags =
                    0b1110_0111 | (i32::from(relative[0]) << 3) | (i32::from(relative[1]) << 4);
                out.extend_from_slice(&flags.to_be_bytes());
            }
            Cb::Cooldown if self.at(V1_21_2) => {
                // Cooldown groups (1.21.2) → items: the default group is the item's name.
                let group = r.string(io::MAX_STRING)?;
                let Some(item) = newest_item_to(self.t.protocol, group) else {
                    return Ok(Some(false));
                };
                write_varint(out, self.old_id(Cb::Cooldown)?);
                write_varint(out, item);
                io::varint(r, out)?;
            }
            Cb::Cooldown if self.next() < V1_21_2 => {
                write_varint(out, self.old_id(Cb::Cooldown)?);
                let item = r.varint()?;
                let Some(item) = self.t.older("minecraft:item", item) else {
                    return Ok(Some(false));
                };
                write_varint(out, item);
                io::varint(r, out)?;
            }
            Cb::EntityPositionSync if self.old() < V1_21_2 => {
                write_varint(out, self.old_id(Cb::TeleportEntity)?);
                io::varint(r, out)?;
                let pmr = r.take(48)?;
                let rot = [r.f32()?, r.f32()?];
                let on_ground = r.u8()?;
                out.extend_from_slice(pmr.get(..24).ok_or(Error::UnexpectedEnd)?);
                out.push(angle(rot[0]));
                out.push(angle(rot[1]));
                out.push(on_ground);
            }
            Cb::AddEntity if self.old() < V1_21_5 => {
                // Experience orbs were added with their own packet before 1.21.5.
                let mut peek = r.clone();
                peek.varint()?;
                peek.skip(16)?;
                let kind = peek.varint()?;
                let orb = self
                    .t
                    .new_entity_types
                    .get(usize::try_from(kind).unwrap_or(usize::MAX))
                    == Some(&"minecraft:experience_orb");
                if !orb {
                    return Ok(None);
                }
                write_varint(out, self.old_id(Cb::AddExperienceOrb)?);
                io::varint(r, out)?;
                r.skip(16)?;
                r.varint()?;
                io::bytes(r, out, 24)?;
                out.extend_from_slice(&1i16.to_be_bytes());
            }
            _ => return Ok(None),
        }
        Ok(Some(true))
    }
}

/// One network NBT text component as a JSON string (before 1.20.3).
fn json_slice(nbt: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    legacy::component(&mut Reader::new(nbt), &mut out, true)?;
    Ok(out)
}

/// The bytes of one network NBT tag.
fn nbt_slice<'a>(r: &mut Reader<'a>) -> Result<&'a [u8]> {
    let start = r.rest();
    let mut sink = Vec::new();
    io::nbt(r, &mut sink)?;
    start
        .get(..start.len().saturating_sub(r.remaining()))
        .ok_or(Error::UnexpectedEnd)
}

/// Skips a `ResolvableProfile` (1.21.9): a full profile or a partial one, then a skin patch.
fn skip_profile(r: &mut Reader<'_>) -> Result<()> {
    let mut sink = Vec::new();
    let full = r.u8()? != 0;
    if full {
        r.skip(16)?;
        r.string(io::MAX_STRING)?;
    } else {
        if r.u8()? != 0 {
            r.string(io::MAX_STRING)?;
        }
        if r.u8()? != 0 {
            r.skip(16)?;
        }
    }
    let p = io::len(r, 16, 2)?;
    for _ in 0..p {
        io::string(r, &mut sink)?;
        io::string(r, &mut sink)?;
        if r.u8()? != 0 {
            r.string(io::MAX_STRING)?;
        }
    }
    // Skin patch: optional body, cape, elytra (identifiers), optional model.
    for _ in 0..3 {
        if r.u8()? != 0 {
            r.string(io::MAX_STRING)?;
        }
    }
    if r.u8()? != 0 {
        r.varint()?;
    }
    Ok(())
}

/// Degrees as a byte angle.
fn angle(deg: f32) -> u8 {
    let v = (deg * 256.0 / 360.0).rem_euclid(256.0).floor();
    #[allow(clippy::as_conversions, reason = "0..256 after rem_euclid")]
    let v = v as u32;
    u8::try_from(v & 0xff).unwrap_or(0)
}

/// The UUID older clients identify an attribute modifier by (1.21 named them): the one the
/// client itself uses for sprinting, else one derived from the name.
fn modifier_uuid(id: &str) -> [u8; 16] {
    if id == "minecraft:sprinting" {
        return 0x662a_6b8d_da3e_4c1c_8813_96ea_6097_278d_u128.to_be_bytes();
    }
    // FNV-1a, 128 bit: stable and different per name.
    let mut h: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for b in id.bytes() {
        h ^= u128::from(b);
        h = h.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
    h.to_be_bytes()
}

#[derive(Debug)]
struct Serverbound {
    t: &'static Tables,
    regs: Arc<Mutex<Registries>>,
    /// The client's last rotation (for `use_item`, which carries it from 1.21 on).
    rot: [f32; 2],
    /// The last player input flags sent to the newer version (1.21.2 format).
    input: u8,
    /// An `interact_at` waiting for its `interact` (before 26.1): entity and hand.
    interact_at: Option<(i32, i32)>,
}

impl ServerboundStep for Serverbound {
    fn translate(
        &mut self,
        state: State,
        body: &[u8],
        out: &mut Vec<u8>,
        extra: &mut Vec<Vec<u8>>,
    ) -> Result<bool> {
        let t = self.t;
        let Some(table) = packets(t, state, false) else {
            out.extend_from_slice(body);
            return Ok(true);
        };
        let mut r = Reader::new(body);
        let id = r.varint()?;
        if state == State::Login {
            write_varint(
                out,
                table
                    .newer(id)
                    .ok_or(Error::Invalid("packet unknown to the server's version"))?,
            );
            // 0: `hello`, whose profile id was optional before 1.20.2.
            if id == 0 && self.at(V1_20_2) {
                legacy::hello_1_20_1(&mut r, out)?;
                return Ok(true);
            }
            out.extend_from_slice(r.take_rest());
            return Ok(true);
        }
        // A client before 1.20.2 is in play while the server configures: it sends nothing.
        if state == State::Configuration && self.at(V1_20_2) {
            return Ok(false);
        }
        let kind = t
            .serverbound(state, id)
            .ok_or(Error::Invalid("packet id"))?;
        if state == State::Play
            && let Some(keep) = self.converted(kind, &mut r, out)?
        {
            return Ok(keep);
        }
        let Some(new_id) = table.newer(id) else {
            // A packet the newer version does not have.
            return Ok(false);
        };
        write_varint(out, new_id);
        let handled = self.packet(state, kind, &mut r, out, extra)?;
        match handled {
            Some(keep) => Ok(keep),
            None if changed(t, state, false).contains(&id) => Ok(false),
            None => {
                out.extend_from_slice(r.take_rest());
                Ok(true)
            }
        }
    }
}

impl Serverbound {
    fn old(&self) -> i32 {
        self.t.protocol
    }

    fn at(&self, v: i32) -> bool {
        self.t.next_protocol >= v && self.t.protocol < v
    }

    fn new_id(&self, kind: Sb) -> Result<i32> {
        self.t
            .new_serverbound(State::Play, kind)
            .ok_or(Error::Invalid("packet the newer version lacks"))
    }

    /// A packet the newer version has for this one's kind.
    fn body(&self, kind: Sb) -> Result<Vec<u8>> {
        let mut b = Vec::with_capacity(8);
        write_varint(&mut b, self.new_id(kind)?);
        Ok(b)
    }

    /// Packets the newer version receives as another packet.
    fn converted(
        &mut self,
        kind: Sb,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<Option<bool>> {
        if kind == Sb::ChatCommand && self.at(V1_20_5) {
            legacy::chat_command_1_20_4(self.t, r, out)?;
            return Ok(Some(true));
        }
        if !self.at(V26_1) || kind != Sb::Interact {
            return Ok(None);
        }
        // Before 26.1: entity, action (0 interact, 1 attack, 2 interact at), [hand | position
        // and hand], sneaking. From 26.1: `attack` (entity), `interact` (entity, hand,
        // position as `LpVec3`, sneaking).
        let entity = r.varint()?;
        match r.varint()? {
            1 => {
                write_varint(out, self.new_id(Sb::Attack)?);
                write_varint(out, entity);
                Ok(Some(true))
            }
            0 => {
                let hand = r.varint()?;
                let sneaking = r.u8()?;
                if self.interact_at.take() == Some((entity, hand)) {
                    // Already sent with its position.
                    return Ok(Some(false));
                }
                write_varint(out, self.new_id(Sb::Interact)?);
                write_varint(out, entity);
                write_varint(out, hand);
                out.push(0);
                out.push(sneaking);
                Ok(Some(true))
            }
            2 => {
                let pos = [r.f32()?, r.f32()?, r.f32()?];
                let hand = r.varint()?;
                let sneaking = r.u8()?;
                self.interact_at = Some((entity, hand));
                write_varint(out, self.new_id(Sb::Interact)?);
                write_varint(out, entity);
                write_varint(out, hand);
                write_lp_vec3(out, pos.map(f64::from));
                out.push(sneaking);
                Ok(Some(true))
            }
            _ => Err(Error::Invalid("interact action")),
        }
    }

    #[allow(clippy::too_many_lines, reason = "one arm per rewritten packet")]
    fn packet(
        &mut self,
        state: State,
        kind: Sb,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
        extra: &mut Vec<Vec<u8>>,
    ) -> Result<Option<bool>> {
        let t = self.t;
        match kind {
            Sb::SelectKnownPacks => common::known_packs(r, out, t.protocol, t.next_protocol)?,
            Sb::ResourcePack if self.at(V1_20_3) => {
                // The pack's id (1.20.3).
                let regs = self.regs.lock().unwrap_or_else(PoisonError::into_inner);
                out.extend_from_slice(&regs.legacy.pack);
                out.extend_from_slice(r.take_rest());
            }
            Sb::ClientInformation => {
                out.extend_from_slice(r.take_rest());
                // 1.21.2 added the particle status: all.
                if self.at(V1_21_2) {
                    write_varint(out, 0);
                }
            }
            _ if state != State::Play => return Ok(None),
            Sb::MovePlayerPos
            | Sb::MovePlayerPosRot
            | Sb::MovePlayerRot
            | Sb::MovePlayerStatusOnly => {
                let rest = r.take_rest();
                let rot_at = match kind {
                    Sb::MovePlayerPosRot => Some(24),
                    Sb::MovePlayerRot => Some(0),
                    _ => None,
                };
                if let Some(at) = rot_at {
                    let mut rr = Reader::new(rest.get(at..).unwrap_or_default());
                    self.rot = [rr.f32()?, rr.f32()?];
                }
                out.extend_from_slice(rest);
                // The server expects the end of each client tick (1.21.2); older clients send
                // at most one movement per tick.
                if self.at(V1_21_2) {
                    extra.push(self.body(Sb::ClientTickEnd)?);
                }
            }
            Sb::AcceptTeleportation => {
                if r.clone().varint()? == SYNTHETIC_TELEPORT {
                    return Ok(Some(false));
                }
                out.extend_from_slice(r.take_rest());
                // 1.21.4: the client reports when it can play; older ones can once teleported.
                if self.at(V1_21_4) {
                    extra.push(self.body(Sb::PlayerLoaded)?);
                }
            }
            Sb::PlayerInput if self.at(V1_21_2) => {
                // Sideways and forward impulse, jump and shift flags → the key flags.
                let xxa = r.f32()?;
                let zza = r.f32()?;
                let flags = r.u8()?;
                let mut input = 0u8;
                if zza > 0.0 {
                    input |= 1;
                }
                if zza < 0.0 {
                    input |= 2;
                }
                if xxa > 0.0 {
                    input |= 4;
                }
                if xxa < 0.0 {
                    input |= 8;
                }
                if flags & 1 != 0 {
                    input |= 16;
                }
                if flags & 2 != 0 {
                    input |= 32;
                }
                self.input = input;
                out.push(input);
            }
            Sb::PlayerCommand if self.at(V1_21_2) => {
                // Entity, action, data. Shift (0 press, 1 release) also goes into the player
                // input from 1.21.2 on.
                io::varint(r, out)?;
                let action = r.varint()?;
                write_varint(out, action);
                out.extend_from_slice(r.take_rest());
                if action == 0 || action == 1 {
                    self.input = if action == 0 {
                        self.input | 32
                    } else {
                        self.input & !32
                    };
                    let mut b = self.body(Sb::PlayerInput)?;
                    b.push(self.input);
                    extra.push(b);
                }
            }
            Sb::PlayerCommand if self.at(V1_21_6) => {
                // Entity, action, data: 1.21.6 dropped the shift actions (shift comes with the
                // player input).
                io::varint(r, out)?;
                let action = r.varint()?;
                if action < 2 {
                    return Ok(Some(false));
                }
                write_varint(out, action.saturating_sub(2));
                out.extend_from_slice(r.take_rest());
            }
            Sb::UseItem if self.at(V1_21) => {
                out.extend_from_slice(r.take_rest());
                for v in self.rot {
                    out.extend_from_slice(&v.to_be_bytes());
                }
            }
            Sb::UseItemOn if self.at(V1_21_2) => {
                // Hand, position, face, cursor, inside; 1.21.2 added the world border hit.
                io::varint(r, out)?;
                io::bytes(r, out, 8)?;
                io::varint(r, out)?;
                io::bytes(r, out, 12 + 1)?;
                out.push(0);
                out.extend_from_slice(r.take_rest());
            }
            Sb::ContainerClick if self.old() >= V1_21_5 => {
                common::hashed_click(t, r, out, |id| t.newer("minecraft:data_component_type", id))?;
            }
            Sb::ContainerClick => self.container_click(r, out)?,
            Sb::PlaceRecipe if self.at(V1_21_2) => {
                // Container byte, recipe name, shift → container, display id, shift.
                let container = r.u8()?;
                let Some(id) = recipe::display_id(r.string(io::MAX_STRING)?) else {
                    return Ok(Some(false));
                };
                write_varint(out, i32::from(container));
                write_varint(out, id);
                out.extend_from_slice(r.take_rest());
            }
            Sb::RecipeBookSeenRecipe if self.at(V1_21_2) => {
                let Some(id) = recipe::display_id(r.string(io::MAX_STRING)?) else {
                    return Ok(Some(false));
                };
                write_varint(out, id);
            }
            Sb::ContainerClose if self.at(V1_21_2) => {
                self.regs
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .cutter
                    .container = None;
                write_varint(out, i32::from(r.u8()?));
            }
            Sb::ContainerButtonClick if self.at(V1_21_2) => {
                // Container id and button as bytes before 1.21.2; a stonecutter's button is the
                // client's recipe index.
                let container = i32::from(r.u8()?);
                let button = i32::from(r.u8()?);
                let regs = self.regs.lock().unwrap_or_else(PoisonError::into_inner);
                write_varint(out, container);
                write_varint(out, regs.cutter.server_index(container, button));
            }
            Sb::SetCreativeModeSlot => {
                io::bytes(r, out, 2)?;
                let regs = self.regs.lock().unwrap_or_else(PoisonError::into_inner);
                let items = Items {
                    t,
                    regs: &regs,
                    clientbound: false,
                    depth: 0,
                };
                if items.client_stack(r, out).is_err() {
                    return Ok(Some(false));
                }
            }
            Sb::MoveVehicle if self.at(V1_21_4) => {
                out.extend_from_slice(r.take_rest());
                out.push(0);
            }
            Sb::ChangeDifficulty if self.at(V1_21_6) => {
                write_varint(out, i32::from(r.u8()?));
            }
            Sb::Chat | Sb::ChatCommandSigned if self.at(V1_21_5) => {
                // The last seen update gained a checksum byte (0: not checked).
                out.extend_from_slice(r.take_rest());
                out.push(0);
            }
            Sb::SetJigsawBlock if self.at(V1_20_3) => {
                // Selection and placement priority (1.20.3).
                out.extend_from_slice(r.take_rest());
                out.extend_from_slice(&[0, 0]);
            }
            Sb::SetBeacon => {
                for _ in 0..2 {
                    if io::boolean(r, out)? {
                        let effect = r.varint()?;
                        write_varint(
                            out,
                            t.newer("minecraft:mob_effect", effect)
                                .ok_or(Error::Invalid("mob effect"))?,
                        );
                    }
                }
            }
            Sb::PlayerAction
            | Sb::ClientCommand
            | Sb::SetJigsawBlock
            | Sb::SetStructureBlock
            | Sb::CookieResponse
            | Sb::CustomClickAction
            | Sb::SeenAdvancements => {
                // Only identifiers were renamed (1.21.11) or actions appended (`client_command`
                // gained `request_gamerule_values` in 26.1).
                out.extend_from_slice(r.take_rest());
            }
            _ => return Ok(None),
        }
        Ok(Some(true))
    }

    /// `container_click`: container id (a byte before 1.21.2), state, slot, button, click type,
    /// changed slots and carried item (full stacks before 1.21.5).
    fn container_click(&mut self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        let container = r.clone().u8().map(i32::from)?;
        if self.at(V1_21_2) {
            write_varint(out, i32::from(r.u8()?));
        } else if self.old() >= V1_21_2 {
            io::varint(r, out)?;
        } else {
            io::bytes(r, out, 1)?;
        }
        io::varint(r, out)?;
        io::bytes(r, out, 3)?;
        io::varint(r, out)?;
        let regs = self.regs.lock().unwrap_or_else(PoisonError::into_inner);
        let items = Items {
            t: self.t,
            regs: &regs,
            clientbound: false,
            depth: 0,
        };
        let n = io::len(r, 128, 3)?;
        io::write_len(out, n);
        let mut input = None;
        for _ in 0..n {
            let slot = r.clone().take(2)?;
            io::bytes(r, out, 2)?;
            if slot == [0, 0] && self.old() < V1_21_2 {
                let mut peek = r.clone();
                input = Some(match peek.varint()? {
                    count if count > 0 => Some(peek.varint()?),
                    _ => None,
                });
            }
            items.click_stack(r, out)?;
        }
        items.click_stack(r, out)?;
        drop(regs);
        if let Some(item) = input
            && self.at(V1_21_2)
        {
            let mut regs = self.regs.lock().unwrap_or_else(PoisonError::into_inner);
            if regs.cutter.container == Some(container) {
                regs.cutter.input = item;
            }
        }
        Ok(())
    }
}

/// Writes an `LpVec3` (1.21.9): `Vec3` components scaled into 15 bits each.
fn write_lp_vec3(out: &mut Vec<u8>, v: [f64; 3]) {
    let max = v.iter().fold(0.0f64, |m, c| m.max(c.abs()));
    if !max.is_finite() || max < 3.051_944_088_384_301e-5 {
        out.push(0);
        return;
    }
    #[allow(
        clippy::as_conversions,
        reason = "A positive, finite ceiling below 2^34"
    )]
    let scale = max.ceil().min(1.7e10) as u64;
    let big = scale & 3 != scale;
    let low = if big { (scale & 3) | 4 } else { scale };
    #[allow(clippy::as_conversions, reason = "exact for these magnitudes")]
    let s = scale as f64;
    let pack = |c: f64| -> u64 {
        let q = ((c / s) * 0.5 + 0.5) * 32766.0;
        #[allow(clippy::as_conversions, reason = "0..=32766 after the clamp")]
        let q = q.round().clamp(0.0, 32766.0) as u64;
        q
    };
    let [x, y, z] = v;
    let packed = low | (pack(x) << 3) | (pack(y) << 18) | (pack(z) << 33);
    let bytes = packed.to_le_bytes();
    out.extend_from_slice(bytes.get(..2).unwrap_or_default());
    let high = u32::try_from((packed >> 16) & 0xffff_ffff).unwrap_or(0);
    out.extend_from_slice(&high.to_be_bytes());
    if big {
        write_varint(out, i32::try_from(scale >> 2).unwrap_or(i32::MAX));
    }
}
