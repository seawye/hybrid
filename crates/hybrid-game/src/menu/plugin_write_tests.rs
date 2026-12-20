//! Plugin handlers of a container click or drag that write the world through the lent level
//! ([`crate::hooks::LentMenu::level_mut`]): the click runs on the written world, never on a
//! copy from before the event, and no item is duplicated or lost.

use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::ids as blocks;
use hybrid_protocol::packets::play::serverbound::ContainerInput;

use super::ClickContext;
use super::container::{MenuKind, Storage};
use super::tests::{install_data, level_with, open, request, stack};
use crate::block::container::items_mut;
use crate::hooks::{Event, EventKind, GameHooks, HookWorld, LentMenu};
use crate::inventory::PlayerInventory;
use crate::level::{Level, update};

const CHEST: BlockPos = BlockPos::new(0, 0, 0);

/// A plugin that runs `write` on the lent level in the handler of `kind`, counting it as a
/// plugin write (as the server's write path does).
struct Writes(EventKind, fn(&mut Level));

impl GameHooks for Writes {
    fn wants(&self, kind: EventKind) -> bool {
        kind == self.0
    }

    fn event_lent(&self, _: HookWorld<'_>, _: &mut Event, _: u128, lent: &mut dyn LentMenu) {
        let level = lent.level_mut().expect("an open container lends its level");
        (self.1)(level);
        level.note_plugin_write();
    }
}

/// A chest at [`CHEST`] holding `items` in its first slots, opened by a new player.
fn open_chest(items: &[(&str, i32)]) -> (Level, PlayerInventory) {
    install_data();
    let mut level = level_with(CHEST, blocks::CHEST.default_state());
    if let Some(slots) = items_mut(&mut level, CHEST) {
        for (slot, &(name, n)) in slots.iter_mut().zip(items) {
            *slot = stack(name, n);
        }
    }
    let mut inv = PlayerInventory::default();
    open(
        &mut inv,
        &mut level,
        request(
            MenuKind::Generic { rows: 3 },
            Storage::Block(CHEST),
            CHEST,
            blocks::CHEST,
        ),
    );
    (level, inv)
}

/// The items of `name` in item entities around the chest.
fn dropped(level: &Level, name: &str) -> i32 {
    let item = stack(name, 1).item;
    let mut found = Vec::new();
    let around = Aabb::new(-8.0, -64.0, -8.0, 8.0, 16.0, 8.0);
    level
        .entities
        .store
        .for_each_in(&around, false, |id| found.push(id));
    found
        .into_iter()
        .filter_map(|id| level.entities.item(id))
        .filter(|d| d.stack.item == item)
        .map(|d| d.stack.count)
        .sum()
}

/// A click handler that removes the clicked chest (its contents drop once): the click is
/// skipped, as the menu is no longer valid, so nothing is taken out of the gone container.
#[test]
fn click_on_a_chest_its_handler_removed_is_skipped() {
    let installed = crate::menu::tests::install_data();
    let game_data: Option<&hybrid_gamedata::GameData> = Some(&installed);
    let installed = crate::menu::tests::install_data();
    let data: Option<&hybrid_gamedata::GameData> = Some(&installed);
    let (mut level, mut inv) = open_chest(&[("diamond", 10)]);
    let hooks = Writes(EventKind::InventoryClick, |level| {
        level.set_block(CHEST, blocks::AIR.default_state(), update::ALL);
    });
    let mut drops = Vec::new();
    super::container::with_view(&mut inv, &mut level, Vec3::default(), None, None, |view| {
        let writes = view.level.plugin_writes();
        assert!(view.click_events(game_data, &hooks, 1, 0, 0, ContainerInput::Pickup));
        assert!(!view.still_valid_after(writes, None, &|_| true, &|_| true));
    });
    assert!(inv.menu.carried.is_empty());
    assert_eq!(dropped(&level, "diamond"), 10);
    // Without a write the menu stays valid and the click runs.
    let (mut level, mut inv) = open_chest(&[("diamond", 10)]);
    let hooks = Writes(EventKind::InventoryClick, |_| {});
    super::container::with_view(&mut inv, &mut level, Vec3::default(), None, None, |view| {
        let writes = view.level.plugin_writes();
        assert!(view.click_events(game_data, &hooks, 1, 0, 0, ContainerInput::Pickup));
        assert!(view.still_valid_after(writes, None, &|_| true, &|_| true));
        let ctx = ClickContext { infinite: false };
        super::container::click(data, view, 0, 0, ContainerInput::Pickup, ctx, &mut drops);
        assert_eq!(view.menu.state.carried.count, 10);
    });
}

