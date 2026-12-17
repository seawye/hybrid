//! Item stacks of 1.12 to 1.19 (`{id, Count, Damage, tag}`) and their nested block entities,
//! entities and items.
//!
//! Until 1.20.5 the `BlockEntityTag` and `EntityTag` of an item's `tag` are typed by the item id
//! (the schema hook `V99.addNames`, applied at every step here). Their own fixes are run by
//! their walkers after the item's: no item fix reads data a nested fix changes, except
//! `ItemStackSpawnEggFix` of 3209, which reads the entity id after the entity renames of
//! 1483 to 2509, so the entity is walked right before that step.

mod fixes;
mod renames;

use std::borrow::Cow;

use hybrid_nbt::{Compound, Tag};

use super::{block, block_entity, entity, steps};
use crate::{Ctx, compound_mut, get_str, list_mut};

/// An item stack value (`ITEM_STACK`).
pub(super) fn item(tag: &mut Tag, cx: Ctx) {
    if let Tag::Compound(c) = tag {
        stack(c, cx);
    }
}

pub(super) use crate::ensure_namespaced;

/// Namespaces an id in place.
fn namespace(id: &mut String) {
    if let Cow::Owned(namespaced) = ensure_namespaced(id) {
        *id = namespaced;
    }
}

/// An item stack compound: its own fixes of every step, then its nested objects.
fn stack(c: &mut Compound, cx: Ctx) {
    let mut entity_walked = false;
    let mut first = true;
    for key in steps(cx) {
        if first {
            // The typed read of `ITEM_NAME` namespaces the id.
            if let Some(Tag::String(id)) = c.get_mut("id") {
                namespace(id);
            }
            first = false;
        }
        add_names(c);
        if key >= 3209_0 && !entity_walked {
            walk_entity(c, cx.child());
            entity_walked = true;
        }
        step(c, key);
    }
    if !entity_walked {
        walk_entity(c, cx.child());
    }
    children(c, cx.child());
}

/// `V99.addNames` with the maps of `V704` and `V705`.
fn add_names(c: &mut Compound) {
    let id = get_str(c, "id").map_or_else(String::new, |id| ensure_namespaced(id).into_owned());
    if let Some(tag) = compound_mut(c, "tag") {
        crate::item::add_names(&id, tag);
    }
}

/// The fixes of one version step of an item stack's own fields.
fn step(c: &mut Compound, key: i32) {
    match key {
        1451_3 => fixes::map_id(c),
        1451_4 => fixes::flatten(c),
        1451_5 => {
            fixes::remove_block_entity(c);
            fixes::spawn_egg(c);
        }
        1458_0 => fixes::custom_name(c),
        1494_0 => fixes::enchantment_names(c),
        1803_0 => fixes::lore(c),
        1948_0 => fixes::ominous_banner(c),
        2514_0 => fixes::uuids(c),
        2523_0 => fixes::attribute_names(c),
        // `ItemRenameFix`, `GoatHornIdFix`, `FilteredBooksFix`, `ItemStackSpawnEggFix`,
        // `EffectDurationFix`, shared with structure templates.
        2679_0.. => crate::legacy::item(c, key),
        _ => {
            if let Some(Tag::String(id)) = c.get_mut("id")
                && let Some(new) = renames::renamed(id, renames::renames(key))
            {
                new.clone_into(id);
            }
        }
    }
}

/// The entity of `tag.EntityTag` (`ENTITY_TREE`).
fn walk_entity(c: &mut Compound, cx: Ctx) {
    if let Some(tag) = compound_mut(c, "tag")
        && let Some(entity) = tag.get_mut("EntityTag")
    {
        entity::entity_tree(entity, cx);
    }
}

/// The nested objects of the item's tag but the entity (`V99.itemStackTag`): the block entity,
/// the items of bundles and crossbows, and the block names of adventure mode predicates.
fn children(c: &mut Compound, cx: Ctx) {
    let Some(tag) = compound_mut(c, "tag") else {
        return;
    };
    if let Some(block_entity) = compound_mut(tag, "BlockEntityTag") {
        block_entity::block_entity(block_entity, cx);
    }
    for field in ["Items", "ChargedProjectiles"] {
        for nested in list_mut(tag, field).into_iter().flatten() {
            item(nested, cx);
        }
    }
    for field in ["CanDestroy", "CanPlaceOn"] {
        for name in list_mut(tag, field).into_iter().flatten() {
            if let Tag::String(name) = name {
                block::block_name(name, cx);
            }
        }
    }
}
