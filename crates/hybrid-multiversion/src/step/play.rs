//! Conversion of clientbound play packets.

use super::{
    Cx, V1_21, V1_21_2, V1_21_4, V1_21_5, V1_21_6, V1_21_9, V26_1, V26_2, block_kind,
    modifier_uuid, to_newest,
};
use crate::Result;
use crate::chunk;
use crate::common;
use crate::generated::Cb;
use crate::io;
use crate::legacy::{self, V1_20_2, V1_20_5};
use hybrid_protocol::Error;
use hybrid_protocol::codec::{Reader, write_str, write_varint, write_varlong};

/// The attributes 1.20.5 added (1.20.4 clients do not know them).
const NEW_ATTRIBUTES_1_20_5: &[&str] = &[
    "minecraft:player.block_break_speed",
    "minecraft:player.block_interaction_range",
    "minecraft:player.entity_interaction_range",
    "minecraft:generic.fall_damage_multiplier",
    "minecraft:generic.gravity",
    "minecraft:generic.jump_strength",
    "minecraft:generic.safe_fall_distance",
    "minecraft:generic.scale",
    "minecraft:generic.step_height",
];

/// The entity types that have `horse.jump_strength` in 1.20.4 (`AbstractHorse`).
const HORSES_1_20_4: &[&str] = &[
    "minecraft:horse",
    "minecraft:donkey",
    "minecraft:mule",
    "minecraft:skeleton_horse",
    "minecraft:zombie_horse",
    "minecraft:llama",
    "minecraft:trader_llama",
    "minecraft:camel",
];