/// A click handler that changes the clicked slot: the click picks up what the handler put
/// there (the live slot), not the stack from before the event.
#[test]
fn click_runs_on_what_its_handler_wrote() {
    let installed = crate::menu::tests::install_data();
    let game_data: Option<&hybrid_gamedata::GameData> = Some(&installed);
    let installed = crate::menu::tests::install_data();
    let data: Option<&hybrid_gamedata::GameData> = Some(&installed);
    let (mut level, mut inv) = open_chest(&[("diamond", 10)]);
    let hooks = Writes(EventKind::InventoryClick, |level| {
        if let Some(slots) = items_mut(level, CHEST) {
            slots[0] = stack("emerald", 3);
        }
    });
    let mut drops = Vec::new();
    super::container::with_view(&mut inv, &mut level, Vec3::default(), None, None, |view| {
        let writes = view.level.plugin_writes();
        assert!(view.click_events(game_data, &hooks, 1, 0, 0, ContainerInput::Pickup));
        assert!(view.still_valid_after(writes, None, &|_| true, &|_| true));
        let ctx = ClickContext { infinite: false };
        super::container::click(data, view, 0, 0, ContainerInput::Pickup, ctx, &mut drops);
        let carried = &view.menu.state.carried;
        assert_eq!((carried.item, carried.count), (stack("emerald", 1).item, 3));
    });
    assert!(items_mut(&mut level, CHEST).is_some_and(|s| s[0].is_empty()));
}

/// A drag whose handler fills one of its target slots: the drag skips it and the rest stays
/// on the cursor (no stack of the drag overwrites the handler's).
#[test]
fn drag_skips_a_slot_its_handler_filled() {
    let installed = crate::menu::tests::install_data();
    let data: Option<&hybrid_gamedata::GameData> = Some(&installed);
    let game_data = data;
    let (mut level, mut inv) = open_chest(&[]);
    let hooks = Writes(EventKind::InventoryDrag, |level| {
        if let Some(slots) = items_mut(level, CHEST) {
            slots[0] = stack("dirt", 64);
        }
    });
    let mut drops = Vec::new();
    super::container::with_view(&mut inv, &mut level, Vec3::default(), None, None, |view| {
        view.menu.state.carried = stack("stone", 4);
        let ctx = ClickContext { infinite: false };
        // Start an even split, add slots 0 and 1, end it.
        for (slot, button) in [(-999, 0), (0, 1), (1, 1), (-999, 2)] {
            let writes = view.level.plugin_writes();
            assert!(view.click_events(
                game_data,
                &hooks,
                1,
                slot,
                button,
                ContainerInput::QuickCraft
            ));
            assert!(view.still_valid_after(writes, None, &|_| true, &|_| true));
            super::container::click(
                data,
                view,
                slot,
                button,
                ContainerInput::QuickCraft,
                ctx,
                &mut drops,
            );
        }
        let carried = &view.menu.state.carried;
        assert_eq!((carried.item, carried.count), (stack("stone", 1).item, 2));
    });
    let slots = items_mut(&mut level, CHEST).expect("chest");
    assert_eq!((slots[0].item, slots[0].count), (stack("dirt", 1).item, 64));
    assert_eq!((slots[1].item, slots[1].count), (stack("stone", 1).item, 2));
}

