//! The static facts of entries of built-in registries that `hybrid.data` gives as JSON from
//! `registry_entry` (2.5: game rules, mob effects, game events; 2.6: attributes, point of
//! interest types, items, data component types; potions; entity types): what the game defines
//! in its code instead of in data packs.

use hybrid_data::block::{BlockId, BlockState, INSTRUMENTS, STATE_COUNT};
use hybrid_data::item::ItemId;
use hybrid_data::names;
use hybrid_data::registry::{DATA_COMPONENT_TYPE, GAME_EVENT};
use hybrid_game::effect::{Category, MobEffect, Operation, attribute::Attribute};
use hybrid_game::level;
use hybrid_game::poi::PoiType;
use hybrid_game::recipe::crafting_remainder;
use hybrid_game::survival::{Rule, RuleType};
use hybrid_protocol::components_nbt::is_transient;
use serde_json::{Value, json};

/// The entry's facts as JSON, `None` for other registries or unknown entries.
pub(super) fn entry(registry: &str, entry: &str) -> Option<String> {
    let value = match registry {
        names::registry::GAME_RULE => game_rule(entry)?,
        names::registry::MOB_EFFECT => mob_effect(entry)?,
        names::registry::POTION => potion(entry)?,
        names::registry::ENTITY_TYPE => entity_type(entry)?,
        names::registry::GAME_EVENT => event(entry)?,
        names::registry::ATTRIBUTE => attribute(entry)?,
        names::registry::POINT_OF_INTEREST_TYPE => poi_type(entry)?,
        names::registry::ITEM => item(entry)?,
        names::registry::DATA_COMPONENT_TYPE => component(entry)?,
        names::registry::BLOCK => block(entry)?,
        _ => return None,
    };
    Some(value.to_string())
}

fn game_rule(name: &str) -> Option<Value> {
    let info = Rule::by_name(name)?.info();
    Some(match info.kind {
        RuleType::Bool => json!({"type": "bool", "default": info.default != 0}),
        RuleType::Int { min, max } => {
            json!({"type": "int", "default": info.default, "min": min, "max": max})
        }
    })
}

fn mob_effect(name: &str) -> Option<Value> {
    let info = MobEffect::by_name(name)?.info();
    let category = match info.category {
        Category::Beneficial => "beneficial",
        Category::Harmful => "harmful",
        Category::Neutral => "neutral",
    };
    let modifiers: Vec<Value> = info
        .modifiers
        .iter()
        .map(|m| {
            let operation = match m.operation {
                Operation::AddValue => "add_value",
                Operation::AddMultipliedBase => "add_multiplied_base",
                Operation::AddMultipliedTotal => "add_multiplied_total",
            };
            json!({
                "attribute": m.attribute.name(),
                "id": m.id,
                "amount": m.amount,
                "operation": operation,
            })
        })
        .collect();
    Some(json!({
        "category": category,
        "color": info.color,
        "instantaneous": info.instantaneous,
        "attribute_modifiers": modifiers,
    }))
}

/// A potion's effects (`Potion.getEffects`), as a `potion_contents` component lists them.
fn potion(name: &str) -> Option<Value> {
    let id = hybrid_data::registry::POTION.id(name)?;
    let effects: Vec<Value> = hybrid_game::effect::potion::potion_effects(id)
        .iter()
        .map(|e| {
            json!({
                "id": e.effect.key(),
                "duration": e.duration,
                "amplifier": e.amplifier,
                "ambient": e.ambient,
                "show_particles": e.visible,
                "show_icon": e.show_icon,
            })
        })
        .collect();
    Some(json!({ "effects": effects }))
}

/// The default attribute bases of an entity type (`DefaultAttributes`), by attribute key; none
/// for a type that is not living.
fn entity_type(name: &str) -> Option<Value> {
    let info = hybrid_data::entity::EntityTypeId::by_name(name)?.info();
    let attributes: serde_json::Map<String, Value> = info
        .attributes
        .iter()
        .filter_map(|&(id, base)| {
            let a = hybrid_data::entity::ATTRIBUTES.get(usize::from(id))?;
            Some((a.name.to_owned(), json!(base)))
        })
        .collect();
    Some(json!({ "attributes": attributes }))
}

fn event(name: &str) -> Option<Value> {
    let id = GAME_EVENT.id(name)?;
    Some(json!({
        "notification_radius": level::notification_radius(id),
        "vibration_frequency": level::frequency(id),
    }))
}

fn attribute(name: &str) -> Option<Value> {
    let a = Attribute::by_name(name)?;
    let (min, max) = a.range();
    Some(json!({
        "default": a.default_value(),
        "min": min,
        "max": max,
        "sentiment": a.sentiment(),
    }))
}

