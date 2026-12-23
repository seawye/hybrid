//! What a tooltip hides. Since 1.21.5 `tooltip_display` hides the whole tooltip or lists the
//! components it does not show (since 26.4 behind a flag that splits long lines). Before,
//! - `hide_tooltip` hid the whole tooltip,
//! - trims, colours, enchantments, unbreakable and attribute modifiers had a flag of their own,
//! - `hide_additional_tooltip` hid what the item itself adds (potion effects, book authors, …).
//!
//! The step 1.21.4 ↔ 1.21.5 converts between the two as Vanilla's `TooltipDisplayComponentFix`
//! does. Attribute modifiers are not portable: hidden ones become an empty list with its flag
//! off, which hides the modifiers the item has by default and is never sent back as a list.

use crate::Result;
use crate::io;
use crate::portable::{Form, Items, write_component};
use crate::step::{V1_21_5, V26_4};
use hybrid_protocol::Error;
use hybrid_protocol::codec::{Reader, write_varint};

const DISPLAY: &str = "minecraft:tooltip_display";
const HIDE_TOOLTIP: &str = "minecraft:hide_tooltip";
const HIDE_ADDITIONAL: &str = "minecraft:hide_additional_tooltip";
const MODIFIERS: &str = "minecraft:attribute_modifiers";

/// The components before 1.21.5 that only this module writes.
pub(crate) const OLD_TYPES: &[&str] = &[HIDE_TOOLTIP, HIDE_ADDITIONAL, MODIFIERS];

/// The portable components whose value ended with a `show_in_tooltip` flag before 1.21.5.
const FLAGGED: &[&str] = &[
    "minecraft:dyed_color",
    "minecraft:enchantments",
    "minecraft:stored_enchantments",
    "minecraft:trim",
    "minecraft:unbreakable",
];

/// What `hide_additional_tooltip` hid (`CONVERTED_ADDITIONAL_TOOLTIP_TYPES`).
const ADDITIONAL: &[&str] = &[
    "minecraft:banner_patterns",
    "minecraft:bees",
    "minecraft:block_entity_data",
    "minecraft:block_state",
    "minecraft:bundle_contents",
    "minecraft:charged_projectiles",
    "minecraft:container",
    "minecraft:container_loot",
    "minecraft:firework_explosion",
    "minecraft:fireworks",
    "minecraft:instrument",
    "minecraft:map_id",
    "minecraft:painting/variant",
    "minecraft:pot_decorations",
    "minecraft:potion_contents",
    "minecraft:tropical_fish/pattern",
    "minecraft:written_book_content",
];

/// `tooltip_display` in the 26.4 codec with the older ids `older` gives; `lines`: keep 26.4's
/// `split_lines` flag. Hidden types the older version lacks leave the list.
pub(crate) fn to_old(
    value: &[u8],
    out: &mut Vec<u8>,
    lines: bool,
    older: &dyn Fn(i32) -> Option<i32>,
) -> Result<()> {
    let mut r = Reader::new(value);
    let split = r.u8()?;
    if lines {
        out.push(split);
    }
    display(&mut r, out, older)
}

/// `hide_tooltip` and the hidden component types.
fn display(
    r: &mut Reader<'_>,
    out: &mut Vec<u8>,
    target: &dyn Fn(i32) -> Option<i32>,
) -> Result<()> {
    io::bytes(r, out, 1)?;
    let n = io::len(r, 1024, 1)?;
    let mut types = Vec::new();
    let mut kept = 0usize;
    for _ in 0..n {
        if let Some(t) = target(r.varint()?) {
            write_varint(&mut types, t);
            kept = kept.saturating_add(1);
        }
    }
    io::write_len(out, kept);
    out.extend_from_slice(&types);
    Ok(())
}

/// `attribute_modifiers` before 1.21.5 as [`Tooltip::finish`] writes them: none, hidden.
pub(super) fn hidden_modifiers(r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    if r.varint()? != 0 || r.u8()? != 0 {
        return Err(Error::Invalid("attribute modifiers"));
    }
    out.extend_from_slice(&[0, 0]);
    Ok(())
}

