//! Plugin handlers that change the record of a menu event (what an enchantment costs and adds, what
//! a drag leaves on the cursor): the menu goes on with the changed record.

use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::ids as blocks;
use hybrid_protocol::packets::play::serverbound::ContainerInput;

use super::MenuSlots;
use super::container::{MenuKind, Storage};
use super::tests::{SURVIVAL, install_data, level_with, open, request, stack};
use crate::hooks::{Event, EventKind, GameHooks, HookWorld, LentMenu, NewText, item_snbt};
use crate::inventory::PlayerInventory;
use crate::item::ItemStack;
use crate::level::Level;
use std::sync::{Arc, Mutex};

const POS: BlockPos = BlockPos::new(0, 0, 0);

/// Runs `change` on every event and keeps the events as they came.
struct Changes {
    change: fn(&mut Event),
    /// Takes the item out of the table in the enchanting event.
    takes: bool,
    seen: Mutex<Vec<Event>>,
}

impl Changes {
    fn new(change: fn(&mut Event)) -> Changes {
        Changes {
            change,
            takes: false,
            seen: Mutex::default(),
        }
    }

    fn run(&self, event: &mut Event) {
        self.seen.lock().expect("seen").push(event.clone());
        (self.change)(event);
    }
}

impl GameHooks for Changes {
    fn wants(&self, kind: EventKind) -> bool {
        matches!(
            kind,
            EventKind::EnchantItem | EventKind::InventoryDrag | EventKind::InventoryClick
        )
    }

    fn event(&self, _: HookWorld<'_>, event: &mut Event) {
        self.run(event);
    }

    fn event_lent(&self, _: HookWorld<'_>, event: &mut Event, _: u128, lent: &mut dyn LentMenu) {
        if self.takes
            && event.kind == EventKind::EnchantItem
            && let Some(item) = lent.slots_mut().item_mut(0)
        {
            *item = ItemStack::EMPTY;
        }
        self.run(event);
    }
}

/// Presses the first button of an enchanting table over a sword at level 10, with `change` as
/// the plugin: whether it worked, the table's item and lapis, and the player's level.
fn enchant(change: fn(&mut Event)) -> (ItemStack, i32, i32) {
    enchant_with(Changes::new(change))
}

fn enchant_with(hooks: Changes) -> (ItemStack, i32, i32) {
    let data = install_data();
    let mut level = level_with(POS, blocks::ENCHANTING_TABLE.default_state());
    level.set_hooks(Arc::new(hooks));
    let mut inv = PlayerInventory::default();
    let table = request(
        MenuKind::Enchantment,
        Storage::Local,
        POS,
        blocks::ENCHANTING_TABLE,
    );
    open(&mut inv, &mut level, table);
    let mut xp = crate::survival::player::Experience {
        level: 10,
        seed: 12345,
        ..Default::default()
    };
    let (item, lapis) = super::container::with_view(
        &mut inv,
        &mut level,
        Vec3::default(),
        Some(&mut xp),
        None,
        |view| {
            for (slot, put) in [
                (0, stack("diamond_sword", 1)),
                (1, stack("lapis_lazuli", 5)),
            ] {
                view.menu.state.carried = put;
                let mut drops = Vec::new();
                super::click(
                    Some(&data),
                    view,
                    slot,
                    0,
                    ContainerInput::Pickup,
                    SURVIVAL,
                    &mut drops,
                );
            }
            assert!(view.menu.data[0] > 0, "an offer: {:?}", view.menu.data);
            assert!(view.button(Some(&data), 0, &mut Vec::new()));
            (view.item(0).clone(), view.item(1).count)
        },
    )
    .expect("view");
    (item, lapis, xp.level)
}

fn enchantments(item: &ItemStack) -> Vec<(String, i32)> {
    let data = install_data();
    super::workstation::crafting_enchantments(item)
        .into_iter()
        .filter_map(|(id, level)| Some((data.enchanting.get(id)?.name.clone(), level)))
        .collect()
}

#[test]
fn an_item_a_handler_takes_out_of_the_table_does_not_come_back() {
    let mut hooks = Changes::new(|e| e.item_out = Some(item_snbt(&stack("golden_sword", 1))));
    hooks.takes = true;
    let (item, lapis, level) = enchant_with(hooks);
    assert!(item.is_empty());
    assert_eq!((lapis, level), (5, 10));
}

