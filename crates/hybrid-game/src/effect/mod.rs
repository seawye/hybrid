//! Status effects (Vanilla `MobEffect`, `MobEffectInstance`, `LivingEntity.activeEffects`) of
//! players and mobs, potions (`Potion`, `PotionContents`) and the attribute modifiers effects
//! add (`AttributeMap`).
//!
//! - [`MobEffect`] and [`info`]: the 40 effects of 26.3 with their category, colour, particle
//!   and attribute modifier templates.
//! - [`EffectInstance`]: duration, amplifier, flags and the chain of hidden effects
//!   (`MobEffectInstance.update`).
//! - [`ActiveEffects`]: the effects of one living entity: adding with Vanilla's merge rules,
//!   the per-tick effect behaviour through an [`EffectHost`], removal, the synched particles
//!   and the packets for the entity's own client.
//! - [`attribute`]: attribute values with modifiers ([`hybrid_item::effect::attribute`]).
//! - [`potion`]: the potion registry and the `potion_contents` / `suspicious_stew_effects`
//!   components.
//! - [`consume`]: what consuming an item does to the effects (food, potions, milk, honey).

pub(crate) use crate::status::active;
pub mod attribute_map;
pub(crate) mod cloud;
pub(crate) use crate::status::consume;
pub(crate) mod living;
pub(crate) mod thrown;

pub use cloud::{dims_of, tick as cloud_tick};
pub use living::{
    add_in_level, add_lent, add_queued, add_queued_by_plugin, add_queued_from, add_to_entity,
    mob_attribute_base, mob_attributes_update, mob_pairing_attributes, player_death_effects,
    player_equipment_modifiers, player_equipment_update, player_range_update,
    player_speed_instance, player_sprint_update, remove_queued, set_mob_attribute_base,
    sync_player_attributes, update_packet as living_update_packet,
};
pub use thrown::{ThrownPotion, kind_of as thrown_kind_of};

pub use crate::status::{
    ActiveEffects, EffectEvent, EffectHost, HurtKind, can_be_affected, entity_in_named_tag,
    entity_in_tag, inverted_heal_and_harm,
};
pub use hybrid_item::effect::*;