impl Items<'_> {
    /// `tooltip_display` between two versions that have it.
    pub(super) fn tooltip_display(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        if self.from() >= V26_4 {
            r.u8()?;
        }
        if self.to() >= V26_4 {
            // Vanilla's default.
            out.push(1);
        }
        display(r, out, &|t| self.component_type(t))
    }
}

/// The tooltip of one patch in the step 1.21.4 ↔ 1.21.5; does nothing in the others.
pub(crate) struct Tooltip {
    active: bool,
    hide: bool,
    additional: bool,
    hidden: Vec<&'static str>,
    /// The patch's components that `hide_additional_tooltip` is about.
    present: Vec<&'static str>,
    /// Where the values written for 1.21.4 have their `show_in_tooltip` flags.
    flags: Vec<(&'static str, usize)>,
}

impl Tooltip {
    pub(crate) fn new(items: &Items<'_>) -> Self {
        Self {
            active: (items.from() < V1_21_5) != (items.to() < V1_21_5),
            hide: false,
            additional: false,
            hidden: Vec::new(),
            present: Vec::new(),
            flags: Vec::new(),
        }
    }

    /// Reads component `name` if the other version has it in another form.
    pub(crate) fn read(
        &mut self,
        items: &Items<'_>,
        name: &str,
        r: &mut Reader<'_>,
    ) -> Result<bool> {
        if !self.active {
            return Ok(false);
        }
        match name {
            DISPLAY => {
                self.hide = r.u8()? != 0;
                for _ in 0..io::len(r, 1024, 1)? {
                    self.hidden.extend(items.component_name(r.varint()?));
                }
            }
            // The newer version has a component of this name, too.
            MODIFIERS if !items.clientbound => {
                hidden_modifiers(r, &mut Vec::new())?;
                self.hidden.push(MODIFIERS);
            }
            HIDE_TOOLTIP => self.hide = true,
            HIDE_ADDITIONAL => self.additional = true,
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Component `name`, read from `value`, was written up to `end` of the target's values.
    pub(crate) fn kept(&mut self, items: &Items<'_>, name: &'static str, value: &[u8], end: usize) {
        if !self.active {
            return;
        }
        if ADDITIONAL.contains(&name) {
            self.present.push(name);
        } else if FLAGGED.contains(&name) {
            if items.clientbound {
                self.flags.push((name, end.saturating_sub(1)));
            } else if value.last() == Some(&0) {
                self.hidden.push(name);
            }
        }
    }

    /// Adds what the target version says about the tooltip to the patch's `values`; returns
    /// how many components that are.
    pub(crate) fn finish(
        mut self,
        items: &Items<'_>,
        values: &mut Vec<u8>,
        form: Form,
    ) -> Result<usize> {
        if !self.active {
            return Ok(0);
        }
        let mut added = 0usize;
        let mut add = |values: &mut Vec<u8>, name: &str, value: &[u8]| -> Result<()> {
            let t = items
                .target_type(name)
                .ok_or(Error::Invalid("tooltip component"))?;
            write_component(values, t, value, form);
            added = added.saturating_add(1);
            Ok(())
        };
        if items.clientbound {
            for (name, at) in &self.flags {
                if self.hidden.contains(name)
                    && let Some(flag) = values.get_mut(*at)
                {
                    *flag = 0;
                }
            }
            if self.hide {
                add(values, HIDE_TOOLTIP, &[])?;
            }
            if self.hidden.contains(&MODIFIERS) {
                add(values, MODIFIERS, &[0, 0])?;
            }
            // Only if it hides nothing the stack should show.
            if self.hidden.iter().any(|n| ADDITIONAL.contains(n))
                && self.present.iter().all(|n| self.hidden.contains(n))
            {
                add(values, HIDE_ADDITIONAL, &[])?;
            }
            return Ok(added);
        }
        if self.additional {
            self.hidden.append(&mut self.present);
        }
        if self.hide || !self.hidden.is_empty() {
            let mut value = vec![u8::from(self.hide)];
            io::write_len(&mut value, self.hidden.len());
            for name in &self.hidden {
                let t = items
                    .target_type(name)
                    .ok_or(Error::Invalid("tooltip component"))?;
                write_varint(&mut value, t);
            }
            add(values, DISPLAY, &value)?;
        }
        Ok(added)
    }
}
