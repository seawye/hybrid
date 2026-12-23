//! Item stacks below the newest steps. The step to 26.2 keeps only the *portable* data
//! components for clients older than its own version: the ones every step below it can convert
//! (names, lore, damage, enchantments, colours, potions, maps, books, contents) and the ones
//! that decide how an item looks ([`crate::looks`]). Each older step reads them in its newer
//! version's codec and writes them in its older one; their registry ids follow the step's
//! tables.
//!
//! A portable component need not exist in every version: the tables of component types, which
//! are generated from each version's registry, say since when a client knows it. A step whose
//! older version lacks a component reads its value and leaves it out (`item_model` ends at the
//! step to 1.21.1, `tooltip_display` becomes the older hide flags at the step to 1.21.4,
//! [`crate::looks::tooltip`]).
//!
//! Every vanilla item keeps its default components (the client has them built in), so what is
//! lost for older clients is only what a stack changes beyond the portable ones.
//!
//! The way back (creative inventory) goes through the same code, up to the server's version:
//! clients of 26.2 and 26.3 have every component, so theirs are all kept ([`Items::other`]).

use crate::Result;
use crate::common::Registries;
use crate::io;
use crate::items::{self, Maps};
use crate::legacy::V1_20_5;
use crate::looks::copy_sound;
use crate::looks::tooltip::{self, Tooltip};
use crate::step::{V1_21, V1_21_2, V1_21_4, V1_21_5, V26_1, V26_2, V26_4};
use crate::table::{Remap, Tables};
use hybrid_base::jcast;
use hybrid_protocol::Error;
use hybrid_protocol::codec::{Reader, write_varint};
use hybrid_protocol::components::{MAX_LIST, registry_refs_in};

/// The components clients older than 26.2 get (each from the version on that has it), sorted.
pub(crate) const PORTABLE: &[&str] = &[
    "minecraft:banner_patterns",
    "minecraft:base_color",
    "minecraft:block_state",
    "minecraft:bundle_contents",
    "minecraft:charged_projectiles",
    "minecraft:container",
    "minecraft:custom_model_data",
    "minecraft:custom_name",
    "minecraft:damage",
    "minecraft:dyed_color",
    "minecraft:enchantment_glint_override",
    "minecraft:enchantments",
    "minecraft:equippable",
    "minecraft:firework_explosion",
    "minecraft:fireworks",
    "minecraft:item_model",
    "minecraft:item_name",
    "minecraft:lodestone_tracker",
    "minecraft:lore",
    "minecraft:map_id",
    "minecraft:max_damage",
    "minecraft:max_stack_size",
    "minecraft:pot_decorations",
    "minecraft:potion_contents",
    "minecraft:profile",
    "minecraft:rarity",
    "minecraft:repair_cost",
    "minecraft:stored_enchantments",
    "minecraft:tooltip_display",
    "minecraft:tooltip_style",
    "minecraft:trim",
    "minecraft:unbreakable",
    "minecraft:writable_book_content",
    "minecraft:written_book_content",
];

/// The components the steps from 26.2 to the server's version cannot take over with only their
/// registry ids rewritten: their codec changed or they hold stacks that may have such ones.
const RESHAPED: &[&str] = &[
    "minecraft:bundle_contents",
    "minecraft:charged_projectiles",
    "minecraft:container",
    "minecraft:equippable",
    "minecraft:pot_decorations",
    "minecraft:sulfur_cube_content",
    "minecraft:tooltip_display",
    "minecraft:use_remainder",
];

/// Most container and bundle levels a stack may be nested in (a shulker box in a bundle in a
/// shulker box is two).
const MAX_NESTING: u8 = 4;
/// The same for stacks of 26.2 and 26.3 clients, which see every level.
const MAX_NESTING_FULL: u8 = 32;
/// Hidden effects under one effect (`hybrid_protocol::components::MAX_HIDDEN_EFFECTS`).
pub(crate) const MAX_EFFECT_DEPTH: u8 = 32;

/// Most bytes of a stack from an older client, with room for forms longer than the server's.
const MAX_CLIENT_STACK: usize = 2 * hybrid_protocol::item::MAX_PATCH_BYTES;