/// The cursor that commands (`player.cursor`, `/clear`) and plugins read and write is the open
/// menu's carried stack (`containerMenu.getCarried()`), never the inventory menu's while a
/// container is open.
#[test]
fn cursor_is_the_open_menus_carried_stack() {
    let (_level, mut inv) = open_chest(&[]);
    inv.menu.carried = stack("stone", 1);
    if let Some(menu) = inv.container.as_deref_mut() {
        menu.state.carried = stack("emerald", 8);
    }
    assert_eq!(inv.carried().count, 8);
    *inv.carried_mut() = stack("emerald", 12);
    let open = inv.container.as_deref().map(|m| m.state.carried.count);
    assert_eq!(open, Some(12));
    assert_eq!(inv.menu.carried.count, 1);
    inv.container = None;
    assert_eq!(inv.carried().count, 1);
}

#[test]
fn live_player_and_transferable_storage_conserve_items() {
    use crate::block::spawner_tests::add_player;
    use hybrid_config::GameMode;
    use hybrid_protocol::text::Component;
    let (mut level, _) = open_chest(&[]);
    let one = add_player(&mut level, Vec3::default(), GameMode::Survival);
    let (_, p) = level.entities.despawn_player(one).expect("player");
    let ids = level.network_ids_arc().clone();
    let owner = level.entities.spawn_player(
        &ids,
        123,
        Vec3::default(),
        hybrid_world::entity::Rotation::default(),
        p,
    );
    let viewer = add_player(&mut level, Vec3::default(), GameMode::Survival);
    for ender in [false, true] {
        let inv = &mut level.entities.player_mut(owner).expect("owner").inventory;
        if ender {
            inv.ender_chest[0] = stack("diamond", 2);
        } else {
            inv.items[0] = stack("diamond", 2);
        }
        assert!(
            super::open_player_storage(
                &mut level,
                viewer,
                owner,
                ender,
                Component::text("storage")
            )
            .is_some()
        );
        assert_eq!(
            super::open_menu_item(&level, viewer, 0),
            Some(stack("diamond", 2))
        );
        super::with_open_menu(&mut level, viewer, |slots, _| {
            slots.set_item(None, 0, stack("stone", 1));
        });
        assert!(super::close_for(&mut level, viewer));
        let inv = &level.entities.player(owner).expect("owner").inventory;
        assert_eq!(
            if ender {
                &inv.ender_chest[0]
            } else {
                &inv.items[0]
            },
            &stack("stone", 1)
        );
    }
    for name in [
        "furnace",
        "blast_furnace",
        "smoker",
        "brewing_stand",
        "lectern",
        "crafter_3x3",
    ] {
        let kind = super::plugin_kind(&format!("minecraft:{name}")).expect("machine");
        let copy = super::SharedContainer::new(kind.container_slots());
        copy.set(0, stack("diamond", 1));
        for id in [viewer, owner] {
            assert!(
                super::open_shared(&mut level, id, kind, Component::text("copy"), &copy).is_some()
            );
            assert_eq!(
                super::open_menu_item(&level, id, 0),
                Some(stack("diamond", 1))
            );
            assert!(super::close_for(&mut level, id));
        }
    }
    shared_take(&mut level, viewer, owner);
    let (mut second, _) = open_chest(&[("emerald", 7)]);
    let identity = second.block_entity_identity(CHEST);
    let target = super::remote::Owner::Block(CHEST, None, [identity, None]);
    let (id, remote) = super::remote::open(
        &mut level,
        &mut second,
        0xABCD,
        target,
        17,
        "minecraft:generic_9x3",
        Component::text("remote"),
    )
    .expect("two lent worlds");
    let inv = &mut level.entities.player_mut(viewer).expect("viewer").inventory;
    let queue = inv
        .container
        .as_mut()
        .and_then(|menu| menu.remote.as_mut())
        .expect("pending window");
    queue.push(hybrid_protocol::sets::ServerboundPlay::ContainerClick(
        hybrid_protocol::packets::play::serverbound::ContainerClick {
            container_id: id,
            state_id: 0,
            slot: 0,
            button: 0,
            input: ContainerInput::Pickup,
            changed: Vec::new(),
            carried: hybrid_protocol::packets::play::serverbound::HashedStack { item: None },
        }
        .into(),
    ));
    assert!(remote.tick(&mut level, &mut second));
    assert_eq!(super::cursor(&level, viewer), Some(stack("emerald", 7)));
    assert!(items_mut(&mut second, CHEST).is_some_and(|s| s[0].is_empty()));
    second.set_block(CHEST, blocks::AIR.default_state(), update::ALL);
    second.set_block(CHEST, blocks::CHEST.default_state(), update::ALL);
    assert!(!remote.tick(&mut level, &mut second));
    remote.release(&mut second);
    assert!(super::open_container(&level, viewer).is_none());
    assert_eq!(
        level
            .entities
            .player(viewer)
            .expect("viewer")
            .inventory
            .items
            .iter()
            .map(|s| s.count)
            .sum::<i32>(),
        7
    );
}

