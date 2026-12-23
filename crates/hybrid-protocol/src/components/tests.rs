use super::*;
use crate::codec::{Encode, write_varint};
use crate::types::Nbt;

/// Static registries plus 8 entries in every dynamic one.
struct TestRegistries;

impl Registries for TestRegistries {
    fn size(&self, registry: &str) -> Option<usize> {
        StaticRegistries.size(registry).or(Some(8))
    }

    fn has_tag(&self, _registry: &str, tag: &str) -> bool {
        tag != "minecraft:missing"
    }
}

fn id(name: &str) -> u16 {
    DATA_COMPONENT_TYPE.id(name).unwrap()
}

fn check(name: &str, data: &[u8]) -> Result<()> {
    validate(id(name), data, &TestRegistries)
}

fn varints(values: &[i32]) -> Vec<u8> {
    let mut out = Vec::new();
    for &v in values {
        write_varint(&mut out, v);
    }
    out
}

fn nbt(tag: Tag) -> Vec<u8> {
    Nbt(Some(tag)).to_bytes()
}

fn text(s: &str) -> Vec<u8> {
    nbt(Component::text(s).to_nbt())
}

fn item(name: &str) -> i32 {
    i32::from(hybrid_data::registry::ITEM.id(name).unwrap())
}

/// An item stack template with the given patch bytes.
fn template(item_id: i32, count: i32, patch: &[u8]) -> Vec<u8> {
    let mut out = varints(&[item_id, count]);
    out.extend_from_slice(patch);
    out
}

#[test]
fn every_type_has_a_codec() {
    for t in 0..TYPE_COUNT {
        let t = u16::try_from(t).unwrap();
        let r = validate(t, &[], &TestRegistries);
        assert_ne!(
            r,
            Err(Error::Invalid("component type without codec")),
            "{:?}",
            DATA_COMPONENT_TYPE.name(t)
        );
    }
}

#[test]
fn simple_values() {
    for (size, valid) in [(1, true), (99, true), (0, false), (100, false), (-1, false)] {
        let value = varints(&[size]);
        assert_eq!(check("minecraft:max_stack_size", &value).is_ok(), valid);
        // Also in an item in a container.
        let mut patch = varints(&[1, 0, i32::from(id("minecraft:max_stack_size"))]);
        patch.extend_from_slice(&value);
        let mut container = vec![1, 1];
        container.extend(template(item("minecraft:stone"), 1, &patch));
        assert_eq!(check("minecraft:container", &container).is_ok(), valid);
    }
    assert_eq!(check("minecraft:damage", &varints(&[300])), Ok(()));
    assert_eq!(check("minecraft:unbreakable", &[]), Ok(()));
    assert_eq!(check("minecraft:enchantment_glint_override", &[1]), Ok(()));
    assert!(check("minecraft:enchantment_glint_override", &[2]).is_err());
    assert_eq!(check("minecraft:rarity", &[3]), Ok(()));
    assert!(check("minecraft:rarity", &[4]).is_err());
    assert_eq!(check("minecraft:rabbit/variant", &[99]), Ok(()));
    assert!(check("minecraft:rabbit/variant", &[6]).is_err());
    assert_eq!(
        check("minecraft:tropical_fish/pattern", &varints(&[0x501])),
        Ok(())
    );
    assert!(check("minecraft:tropical_fish/pattern", &varints(&[0x601])).is_err());
    assert_eq!(
        check("minecraft:item_model", &[5, b'a', b':', b'b', b'/', b'c']),
        Ok(())
    );
    assert!(check("minecraft:item_model", &[3, b'A', b':', b'b']).is_err());
    assert!(check("minecraft:enchantable", &[0]).is_err());
}

#[test]
fn floats_must_be_finite() {
    let mut data = vec![1, 0];
    data.extend_from_slice(&1.5f32.to_be_bytes());
    assert_eq!(check("minecraft:use_effects", &data), Ok(()));
    let mut data = vec![1, 0];
    data.extend_from_slice(&f32::NAN.to_be_bytes());
    assert!(check("minecraft:use_effects", &data).is_err());
}

#[test]
fn enchantments() {
    // Two entries: enchantment 3 at level 5, enchantment 7 at level 255.
    assert_eq!(
        check("minecraft:enchantments", &varints(&[2, 3, 5, 7, 255])),
        Ok(())
    );
    assert_eq!(check("minecraft:stored_enchantments", &[0]), Ok(()));
    // Level out of range, id out of range.
    assert!(check("minecraft:enchantments", &varints(&[1, 3, 256])).is_err());
    assert!(check("minecraft:enchantments", &varints(&[1, 8, 1])).is_err());
    // The dynamic registry is unknown to the static tables.
    assert!(validate(ids::ENCHANTMENTS, &varints(&[1, 0, 1]), &StaticRegistries).is_err());
}

