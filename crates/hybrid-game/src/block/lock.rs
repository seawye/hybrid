//! `LockCode`: the `lock` of container block entities (`BaseContainerBlockEntity`) and
//! beacons. The lock is an item predicate stored as its persistent NBT form; a player opens
//! the block only with a matching main-hand item (spectators always).

use hybrid_base::BlockPos;
use hybrid_data::registry::HolderSetRef;
use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::components::ids;
use hybrid_protocol::item::ItemStack;

use crate::state::level::Level;
use crate::state::level::block_entity::BlockEntity;
pub(crate) use hybrid_gamedata::advancements::predicate::LockWorld;

/// `LockCode.TAG_LOCK`.
const TAG_LOCK: &str = "lock";

/// `LockCode.fromTag`: a lock that is no item predicate (or the empty one, `NO_LOCK`) reads
/// as no lock.
pub fn load(nbt: &Compound) -> Option<Tag> {
    match nbt.get(TAG_LOCK) {
        Some(Tag::Compound(c)) if !c.is_empty() => Some(Tag::Compound(c.clone())),
        _ => None,
    }
}

/// `LockCode.addToTag`.
pub fn save(lock: &Option<Tag>, out: &mut Compound) {
    if let Some(lock) = lock {
        out.insert(TAG_LOCK, lock.clone());
    }
}

/// The `minecraft:lock` component value of a lock (`collectImplicitComponents`).
pub fn component(lock: &Tag) -> Option<Box<[u8]>> {
    hybrid_item::item_nbt::component_from_nbt(ids::LOCK, lock)
}

/// The lock a stack gives the block it places (`applyImplicitComponents`).
pub fn from_stack(stack: &ItemStack) -> Option<Tag> {
    stack
        .component(ids::LOCK)
        .and_then(|wire| hybrid_item::item_nbt::component_to_nbt(ids::LOCK, wire))
        .filter(|t| !matches!(t, Tag::Compound(c) if c.is_empty()))
}

/// The lock field of a block entity that has one.
pub fn slot(entity: &BlockEntity) -> Option<&Option<Tag>> {
    match entity {
        BlockEntity::Container(c) => Some(&c.lock),
        BlockEntity::Hopper(h) => Some(&h.lock),
        BlockEntity::Furnace(f) => Some(&f.lock),
        BlockEntity::BrewingStand(b) => Some(&b.lock),
        BlockEntity::Crafter(c) => Some(&c.lock),
        BlockEntity::Beacon(b) => Some(&b.lock),
        _ => None,
    }
}

/// [`slot`], mutable.
pub fn slot_mut(entity: &mut BlockEntity) -> Option<&mut Option<Tag>> {
    match entity {
        BlockEntity::Container(c) => Some(&mut c.lock),
        BlockEntity::Hopper(h) => Some(&mut h.lock),
        BlockEntity::Furnace(f) => Some(&mut f.lock),
        BlockEntity::BrewingStand(b) => Some(&mut b.lock),
        BlockEntity::Crafter(c) => Some(&mut c.lock),
        BlockEntity::Beacon(b) => Some(&mut b.lock),
        _ => None,
    }
}

/// `canOpen` for a non-spectator: the block at `pos` has no lock or `main_hand` unlocks it.
pub fn can_open(level: &Level, pos: BlockPos, main_hand: &ItemStack) -> bool {
    level
        .block_entity(pos)
        .and_then(slot)
        .and_then(Option::as_ref)
        .is_none_or(|lock| unlocks_with(level.game_data(), lock, main_hand))
}

/// `LockCode.unlocksWith`: `ItemPredicate.test` of the stored predicate. Exact components
/// are compared with the stack's components (defaults included); the sub-predicates
/// (`predicates`) are those of the advancement item predicates.
pub fn unlocks_with(
    data: Option<&hybrid_gamedata::GameData>,
    lock: &Tag,
    stack: &ItemStack,
) -> bool {
    let Tag::Compound(p) = lock else {
        return false;
    };
    let (item, count) = if stack.is_empty() {
        (0, 0)
    } else {
        (stack.item, stack.count)
    };
    if let Some(items) = p.get("items")
        && !holder_set_contains(data, items, item)
    {
        return false;
    }
    if let Some(bounds) = p.get("count")
        && !count_matches(bounds, count)
    {
        return false;
    }
    if let Some(Tag::Compound(c)) = p.get("predicates")
        && !sub_predicates_match(data, stack, c)
    {
        return false;
    }
    match p.get("components") {
        None => true,
        Some(Tag::Compound(c)) => c.iter().all(|(k, v)| component_matches(stack, k, v)),
        Some(_) => false,
    }
}