fn shared_take(
    level: &mut Level,
    viewer: hybrid_world::entity::EntityId,
    owner: hybrid_world::entity::EntityId,
) {
    use hybrid_protocol::text::Component;
    let copy = super::SharedContainer::new(27);
    copy.set(0, stack("diamond", 3));
    copy.track();
    let kind = MenuKind::Generic { rows: 3 };
    for id in [viewer, owner] {
        assert!(super::open_shared(level, id, kind, Component::text("copy"), &copy).is_some());
    }
    let mut players = level.entities.lend_players();
    let row = level.entities.player_row(owner).expect("owner");
    super::with_menu_owner(level, &mut players, row, |p, level| {
        let inv = &mut p.inventory;
        let pos = Vec3::default();
        let drops = &mut Vec::new();
        super::container::with_view(inv, level, pos, None, None, |view| {
            let click = |view: &mut super::container::ContainerView<'_>, drops: &mut Vec<_>| {
                super::container::click(
                    None,
                    view,
                    0,
                    0,
                    ContainerInput::Pickup,
                    ClickContext { infinite: false },
                    drops,
                );
            };
            view.inv.items[0] = stack("diamond", 3);
            super::container::click(
                None,
                view,
                0,
                0,
                ContainerInput::Swap,
                ClickContext { infinite: false },
                drops,
            );
            assert_eq!(copy.deposits(), [(0, 123, 3)]);
            copy.set(0, stack("gold_ingot", 2));
            click(view, drops);
            assert!(view.menu.state.carried.is_empty());
            click(view, drops);
            assert_eq!(view.menu.state.carried, stack("gold_ingot", 2));
        });
    });
    level.entities.restore_players(players);
    assert!(super::open_menu_item(level, viewer, 0).is_some_and(|s| s.is_empty()));
    for id in [viewer, owner] {
        assert!(super::close_for(level, id));
    }
    assert!(copy.get(0).is_some_and(|s| s.is_empty()));
}