#[test]
fn text_components() {
    assert_eq!(check("minecraft:custom_name", &text("Sword")), Ok(()));
    let mut lore = vec![2];
    lore.extend(text("a"));
    lore.extend(text("b"));
    assert_eq!(check("minecraft:lore", &lore), Ok(()));
    // An empty tag is not a text component.
    assert!(check("minecraft:custom_name", &[0]).is_err());
}

#[test]
fn nbt_values() {
    let compound = nbt(Tag::Compound(Compound::new().with("a", 1i32)));
    assert_eq!(check("minecraft:custom_data", &compound), Ok(()));
    assert_eq!(check("minecraft:bucket_entity_data", &compound), Ok(()));
    let mut entity = varints(&[1]);
    entity.extend_from_slice(&compound);
    assert_eq!(check("minecraft:entity_data", &entity), Ok(()));
    assert!(check("minecraft:custom_data", &nbt(Tag::String("x".into()))).is_err());

    let loot = Compound::new()
        .with("loot_table", "minecraft:chests/simple_dungeon")
        .with("seed", 5i64);
    assert_eq!(
        check("minecraft:container_loot", &nbt(Tag::Compound(loot))),
        Ok(())
    );
    let bad = Compound::new().with("loot_table", "Bad Name");
    assert!(check("minecraft:container_loot", &nbt(Tag::Compound(bad))).is_err());

    let stick = Compound::new().with("minecraft:oak_log", "axis");
    assert_eq!(
        check("minecraft:debug_stick_state", &nbt(Tag::Compound(stick))),
        Ok(())
    );
    let stick = Compound::new().with("minecraft:oak_log", "facing");
    assert!(check("minecraft:debug_stick_state", &nbt(Tag::Compound(stick))).is_err());

    let entry = Compound::new()
        .with("type", "minecraft:red_x")
        .with("x", 1.0f64)
        .with("z", 2.0f64)
        .with("rotation", 180.0f32);
    let decorations = Compound::new().with("+", entry);
    assert_eq!(
        check(
            "minecraft:map_decorations",
            &nbt(Tag::Compound(decorations))
        ),
        Ok(())
    );
}

#[test]
fn potion_contents() {
    // Potion 5, no color, one effect (id 2, amplifier 1, 200 ticks, flags, no hidden
    // effect), no custom name.
    let data = [1, 5, 0, 1, 2, 1, 0xC8, 0x01, 0, 1, 1, 0, 0];
    assert_eq!(check("minecraft:potion_contents", &data), Ok(()));
    // A hidden effect chain.
    let data = [0, 0, 1, 2, 1, 1, 0, 1, 1, 1, 0, 1, 0, 1, 1, 0, 0];
    assert_eq!(check("minecraft:potion_contents", &data), Ok(()));
    // Unknown potion id.
    let potions = i32::try_from(hybrid_data::registry::POTION.len()).unwrap();
    let mut data = vec![1];
    data.extend(varints(&[potions, 0, 0, 0]));
    assert!(check("minecraft:potion_contents", &data).is_err());
}

#[test]
fn holder_sets() {
    // A tag, a direct set and an unknown tag.
    let mut tag = vec![0, 19];
    tag.extend_from_slice(b"minecraft:planks_ok");
    assert_eq!(check("minecraft:repairable", &tag), Ok(()));
    assert_eq!(check("minecraft:repairable", &varints(&[3, 1, 2])), Ok(()));
    let mut missing = vec![0, 17];
    missing.extend_from_slice(b"minecraft:missing");
    assert!(check("minecraft:repairable", &missing).is_err());
    let items = i32::try_from(hybrid_data::registry::ITEM.len()).unwrap();
    assert!(check("minecraft:repairable", &varints(&[2, items])).is_err());
}

