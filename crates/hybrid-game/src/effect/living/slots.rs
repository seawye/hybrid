//! The attributes the items of changed equipment slots touch.

use super::Attribute;
use crate::state::PlayerData;

/// Adds to `changed` every attribute a modifier of the item in one of `slots` (ordinals)
/// names: `handleEquipmentChanges` removes and adds those modifiers again.
pub(super) fn touched_attributes(
    data: Option<&hybrid_gamedata::GameData>,
    player: &PlayerData,
    slots: &[u8],
    changed: &mut Vec<Attribute>,
) {
    let mut list = Vec::new();
    for slot in crate::entity_data::EQUIPMENT_SLOTS {
        let stack = player.inventory.equipment(slot);
        if !slots.contains(&slot.ordinal()) || stack.is_empty() {
            continue;
        }
        for (i, a) in hybrid_data::entity::ATTRIBUTES.iter().enumerate() {
            let Ok(id) = u8::try_from(i) else {
                break;
            };
            list.clear();
            crate::item::attribute_modifier_ids(data, stack, slot, a.name, &mut list);
            if !list.is_empty() && !changed.contains(&Attribute(id)) {
                changed.push(Attribute(id));
            }
        }
    }
}