#[test]
fn detached_storage_follows_its_players_and_never_the_replacement() {
    use hybrid_protocol::sets::ServerboundPlay;
    use hybrid_protocol::text::Component;
    let (mut home, _) = open_chest(&[]);
    let viewer = crate::block::spawner_tests::add_player(
        &mut home,
        Vec3::default(),
        hybrid_config::GameMode::Survival,
    );
    let (mut target, _) = open_chest(&[("emerald", 7)]);
    let id = target.block_entity_identity(CHEST);
    let (window, binding) = super::remote::open(
        &mut home,
        &mut target,
        0xABCD,
        super::remote::Owner::Block(CHEST, None, [id, None]),
        3,
        "minecraft:generic_9x3",
        Component::text("view"),
    )
    .expect("binding");
    let store = super::SharedContainer::new(27);
    store.track();
    let inv = &mut home.entities.player_mut(viewer).expect("viewer").inventory;
    let menu = inv.container.as_mut().expect("menu");
    assert!(!menu.attach_storage(2, store.clone(), None));
    assert!(menu.attach_storage(3, store.clone(), None));
    menu.state.carried = stack("stone", 5);
    target.set_block(CHEST, blocks::AIR.default_state(), update::ALL);
    target.set_block(CHEST, blocks::CHEST.default_state(), update::ALL);
    items_mut(&mut target, CHEST).expect("new")[0] = stack("diamond", 2);
    assert!(binding.tick(&mut home, &mut target));
    assert_eq!(dropped(&target, "emerald"), 7);
    assert!(store.get(0).expect("empty").is_empty());
    for (button, count) in [(0, 5), (1, 2)] {
        let menu = home
            .entities
            .player_mut(viewer)
            .expect("viewer")
            .inventory
            .container
            .as_mut()
            .expect("menu");
        menu.remote
            .as_mut()
            .expect("queue")
            .push(ServerboundPlay::ContainerClick(
                hybrid_protocol::packets::play::serverbound::ContainerClick {
                    container_id: window,
                    state_id: 0,
                    slot: 0,
                    button,
                    input: ContainerInput::Pickup,
                    changed: Vec::new(),
                    carried: hybrid_protocol::packets::play::serverbound::HashedStack {
                        item: None,
                    },
                }
                .into(),
            ));
        assert!(binding.tick(&mut home, &mut target));
        assert_eq!(store.deposits(), [(0, 0xABCD, count)]);
    }
    binding.end(&mut home);
    binding.release(&mut target);
    assert_eq!(store.get(0), Some(stack("stone", 2)));
    assert_eq!(
        items_mut(&mut target, CHEST).expect("new")[0],
        stack("diamond", 2)
    );
    store.set(0, stack("gold_ingot", 1));
    assert_eq!(store.deposits(), []);
    let mut slots = store.lock();
    slots.deposit(0, stack("gold_ingot", 4), Some(17));
    slots.deposit(0, stack("gold_ingot", 8), Some(29));
    drop(slots);
    store.set(0, stack("gold_ingot", 5));
    assert_eq!(store.deposits(), [(0, 17, 3), (0, 29, 1)]);
    let mut full = PlayerInventory::default();
    full.items.fill(stack("stone", 64));
    full.items[1] = stack("emerald", 63);
    assert!(!full.restore_deposit(stack("emerald", 2)));
    assert_eq!(full.items[1].count, 63);
    assert!(full.restore_deposit(stack("emerald", 1)));
    assert_eq!(full.items[1].count, 64);
    detached_half();
}

fn detached_half() {
    let (mut level, mut inv) = open_chest(&[("emerald", 7)]);
    let other = BlockPos::new(1, 0, 0);
    level.set_block(other, blocks::CHEST.default_state(), update::ALL);
    items_mut(&mut level, other).expect("other")[0] = stack("gold_ingot", 4);
    open(
        &mut inv,
        &mut level,
        request(
            MenuKind::Generic { rows: 6 },
            Storage::Double(CHEST, other),
            CHEST,
            blocks::CHEST,
        ),
    );
    let menu = inv.container.as_mut().expect("chest");
    menu.session = 5;
    menu.player = 7;
    menu.reachable = false;
    let first = super::SharedContainer::new(27);
    let second = super::SharedContainer::new(27);
    first.track();
    assert!(menu.attach_storage(5, first.clone(), Some(second.clone())));
    level.set_block(CHEST, blocks::AIR.default_state(), update::ALL);
    level.set_block(CHEST, blocks::CHEST.default_state(), update::ALL);
    items_mut(&mut level, CHEST).expect("new")[0] = stack("stone", 1);
    super::container::with_view(&mut inv, &mut level, Vec3::default(), None, None, |view| {
        for slot in [27, 0] {
            super::container::click(
                None,
                view,
                slot,
                0,
                ContainerInput::Pickup,
                ClickContext { infinite: false },
                &mut Vec::new(),
            );
        }
    });
    assert_eq!(first.deposits(), [(0, 7, 4)]);
    assert_eq!(first.get(0), Some(stack("gold_ingot", 4)));
    assert!(second.get(0).expect("empty").is_empty());
    assert_eq!(
        items_mut(&mut level, CHEST).expect("new")[0],
        stack("stone", 1)
    );
    assert!(items_mut(&mut level, other).expect("other")[0].is_empty());
}

