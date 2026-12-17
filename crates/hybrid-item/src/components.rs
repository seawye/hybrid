//! Helpers over single item components that several areas share (crossbow projectiles, pot
//! sherds, dyes, map ids and decorations).

use hybrid_base::BlockPos;
use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::codec::{Reader, write_varint};
use hybrid_protocol::components::ids;

use crate::item::ItemStack;

/// The loaded projectiles (`charged_projectiles`).
pub fn charged(stack: &ItemStack) -> Vec<ItemStack> {
    let Some(value) = stack.component(ids::CHARGED_PROJECTILES) else {
        return Vec::new();
    };
    let mut r = Reader::new(value);
    let Ok(n) = r.varint() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for _ in 0..n.clamp(0, 1024) {
        match ItemStack::decode_template(&mut r) {
            Ok(s) => out.push(s),
            Err(_) => break,
        }
    }
    out
}

/// Sets `charged_projectiles`; no projectiles is the crossbow's default (empty) value.
pub fn set_charged(stack: &mut ItemStack, projectiles: &[ItemStack]) {
    if projectiles.is_empty() {
        if let Some(p) = stack.patch.as_deref_mut() {
            p.unset(ids::CHARGED_PROJECTILES);
            if p.is_empty() {
                stack.patch = None;
            }
        }
        return;
    }
    let mut out = Vec::new();
    write_varint(&mut out, i32::try_from(projectiles.len()).unwrap_or(0));
    for s in projectiles {
        s.encode_template(&mut out);
    }
    stack.set_component(ids::CHARGED_PROJECTILES, out.into_boxed_slice());
}

/// The sherd items of a `minecraft:pot_decorations` value in the order a cracked pot drops
/// them (left, back, front, right); sides without one are skipped.
pub fn sherds_of(value: &[u8]) -> Vec<ItemStack> {
    {
        let mut r = hybrid_protocol::codec::Reader::new(value);
        // back, left, right, front
        let mut sides: [ItemStack; 4] = Default::default();
        for side in &mut sides {
            match ItemStack::decode_template_optional(&mut r) {
                Ok(stack) => *side = stack,
                Err(_) => return Vec::new(),
            }
        }
        let [back, left, right, front] = sides;
        [left, back, front, right]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect()
    }
}

/// The `dye` component of a stack (patched or the item's default), as a `DyeColor` id.
#[inline]
pub fn dye_color(stack: &ItemStack) -> Option<i32> {
    let v = crate::item_nbt::effective_component(stack, ids::DYE)?;
    Reader::new(&v).varint().ok()
}

/// `MapItemSavedData.MAX_SCALE`.
pub const MAX_SCALE: i8 = 4;

/// `MapPostProcessing`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostProcessing {
    /// `LOCK`.
    Lock,
    /// `SCALE`.
    Scale,
}

/// The `map_id` of a stack.
#[inline]
pub fn map_id(stack: &ItemStack) -> Option<i32> {
    stack
        .component(ids::MAP_ID)
        .and_then(|v| Reader::new(v).varint().ok())
}

/// Sets the `map_id` of a stack.
#[inline]
pub fn set_map_id(stack: &mut ItemStack, id: i32) {
    let mut out = Vec::with_capacity(5);
    write_varint(&mut out, id);
    stack.set_component(ids::MAP_ID, out.into_boxed_slice());
}

/// Sets `map_post_processing`.
pub fn set_post_processing(stack: &mut ItemStack, value: PostProcessing) {
    let id = match value {
        PostProcessing::Lock => 0,
        PostProcessing::Scale => 1,
    };
    stack.set_component(ids::MAP_POST_PROCESSING, Box::new([id]));
}

/// The stack's `map_decorations` as a compound (empty without).
pub fn decorations_nbt(stack: &ItemStack) -> Compound {
    use hybrid_protocol::codec::DecodeLimited;
    stack
        .component(ids::MAP_DECORATIONS)
        .and_then(|v| {
            hybrid_protocol::types::Nbt::decode_limited(&mut Reader::new(v), 1 << 21).ok()
        })
        .and_then(|n| match n.0 {
            Some(Tag::Compound(c)) => Some(c),
            _ => None,
        })
        .unwrap_or_default()
}

/// Copies the `map_id` of `from` onto `stack` and adds `from`'s decorations to the stack's
/// (`ExplorationMapFunction.run` on a stack that is not empty: its item stays).
pub fn take_exploration_map(stack: &mut ItemStack, from: &ItemStack) {
    use hybrid_protocol::codec::Encode;
    if let Some(id) = from.component(ids::MAP_ID) {
        stack.set_component(ids::MAP_ID, id.into());
    }
    let added = decorations_nbt(from);
    if added.is_empty() {
        return;
    }
    let mut c = decorations_nbt(stack);
    for (k, v) in added.iter() {
        c.insert(k, v.clone());
    }
    let mut out = Vec::new();
    hybrid_protocol::types::Nbt(Some(Tag::Compound(c))).encode(&mut out);
    stack.set_component(ids::MAP_DECORATIONS, out.into_boxed_slice());
}

/// `MapItemSavedData.addTargetDecoration`: a decoration at `pos` in the stack's
/// `map_decorations`.
pub fn add_target_decoration(stack: &mut ItemStack, pos: BlockPos, key: &str, kind: &str) {
    use hybrid_protocol::codec::Encode;
    let mut c = decorations_nbt(stack);
    let mut entry = Compound::new();
    entry.insert("type", Tag::String(kind.to_owned()));
    entry.insert("x", Tag::Double(f64::from(pos.x)));
    entry.insert("z", Tag::Double(f64::from(pos.z)));
    entry.insert("rotation", Tag::Float(180.0));
    c.insert(key, Tag::Compound(entry));
    let mut out = Vec::new();
    hybrid_protocol::types::Nbt(Some(Tag::Compound(c))).encode(&mut out);
    stack.set_component(ids::MAP_DECORATIONS, out.into_boxed_slice());
}
