//! The `set` of entity properties that only the entity store holds. The world's and an event's
//! `hybrid.entities` share it, so that a handler of an event that lends the entities writes
//! them as outside events, as on Paper.

use hybrid_abi::entities::prop;
use hybrid_abi::{Value, value_tag};
use hybrid_game::entities::Entities;
use hybrid_game::mob::MemoryType;
use hybrid_item::effect::potion::PotionContents;
use hybrid_plugin_host::api::{Error, Result, keys};

use super::{
    body_props, combat_props, entity_gaps, entity_objects, mob_more_props, mob_state_props,
    object_state_props, player_props,
};

/// Writes `p` of `entity`, `None` where it needs more than the entity store.
pub(super) fn set(ents: &mut Entities, entity: u128, p: u32, value: &Value) -> Option<Result<()>> {
    if p == prop::PLAYER_SPECTATOR_TARGET {
        return Some(player_props::set_spectator_target(ents, entity, value).map_err(Error::code));
    }
    if matches!(
        p,
        prop::CLEAR_POTION_COLOR | prop::CLEAR_BASE_POTION | prop::FORGET_MEMORY
    ) {
        return Some(clear_field(ents, entity, p, value));
    }
    entity_objects::set(ents, entity, p, value)
        .or_else(|| entity_gaps::set_stored(ents, entity, p, value))
        .or_else(|| body_props::set(ents, entity, p, value))
        .or_else(|| combat_props::set(ents, entity, p, value))
        .or_else(|| mob_state_props::set_stored(ents, entity, p, value))
        .or_else(|| mob_more_props::set(ents, entity, p, value))
        .or_else(|| object_state_props::set(ents, entity, p, value))
        .map(|r| r.map_err(Error::code))
}

/// Whether `p`, which [`set`] left, needs the whole world: a player's own view distance, a
/// piglin's dance, a sniffer's state.
pub(super) fn needs_world(p: u32) -> bool {
    entity_gaps::ours(p) || mob_state_props::needs_tick(p)
}

/// `Mob.setMemory(..., null)` and the potion clears of clouds and arrows.
fn clear_field(ents: &mut Entities, entity: u128, p: u32, value: &Value) -> Result<()> {
    let id = player_props::any_entity(ents, entity).map_err(Error::code)?;
    if p == prop::FORGET_MEMORY {
        if value.tag != value_tag::KEY {
            return Err(Error::invalid("expected a memory key"));
        }
        let name = keys::require(value.key)?;
        let name = name.strip_prefix("minecraft:").unwrap_or(name);
        let memory = MemoryType::ALL
            .into_iter()
            .find(|m| m.name() == name && m.serializable())
            .ok_or_else(|| Error::invalid("unknown serialized memory"))?;
        let brain = ents
            .mob_mut(id)
            .and_then(|m| m.brain.as_deref_mut())
            .filter(|b| b.is_registered(memory))
            .ok_or_else(|| Error::invalid("memory is not registered"))?;
        brain.erase(memory);
        return Ok(());
    }
    if value.tag != value_tag::BOOL || value.i != 1 {
        return Err(Error::invalid("expected true to clear a potion field"));
    }
    let clear = |contents: &mut PotionContents| {
        if p == prop::CLEAR_BASE_POTION {
            contents.potion.take().is_some()
        } else {
            contents.custom_color.take().is_some()
        }
    };
    let changed = if let Some(cloud) = ents.cloud_mut(id) {
        clear(&mut cloud.contents)
    } else if let Some(arrow) = ents.arrow_mut(id) {
        let mut contents = PotionContents::of_stack(&arrow.item);
        if !clear(&mut contents) {
            return Ok(());
        }
        arrow.item.set_component(
            hybrid_protocol::components::ids::POTION_CONTENTS,
            contents.encode(),
        );
        true
    } else {
        return Err(Error::invalid("expected a cloud or arrow"));
    };
    if changed && let Some(mut entity) = ents.store.get_mut(id) {
        entity.mark_data_dirty();
    }
    Ok(())
}
