//! Items: the item crate's stacks, components and tool rules ([`hybrid_item::item`]) and the
//! rules that also read the game data's enchantment effects.

pub use hybrid_item::item::*;

use hybrid_protocol::components::ids;

/// The `attribute_modifiers` of a stack for `attribute` while worn in `slot`, as
/// `(operation, amount)`, followed by those of its enchantments (`minecraft:attributes`).
pub fn attribute_modifiers(
    game_data: Option<&hybrid_gamedata::GameData>,
    stack: &ItemStack,
    slot: EquipmentSlot,
    attribute: &str,
    out: &mut Vec<(u8, f64)>,
) {
    if stack.is_empty() {
        return;
    }
    if let Some(id) = attribute_id(attribute) {
        match patched(stack, ids::ATTRIBUTE_MODIFIERS) {
            Patched::Value(v) => {
                for m in read_attribute_modifiers(v).unwrap_or_default() {
                    if m.attribute == id && slot_group_matches(m.slot_group, slot) {
                        out.push((m.operation, m.amount));
                    }
                }
            }
            Patched::Removed => {}
            Patched::Default => {
                for m in item_id(stack).info().modifiers {
                    if m.attribute == id && slot_group_matches(m.slot, slot) {
                        out.push((m.operation, m.amount));
                    }
                }
            }
        }
    }
    if let Some(data) = game_data {
        data.enchants
            .attribute_modifiers(stack, slot, attribute, out);
    }
}

/// [`attribute_modifiers`] with the modifiers' ids, as `(id, operation, amount)`.
pub fn attribute_modifier_ids(
    game_data: Option<&hybrid_gamedata::GameData>,
    stack: &ItemStack,
    slot: EquipmentSlot,
    attribute: &str,
    out: &mut Vec<(String, u8, f64)>,
) {
    if stack.is_empty() {
        return;
    }
    if let Some(id) = attribute_id(attribute) {
        match patched(stack, ids::ATTRIBUTE_MODIFIERS) {
            Patched::Value(v) => {
                for m in read_attribute_modifiers(v).unwrap_or_default() {
                    if m.attribute == id && slot_group_matches(m.slot_group, slot) {
                        out.push((m.id, m.operation, m.amount));
                    }
                }
            }
            Patched::Removed => {}
            Patched::Default => {
                for m in item_id(stack).info().modifiers {
                    if m.attribute == id && slot_group_matches(m.slot, slot) {
                        out.push((m.id.to_owned(), m.operation, m.amount));
                    }
                }
            }
        }
    }
    if let Some(data) = game_data {
        data.enchants
            .attribute_modifier_ids(stack, slot, attribute, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sword_attack_damage_and_speed() {
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let sword = ItemStack::new(hybrid_data::item::ids::DIAMOND_SWORD.0, 1);
        let mut damage = Vec::new();
        attribute_modifiers(
            game_data,
            &sword,
            EquipmentSlot::MainHand,
            "minecraft:attack_damage",
            &mut damage,
        );
        assert!((attribute_value(1.0, &damage, 0.0, 2048.0) - 7.0).abs() < 1e-9);
        let mut speed = Vec::new();
        attribute_modifiers(
            game_data,
            &sword,
            EquipmentSlot::MainHand,
            "minecraft:attack_speed",
            &mut speed,
        );
        assert!((attribute_value(4.0, &speed, 0.0, 1024.0) - 1.6).abs() < 1e-6);
        // In the off hand it does nothing.
        let mut off = Vec::new();
        attribute_modifiers(
            game_data,
            &sword,
            EquipmentSlot::OffHand,
            "minecraft:attack_damage",
            &mut off,
        );
        assert!(off.is_empty(), "{off:?}");
    }

    #[test]
    fn patched_modifiers_weapon_and_damage() {
        use hybrid_data::item::ids as items;
        let data: Option<&hybrid_gamedata::GameData> = None;
        let mut stick = ItemStack::new(items::STICK.0, 1);
        let attack = attribute_id("minecraft:attack_damage").unwrap();
        // One modifier: attribute, id, amount, add_value, mainhand, default display.
        let mut wire = vec![1u8, u8::try_from(attack).unwrap()];
        wire.push(14);
        wire.extend_from_slice(b"minecraft:test");
        wire.extend(3.0f64.to_be_bytes());
        wire.extend([0, 1, 0]);
        stick.set_component(ids::ATTRIBUTE_MODIFIERS, wire.into_boxed_slice());
        let mut damage = Vec::new();
        attribute_modifiers(
            data,
            &stick,
            EquipmentSlot::MainHand,
            "minecraft:attack_damage",
            &mut damage,
        );
        assert_eq!(damage, vec![(0, 3.0)]);
        // A sword whose modifiers are removed has none.
        let mut sword = ItemStack::new(items::DIAMOND_SWORD.0, 1);
        sword.remove_component(ids::ATTRIBUTE_MODIFIERS);
        let mut none = Vec::new();
        attribute_modifiers(
            data,
            &sword,
            EquipmentSlot::MainHand,
            "minecraft:attack_damage",
            &mut none,
        );
        assert!(none.is_empty(), "{none:?}");
        // `weapon` from the patch.
        assert!(weapon(&stick).is_none());
        stick.set_component(ids::WEAPON, vec![2, 0, 0, 0, 0].into_boxed_slice());
        assert_eq!(weapon(&stick).map(|w| w.item_damage_per_attack), Some(2));
        // `!damage` makes a sword unbreakable in effect.
        let mut sword = ItemStack::new(items::DIAMOND_SWORD.0, 1);
        assert!(is_damageable(&sword));
        sword.remove_component(ids::DAMAGE);
        assert!(!is_damageable(&sword));
    }
}