/// Whether older clients get a component.
pub(crate) fn portable(name: &str) -> bool {
    PORTABLE.binary_search(&name).is_ok()
}

/// How a patch holds its values: as they are (trusted) or each after its length (untrusted,
/// from clients since 1.21.5).
#[derive(Clone, Copy)]
pub(crate) enum Form {
    Trusted,
    Delimited,
}

/// Writes one component (type, value) of a patch.
pub(crate) fn write_component(out: &mut Vec<u8>, t: i32, value: &[u8], form: Form) {
    write_varint(out, t);
    if matches!(form, Form::Delimited) {
        io::write_len(out, value.len());
    }
    out.extend_from_slice(value);
}

/// The stack of a 26.2 or 26.3 client's `set_creative_mode_slot` (the rest of the packet) in
/// the step's newer version. `false`: the server cannot read it, the packet is dropped.
pub(crate) fn creative_stack(t: &Tables, r: &mut Reader<'_>, out: &mut Vec<u8>) -> bool {
    let items = Items {
        t,
        // Its synchronised entries are the server's.
        regs: &Registries::default(),
        clientbound: false,
        depth: 0,
    };
    items.client_stack(r, out).is_ok()
}

/// Translation direction of one step.
#[derive(Clone, Copy)]
pub(crate) struct Items<'a> {
    pub t: &'a Tables,
    pub regs: &'a Registries,
    /// Server to client (newer → older) or the reverse.
    pub clientbound: bool,
    /// Stacks this one is nested in (containers, bundles).
    pub depth: u8,
}