#[test]
fn shared_click_runs_once_on_what_its_handlers_left() {
    use super::shared_click::{finish, park, take};
    use hybrid_protocol::text::Component;
    struct Global;
    impl GameHooks for Global {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::InventoryClick
        }
        fn queue_menu_click(&self, _: u128) -> bool {
            true
        }
    }
    let (mut level, _) = open_chest(&[]);
    let viewer = crate::block::spawner_tests::add_player(
        &mut level,
        Vec3::default(),
        hybrid_config::GameMode::Survival,
    );
    let store = super::SharedContainer::new(9);
    store.set(0, stack("diamond", 1));
    let open = |level: &mut Level| {
        super::open_shared(
            level,
            viewer,
            MenuKind::Generic { rows: 1 },
            Component::text("trade"),
            &store,
        )
        .expect("open");
    };
    let queue = |level: &mut Level| {
        let mut players = level.entities.lend_players();
        let p = players
            .get_mut(level.entities.player_row(viewer).expect("row"))
            .expect("viewer");
        super::with_view(
            &mut p.inventory,
            level,
            Vec3::default(),
            None,
            None,
            |view| {
                assert!(park(view, &Global, 0xABCD, 0, 0, ContainerInput::Pickup));
            },
        );
        level.entities.restore_players(players);
        assert!(take(level, 0xABCD).is_some());
        assert!(take(level, 0xABCD).is_none());
    };
    open(&mut level);
    queue(&mut level);
    finish(&mut level, 0xABCD, false);
    assert_eq!(store.get(0), Some(stack("diamond", 1)));
    // A handler's no-op write (an empty slot emptied) changes nothing, not even the version.
    queue(&mut level);
    let version = store.version();
    assert!(store.set(5, crate::item::ItemStack::EMPTY));
    assert_eq!(store.version(), version);
    finish(&mut level, 0xABCD, true);
    assert!(store.get(0).is_some_and(|s| s.is_empty()));
    assert_eq!(super::cursor(&level, viewer), Some(stack("diamond", 1)));
    // As on Paper, a handler's write stays and the click runs once on it: the diamond is put
    // back next to the handler's gold.
    queue(&mut level);
    store.set(1, stack("gold_ingot", 5));
    finish(&mut level, 0xABCD, true);
    finish(&mut level, 0xABCD, true);
    assert_eq!(store.get(0), Some(stack("diamond", 1)));
    assert_eq!(store.get(1), Some(stack("gold_ingot", 5)));
    assert!(super::cursor(&level, viewer).is_some_and(|s| s.is_empty()));
    // A click parked on a menu that was replaced since never runs.
    queue(&mut level);
    open(&mut level);
    finish(&mut level, 0xABCD, true);
    assert_eq!(store.get(0), Some(stack("diamond", 1)));
}

