//! Items of any size cross the plugin boundary whole: what a plugin reads it can write back, on
//! every way an item takes (handles, slots, block entities, entities, persistent data).

use hybrid_abi::blocks::BlockUpdate;
use hybrid_abi::inventories::{Holder, holder};
use hybrid_abi::{
    BlockPos, Bytes, DataValue, Items, Uuid, WorldHandle, data_type, item_stack, limits,
};
use hybrid_data::names;
use hybrid_game::hooks::HookWorld;
use hybrid_game::item::ItemStack;
use hybrid_game::level::Level;
use hybrid_nbt::{Compound, List, Tag, snbt};
use hybrid_plugin_host::api::{BlocksWrite, InventoriesRead, InventoriesWrite, persistent};

use crate::LevelView;
use crate::items::{
    Stacks, compound_of, named_nbt, plugin_stack, read_nbt, snbt_compound, stack_of,
};

const WORLD: WorldHandle = WorldHandle {
    index: 0,
    generation: 0,
};

fn item(id: &str, component: &str, value: Tag) -> Compound {
    Compound::new()
        .with("id", id)
        .with("count", 1)
        .with("components", Compound::new().with(component, value))
}

/// A writable book with every page full of three-byte characters.
fn book(n: usize) -> Compound {
    let page = format!("{n:04}{}", "\u{4e00}".repeat(1020));
    let pages = (0..100).map(|_| Tag::Compound(Compound::new().with("raw", page.as_str())));
    let content = Compound::new().with("pages", List(pages.collect()));
    item(
        "minecraft:writable_book",
        "minecraft:writable_book_content",
        Tag::Compound(content),
    )
}

/// An item inside another one: a count of 1 is not written.
fn inside(mut item: Compound) -> Tag {
    item.remove("count");
    Tag::Compound(item)
}

/// Writes the count of every item in `tag`.
fn spell_counts(tag: &mut Tag) {
    match tag {
        Tag::Compound(c) => {
            if c.get("id").is_some() && c.get("count").is_none() {
                c.insert("count", 1);
            }
            c.iter_mut().for_each(|(_, v)| spell_counts(v));
        }
        Tag::List(l) => l.0.iter_mut().for_each(spell_counts),
        _ => {}
    }
}

fn bundle(items: Vec<Compound>) -> Compound {
    let items = List(items.into_iter().map(inside).collect());
    item(
        "minecraft:bundle",
        "minecraft:bundle_contents",
        Tag::List(items),
    )
}

fn shulker(items: Vec<Compound>) -> Compound {
    let slots = (0i32..).zip(items);
    let slots = slots
        .map(|(slot, i)| Tag::Compound(Compound::new().with("slot", slot).with("item", inside(i))));
    item(
        "minecraft:shulker_box",
        "minecraft:container",
        Tag::List(List(slots.collect())),
    )
}

fn stack(item: &Compound) -> ItemStack {
    let stack = stack_of(item).expect("item");
    // Nothing of it was dropped on the way in.
    let sorted = |c: &Compound| snbt::to_sorted_string(&Tag::Compound(c.clone()));
    let (a, b) = (sorted(item), sorted(&compound_of(&stack)));
    let at = a.bytes().zip(b.bytes()).position(|(x, y)| x != y);
    let end = a.len().min(b.len());
    assert!(a == b, "changed at {at:?} of {end}: {a:.300} / {b:.300}");
    stack
}

/// A full shulker box of full books: over 8 MiB, larger than any former limit.
fn books() -> ItemStack {
    stack(&shulker((0..27).map(book).collect()))
}

/// The largest nesting a player can build: a shulker box, sixteen bundles and a last empty one.
fn nested() -> ItemStack {
    let mut inner = item(
        "minecraft:bundle",
        "minecraft:custom_name",
        Tag::String("last".to_owned()),
    );
    for _ in 0..16 {
        inner = bundle(vec![inner]);
    }
    stack(&shulker(vec![inner]))
}

/// A plugin's data on the item, over 2 MiB in one tag.
fn plugin_data() -> ItemStack {
    let values = Compound::new().with("test:items", Tag::ByteArray(vec![7; 3 << 20]));
    let custom = Compound::new().with("PublicBukkitValues", Tag::Compound(values));
    stack(&item(
        "minecraft:paper",
        "minecraft:custom_data",
        Tag::Compound(custom),
    ))
}

fn all() -> [ItemStack; 3] {
    [books(), nested(), plugin_data()]
}

fn same(a: &ItemStack, b: &ItemStack) {
    // Not `assert_eq`: it would print the whole item.
    assert!(a == b, "the item came back changed");
}

#[test]
fn text_and_bytes_read_back() {
    for stack in all() {
        let item = compound_of(&stack);
        let text = snbt::to_string(&Tag::Compound(item.clone()));
        same(
            &plugin_stack(&snbt_compound(&text).expect("text"), text.len()).expect("item"),
            &stack,
        );
        let bytes = named_nbt(&item).expect("bytes");
        same(
            &stack_of(&read_nbt(&bytes).expect("bytes")).expect("item"),
            &stack,
        );
    }
    let text = snbt::to_string(&Tag::Compound(compound_of(&books())));
    assert!(text.len() > 3 * limits::MAX_SNBT as usize);
}