impl Items<'_> {
    pub(crate) fn from(&self) -> i32 {
        if self.clientbound {
            self.t.next_protocol
        } else {
            self.t.protocol
        }
    }

    pub(crate) fn to(&self) -> i32 {
        if self.clientbound {
            self.t.protocol
        } else {
            self.t.next_protocol
        }
    }

    /// The direction for the stacks inside a component of this one, up to the most levels.
    pub(crate) fn nested(&self) -> Result<Self> {
        // The steps after this one stop at the lower limit: drop deeper stacks here already.
        let full = self.from() >= V26_2 && !(self.clientbound && self.to() < V26_2);
        let max = if full { MAX_NESTING_FULL } else { MAX_NESTING };
        if self.depth >= max {
            return Err(Error::Invalid("item nesting"));
        }
        Ok(Self {
            depth: self.depth.saturating_add(1),
            ..*self
        })
    }

    /// A static registry id in the target version.
    pub(crate) fn id(&self, registry: &str, id: i32) -> Option<i32> {
        if self.clientbound {
            self.t.older(registry, id)
        } else {
            self.t.newer(registry, id)
        }
    }

    /// A synchronised registry id in the target version.
    pub(crate) fn dynamic(&self, registry: &str, id: i32) -> Option<i32> {
        if self.clientbound {
            return self.regs.older(registry, id);
        }
        match self.regs.get(registry) {
            Some(d) => d
                .to_old
                .iter()
                .zip(&d.fallback)
                .position(|(&o, &fallback)| o == id && !fallback)
                .and_then(|i| i32::try_from(i).ok()),
            None => Some(id),
        }
    }

    /// An enchantment id: synchronised from 1.21 on, a static registry before.
    fn enchantment(&self, id: i32) -> Option<i32> {
        let (from, to) = (self.from(), self.to());
        if from >= V1_21 && to >= V1_21 {
            return self.dynamic("minecraft:enchantment", id);
        }
        if from < V1_21 && to < V1_21 {
            return Some(id);
        }
        // The step 1.20.5 ↔ 1.21: by name between the static and the synchronised registry.
        let names = self.regs.dropped("minecraft:enchantment")?;
        if self.clientbound {
            let name = names.get(usize::try_from(id).ok()?)?;
            let i = self.t.old_enchantments.iter().position(|n| n == name)?;
            i32::try_from(i).ok()
        } else {
            let name = self.t.old_enchantments.get(usize::try_from(id).ok()?)?;
            let i = names.iter().position(|n| n == name)?;
            i32::try_from(i).ok()
        }
    }

    /// The target id of a component type, if the target version has it.
    pub(crate) fn component_type(&self, id: i32) -> Option<i32> {
        if !self.clientbound && self.t.protocol == V26_2 {
            return crate::v26_2::component_to_new(id);
        }
        self.id("minecraft:data_component_type", id)
    }

    /// The component types of the step's older version, by id.
    fn old_component_types(&self) -> &'static [&'static str] {
        crate::STEPS
            .iter()
            .find(|t| t.next_protocol == self.t.protocol)
            .map_or(&[], |t| t.new_data_component_types)
    }

    /// The target id of a component type by name.
    pub(crate) fn target_type(&self, name: &str) -> Option<i32> {
        let names = if self.clientbound {
            self.old_component_types()
        } else {
            self.t.new_data_component_types
        };
        let i = names.iter().position(|n| *n == name)?;
        i32::try_from(i).ok()
    }

    /// The name of a component type of the source version.
    pub(crate) fn component_name(&self, id: i32) -> Option<&'static str> {
        let (names, id) = match (self.clientbound, self.component_type(id)) {
            (true, _) => (self.t.new_data_component_types, id),
            (false, Some(new)) => (self.t.new_data_component_types, new),
            // Only the older version has it.
            (false, None) => (self.old_component_types(), id),
        };
        names.get(usize::try_from(id).ok()?).copied()
    }

    /// A component of a 26.2 or 26.3 client with the registry ids of the newer version. The
    /// codecs are the server's, except that the sound of `consumable` became optional in 26.4.
    fn other(&self, t: i32, name: &str, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        let t = u16::try_from(t).map_err(|_| Error::Invalid("component type"))?;
        let mut refs = Vec::new();
        if name != "minecraft:consumable" {
            return items::value_to_old(t, r, out, &ToNewer(*self), &mut refs);
        }
        let mut value = Vec::new();
        io::bytes(r, &mut value, 4)?;
        io::varint(r, &mut value)?;
        self.sound_to_optional(r, &mut value, copy_sound)?;
        let head = value.len();
        value.extend_from_slice(r.rest());
        let mut v = Reader::new(&value);
        let mut new = Vec::new();
        items::value_to_old(t, &mut v, &mut new, &ToNewer(*self), &mut refs)?;
        if self.to() < V26_4 {
            // 26.3 still requires the sound.
            let empty = crate::generated::v26_3::OLD_SOUND_EVENT_INTENTIONALLY_EMPTY;
            crate::v26_3::consumable(&new, out, empty)?;
        } else {
            out.extend_from_slice(&new);
        }
        let used = value.len().saturating_sub(v.remaining());
        r.skip(used.checked_sub(head).ok_or(Error::UnexpectedEnd)?)
    }

    /// `ItemStack.OPTIONAL_STREAM_CODEC`: count, then item and patch unless empty.
    pub(crate) fn stack(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        if self.to() < V1_20_5 {
            return crate::legacy::stack(self, r, out);
        }
        let count = r.varint()?;
        if count <= 0 {
            write_varint(out, 0);
            return Ok(());
        }
        let item = r.varint()?;
        if let Some(item) = self.id("minecraft:item", item) {
            write_varint(out, count);
            write_varint(out, item);
            self.patch(r, out)
        } else {
            // An item the target version lacks: nothing (clientbound items always map).
            self.patch(r, &mut Vec::new())?;
            write_varint(out, 0);
            Ok(())
        }
    }

    /// `ItemStackTemplate` (26.1): item, count, patch.
    pub(crate) fn template(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        let item = r.varint()?;
        write_varint(out, self.id("minecraft:item", item).unwrap_or(1));
        io::varint(r, out)?;
        self.patch(r, out)
    }

    /// The item particle's item: a template from 26.1 on, a stack before.
    pub(crate) fn particle_item(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        match (self.from() >= V26_1, self.to() >= V26_1) {
            (true, true) => self.template(r, out),
            (false, false) => self.stack(r, out),
            (true, false) => {
                let item = r.varint()?;
                let count = r.varint()?;
                write_varint(out, count.max(1));
                write_varint(out, self.id("minecraft:item", item).unwrap_or(1));
                self.patch(r, out)
            }
            (false, true) => {
                let count = r.varint()?;
                let item = if count > 0 { r.varint()? } else { 1 };
                write_varint(out, self.id("minecraft:item", item).unwrap_or(1));
                write_varint(out, count.max(1));
                if count > 0 {
                    self.patch(r, out)
                } else {
                    write_varint(out, 0);
                    write_varint(out, 0);
                    Ok(())
                }
            }
        }
    }

    /// `DataComponentPatch` (trusted): components of other than the portable types cannot be
    /// read; such a stack fails (the packet is dropped).
    pub(crate) fn patch(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        self.patch_as(r, out, Form::Trusted, Form::Trusted)
    }

    fn patch_as(
        &self,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
        read: Form,
        write: Form,
    ) -> Result<()> {
        let added = io::len(r, 256, 1)?;
        let removed = io::len(r, 256, 1)?;
        let (kept, values) = self.typed(r, added, read, write)?;
        let mut removals = Vec::new();
        let mut kept_removed = 0usize;
        for _ in 0..removed {
            if let Some(t) = self.component_type(r.varint()?) {
                write_varint(&mut removals, t);
                kept_removed = kept_removed.saturating_add(1);
            }
        }
        io::write_len(out, kept);
        io::write_len(out, kept_removed);
        out.extend_from_slice(&values);
        out.extend_from_slice(&removals);
        Ok(())
    }

    /// A list of typed components (an exact component predicate of a merchant cost).
    pub(crate) fn components(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        let n = io::len(r, 256, 1)?;
        let (kept, values) = self.typed(r, n, Form::Trusted, Form::Trusted)?;
        io::write_len(out, kept);
        out.extend_from_slice(&values);
        Ok(())
    }

    /// `n` components (type, value): how many the target keeps and their bytes. Types that
    /// cannot be read are left out where their length is known and fail otherwise.
    fn typed(
        &self,
        r: &mut Reader<'_>,
        n: usize,
        read: Form,
        write: Form,
    ) -> Result<(usize, Vec<u8>)> {
        let mut values = Vec::new();
        let mut kept = 0usize;
        let mut tooltip = Tooltip::new(self);
        // A value of the server that this code cannot convert is left out: its packet has more
        // than this one component.
        let skips = self.clientbound && self.from() >= V26_2 && matches!(read, Form::Trusted);
        for _ in 0..n {
            let t = r.varint()?;
            let mut own;
            let value = match read {
                Form::Trusted => &mut *r,
                Form::Delimited => {
                    let len = io::len(r, 1 << 20, 1)?;
                    own = Reader::new(r.take(len)?);
                    &mut own
                }
            };
            let start = value.rest();
            let at = value.clone();
            let mut v = Vec::new();
            let name = self.component_name(t);
            // Clients of 26.2 and 26.3 have every component the newer version has.
            let full = self.from() >= V26_2 && self.component_type(t).is_some();
            let keep = match name {
                Some(name) if tooltip.read(self, name, value)? => Ok(false),
                Some(name) if full && !RESHAPED.contains(&name) => {
                    self.other(t, name, value, &mut v).map(|()| true)
                }
                Some(name) if full || self.reads(name) => self.component(name, value, &mut v),
                _ if matches!(read, Form::Delimited) => continue,
                _ => Err(Error::Invalid(
                    "data component an older version cannot read",
                )),
            };
            let keep = match keep {
                Err(_) if skips => {
                    *value = at;
                    self.skip(t, value)?;
                    false
                }
                keep => keep?,
            };
            if matches!(read, Form::Delimited) && value.remaining() != 0 {
                return Err(Error::Invalid("data component length"));
            }
            if keep
                && let Some(name) = name
                && let Some(t) = self.component_type(t)
            {
                let used = start.len().saturating_sub(value.remaining());
                write_component(&mut values, t, &v, write);
                kept = kept.saturating_add(1);
                let value = start.get(..used).unwrap_or_default();
                tooltip.kept(self, name, value, values.len());
            }
        }
        kept = kept.saturating_add(tooltip.finish(self, &mut values, write)?);
        Ok((kept, values))
    }

    /// Skips a value of component type `t` of the source version, 26.2 or newer: its codecs are
    /// the server's.
    fn skip(&self, t: i32, r: &mut Reader<'_>) -> Result<()> {
        let codec = |t: u16| {
            let newest = crate::step::to_newest;
            newest("minecraft:data_component_type", self.from(), i32::from(t))
        };
        let t = u16::try_from(t).map_err(|_| Error::Invalid("component type"))?;
        let len = registry_refs_in(t, r.rest(), &mut Vec::new(), &codec)?;
        r.skip(len)
    }

    /// Whether [`Self::component`] reads a component of the source version.
    fn reads(&self, name: &str) -> bool {
        portable(name) || self.from() < V1_21_5 && tooltip::OLD_TYPES.contains(&name)
    }

    /// A stack a client sends for its creative inventory: trusted codec before 1.21.5,
    /// length-prefixed values from then on.
    pub(crate) fn client_stack(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        // The server takes no larger stack: not worth translating.
        if r.remaining() > MAX_CLIENT_STACK {
            return Err(Error::Invalid("item stack size"));
        }
        if self.from() < V1_20_5 {
            return crate::legacy::client_stack(self, r, out, true);
        }
        let count = r.varint()?;
        if count <= 0 {
            write_varint(out, 0);
            return Ok(());
        }
        let item = self
            .id("minecraft:item", r.varint()?)
            .ok_or(Error::Invalid("item unknown to the newer version"))?;
        write_varint(out, count);
        write_varint(out, item);
        let form = |protocol: i32| {
            if protocol >= V1_21_5 {
                Form::Delimited
            } else {
                Form::Trusted
            }
        };
        self.patch_as(r, out, form(self.from()), form(self.to()))
    }

    /// A stack in a container click before 1.21.5, for a newer version: item and count, the
    /// components left out (from 1.21.5 on the server only compares hashes and sends the slot
    /// again when they differ).
    pub(crate) fn click_stack(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        if self.from() < V1_20_5 {
            return crate::legacy::client_stack(self, r, out, false);
        }
        let count = r.varint()?;
        if count <= 0 {
            if self.to() >= V1_21_5 {
                out.push(0);
            } else {
                write_varint(out, 0);
            }
            return Ok(());
        }
        let item = r.varint()?;
        self.patch(r, &mut Vec::new())?;
        let item = self.id("minecraft:item", item).unwrap_or(1);
        if self.to() >= V1_21_5 {
            // HashedStack: present, item, count, no added or removed component hashes.
            out.push(1);
            write_varint(out, item);
            write_varint(out, count);
            out.extend_from_slice(&[0, 0]);
        } else {
            write_varint(out, count);
            write_varint(out, item);
            out.extend_from_slice(&[0, 0]);
        }
        Ok(())
    }

    /// `potion_contents`: potion, color, custom effects and (1.21.2) custom name.
    #[inline]
    fn potion_contents(
        &self,
        from: i32,
        to: i32,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<()> {
        if io::boolean(r, out)? {
            let potion = r.varint()?;
            write_varint(out, self.id("minecraft:potion", potion).unwrap_or(0));
        }
        if io::boolean(r, out)? {
            io::bytes(r, out, 4)?;
        }
        let n = io::len(r, MAX_LIST, 7)?;
        let mut list = Vec::new();
        let mut kept = 0usize;
        for _ in 0..n {
            let effect = r.varint()?;
            let mut details = Vec::new();
            effect_details(r, &mut details, 0)?;
            if let Some(effect) = self.id("minecraft:mob_effect", effect) {
                write_varint(&mut list, effect);
                list.extend_from_slice(&details);
                kept = kept.saturating_add(1);
            }
        }
        io::write_len(out, kept);
        out.extend_from_slice(&list);
        // Custom name (1.21.2).
        let mut custom = Vec::new();
        if from >= V1_21_2 {
            if io::boolean(r, &mut custom)? {
                io::string(r, &mut custom)?;
            }
        } else {
            custom.push(0);
        }
        if to >= V1_21_2 {
            out.extend_from_slice(&custom);
        }
        Ok(())
    }

    /// `custom_model_data`: lists from 1.21.4 on, one integer before. `false` drops it.
    #[inline]
    fn custom_model_data(
        from: i32,
        to: i32,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<bool> {
        if from >= V1_21_4 {
            let mut value = Vec::new();
            let floats = io::len(r, MAX_LIST, 4)?;
            let mut first = None;
            io::write_len(&mut value, floats);
            for _ in 0..floats {
                let f = r.f32()?;
                first.get_or_insert(f);
                value.extend_from_slice(&f.to_be_bytes());
            }
            let flags = io::len(r, MAX_LIST, 1)?;
            io::write_len(&mut value, flags);
            io::bytes(r, &mut value, flags)?;
            let strings = io::len(r, MAX_LIST, 1)?;
            io::write_len(&mut value, strings);
            for _ in 0..strings {
                io::string(r, &mut value)?;
            }
            let colors = io::len(r, MAX_LIST, 4)?;
            io::write_len(&mut value, colors);
            io::bytes(r, &mut value, colors.saturating_mul(4))?;
            if to >= V1_21_4 {
                out.extend_from_slice(&value);
            } else {
                // Before 1.21.4 one integer: the first float.
                let Some(f) = first else { return Ok(false) };
                let v = f.clamp(-2.0e9, 2.0e9).round();
                #[allow(clippy::as_conversions, reason = "in range after the clamp")]
                write_varint(out, jcast::f2i(v));
            }
        } else {
            let v = r.varint()?;
            if to >= V1_21_4 {
                #[allow(clippy::as_conversions, reason = "lossless for model numbers")]
                let f = jcast::i2f(v);
                out.push(1);
                out.extend_from_slice(&f.to_be_bytes());
                out.extend_from_slice(&[0, 0, 0]);
            } else {
                write_varint(out, v);
            }
        }
        Ok(true)
    }

    /// `container`: optional stacks (templates with a presence flag from 26.1 on).
    #[inline]
    fn container(&self, from: i32, to: i32, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        let nested = self.nested()?;
        // Optional stacks: templates with a presence flag from 26.1 on.
        let n = io::len(r, 256, 1)?;
        io::write_len(out, n);
        for _ in 0..n {
            let present = if from >= V26_1 {
                r.u8()? != 0
            } else {
                let mut peek = r.clone();
                let present = peek.varint()? > 0;
                if !present {
                    r.varint()?;
                }
                present
            };
            if !present {
                if to >= V26_1 {
                    out.push(0);
                } else {
                    write_varint(out, 0);
                }
                continue;
            }
            if to >= V26_1 {
                out.push(1);
            }
            nested.particle_item(r, out)?;
        }
        Ok(())
    }

    /// One portable component value from the source into the target version. `false` drops it.
    pub(crate) fn component(
        &self,
        name: &str,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<bool> {
        let (from, to) = (self.from(), self.to());
        // `show_in_tooltip` flags until 1.21.4 (1.21.5 moved them to `tooltip_display`).
        let read_show = |r: &mut Reader<'_>| -> Result<bool> {
            if from < V1_21_5 {
                Ok(r.u8()? != 0)
            } else {
                Ok(true)
            }
        };
        let write_show = |out: &mut Vec<u8>, show: bool| {
            if to < V1_21_5 {
                out.push(u8::from(show));
            }
        };
        match name.trim_start_matches("minecraft:") {
            "max_stack_size" | "max_damage" | "damage" | "rarity" | "repair_cost" | "map_id"
            | "base_color" => {
                io::varint(r, out)?;
            }
            "enchantment_glint_override" => io::bytes(r, out, 1)?,
            "custom_name" | "item_name" => io::nbt(r, out)?,
            "lore" => {
                let n = io::len(r, 256, 1)?;
                io::write_len(out, n);
                for _ in 0..n {
                    io::nbt(r, out)?;
                }
            }
            "unbreakable" => {
                let show = read_show(r)?;
                write_show(out, show);
            }
            "dyed_color" => {
                io::bytes(r, out, 4)?;
                let show = read_show(r)?;
                write_show(out, show);
            }
            "enchantments" | "stored_enchantments" => {
                let n = io::len(r, MAX_LIST, 2)?;
                let mut list = Vec::new();
                let mut kept = 0usize;
                for _ in 0..n {
                    let id = r.varint()?;
                    let level = r.varint()?;
                    if let Some(id) = self.enchantment(id) {
                        write_varint(&mut list, id);
                        write_varint(&mut list, level);
                        kept = kept.saturating_add(1);
                    }
                }
                io::write_len(out, kept);
                out.extend_from_slice(&list);
                let show = read_show(r)?;
                write_show(out, show);
            }
            "potion_contents" => self.potion_contents(from, to, r, out)?,
            "custom_model_data" => return Self::custom_model_data(from, to, r, out),
            "container" => self.container(from, to, r, out)?,
            "bundle_contents" | "charged_projectiles" => {
                let nested = self.nested()?;
                let n = io::len(r, MAX_LIST, 3)?;
                io::write_len(out, n);
                for _ in 0..n {
                    nested.particle_item(r, out)?;
                }
            }
            "writable_book_content" => {
                let n = io::len(r, MAX_LIST, 2)?;
                io::write_len(out, n);
                for _ in 0..n {
                    io::string(r, out)?;
                    if io::boolean(r, out)? {
                        io::string(r, out)?;
                    }
                }
            }
            "written_book_content" => {
                // Title (filterable), author, generation, pages (filterable components),
                // resolved.
                io::string(r, out)?;
                if io::boolean(r, out)? {
                    io::string(r, out)?;
                }
                io::string(r, out)?;
                io::varint(r, out)?;
                let n = io::len(r, MAX_LIST, 2)?;
                io::write_len(out, n);
                // Pages may hold click events (1.21.5 changed their shape).
                let old_events = self.clientbound
                    && self.t.protocol < crate::step::V1_21_5
                    && self.t.next_protocol >= crate::step::V1_21_5;
                for _ in 0..n {
                    io::component(r, out, old_events)?;
                    if io::boolean(r, out)? {
                        io::component(r, out, old_events)?;
                    }
                }
                io::bytes(r, out, 1)?;
            }
            "trim" => {
                // Material and pattern holders: registry id + 1, or 0 and an inline value.
                let mut ok = true;
                for registry in ["minecraft:trim_material", "minecraft:trim_pattern"] {
                    let id = r.varint()?;
                    if id == 0 {
                        return Err(Error::Invalid("inline trim"));
                    }
                    match self.dynamic(registry, id.saturating_sub(1)) {
                        Some(old) => write_varint(out, old.saturating_add(1)),
                        None => ok = false,
                    }
                }
                let show = read_show(r)?;
                write_show(out, show);
                return Ok(ok);
            }
            _ => return self.look(name, r, out),
        }
        Ok(true)
    }
}

/// The ids of a step's newer version in a value of its older one (for [`Items::other`]).
struct ToNewer<'a>(Items<'a>);