/// Click handlers on a plugin container's menu that write a slot of it (Bukkit's
/// `Inventory.setItem`), once with the stack it already holds (an empty slot emptied) and once
/// with a new one: the click still runs on the live slots and nothing else changes, as on Paper.
#[test]
fn plugin_menu_click_keeps_its_handlers_slot_writes() {
    use hybrid_protocol::text::Component;
    use std::sync::{Arc, Mutex};
    struct SetsSlot(
        Arc<super::SharedContainer>,
        Mutex<Vec<crate::item::ItemStack>>,
    );
    impl GameHooks for SetsSlot {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::InventoryClick
        }
        fn event_lent(&self, _: HookWorld<'_>, _: &mut Event, _: u128, _: &mut dyn LentMenu) {
            let next = self.1.lock().expect("writes").pop();
            if let Some(stack) = next {
                assert!(self.0.set(8, stack));
            }
        }
    }
    let (mut level, _) = open_chest(&[]);
    let viewer = crate::block::spawner_tests::add_player(
        &mut level,
        Vec3::default(),
        hybrid_config::GameMode::Survival,
    );
    let store = super::SharedContainer::new(9);
    store.set(0, stack("stone", 3));
    store.set(4, stack("diamond_sword", 1));
    super::open_shared(
        &mut level,
        viewer,
        MenuKind::Generic { rows: 1 },
        Component::text("plugin"),
        &store,
    )
    .expect("open");
    let hooks = SetsSlot(
        store.clone(),
        Mutex::new(vec![stack("dirt", 2), crate::item::ItemStack::EMPTY]),
    );
    let mut players = level.entities.lend_players();
    let p = players
        .get_mut(level.entities.player_row(viewer).expect("row"))
        .expect("viewer");
    let mut drops = Vec::new();
    super::with_view(
        &mut p.inventory,
        &mut level,
        Vec3::default(),
        None,
        None,
        |view| {
            for _ in 0..2 {
                assert!(view.click_events(None, &hooks, 0xABCD, 0, 0, ContainerInput::Pickup));
                let ctx = ClickContext { infinite: false };
                super::container::click(None, view, 0, 0, ContainerInput::Pickup, ctx, &mut drops);
                if view.menu.state.carried.is_empty() {
                    break;
                }
                assert_eq!(view.menu.state.carried, stack("stone", 3));
            }
        },
    );
    level.entities.restore_players(players);
    assert_eq!(drops.len(), 0);
    assert_eq!(store.get(0), Some(stack("stone", 3)));
    assert_eq!(store.get(4), Some(stack("diamond_sword", 1)));
    assert_eq!(store.get(8), Some(stack("dirt", 2)));
    assert!(super::cursor(&level, viewer).is_some_and(|s| s.is_empty()));
}

/// A chest whose slot size a plugin set to 1 (Bukkit's `Inventory.setMaxStackSize`): a
/// shift-click puts one diamond into each free slot and the rest stays in the source slot;
/// nothing is created or lost.
#[test]
fn shift_click_into_a_chest_follows_its_plugin_max_stack() {
    let installed = crate::menu::tests::install_data();
    let data: Option<&hybrid_gamedata::GameData> = Some(&installed);
    let mut level = level_with(CHEST, blocks::CHEST.default_state());
    if let Some(items) = items_mut(&mut level, CHEST) {
        for slot in items.iter_mut().skip(2) {
            *slot = stack("stone", 64);
        }
    }
    assert!(crate::block::ContainerRef::Block(CHEST).set_plugin_max_stack(&mut level, 1));
    let mut inv = PlayerInventory::default();
    inv.items[0] = stack("diamond", 5);
    open(
        &mut inv,
        &mut level,
        request(
            MenuKind::Generic { rows: 3 },
            Storage::Block(CHEST),
            CHEST,
            blocks::CHEST,
        ),
    );
    let mut drops = Vec::new();
    super::container::with_view(&mut inv, &mut level, Vec3::default(), None, None, |view| {
        let ctx = ClickContext { infinite: false };
        super::container::click(
            data,
            view,
            54,
            0,
            ContainerInput::QuickMove,
            ctx,
            &mut drops,
        );
    });
    let chest = crate::block::container::items(&level, CHEST).expect("chest");
    assert_eq!((chest[0].count, chest[1].count), (1, 1));
    assert_eq!(inv.items[0].count, 3);
    assert_eq!(drops, [] as [crate::state::inventory::Drop; 0]);
}