#[test]
fn a_handler_chooses_the_enchantments_and_the_item() {
    let (item, lapis, level) = enchant(|e| {
        assert_eq!(e.extra, 0, "the button");
        e.text_out = Some(NewText::Plain(r#"{"minecraft:looting":3}"#.to_owned()));
        e.item_out = Some(item_snbt(&stack("golden_sword", 1)));
    });
    assert_eq!(item.item, stack("golden_sword", 1).item);
    assert_eq!(enchantments(&item), [("minecraft:looting".to_owned(), 3)]);
    // The button's price stays.
    assert_eq!((lapis, level), (4, 9));
}

#[test]
fn nothing_is_enchanted_above_the_level_without_enchantments_or_cancelled() {
    let cases: [fn(&mut Event); 3] = [
        |e| e.value = 11,
        |e| e.text_out = Some(NewText::Plain("{}".to_owned())),
        |e| e.cancelled = true,
    ];
    for change in cases {
        let (item, lapis, level) = enchant(change);
        assert_eq!(item, stack("diamond_sword", 1));
        assert_eq!((lapis, level), (5, 10));
    }
}

/// Drags `carried` over `slots` of a chest whose first slot holds `first`: the chest's first three
/// slots, the cursor and the events.
fn drag(
    first: ItemStack,
    carried: ItemStack,
    slots: &[i16],
    change: fn(&mut Event),
) -> (Vec<ItemStack>, ItemStack, Vec<Event>) {
    let data = install_data();
    let mut level: Level = level_with(POS, blocks::CHEST.default_state());
    if let Some(items) = crate::block::container::items_mut(&mut level, POS) {
        items[0] = first;
    }
    let mut inv = PlayerInventory::default();
    let chest = request(
        MenuKind::Generic { rows: 3 },
        Storage::Block(POS),
        POS,
        blocks::CHEST,
    );
    open(&mut inv, &mut level, chest);
    let hooks = Changes::new(change);
    let steps = std::iter::once((-999, 0))
        .chain(slots.iter().map(|&slot| (slot, 1)))
        .chain([(-999, 2)]);
    let (items, cursor) =
        super::container::with_view(&mut inv, &mut level, Vec3::default(), None, None, |view| {
            view.menu.state.carried = carried;
            for (slot, button) in steps {
                let input = ContainerInput::QuickCraft;
                if view.click_events(Some(&data), &hooks, 1, slot, button, input) {
                    let mut drops = Vec::new();
                    super::click(Some(&data), view, slot, button, input, SURVIVAL, &mut drops);
                    assert_eq!(drops.len(), 0);
                }
            }
            let items = (0..3).map(|i| view.item(i).clone()).collect();
            (items, view.menu.state.carried.clone())
        })
        .expect("view");
    (items, cursor, hooks.seen.into_inner().expect("seen"))
}

#[test]
fn a_drag_names_its_results_and_takes_a_changed_cursor() {
    let (first, carried) = (stack("stone", 3), stack("stone", 7));
    let (items, cursor, seen) = drag(first.clone(), carried.clone(), &[0, 1], |_| {});
    let results = [stack("stone", 6), stack("stone", 3), ItemStack::EMPTY];
    assert_eq!((&items[..], &cursor), (&results[..], &stack("stone", 1)));
    let [event] = &seen[..] else {
        panic!("one event: {seen:?}");
    };
    assert_eq!(event.kind, EventKind::InventoryDrag);
    assert_eq!(event.text, "[0,1]");
    assert_eq!(event.other_item, item_snbt(&carried));
    let after = [&results[0], &results[1], &cursor];
    assert_eq!(event.item, crate::hooks::items_snbt(after));

    let (items, cursor, _) = drag(first.clone(), carried.clone(), &[0, 1], |e| {
        e.item_out = Some(item_snbt(&stack("emerald", 2)));
    });
    assert_eq!((&items[..], cursor), (&results[..], stack("emerald", 2)));

    let (items, cursor, _) = drag(first.clone(), carried.clone(), &[0, 1], |e| {
        e.cancelled = true;
    });
    assert_eq!((&items[0], cursor), (&first, carried));
    assert!(items[1].is_empty());
}

/// Vanilla runs a drag over one slot as a click on it, and so do the plugins see it.
#[test]
fn a_drag_over_one_slot_is_a_click() {
    let (first, carried) = (ItemStack::EMPTY, stack("stone", 7));
    let (items, cursor, seen) = drag(first.clone(), carried.clone(), &[2], |_| {});
    assert_eq!((&items[2], &cursor), (&carried, &ItemStack::EMPTY));
    let [event] = &seen[..] else {
        panic!("one event: {seen:?}");
    };
    assert_eq!(
        (event.kind, event.value, event.extra),
        (EventKind::InventoryClick, 2, 0)
    );
    let (items, cursor, _) = drag(first, carried.clone(), &[2], |e| e.cancelled = true);
    assert!(items[2].is_empty());
    assert_eq!(cursor, carried);
}