#[test]
fn container_with_nested_stacks() {
    // A shulker box with a damaged sword and an empty slot.
    let damage = id("minecraft:damage");
    let patch = varints(&[1, 0, i32::from(damage), 12]);
    let mut data = vec![2, 1];
    data.extend(template(item("minecraft:diamond_sword"), 1, &patch));
    data.push(0);
    assert_eq!(check("minecraft:container", &data), Ok(()));

    // A bundle holding a written book inside a container.
    // Title "T" without a filtered form, author "", generation 0, one page without a
    // filtered form, not resolved.
    let mut book = vec![1, b'T', 0, 0, 0, 1];
    book.extend(text("page"));
    book.extend_from_slice(&[0, 0]);
    let mut book_patch = varints(&[1, 0, i32::from(id("minecraft:written_book_content"))]);
    book_patch.extend(book);
    let mut bundle = vec![1];
    bundle.extend(template(item("minecraft:written_book"), 1, &book_patch));
    let mut bundle_patch = varints(&[1, 0, i32::from(id("minecraft:bundle_contents"))]);
    bundle_patch.extend(bundle);
    let mut data = vec![1, 1];
    data.extend(template(item("minecraft:bundle"), 1, &bundle_patch));
    assert_eq!(check("minecraft:container", &data), Ok(()));

    // Air and count 0 are not templates.
    let mut data = vec![1, 1];
    data.extend(template(0, 1, &[0, 0]));
    assert!(check("minecraft:container", &data).is_err());
    let mut data = vec![1, 1];
    data.extend(template(item("minecraft:stone"), 0, &[0, 0]));
    assert!(check("minecraft:container", &data).is_err());
}

#[test]
fn nesting_is_limited() {
    let container = i32::from(id("minecraft:container"));
    let shulker = item("minecraft:shulker_box");
    let mut value = vec![0]; // an empty container
    for _ in 0..=MAX_NESTING {
        let mut patch = varints(&[1, 0, container]);
        patch.extend(&value);
        let mut next = vec![1, 1];
        next.extend(template(shulker, 1, &patch));
        value = next;
    }
    assert_eq!(
        check("minecraft:container", &value),
        Err(Error::Invalid("component values nested too deeply"))
    );
}

#[test]
fn malformed_values() {
    // Truncated.
    assert_eq!(
        check("minecraft:max_stack_size", &[]),
        Err(Error::UnexpectedEnd)
    );
    assert!(check("minecraft:use_effects", &[1, 0, 0]).is_err());
    assert!(check("minecraft:custom_name", &text("abc")[..4]).is_err());
    // Trailing bytes.
    assert_eq!(
        check("minecraft:max_stack_size", &[16, 0]),
        Err(Error::Invalid("trailing bytes after component value"))
    );
    assert!(check("minecraft:unbreakable", &[0]).is_err());
    // Out-of-range registry id; dynamic registries the server does not know.
    assert!(check("minecraft:damage_type", &[8]).is_err());
    assert!(validate(id("minecraft:damage_type"), &[0], &StaticRegistries).is_err());
    // Unknown type.
    let unknown = u16::try_from(TYPE_COUNT).unwrap();
    assert!(validate(unknown, &[0], &TestRegistries).is_err());
    // Oversized lists.
    let mut lore = varints(&[257]);
    for _ in 0..257 {
        lore.extend(text(""));
    }
    assert!(matches!(
        check("minecraft:lore", &lore),
        Err(Error::TooLong { .. })
    ));
    let mut pages = vec![101];
    pages.extend(std::iter::repeat_n(0u8, 202));
    assert!(check("minecraft:writable_book_content", &pages).is_err());
    // A count larger than the input.
    assert_eq!(
        check("minecraft:custom_model_data", &varints(&[1000])),
        Err(Error::UnexpectedEnd)
    );
}

#[test]
fn fireworks_and_banners() {
    // Flight 2, one star explosion with one color, no fade colors, trail.
    let mut data = vec![2, 1, 2, 1];
    data.extend_from_slice(&0x00FF_0000i32.to_be_bytes());
    data.extend_from_slice(&[0, 1, 0]);
    assert_eq!(check("minecraft:fireworks", &data), Ok(()));
    // Two layers: registered pattern 3 (id + 1) in red, a direct pattern in blue.
    let mut data = vec![2, 4, 14, 0, 9];
    data.extend_from_slice(b"minecraft");
    data.extend_from_slice(&[1, b'k', 11]);
    assert_eq!(check("minecraft:banner_patterns", &data), Ok(()));
}

#[test]
fn profiles() {
    // A partial profile with a name, no id, no properties, default skin.
    let data = [0, 1, 3, b'B', b'o', b'b', 0, 0, 0, 0, 0, 0];
    assert_eq!(check("minecraft:profile", &data), Ok(()));
    // Name too long for a player name.
    let mut data = vec![0, 1, 17];
    data.extend_from_slice(&[b'a'; 17]);
    data.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    assert!(check("minecraft:profile", &data).is_err());
}
