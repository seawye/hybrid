//! The portable components ([`crate::portable`]) that decide how an item looks: item model,
//! worn equipment, tooltip, player heads, banners, fireworks, charged crossbows, decorated
//! pots, block states and lodestone compasses.
//!
//! What a client's version has no field for is left out, and the way back fills in the
//! server's default. Vanilla's own model of an item the client lacks becomes the model of the
//! item's stand-in, which is what such a stack shows itself.

use crate::Result;
use crate::common;
use crate::io;
use crate::portable::Items;
use crate::step::{V1_21_2, V1_21_5, V1_21_6, V1_21_9, V26_3, V26_4, newest_item_to, to_newest};
use hybrid_protocol::Error;
use hybrid_protocol::codec::{Reader, write_str, write_varint};

pub(crate) mod tooltip;

/// `EquipmentSlot.SADDLE` (1.21.5).
const SLOT_SADDLE: i32 = 7;

/// The one item renamed since item models exist (1.21.9): newer and older name.
const CHAIN: (&str, &str) = ("minecraft:iron_chain", "minecraft:chain");

/// `item_model` for the version of protocol `protocol` (at least 1.21.2).
pub(crate) fn item_model_to_old(value: &[u8], protocol: i32, out: &mut Vec<u8>) -> Result<()> {
    let model = Reader::new(value).string(io::MAX_STRING)?;
    let known = newest_item_to(protocol, model)
        .and_then(|id| to_newest("minecraft:item", protocol, id))
        .and_then(|id| hybrid_data::registry::ITEM.name(id))
        .unwrap_or(model);
    write_str(
        out,
        if known == CHAIN.0 && protocol < V1_21_9 {
            CHAIN.1
        } else {
            known
        },
    );
    Ok(())
}