impl Maps for ToNewer<'_> {
    fn registry(&self, name: &str) -> Option<&'static Remap> {
        (self.0.t.remap)(name)
    }

    fn id(&self, registry: &str, id: i32) -> Option<i32> {
        self.0.id(registry, id)
    }

    fn component(&self, t: u16) -> Option<u16> {
        self.0
            .component_type(i32::from(t))
            .and_then(|t| u16::try_from(t).ok())
    }

    fn codec_type(&self, t: u16) -> Option<u16> {
        crate::step::to_newest(
            "minecraft:data_component_type",
            self.0.t.next_protocol,
            i32::from(self.component(t)?),
        )
    }
}

/// `MobEffectInstance.Details`: amplifier, duration, ambient, particles, icon, and optionally
/// the hidden effect underneath (recursive; the same in every version).
fn effect_details(r: &mut Reader<'_>, out: &mut Vec<u8>, depth: u8) -> Result<()> {
    if depth > MAX_EFFECT_DEPTH {
        return Err(Error::Invalid("effect details too deep"));
    }
    io::varint(r, out)?;
    io::varint(r, out)?;
    io::bytes(r, out, 3)?;
    if io::boolean(r, out)? {
        effect_details(r, out, depth.saturating_add(1))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn portable_is_sorted() {
        assert!(super::PORTABLE.windows(2).all(|w| w.first() < w.last()));
    }
}