/// `PoiType`: the block states of the type (`matchingStates`), `maxTickets` and `validRange`.
fn poi_type(name: &str) -> Option<Value> {
    let ty = PoiType::by_name(name)?;
    let states: Vec<String> = (0..STATE_COUNT)
        .filter_map(|i| u16::try_from(i).ok().map(BlockState))
        .filter(|&s| PoiType::of_state(s) == Some(ty))
        .map(super::state_text)
        .collect();
    Some(json!({
        "states": states,
        "max_tickets": ty.max_tickets(),
        "valid_range": ty.valid_range(),
    }))
}

/// `Item.getCraftingRemainder`: the item key, missing for none.
fn item(name: &str) -> Option<Value> {
    let id = ItemId::by_name(name)?;
    Some(match crafting_remainder(id.0) {
        Some(r) => json!({"crafting_remainder": ItemId(r).name()}),
        None => json!({}),
    })
}

/// `DataComponentType.isTransient`, inverted: whether the component is saved with item stacks.
fn component(name: &str) -> Option<Value> {
    let id = DATA_COMPONENT_TYPE.id(name)?;
    Some(json!({"persistent": !is_transient(id)}))
}

/// `BlockState.instrument()` of the block's default state as its serialized name.
fn block(name: &str) -> Option<Value> {
    let state = BlockId::by_name(name)?.default_state();
    let instrument = INSTRUMENTS.get(usize::from(state.misc().instrument))?;
    Some(json!({"instrument": instrument}))
}

#[cfg(test)]
mod tests {
    use super::entry;
    use serde_json::{Value, json};

    fn facts(registry: &str, name: &str) -> Value {
        let text = entry(registry, name).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or(Value::Null)
    }

    #[test]
    fn attributes_have_bounds_and_sentiment() {
        let health = facts("minecraft:attribute", "minecraft:max_health");
        assert_eq!(
            health,
            json!({"default": 20.0, "min": 1.0, "max": 1024.0, "sentiment": "positive"})
        );
        let fall = facts("minecraft:attribute", "fall_damage_multiplier");
        assert_eq!(fall["sentiment"], "negative");
        assert_eq!(
            facts("minecraft:attribute", "gravity")["sentiment"],
            "neutral"
        );
        assert!(entry("minecraft:attribute", "minecraft:nothing").is_none());
    }

    #[test]
    fn poi_types_list_their_states() {
        let meeting = facts("minecraft:point_of_interest_type", "minecraft:meeting");
        assert_eq!(meeting["max_tickets"], 32);
        assert_eq!(meeting["valid_range"], 6);
        let states = meeting["states"].as_array().cloned().unwrap_or_default();
        assert_ne!(states, Vec::<Value>::new());
        assert!(
            states
                .iter()
                .all(|s| s.as_str().is_some_and(|s| s.starts_with("minecraft:bell")))
        );
    }

    #[test]
    fn items_components_and_blocks() {
        assert_eq!(
            facts("minecraft:item", "minecraft:water_bucket"),
            json!({"crafting_remainder": "minecraft:bucket"})
        );
        assert_eq!(facts("minecraft:item", "stone"), json!({}));
        let component = |n| facts("minecraft:data_component_type", n)["persistent"].clone();
        assert_eq!(component("minecraft:custom_name"), json!(true));
        assert_eq!(component("minecraft:creative_slot_lock"), json!(false));
        let instrument = |n| facts("minecraft:block", n)["instrument"].clone();
        assert_eq!(instrument("minecraft:stone"), json!("basedrum"));
        assert_eq!(instrument("minecraft:dirt"), json!("harp"));
        assert_eq!(instrument("minecraft:player_head"), json!("custom_head"));
    }

    #[test]
    fn potions_list_their_effects() {
        let effects = |n| facts("minecraft:potion", n)["effects"].clone();
        assert_eq!(
            effects("minecraft:long_swiftness"),
            json!([{"id": "minecraft:speed", "duration": 9600, "amplifier": 0, "ambient": false,
                "show_particles": true, "show_icon": true}])
        );
        assert_eq!(effects("minecraft:water"), json!([]));
    }

    #[test]
    fn entity_types_list_their_default_attributes() {
        let attributes = |n| facts("minecraft:entity_type", n)["attributes"].clone();
        let stand = attributes("minecraft:armor_stand");
        assert_eq!(stand["minecraft:max_health"], json!(20.0));
        assert!(stand.get("minecraft:attack_damage").is_none());
        assert_eq!(attributes("minecraft:item"), json!({}));
    }
}