/// A holder set of items: `"id"`, `"#tag"` or a list of ids.
fn holder_set_contains(data: Option<&hybrid_gamedata::GameData>, set: &Tag, item: u16) -> bool {
    let one = |name: &str| match HolderSetRef::parse(name) {
        HolderSetRef::Tag(tag) => data.is_some_and(|d| d.item_in_tag(item, &tag)),
        HolderSetRef::Id(id) => hybrid_data::registry::ITEM.id(&id) == Some(item),
    };
    match set {
        Tag::String(s) => one(s),
        Tag::List(list) => list.0.iter().any(|t| t.as_str().is_some_and(one)),
        _ => false,
    }
}

/// `MinMaxBounds.Ints`: an exact int or `{min, max}`.
fn count_matches(bounds: &Tag, count: i32) -> bool {
    match bounds {
        Tag::Compound(c) => {
            let get = |k: &str| c.get(k).and_then(Tag::as_i64);
            let count = i64::from(count);
            get("min").is_none_or(|m| count >= m) && get("max").is_none_or(|m| count <= m)
        }
        t => t.as_i64() == Some(i64::from(count)),
    }
}

/// A lock's predicate in NBT as the JSON its codec reads (bytes 0 and 1 as booleans).
fn nbt_to_json(tag: &Tag) -> serde_json::Value {
    use serde_json::Value;
    match tag {
        Tag::Byte(b @ (0 | 1)) => Value::Bool(*b == 1),
        Tag::Byte(b) => Value::from(*b),
        Tag::Short(v) => Value::from(*v),
        Tag::Int(v) => Value::from(*v),
        Tag::Long(v) => Value::from(*v),
        Tag::Float(v) => Value::from(f64::from(*v)),
        Tag::Double(v) => Value::from(*v),
        Tag::String(s) => Value::String(s.clone()),
        Tag::List(l) => Value::Array(l.0.iter().map(nbt_to_json).collect()),
        Tag::Compound(c) => Value::Object(
            c.iter()
                .map(|(k, v)| (k.to_string(), nbt_to_json(v)))
                .collect(),
        ),
        Tag::ByteArray(a) => Value::Array(a.iter().map(|v| Value::from(*v)).collect()),
        Tag::IntArray(a) => Value::Array(a.iter().map(|v| Value::from(*v)).collect()),
        Tag::LongArray(a) => Value::Array(a.iter().map(|v| Value::from(*v)).collect()),
    }
}

/// `DataComponentPredicates` (`predicates`): every sub-predicate the advancement item
/// predicates know (`custom_data`, `enchantments`, `damage`, `potion_contents`, …).
fn sub_predicates_match(
    data: Option<&hybrid_gamedata::GameData>,
    stack: &ItemStack,
    predicates: &hybrid_nbt::Compound,
) -> bool {
    let json = serde_json::json!({ "predicates": nbt_to_json(&Tag::Compound(predicates.clone())) });
    hybrid_gamedata::advancements::predicate::ItemPredicate::parse(&json)
        .is_ok_and(|p| p.is_supported() && p.test(data, stack, &LockWorld(data)))
}

/// `DataComponentExactPredicate`: the stack's value of `key` (its default included) equals
/// `expected`.
fn component_matches(stack: &ItemStack, key: &str, expected: &Tag) -> bool {
    let Some(id) = hybrid_protocol::components_nbt::type_by_name(key) else {
        return false;
    };
    let Some(actual) = hybrid_item::item_nbt::effective_component(stack, id) else {
        return false;
    };
    if id == ids::CUSTOM_NAME || id == ids::ITEM_NAME {
        // Text components compare as components (`"Key"` equals `{text: "Key"}`).
        let actual = hybrid_item::item_nbt::component_to_nbt(id, &actual);
        let text = hybrid_protocol::text::Component::try_from_nbt;
        return match (actual.as_ref().map(text), text(expected)) {
            (Some(Ok(a)), Ok(b)) => a == b,
            _ => false,
        };
    }
    hybrid_item::item_nbt::component_from_nbt(id, expected).is_some_and(|wire| *wire == *actual)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_data_predicate_unlocks() {
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let lock = hybrid_nbt::snbt::parse_compound(
            "{items:\"tripwire_hook\",predicates:{\"minecraft:custom_data\":\"{key:1b}\"}}",
        )
        .map(Tag::Compound)
        .expect("lock");
        let hook = hybrid_data::registry::ITEM
            .id("minecraft:tripwire_hook")
            .expect("hook");
        let plain = ItemStack::new(hook, 1);
        assert!(!unlocks_with(game_data, &lock, &plain));
        let mut keyed = plain.clone();
        let t = hybrid_protocol::components_nbt::type_by_name("minecraft:custom_data")
            .expect("type");
        let data = hybrid_nbt::snbt::parse_compound("{key:1b,other:2}").expect("data");
        let wire =
            hybrid_item::item_nbt::component_from_nbt(t, &Tag::Compound(data)).expect("wire");
        keyed.set_component(t, wire);
        assert!(unlocks_with(game_data, &lock, &keyed));
    }
}