impl Cx<'_, '_> {
    /// The play packets this step rewrites. `None`: copy the rest unless the shape changed.
    #[allow(clippy::too_many_lines, reason = "one arm per rewritten packet")]
    pub(super) fn play(
        &mut self,
        kind: Cb,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<Option<bool>> {
        let t = self.t;
        if t.protocol < V1_20_5
            && let Some(done) = self.legacy_play(kind, r, out)?
        {
            return Ok(Some(done));
        }
        let named = self.at(V1_20_2);
        match kind {
            Cb::LevelChunkWithLight => {
                io::bytes(r, out, 8)?;
                self.heightmaps(r, out)?;
                let len = io::len(r, 2_097_152, 1)?;
                let data = r.take(len)?;
                let mut sections = Vec::with_capacity(len.saturating_add(64));
                self.sections(data, &mut sections, false)?;
                io::write_len(out, sections.len());
                out.extend_from_slice(&sections);
                self.block_entities(r, out, &sections)?;
                out.extend_from_slice(r.take_rest());
            }
            Cb::ChunksBiomes => {
                let n = io::len(r, 1024, 9)?;
                io::write_len(out, n);
                for _ in 0..n {
                    io::bytes(r, out, 8)?;
                    let len = io::len(r, 2_097_152, 1)?;
                    let data = r.take(len)?;
                    let mut sections = Vec::with_capacity(len.saturating_add(16));
                    self.sections(data, &mut sections, true)?;
                    io::write_len(out, sections.len());
                    out.extend_from_slice(&sections);
                }
            }
            Cb::Login => {
                io::bytes(r, out, 5)?;
                let n = io::len(r, 1024, 1)?;
                io::write_len(out, n);
                for _ in 0..n {
                    io::string(r, out)?;
                }
                for _ in 0..3 {
                    io::varint(r, out)?;
                }
                io::bytes(r, out, 3)?;
                self.spawn_info(r, out)?;
                if self.at(V26_2) {
                    r.skip(1)?;
                }
                // Whether chat must be signed: with the server data before 1.20.5.
                if self.at(V1_20_5) {
                    self.legacy.secure_chat = r.u8()? != 0;
                }
                out.extend_from_slice(r.take_rest());
            }
            Cb::Respawn => {
                self.spawn_info(r, out)?;
                out.extend_from_slice(r.take_rest());
            }
            Cb::AddEntity => {
                io::varint(r, out)?;
                io::bytes(r, out, 16)?;
                let kind = r.varint()?;
                let Some(old) = t.older("minecraft:entity_type", kind) else {
                    return Ok(Some(false));
                };
                write_varint(out, old);
                io::bytes(r, out, 24)?;
                // Velocity: an `LpVec3` after the position from 1.21.9 on, three shorts at the
                // end before.
                let mut velocity = None;
                if self.next() >= V1_21_9 {
                    let start = r.rest();
                    let v = common::read_lp_vec3(r)?;
                    if self.old() >= V1_21_9 {
                        let len = start.len().saturating_sub(r.remaining());
                        out.extend_from_slice(start.get(..len).ok_or(Error::UnexpectedEnd)?);
                    } else {
                        velocity = Some(v);
                    }
                }
                io::bytes(r, out, 3)?;
                let data = r.varint()?;
                let falling_block = t
                    .new_entity_types
                    .get(usize::try_from(kind).unwrap_or(usize::MAX))
                    == Some(&"minecraft:falling_block");
                write_varint(
                    out,
                    if falling_block {
                        self.block_state(data)
                    } else {
                        data
                    },
                );
                match velocity {
                    Some(v) => common::write_velocity_shorts(out, v),
                    None => out.extend_from_slice(r.take_rest()),
                }
            }
            Cb::SetEntityMotion => {
                io::varint(r, out)?;
                if self.at(V1_21_9) {
                    let v = common::read_lp_vec3(r)?;
                    common::write_velocity_shorts(out, v);
                } else {
                    out.extend_from_slice(r.take_rest());
                }
            }
            Cb::PlayerPosition if self.at(V1_21_2) => {
                // Teleport id, position, movement, rotation, relative flags → position,
                // rotation, flags byte (movement deltas did not exist), teleport id.
                let teleport = r.varint()?;
                io::bytes(r, out, 24)?;
                r.skip(24)?;
                io::bytes(r, out, 8)?;
                let relatives = r.i32()?;
                out.push(u8::try_from(relatives & 0x1f).unwrap_or(0));
                write_varint(out, teleport);
            }
            Cb::SetEntityData => {
                let entity = io::varint(r, out)?;
                let Some(kind) = self.ctx.entity_type(entity) else {
                    return Ok(Some(false));
                };
                if !self.entity_data(kind, r, out)? {
                    return Ok(Some(false));
                }
            }
            Cb::SetEquipment => {
                io::varint(r, out)?;
                // Slots the older version lacks are left out (body 1.20.5, saddle 1.21.5): its
                // decoder indexes its slot array with the id and fails the connection.
                let slots = match self.old() {
                    v if v < V1_20_5 => 6,
                    v if v < V1_21_5 => 7,
                    _ => u8::MAX,
                };
                let mut kept: Vec<(u8, Vec<u8>)> = Vec::new();
                loop {
                    let slot = r.u8()?;
                    let mut stack = Vec::new();
                    self.items().stack(r, &mut stack)?;
                    if slot & 0x7f < slots {
                        kept.push((slot & 0x7f, stack));
                    }
                    if slot & 0x80 == 0 {
                        break;
                    }
                }
                let Some(last) = kept.len().checked_sub(1) else {
                    return Ok(Some(false));
                };
                for (i, (slot, stack)) in kept.into_iter().enumerate() {
                    out.push(if i == last { slot } else { slot | 0x80 });
                    out.extend_from_slice(&stack);
                }
            }
            Cb::ContainerSetContent => {
                let cutter = self.cutter_open(r)?;
                self.container_id(r, out)?;
                io::varint(r, out)?;
                let n = io::len(r, 1024, 1)?;
                io::write_len(out, n);
                for i in 0..n {
                    let at = out.len();
                    self.items().stack(r, out)?;
                    if cutter && i == 0 {
                        self.regs
                            .cutter
                            .set_input(out.get(at..).unwrap_or_default());
                    }
                }
                self.items().stack(r, out)?;
            }
            Cb::ContainerSetSlot => {
                let cutter = self.cutter_open(r)?;
                self.container_id(r, out)?;
                io::varint(r, out)?;
                let slot = r.clone().take(2)?;
                io::bytes(r, out, 2)?;
                let at = out.len();
                self.items().stack(r, out)?;
                if cutter && slot == [0, 0] {
                    self.regs
                        .cutter
                        .set_input(out.get(at..).unwrap_or_default());
                }
            }
            // Before 1.21.2 both arrive as `container_set_slot` (`converted`).
            Cb::SetCursorItem => self.items().stack(r, out)?,
            Cb::SetPlayerInventory => {
                io::varint(r, out)?;
                self.items().stack(r, out)?;
            }
            Cb::ContainerClose
            | Cb::ContainerSetData
            | Cb::HorseScreenOpen
            | Cb::MountScreenOpen => {
                if kind == Cb::ContainerClose && self.at(V1_21_2) {
                    self.regs.cutter.container = None;
                }
                self.container_id(r, out)?;
                out.extend_from_slice(r.take_rest());
            }
            Cb::OpenScreen => {
                let container = io::varint(r, out)?;
                let menu = r.varint()?;
                if self.at(V1_21_2) {
                    let newest = to_newest("minecraft:menu", self.next(), menu);
                    let cutter = newest.and_then(|m| hybrid_data::registry::MENU.name(m));
                    self.regs.cutter.container =
                        (cutter == Some("minecraft:stonecutter")).then_some(container);
                    self.regs.cutter.input = None;
                }
                let Some(menu) = t.older("minecraft:menu", menu) else {
                    return Ok(Some(false));
                };
                write_varint(out, menu);
                self.component(r, out)?;
            }
            Cb::MerchantOffers if self.at(V1_20_5) => {
                legacy::merchant_offers(&self.items(), r, out)?;
            }
            Cb::MerchantOffers if self.next() < V1_20_5 => {
                io::varint(r, out)?;
                let n = io::len(r, 1024, 4)?;
                io::write_len(out, n);
                for _ in 0..n {
                    for _ in 0..3 {
                        self.items().stack(r, out)?;
                    }
                    io::bytes(r, out, 1 + 4 * 6)?;
                }
                out.extend_from_slice(r.take_rest());
            }
            Cb::MerchantOffers => {
                io::varint(r, out)?;
                let n = io::len(r, 1024, 4)?;
                io::write_len(out, n);
                for _ in 0..n {
                    self.item_cost(r, out)?;
                    self.items().stack(r, out)?;
                    if io::boolean(r, out)? {
                        self.item_cost(r, out)?;
                    }
                    io::bytes(r, out, 1 + 4 * 6)?;
                }
                out.extend_from_slice(r.take_rest());
            }
            Cb::SetHeldSlot | Cb::SetCarriedItem if self.at(V1_21_4) => {
                let slot = r.varint()?;
                out.push(u8::try_from(slot).map_err(|_| Error::Invalid("slot"))?);
            }
            Cb::UpdateAttributes if self.next() < V1_20_5 => {
                out.extend_from_slice(r.take_rest());
            }
            Cb::UpdateAttributes if self.at(V1_20_5) => {
                // Attributes by name, operations as bytes before 1.20.5. Attributes 1.20.4
                // lacks are left out (its client warns about each), and the jump strength of
                // horses has its old name.
                let entity = io::varint(r, out)?;
                let horse = self
                    .ctx
                    .entity_type(entity)
                    .and_then(|k| usize::try_from(k).ok())
                    .and_then(|k| t.new_entity_types.get(k))
                    .is_some_and(|n| HORSES_1_20_4.contains(n));
                let n = io::len(r, 1024, 10)?;
                let mut list = Vec::new();
                let mut kept = 0usize;
                for _ in 0..n {
                    let name = match legacy::attribute_name(t, r.varint()?)? {
                        "minecraft:generic.jump_strength" if horse => {
                            Some("minecraft:horse.jump_strength")
                        }
                        name if NEW_ATTRIBUTES_1_20_5.contains(&name) => None,
                        name => Some(name),
                    };
                    let mut entry = Vec::new();
                    io::bytes(r, &mut entry, 8)?;
                    let m = io::len(r, 1024, 10)?;
                    io::write_len(&mut entry, m);
                    for _ in 0..m {
                        io::bytes(r, &mut entry, 24)?;
                        entry.push(u8::try_from(r.varint()?).unwrap_or(0));
                    }
                    if let Some(name) = name {
                        write_str(&mut list, name);
                        list.extend_from_slice(&entry);
                        kept = kept.saturating_add(1);
                    }
                }
                io::write_len(out, kept);
                out.extend_from_slice(&list);
            }
            Cb::UpdateAttributes => {
                io::varint(r, out)?;
                let n = io::len(r, 1024, 10)?;
                let mut list = Vec::new();
                let mut kept = 0usize;
                for _ in 0..n {
                    let attribute = r.varint()?;
                    let mut entry = Vec::new();
                    io::bytes(r, &mut entry, 8)?;
                    let m = io::len(r, 1024, 10)?;
                    io::write_len(&mut entry, m);
                    for _ in 0..m {
                        if self.at(V1_21) {
                            let id = r.string(io::MAX_STRING)?;
                            entry.extend_from_slice(&modifier_uuid(id));
                        } else if self.next() >= V1_21 {
                            io::string(r, &mut entry)?;
                        } else {
                            io::bytes(r, &mut entry, 16)?;
                        }
                        io::bytes(r, &mut entry, 8)?;
                        io::varint(r, &mut entry)?;
                    }
                    if let Some(old) = t.older("minecraft:attribute", attribute) {
                        write_varint(&mut list, old);
                        list.extend_from_slice(&entry);
                        kept = kept.saturating_add(1);
                    }
                }
                io::write_len(out, kept);
                out.extend_from_slice(&list);
            }
            Cb::UpdateMobEffect | Cb::RemoveMobEffect => {
                io::varint(r, out)?;
                let effect = r.varint()?;
                let Some(effect) = t.older("minecraft:mob_effect", effect) else {
                    return Ok(Some(false));
                };
                write_varint(out, effect);
                if kind == Cb::UpdateMobEffect && self.at(V1_20_5) {
                    // Amplifier as a byte, no factor data before 1.20.5.
                    out.push(u8::from_ne_bytes(
                        i8::try_from(r.varint()?).unwrap_or(0).to_ne_bytes(),
                    ));
                    io::varint(r, out)?;
                    io::bytes(r, out, 1)?;
                    out.push(0);
                }
                out.extend_from_slice(r.take_rest());
            }
            Cb::Sound | Cb::SoundEntity => {
                common::sound(t, r, out)?;
                out.extend_from_slice(r.take_rest());
            }
            Cb::LevelParticles if self.old() < V1_20_5 => {
                return self.legacy_particles(r, out).map(Some);
            }
            Cb::LevelParticles => {
                io::bytes(r, out, 1)?;
                if self.next() >= V1_21_4 {
                    let always = r.u8()?;
                    if self.old() >= V1_21_4 {
                        out.push(always);
                    }
                }
                io::bytes(r, out, 24 + 16 + 4)?;
                if !self.particle(r, out)? {
                    return Ok(Some(false));
                }
            }
            Cb::Explode => return self.explode(r, out).map(Some),
            Cb::LevelEvent => {
                let event = r.i32()?;
                out.extend_from_slice(&event.to_be_bytes());
                io::bytes(r, out, 8)?;
                let data = r.i32()?;
                let data = if event == 2001 {
                    self.block_state(data)
                } else {
                    data
                };
                out.extend_from_slice(&data.to_be_bytes());
                io::bytes(r, out, 1)?;
            }
            Cb::BlockUpdate => {
                io::bytes(r, out, 8)?;
                write_varint(out, self.block_state(r.varint()?));
            }
            Cb::SectionBlocksUpdate => {
                io::bytes(r, out, 8)?;
                let n = io::len(r, 4096, 1)?;
                io::write_len(out, n);
                for _ in 0..n {
                    let v = r.varlong()?;
                    let state = i32::try_from(v >> 12).unwrap_or(0);
                    write_varlong(
                        out,
                        (i64::from(self.block_state(state)) << 12) | (v & 0xfff),
                    );
                }
            }
            Cb::BlockEvent => {
                io::bytes(r, out, 10)?;
                write_varint(out, t.older("minecraft:block", r.varint()?).unwrap_or(0));
            }
            Cb::BlockEntityData => {
                io::bytes(r, out, 8)?;
                let kind = r.varint()?;
                let Some(kind) = t.older("minecraft:block_entity_type", kind) else {
                    return Ok(Some(false));
                };
                write_varint(out, kind);
                legacy::nbt(r, out, named)?;
            }
            Cb::UpdateTags => self.regs.update_tags(t, r, out)?,
            Cb::AwardStats => common::award_stats(t, r, out)?,
            Cb::Commands => common::commands(t, r, out)?,
            Cb::SetDefaultSpawnPosition if self.at(V1_21_9) => {
                // Respawn data: dimension, position, yaw, pitch → position, angle.
                r.string(io::MAX_STRING)?;
                io::bytes(r, out, 12)?;
            }
            Cb::SetTime => return self.set_time(r, out).map(Some),
            Cb::PlayerInfoUpdate => self.player_info(r, out)?,
            Cb::PlayerChat => return self.player_chat(r, out).map(Some),
            Cb::DisguisedChat => {
                self.component(r, out)?;
                if !self.chat_type(r, out)? {
                    return Ok(Some(false));
                }
                self.chat_names(r, out)?;
            }
            Cb::SystemChat | Cb::SetTitleText | Cb::SetSubtitleText | Cb::SetActionBarText
                if self.at(V1_21_5) =>
            {
                io::component(r, out, true)?;
                out.extend_from_slice(r.take_rest());
            }
            Cb::TabList if self.at(V1_21_5) => {
                io::component(r, out, true)?;
                io::component(r, out, true)?;
            }
            Cb::SetPlayerTeam => self.team(r, out)?,
            Cb::ChangeDifficulty if self.at(V1_21_6) => {
                let d = r.varint()?;
                out.push(u8::try_from(d).map_err(|_| Error::Invalid("difficulty"))?);
                io::bytes(r, out, 1)?;
            }
            Cb::DamageEvent => {
                io::varint(r, out)?;
                let kind = r.varint()?;
                let Some(kind) = self.regs.older("minecraft:damage_type", kind) else {
                    return Ok(Some(false));
                };
                write_varint(out, kind);
                out.extend_from_slice(r.take_rest());
            }
            Cb::MapItemData => {
                io::varint(r, out)?;
                io::bytes(r, out, 2)?;
                if io::boolean(r, out)? {
                    let n = io::len(r, 1024, 5)?;
                    let mut list = Vec::new();
                    let mut kept = 0usize;
                    for _ in 0..n {
                        let kind = r.varint()?;
                        let mut d = Vec::new();
                        io::bytes(r, &mut d, 3)?;
                        if io::boolean(r, &mut d)? {
                            io::nbt(r, &mut d)?;
                        }
                        if let Some(kind) = t.older("minecraft:map_decoration_type", kind) {
                            write_varint(&mut list, kind);
                            list.extend_from_slice(&d);
                            kept = kept.saturating_add(1);
                        }
                    }
                    io::write_len(out, kept);
                    out.extend_from_slice(&list);
                }
                out.extend_from_slice(r.take_rest());
            }
            // 1.21.4 wrote the same doubles and floats through `Vec3.STREAM_CODEC`.
            Cb::MoveVehicle => out.extend_from_slice(r.take_rest()),
            Cb::ProjectilePower if self.at(V1_21) => return Ok(Some(false)),
            Cb::UpdateAdvancements => self.advancements(r, out)?,
            Cb::UpdateRecipes if self.old() >= V1_21_2 => self.items().update_recipes(r, out)?,
            Cb::UpdateRecipes if self.old() < V1_20_5 => legacy::recipes(&self.items(), r, out)?,
            Cb::UpdateRecipes => self.items().old_recipes(r, out)?,
            Cb::RecipeBookAdd => self.items().recipe_book_add(r, out)?,
            Cb::PlaceGhostRecipe if self.old() >= V1_21_2 => {
                self.items().place_ghost_recipe(r, out)?;
            }
            _ => return Ok(None),
        }
        Ok(Some(true))
    }

    /// `update_advancements`: the display icon is a stack template from 26.1 on and a stack
    /// before; 1.21.5 added whether to show the advancements screen.
    fn advancements(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        io::bytes(r, out, 1)?;
        let n = io::len(r, 1 << 16, 2)?;
        io::write_len(out, n);
        for _ in 0..n {
            io::string(r, out)?;
            if io::boolean(r, out)? {
                io::string(r, out)?;
            }
            if io::boolean(r, out)? {
                self.component(r, out)?;
                self.component(r, out)?;
                self.items().particle_item(r, out)?;
                io::varint(r, out)?;
                let flags = r.i32()?;
                out.extend_from_slice(&flags.to_be_bytes());
                if flags & 1 != 0 {
                    io::string(r, out)?;
                }
                io::bytes(r, out, 8)?;
            }
            legacy::requirements(r, out, self.at(V1_20_2))?;
            io::bytes(r, out, 1)?;
        }
        let rest = r.take_rest();
        if self.at(V1_21_5) {
            let len = rest.len().checked_sub(1).ok_or(Error::UnexpectedEnd)?;
            out.extend_from_slice(rest.get(..len).ok_or(Error::UnexpectedEnd)?);
        } else {
            out.extend_from_slice(rest);
        }
        Ok(())
    }

    /// Container ids: an unsigned (or, for slots, signed) byte before 1.21.2, a VarInt since.
    /// Whether the packet's container (next in `r`) is the open stonecutter of a client before
    /// 1.21.2.
    fn cutter_open(&self, r: &Reader<'_>) -> Result<bool> {
        if !self.at(V1_21_2) || self.regs.cutter.container.is_none() {
            return Ok(false);
        }
        Ok(self.regs.cutter.container == Some(r.clone().varint()?))
    }

    fn container_id(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        if self.at(V1_21_2) {
            let id = r.varint()?;
            out.push(u8::from_ne_bytes(
                i8::try_from(id).unwrap_or(0).to_ne_bytes(),
            ));
        } else if self.next() >= V1_21_2 {
            io::varint(r, out)?;
        } else {
            io::bytes(r, out, 1)?;
        }
        Ok(())
    }

    /// `CommonPlayerSpawnInfo`: the dimension type is a synchronised registry id; 1.21.2 added
    /// the sea level.
    fn spawn_info(&mut self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        if self.next() < V1_20_5 {
            io::string(r, out)?;
        } else {
            let dim = r.varint()?;
            if let Some(y) = usize::try_from(dim)
                .ok()
                .and_then(|d| self.regs.dimension_min_y.get(d))
            {
                self.regs.min_y = Some(*y);
            }
            let old = self
                .regs
                .older("minecraft:dimension_type", dim)
                .unwrap_or(0);
            if self.old() >= V1_20_5 {
                write_varint(out, old);
            } else {
                // Named before 1.20.5.
                let name = self
                    .regs
                    .legacy
                    .kept_name("minecraft:dimension_type", old)
                    .unwrap_or("minecraft:overworld");
                write_str(out, name);
            }
        }
        io::string(r, out)?;
        io::bytes(r, out, 8 + 1 + 1 + 1 + 1)?;
        if io::boolean(r, out)? {
            io::string(r, out)?;
            io::bytes(r, out, 8)?;
        }
        io::varint(r, out)?;
        if self.at(V1_21_2) {
            r.varint()?;
        } else if self.next() >= V1_21_2 {
            io::varint(r, out)?;
        }
        Ok(())
    }

    /// Heightmaps: a list of (type, long array) from 1.21.5 on, NBT before.
    fn heightmaps(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        // Network NBT: a nameless root compound with one long array per type.
        const NAMES: [&str; 6] = [
            "WORLD_SURFACE_WG",
            "WORLD_SURFACE",
            "OCEAN_FLOOR_WG",
            "OCEAN_FLOOR",
            "MOTION_BLOCKING",
            "MOTION_BLOCKING_NO_LEAVES",
        ];
        if !self.at(V1_21_5) {
            if self.next() >= V1_21_5 {
                return chunk::heightmaps(r, out);
            }
            return legacy::nbt(r, out, self.at(V1_20_2));
        }
        out.push(10);
        let n = io::len(r, 16, 2)?;
        for _ in 0..n {
            let kind = r.varint()?;
            let longs = io::len(r, 1024, 8)?;
            let data = r.take(longs.saturating_mul(8))?;
            let Some(name) = usize::try_from(kind).ok().and_then(|k| NAMES.get(k)) else {
                continue;
            };
            out.push(12);
            out.extend_from_slice(&u16::try_from(name.len()).unwrap_or(0).to_be_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&i32::try_from(longs).unwrap_or(0).to_be_bytes());
            out.extend_from_slice(data);
        }
        out.push(0);
        Ok(())
    }

    /// Chunk sections (or only biome containers): counts, block states, biomes.
    fn sections(&self, data: &[u8], out: &mut Vec<u8>, biomes_only: bool) -> Result<()> {
        let mut r = Reader::new(data);
        let format = chunk::Format {
            len_in: self.next() < V1_21_5,
            len_out: self.old() < V1_21_5,
        };
        let biome_kind = self.regs.biome_kind();
        let biome_map = self.regs.biome_map();
        let block_map = |id| self.block_state(id);
        while r.remaining() > 0 {
            if !biomes_only {
                io::bytes(&mut r, out, 2)?;
                // 26.1 added the fluid count.
                if self.next() >= V26_1 {
                    let fluids = r.take(2)?;
                    if self.old() >= V26_1 {
                        out.extend_from_slice(fluids);
                    }
                }
                chunk::container_in(&mut r, out, block_kind(self.t), &block_map, format)?;
            }
            chunk::container_in(&mut r, out, biome_kind, &biome_map, format)?;
        }
        Ok(())
    }

    /// The block entities of a chunk: packed xz, y, type, NBT. Those of types the older
    /// version lacks are left out; a bed block entity is added for each bed where the older
    /// version has them and the newer not (`sections`: the chunk's sections as written).
    fn block_entities(&self, r: &mut Reader<'_>, out: &mut Vec<u8>, sections: &[u8]) -> Result<()> {
        let t = self.t;
        let named = self.at(V1_20_2);
        let n = io::len(r, 1 << 16, 4)?;
        let mut entries = Vec::new();
        let mut count = 0usize;
        for _ in 0..n {
            let start = entries.len();
            io::bytes(r, &mut entries, 3)?;
            let kind = t.older("minecraft:block_entity_type", r.varint()?);
            write_varint(&mut entries, kind.unwrap_or(0));
            legacy::nbt(r, &mut entries, named)?;
            if kind.is_some() {
                count = count.saturating_add(1);
            } else {
                entries.truncate(start);
            }
        }
        if t.old_bed_block_entity >= 0 {
            let beds = t.old_bed_states;
            let bed = |state: i32| {
                u16::try_from(state).is_ok_and(|s| {
                    let i = beds.partition_point(|b| b.0 <= s);
                    i.checked_sub(1)
                        .and_then(|i| beds.get(i))
                        .is_some_and(|b| s.saturating_sub(b.0) < b.1)
                })
            };
            let min_y = self.regs.min_y.unwrap_or(-64);
            chunk::find_blocks(
                sections,
                self.old() >= V26_1,
                self.old() < V1_21_5,
                &bed,
                &mut |section, index| {
                    let y = i64::from(min_y).saturating_add(
                        i64::try_from(section.saturating_mul(16).saturating_add(index >> 8))
                            .unwrap_or(0),
                    );
                    let xz = u8::try_from((index & 15) << 4 | (index >> 4 & 15)).unwrap_or(0);
                    entries.push(xz);
                    entries.extend_from_slice(&i16::try_from(y).unwrap_or(0).to_be_bytes());
                    write_varint(&mut entries, t.old_bed_block_entity);
                    // No data: Vanilla sends an empty update tag as none.
                    entries.push(0);
                    count = count.saturating_add(1);
                },
            )?;
        }
        io::write_len(out, count);
        out.extend_from_slice(&entries);
        Ok(())
    }

    /// `ItemCost`: item id, count, a component list (exact predicate).
    fn item_cost(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        write_varint(
            out,
            self.t.older("minecraft:item", r.varint()?).unwrap_or(1),
        );
        io::varint(r, out)?;
        self.items().components(r, out)
    }
}