/// A large item of which a part cannot be kept fails instead of losing that part.
#[test]
fn large_items_read_whole_or_fail() {
    let long = item(
        "minecraft:paper",
        "minecraft:custom_data",
        Tag::Compound(Compound::new().with("text", "a".repeat(70_000))),
    );
    let text = snbt::to_string(&Tag::Compound(long));
    let item = snbt_compound(&text).expect("text");
    assert!(plugin_stack(&item, text.len()).is_err());
}

/// Hostile nesting stays refused, whatever its length.
#[test]
fn deep_text_is_refused() {
    let deep = format!("{{a:{}{}}}", "[".repeat(1 << 22), "]".repeat(1 << 22));
    assert!(snbt_compound(&deep).is_err());
}

fn chest(level: &mut Level) -> Holder {
    level.set_block(
        hybrid_base::BlockPos::new(2, -59, 2),
        hybrid_data::block::ids::CHEST.default_state(),
        3,
    );
    Holder {
        size: hybrid_abi::size_of::<Holder>(),
        kind: holder::BLOCK,
        entity: Uuid::from_u128(0),
        pos: BlockPos { x: 2, y: -59, z: 2 },
        world: WORLD,
        container: 0,
    }
}

fn slots(view: &LevelView<'_>, stacks: &Stacks, chest: &Holder) -> Vec<ItemStack> {
    let mut out = [item_stack::EMPTY; 27];
    view.slots(chest, 0, &mut out).expect("slots");
    let read = |h| stacks.get(h).expect("stack");
    out.into_iter().map(read).collect()
}

#[test]
fn chest_slots_and_block_entity_read_back() {
    let mut level = crate::test_level::flat_level();
    let stacks = Stacks::default();
    let chest = chest(&mut level);
    let items = all();
    let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
    view.level_mut = Some(&mut level);
    let handles = items.clone().map(|s| stacks.insert(s).expect("handle"));
    view.set_slots(&chest, 0, &handles).expect("set");
    let check = |view: &LevelView<'_>| {
        let now = slots(view, &stacks, &chest);
        for (a, b) in items.iter().zip(&now) {
            same(a, b);
        }
        assert_eq!(now.iter().filter(|s| !s.is_empty()).count(), items.len());
    };
    check(&view);
    // `BlockState.update`: the block entity's whole data as binary NBT.
    let at = hybrid_base::BlockPos::new(2, -59, 2);
    let saved = view.level_mut.as_ref().expect("level").block_entity_nbt(at);
    let mut saved = saved.expect("chest");
    for key in ["id", "x", "y", "z"] {
        saved.remove(key);
    }
    // As plugins write an item in a container: its count of 1 spelled out.
    if let Some(Tag::List(items)) = saved.get_mut("Items") {
        items.0.iter_mut().for_each(spell_counts);
    }
    let bytes = named_nbt(&saved).expect("nbt");
    view.set_slots(&chest, 0, &[item_stack::EMPTY; 3])
        .expect("clear");
    let update = BlockUpdate {
        size: hybrid_abi::size_of::<BlockUpdate>(),
        state: u32::from(hybrid_data::block::ids::CHEST.default_state().0),
        mode: 0,
        force: 1,
        identity: 0,
        nbt: Bytes::new(&bytes),
        remove: Items::new(&[]),
    };
    assert!(
        view.update_state(WORLD, chest.pos, &update)
            .expect("update")
    );
    check(&view);
}

#[test]
fn entities_read_back() {
    let entity = |id: &str| {
        let pos = [0.5, -59.0, 0.5].map(Tag::Double).to_vec();
        Compound::new().with("id", id).with("Pos", List(pos))
    };
    for stack in all() {
        let held = compound_of(&stack);
        let item = Tag::Compound(held.clone());
        let worn = Compound::new().with("head", item.clone());
        let frame = entity(names::entity_type::ITEM_FRAME)
            .with("block_pos", Tag::IntArray(vec![0, -59, 0]));
        let cases = [
            (
                entity(names::entity_type::ITEM).with("Item", item.clone()),
                "Item",
            ),
            (frame.with("Item", item), "Item"),
            (
                entity(names::entity_type::ARMOR_STAND).with("equipment", worn),
                "equipment",
            ),
        ];
        let mut level = crate::test_level::flat_level();
        for (uuid, (data, key)) in (1u128..).zip(cases) {
            // As a plugin's text.
            let text = snbt::to_string(&Tag::Compound(data));
            let data = snbt_compound(&text)
                .expect("data")
                .with("UUID", Tag::uuid(uuid));
            assert!(level.load_entity(data));
            let id = level.entities.store.by_uuid(uuid).expect("entity");
            let saved = hybrid_game::mob::nbt_save_full(None, &level.entities, id);
            let saved = saved.expect("saved");
            let mut found = saved.get(key).and_then(Tag::as_compound).expect("item");
            if let Some(head) = found.get("head") {
                found = head.as_compound().expect("item");
            }
            assert!(*found == held, "the item changed");
        }
    }
}

/// Plugins keep serialized items in persistent data.
#[test]
fn persistent_values_read_back() {
    let bytes = named_nbt(&compound_of(&books())).expect("nbt");
    let value = DataValue {
        kind: data_type::BYTE_ARRAY,
        bytes: Bytes::new(&bytes),
    };
    let tag = persistent::to_tag(&value).expect("tag");
    let same = persistent::bytes_of(&tag) == (data_type::BYTE_ARRAY, bytes);
    assert!(same, "the value changed");
}