impl Items<'_> {
    /// One component value from the source into the target version ([`Items::component`]).
    /// `false` drops it.
    pub(crate) fn look(&self, name: &str, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<bool> {
        match name.trim_start_matches("minecraft:") {
            "item_model" => self.item_model(r, out)?,
            "tooltip_style" => io::string(r, out)?,
            "hide_tooltip" | "hide_additional_tooltip" => {}
            "attribute_modifiers" => tooltip::hidden_modifiers(r, out)?,
            "tooltip_display" => self.tooltip_display(r, out)?,
            "equippable" => return self.equippable(r, out),
            "profile" => self.profile(r, out)?,
            "banner_patterns" => self.banner_patterns(r, out)?,
            "firework_explosion" => firework_explosion(r, out)?,
            "fireworks" => {
                io::varint(r, out)?;
                let n = io::len(r, 256, 5)?;
                io::write_len(out, n);
                for _ in 0..n {
                    firework_explosion(r, out)?;
                }
            }
            "pot_decorations" => self.pot_decorations(r, out)?,
            "block_state" => {
                let n = io::len(r, 1 << 16, 2)?;
                io::write_len(out, n);
                for _ in 0..n {
                    io::string(r, out)?;
                    io::string(r, out)?;
                }
            }
            "lodestone_tracker" => {
                // Dimension and position, tracked.
                if io::boolean(r, out)? {
                    io::string(r, out)?;
                    io::bytes(r, out, 8)?;
                }
                io::bytes(r, out, 1)?;
            }
            // No look, but they hold a stack.
            "use_remainder" | "sulfur_cube_content" => self.nested()?.template(r, out)?,
            _ => return Err(Error::Invalid("data component")),
        }
        Ok(true)
    }

    fn item_model(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        if self.clientbound {
            let mut value = Vec::new();
            io::string(r, &mut value)?;
            // The step to 1.21.1 leaves the component out.
            return item_model_to_old(&value, self.to().max(V1_21_2), out);
        }
        let model = r.string(io::MAX_STRING)?;
        let renamed = model == CHAIN.1 && self.from() < V1_21_9 && self.to() >= V1_21_9;
        write_str(out, if renamed { CHAIN.0 } else { model });
        Ok(())
    }

    /// `equippable`: slot, equip sound, asset, camera overlay, allowed entities, flags, and
    /// since 1.21.5 equipping by interaction, since 1.21.6 shearing with its sound. The sounds
    /// are optional since 26.4; before, `intentionally_empty` stands for none.
    fn equippable(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<bool> {
        let (from, to) = (self.from(), self.to());
        let slot = io::varint(r, out)?;
        let sound = |r: &mut Reader<'_>, out: &mut Vec<u8>| {
            if from < V26_4 && to >= V26_4 {
                self.sound_to_optional(r, out, |r, out| self.sound(r, out))
            } else {
                self.sound(r, out)
            }
        };
        sound(r, out)?;
        for _ in 0..2 {
            if io::boolean(r, out)? {
                io::string(r, out)?;
            }
        }
        if io::boolean(r, out)? {
            self.holder_set("minecraft:entity_type", r, out)?;
        }
        io::bytes(r, out, 3)?;
        let interact = from >= V1_21_5 && r.u8()? != 0;
        if to >= V1_21_5 {
            out.push(u8::from(interact));
        }
        let mut shearing = Vec::new();
        if from >= V1_21_6 {
            io::bytes(r, &mut shearing, 1)?;
            sound(r, &mut shearing)?;
        } else if to >= V1_21_6 {
            shearing.push(0);
            let empty = crate::STEPS
                .iter()
                .find(|t| t.protocol == to)
                .map_or(0, |t| t.old_intentionally_empty);
            write_varint(&mut shearing, empty.saturating_add(1));
        }
        if to >= V1_21_6 {
            out.extend_from_slice(&shearing);
        }
        Ok(slot != SLOT_SADDLE || to >= V1_21_5)
    }

    /// A sound holder: a registry id + 1, or 0 and the event itself. An id the older version
    /// lacks becomes the event by name, and the name the id again on the way back.
    fn sound(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        if self.clientbound {
            return common::sound(self.t, r, out);
        }
        let mut peek = r.clone();
        let id = peek.varint()?;
        if id != 0 {
            let id = self
                .t
                .newer("minecraft:sound_event", id.saturating_sub(1))
                .ok_or(Error::Invalid("sound event"))?;
            write_varint(out, id.saturating_add(1));
            *r = peek;
            return Ok(());
        }
        let name = peek.string(io::MAX_STRING)?;
        if peek.u8()? == 0
            && let Some((id, _)) = self.t.sound_added.iter().find(|(_, n)| *n == name)
        {
            write_varint(out, i32::from(*id).saturating_add(1));
            *r = peek;
            return Ok(());
        }
        copy_sound(r, out)
    }

    /// A required sound (before 26.4) as an optional one, written by `sound`:
    /// `intentionally_empty` is none.
    pub(crate) fn sound_to_optional(
        &self,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
        sound: impl FnOnce(&mut Reader<'_>, &mut Vec<u8>) -> Result<()>,
    ) -> Result<()> {
        let mut peek = r.clone();
        if peek.varint()? == self.t.old_intentionally_empty.saturating_add(1) {
            *r = peek;
            out.push(0);
            return Ok(());
        }
        out.push(1);
        sound(r, out)
    }

    /// A `HolderSet` of a static registry: a tag name (0) or n - 1 ids; ids the target version
    /// lacks leave it.
    fn holder_set(&self, registry: &str, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        let n = r.varint()?;
        if n == 0 {
            write_varint(out, 0);
            return io::string(r, out);
        }
        let mut ids = Vec::new();
        let mut kept = 1i32;
        for _ in 1..n {
            if let Some(id) = self.id(registry, r.varint()?) {
                write_varint(&mut ids, id);
                kept = kept.saturating_add(1);
            }
        }
        write_varint(out, kept);
        out.extend_from_slice(&ids);
        Ok(())
    }

    /// `profile`: optional name and id, properties before 1.21.9; since then a complete or a
    /// partial profile and the skin's replaced parts.
    fn profile(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        let (old, new) = (self.from() < V1_21_9, self.to() >= V1_21_9);
        let (mut name, mut id) = (None, None);
        if !old && r.u8()? != 0 {
            id = Some(r.take(16)?);
            name = Some(r.string(io::MAX_STRING)?);
        } else {
            if r.u8()? != 0 {
                name = Some(r.string(io::MAX_STRING)?);
            }
            if r.u8()? != 0 {
                id = Some(r.take(16)?);
            }
        }
        if let (true, Some(name), Some(id)) = (new, name, id) {
            out.push(1);
            out.extend_from_slice(id);
            write_str(out, name);
        } else {
            if new {
                out.push(0);
            }
            out.push(u8::from(name.is_some()));
            if let Some(name) = name {
                write_str(out, name);
            }
            out.push(u8::from(id.is_some()));
            out.extend_from_slice(id.unwrap_or_default());
        }
        let n = io::len(r, 16, 3)?;
        io::write_len(out, n);
        for _ in 0..n {
            io::string(r, out)?;
            io::string(r, out)?;
            if io::boolean(r, out)? {
                io::string(r, out)?;
            }
        }
        let mut skin = Vec::new();
        if old {
            skin.extend_from_slice(&[0; 4]);
        } else {
            // Body, cape and elytra textures, model.
            for _ in 0..3 {
                if io::boolean(r, &mut skin)? {
                    io::string(r, &mut skin)?;
                }
            }
            if io::boolean(r, &mut skin)? {
                io::bytes(r, &mut skin, 1)?;
            }
        }
        if new {
            out.extend_from_slice(&skin);
        }
        Ok(())
    }

    /// `banner_patterns`: pattern holders (registry id + 1, or 0 and an inline pattern) with
    /// their colour; patterns the target version lacks are left out.
    fn banner_patterns(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        let n = io::len(r, 1 << 16, 2)?;
        let mut layers = Vec::new();
        let mut kept = 0usize;
        for _ in 0..n {
            let id = r.varint()?;
            let known = if id == 0 {
                write_varint(&mut layers, 0);
                io::string(r, &mut layers)?;
                io::string(r, &mut layers)?;
                true
            } else if let Some(id) = self.dynamic("minecraft:banner_pattern", id.saturating_sub(1))
            {
                write_varint(&mut layers, id.saturating_add(1));
                true
            } else {
                false
            };
            let color = r.varint()?;
            if known {
                write_varint(&mut layers, color);
                kept = kept.saturating_add(1);
            }
        }
        io::write_len(out, kept);
        out.extend_from_slice(&layers);
        Ok(())
    }

    /// `pot_decorations`: up to four item ids before 26.3, where brick is a plain side; four
    /// optional stack templates since then.
    fn pot_decorations(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        if self.from() >= V26_3 {
            let nested = self.nested()?;
            for _ in 0..4 {
                if io::boolean(r, out)? {
                    nested.template(r, out)?;
                }
            }
            return Ok(());
        }
        let n = io::len(r, 4, 1)?;
        let new = self.to() >= V26_3;
        if !new {
            io::write_len(out, n);
        }
        for i in 0..4 {
            let item = if i < n { Some(r.varint()?) } else { None };
            if !new {
                if let Some(item) = item {
                    write_varint(out, self.id("minecraft:item", item).unwrap_or(1));
                }
                continue;
            }
            match item
                .filter(|&i| i != crate::generated::v26_2::OLD_ITEM_BRICK)
                .and_then(|i| self.id("minecraft:item", i))
            {
                Some(item) => {
                    out.push(1);
                    write_varint(out, item);
                    out.extend_from_slice(&[1, 0, 0]);
                }
                None => out.push(0),
            }
        }
        Ok(())
    }
}

/// A sound holder as it is.
pub(crate) fn copy_sound(r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    if io::varint(r, out)? == 0 {
        io::string(r, out)?;
        if io::boolean(r, out)? {
            io::bytes(r, out, 4)?;
        }
    }
    Ok(())
}

/// `FireworkExplosion`: shape, colours, fade colours, trail, twinkle (the same everywhere).
fn firework_explosion(r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    io::varint(r, out)?;
    for _ in 0..2 {
        let n = io::len(r, 1 << 16, 4)?;
        io::write_len(out, n);
        io::bytes(r, out, n.saturating_mul(4))?;
    }
    io::bytes(r, out, 2)
}
