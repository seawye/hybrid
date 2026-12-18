//! The `menus` family: every menu of the game (the `minecraft:menu` registry and the player's
//! own inventory) worked with every class of container click by a client player
//! (`gen_menus_<class>_<menu>`): its inventory holds a fixed mix of items every menu has a
//! use for, a container block's own slots are filled too, and one click per tick goes over
//! every slot of the menu (and one past its end, which both servers must ignore).
//!
//! Classes ([`CLASSES`]): `pickup` (left and right click), `quick_move` (shift-click), `swap`
//! (hotbar key and off hand), `throw` (one and all), `clone` (creative), `drag` (left, right
//! and creative middle drags over every slot), `pickup_all` (double-click), and `buttons`:
//! the inventory shift-clicked into the menu, then what the menu offers besides clicks
//! (enchanting options, stonecutter, loom and lectern buttons, beacon effects, an anvil name,
//! trades, crafter slot toggles), then every menu slot shift-clicked out.
//!
//! A menu type the generator does not know fails the family.

use hybrid_protocol::packets::play::serverbound::{
    ContainerInput, ContainerSlotStateChanged, Hand, Interact, RenameItem, SelectTrade, SetBeacon,
};
use hybrid_protocol::types::{LpVec3, Vec3};
use serde_json::{Value, json};

use super::client::{PLAYER, STATION, Script, scenario};

/// The click classes.
pub(super) const CLASSES: &[&str] = &[
    "pickup",
    "quick_move",
    "swap",
    "throw",
    "clone",
    "drag",
    "pickup_all",
    "buttons",
];

/// What a menu offers besides clicks.
#[derive(Clone, Copy)]
enum Extra {
    None,
    /// `container_button_click` with these ids.
    Buttons(&'static [i32]),
    /// `set_beacon` without powers, paid with an emerald.
    Beacon,
    /// `rename_item`.
    Rename,
    /// `select_trade` of the first offers.
    Trades,
    /// `container_slot_state_changed` of every crafting slot.
    CrafterSlots,
}

/// How the player gets a menu.
#[derive(Clone, Copy)]
enum Open {
    /// Its own inventory (container 0).
    Inventory,
    /// Using a block placed at [`STATION`] with this `setblock` argument.
    Block(&'static str),
    /// Using the left half of a double chest.
    DoubleChest,
    /// Interacting with a villager.
    Villager,
}

/// A menu: registry id (`inventory` for the player's own), how it opens, its own slots (the
/// player's inventory follows them, except in a lectern's), the container slots of its block
/// that are filled first, and its extras.
struct Menu {
    id: &'static str,
    open: Open,
    own: i16,
    fill: usize,
    extra: Extra,
}

impl Menu {
    /// Every slot of the menu.
    fn slots(&self) -> i16 {
        if self.id == "lectern" {
            self.own
        } else {
            self.own + 36
        }
    }
}

/// Every menu a player can open, by registry id.
const MENUS: &[Menu] = &[
    // The inventory menu's own slots: result, crafting grid and armor; the off hand (45)
    // comes after the player's inventory.
    menu("inventory", Open::Inventory, 9, 0, Extra::None),
    menu(
        "generic_9x3",
        Open::Block("minecraft:barrel"),
        27,
        27,
        Extra::None,
    ),
    menu("generic_9x6", Open::DoubleChest, 54, 0, Extra::None),
    menu(
        "generic_3x3",
        Open::Block("minecraft:dropper"),
        9,
        9,
        Extra::None,
    ),
    menu(
        "crafter_3x3",
        Open::Block("minecraft:crafter"),
        10,
        9,
        Extra::CrafterSlots,
    ),
    menu(
        "jukebox",
        Open::Block("minecraft:jukebox"),
        27,
        27,
        Extra::None,
    ),
    menu("anvil", Open::Block("minecraft:anvil"), 3, 0, Extra::Rename),
    menu(
        "beacon",
        Open::Block("minecraft:beacon"),
        1,
        0,
        Extra::Beacon,
    ),
    menu(
        "blast_furnace",
        Open::Block("minecraft:blast_furnace"),
        3,
        3,
        Extra::None,
    ),
    menu(
        "brewing_stand",
        Open::Block("minecraft:brewing_stand"),
        5,
        5,
        Extra::None,
    ),
    menu(
        "crafting",
        Open::Block("minecraft:crafting_table"),
        10,
        0,
        Extra::None,
    ),
    menu(
        "enchantment",
        Open::Block("minecraft:enchanting_table"),
        2,
        0,
        Extra::Buttons(&[0, 1, 2]),
    ),
    menu(
        "furnace",
        Open::Block("minecraft:furnace"),
        3,
        3,
        Extra::None,
    ),
    menu(
        "grindstone",
        Open::Block("minecraft:grindstone[face=floor]"),
        3,
        0,
        Extra::None,
    ),
    menu("hopper", Open::Block("minecraft:hopper"), 5, 5, Extra::None),
    menu(
        "lectern",
        Open::Block(
            "minecraft:lectern[has_book=true]{Book:{id:\"minecraft:writable_book\",count:1,\
             components:{\"minecraft:writable_book_content\":{pages:[\"a\",\"b\",\"c\"]}}}}",
        ),
        1,
        0,
        Extra::Buttons(&[2, 1, 2, 2, 100, 102, 3]),
    ),
    menu(
        "loom",
        Open::Block("minecraft:loom"),
        4,
        0,
        Extra::Buttons(&[0, 1, 5, 40, 1]),
    ),
    menu("merchant", Open::Villager, 3, 0, Extra::Trades),
    menu(
        "shulker_box",
        Open::Block("minecraft:shulker_box"),
        27,
        27,
        Extra::None,
    ),
    menu(
        "smithing",
        Open::Block("minecraft:smithing_table"),
        4,
        0,
        Extra::None,
    ),
    menu("smoker", Open::Block("minecraft:smoker"), 3, 3, Extra::None),
    menu(
        "cartography_table",
        Open::Block("minecraft:cartography_table"),
        3,
        0,
        Extra::None,
    ),
    menu(
        "stonecutter",
        Open::Block("minecraft:stonecutter"),
        2,
        0,
        Extra::Buttons(&[0, 1, 2, 3, 30]),
    ),
];

/// Menus whose slots take no clicks in Hybrid on purpose (an always-on fix of the security
/// rules: the lectern's book slot would hand a modified client the book): only the classes
/// without slot clicks of their own (`quick_move` does nothing there, `buttons`).
const CLICKLESS: &[&str] = &["lectern"];

/// Menus of the registry no block or entity of the game opens.
const NOT_OPENED: &[&str] = &["generic_9x1", "generic_9x2", "generic_9x4", "generic_9x5"];

const fn menu(id: &'static str, open: Open, own: i16, fill: usize, extra: Extra) -> Menu {
    Menu {
        id,
        open,
        own,
        fill,
        extra,
    }
}

/// The player's inventory: slot, stack, count (main 9..=35, hotbar 0..=8, off hand 40).
/// Enchanted stacks carry one enchantment each: Vanilla writes several in hash order, which
/// the item's show-item hover makes visible.
const INVENTORY: &[(usize, &str, u32)] = &[
    (0, "minecraft:cobblestone", 64),
    (1, "minecraft:coal", 16),
    (2, "minecraft:raw_iron", 8),
    (3, "minecraft:diamond_sword[enchantments={sharpness:3}]", 1),
    (4, "minecraft:iron_sword[damage=100]", 1),
    (5, "minecraft:lapis_lazuli", 32),
    (6, "minecraft:white_banner", 2),
    (7, "minecraft:red_dye", 8),
    (8, "minecraft:emerald", 20),
    (
        9,
        "minecraft:enchanted_book[stored_enchantments={mending:1}]",
        1,
    ),
    (10, "minecraft:book", 3),
    (11, "minecraft:paper", 9),
    (12, "minecraft:map", 2),
    (13, "minecraft:glass_bottle", 3),
    (
        14,
        "minecraft:potion[potion_contents={potion:\"minecraft:water\"}]",
        3,
    ),
    (15, "minecraft:nether_wart", 4),
    (16, "minecraft:blaze_powder", 4),
    (17, "minecraft:netherite_upgrade_smithing_template", 1),
    (18, "minecraft:netherite_ingot", 2),
    (19, "minecraft:diamond_pickaxe", 1),
    (20, "minecraft:iron_ingot", 10),
    (21, "minecraft:oak_log", 16),
    (22, "minecraft:oak_planks", 32),
    (23, "minecraft:stick", 16),
    (24, "minecraft:stone", 24),
    (25, "minecraft:music_disc_cat", 1),
    (26, "minecraft:glass_pane", 3),
    (27, "minecraft:flower_banner_pattern", 1),
    (28, "minecraft:leather_chestplate", 1),
    (29, "minecraft:diamond", 6),
    (30, "minecraft:sugar", 10),
    (31, "minecraft:gunpowder", 5),
    (32, "minecraft:ender_pearl", 16),
    (33, "minecraft:wheat_seeds", 30),
    (34, "minecraft:shulker_box", 1),
    (35, "minecraft:cobblestone", 20),
    (40, "minecraft:shield", 1),
];

/// What a container block's own slots hold first (cycled over its slots).
const CONTENTS: &[(&str, u32)] = &[
    ("minecraft:raw_iron", 5),
    ("minecraft:coal", 7),
    ("minecraft:dirt", 64),
    ("minecraft:music_disc_13", 1),
    ("minecraft:redstone", 9),
    ("minecraft:oak_planks", 12),
];

pub(super) fn menus() -> Result<Vec<(String, Value)>, String> {
    for id in hybrid_data::registry::MENU.entries {
        let path = id.trim_start_matches("minecraft:");
        if !MENUS.iter().any(|m| m.id == path) && !NOT_OPENED.contains(&path) {
            return Err(format!(
                "menu {id}: the generator does not know how to open it"
            ));
        }
    }
    let mut out = Vec::new();
    for menu in MENUS {
        for class in CLASSES {
            if CLICKLESS.contains(&menu.id) && !matches!(*class, "quick_move" | "buttons") {
                continue;
            }
            out.push((
                format!("gen_menus_{class}_{}", menu.id),
                menu_scenario(menu, class),
            ));
        }
    }
    Ok(out)
}

fn menu_scenario(menu: &Menu, class: &str) -> Value {
    let mut s = Script::new();
    for (slot, stack, count) in INVENTORY {
        s.give(*slot, stack, *count);
    }
    if class == "clone" {
        s.command(format!("gamemode creative {PLAYER}"));
    }
    let [x, y, z] = STATION;
    let mut villager = false;
    let container = match menu.open {
        Open::Inventory => 0,
        Open::Block(block) => {
            s.command(format!("setblock {x} {y} {z} {block}"));
            for i in 0..menu.fill {
                let (item, count) = CONTENTS[i % CONTENTS.len()];
                s.command(format!(
                    "item replace block {x} {y} {z} container.{i} with {item} {count}"
                ));
            }
            s.wait(1);
            s.open(STATION)
        }
        Open::DoubleChest => {
            // `ChestBlock.getConnectedDirection`: a left half connects clockwise of its
            // facing, here to the west.
            s.command(format!(
                "setblock {x} {y} {z} minecraft:chest[facing=south,type=left]"
            ));
            s.command(format!(
                "setblock {} {y} {z} minecraft:chest[facing=south,type=right]",
                x - 1
            ));
            for i in 0..27 {
                let (item, count) = CONTENTS[i % CONTENTS.len()];
                s.command(format!(
                    "item replace block {x} {y} {z} container.{i} with {item} {count}"
                ));
            }
            s.wait(1);
            s.open(STATION)
        }
        Open::Villager => {
            villager = true;
            s.command(
                "data merge entity @e[type=minecraft:villager,limit=1] {VillagerData:{\
                 profession:\"minecraft:librarian\",level:3,type:\"minecraft:plains\"}}",
            );
            s.wait(1);
            s.packet(
                &Interact {
                    entity_id: 0,
                    hand: Hand::MainHand,
                    location: LpVec3(Vec3 {
                        x: 0.0,
                        y: 1.0,
                        z: 0.0,
                    }),
                    using_secondary_action: false,
                },
                Some("villager"),
            );
            s.opened()
        }
    };
    s.wait(1);
    clicks(&mut s, menu, container, class);
    s.wait(1);
    if container != 0 {
        s.close(container);
    }
    let description = format!(
        "Generated: the {} menu worked with {class} clicks over every slot.",
        menu.id
    );
    let mut json = scenario(&description, &s, 5);
    json["client_view"] = json!(true);
    if villager && let Some(list) = json["entities"].as_array_mut() {
        list.push(json!({"name": "villager", "type": "minecraft:villager",
            "pos": [2.5, -60.0, 4.5], "rot": [180, 0], "seed": 7}));
    }
    json
}

/// One tick per slot: the clicks of `class` over every slot of the menu and one past it.
fn clicks(s: &mut Script, menu: &Menu, container: i32, class: &str) {
    let slots = 0..=menu.slots();
    let each = |s: &mut Script, f: &dyn Fn(&mut Script, i16)| {
        for slot in slots.clone() {
            f(s, slot);
            s.wait(1);
        }
    };
    match class {
        "pickup" => {
            each(s, &|s, i| {
                s.click(container, i, 0, ContainerInput::Pickup);
                s.click(container, i, 1, ContainerInput::Pickup);
            });
            s.click(container, -999, 0, ContainerInput::Pickup);
        }
        "quick_move" => each(s, &|s, i| {
            s.click(container, i, 0, ContainerInput::QuickMove);
        }),
        "swap" => each(s, &|s, i| {
            s.click(container, i, 0, ContainerInput::Swap);
            s.click(container, i, 40, ContainerInput::Swap);
        }),
        "throw" => each(s, &|s, i| {
            s.click(container, i, 0, ContainerInput::Throw);
            s.click(container, i, 1, ContainerInput::Throw);
        }),
        "clone" => each(s, &|s, i| {
            s.click(container, i, 2, ContainerInput::Clone);
            s.click(container, -999, 0, ContainerInput::Pickup);
        }),
        "pickup_all" => each(s, &|s, i| {
            s.click(container, i, 0, ContainerInput::Pickup);
            s.click(container, i, 0, ContainerInput::PickupAll);
            s.click(container, i, 0, ContainerInput::Pickup);
        }),
        "drag" => drags(s, menu, container),
        _ => buttons(s, menu, container),
    }
}

/// Left, right and middle (creative only: nothing in survival) drags of a carried stack over
/// every slot: `QUICK_CRAFT` start (button 0, 4, 8), a slot each (1, 5, 9), end (2, 6, 10).
fn drags(s: &mut Script, menu: &Menu, container: i32) {
    // The player's hotbar slot 0 (cobblestone) and main slot 22 (planks) in this menu.
    let hotbar0 = menu.own + 27;
    let planks = menu.own + 13;
    for (from, start) in [(hotbar0, 0), (planks, 4), (hotbar0, 8)] {
        s.click(container, from, 0, ContainerInput::Pickup);
        s.click(container, -999, start, ContainerInput::QuickCraft);
        for slot in 0..=menu.slots() {
            s.click(container, slot, start + 1, ContainerInput::QuickCraft);
        }
        s.click(container, -999, start + 2, ContainerInput::QuickCraft);
        s.click(container, -999, 0, ContainerInput::Pickup);
        s.wait(1);
    }
}

/// The inventory shift-clicked into the menu, the menu's extras, every slot shift-clicked
/// out.
fn buttons(s: &mut Script, menu: &Menu, container: i32) {
    for slot in menu.own..menu.slots() {
        s.click(container, slot, 0, ContainerInput::QuickMove);
    }
    s.wait(1);
    match menu.extra {
        Extra::None => {}
        Extra::Buttons(ids) => {
            for id in ids {
                s.button(container, *id);
                s.wait(1);
            }
        }
        Extra::Beacon => {
            // An emerald (hotbar slot 8) as payment, then no powers: the only request a beacon
            // without pyramid takes (any power there kicks the player, in Vanilla too).
            s.place_one(container, 36, 0);
            s.packet(
                &SetBeacon {
                    primary: None,
                    secondary: None,
                },
                None,
            );
            s.wait(1);
        }
        Extra::Rename => {
            s.packet(
                &RenameItem {
                    name: "Renamed".to_owned(),
                },
                None,
            );
            s.wait(1);
        }
        Extra::Trades => {
            for item in 0..3 {
                s.packet(&SelectTrade { item }, None);
                s.click(container, 2, 0, ContainerInput::QuickMove);
                s.wait(1);
            }
        }
        Extra::CrafterSlots => {
            for slot in 0..9 {
                s.packet(
                    &ContainerSlotStateChanged {
                        slot_id: slot,
                        container_id: container,
                        new_state: slot % 2 == 0,
                    },
                    None,
                );
            }
            s.wait(1);
        }
    }
    for slot in 0..menu.own {
        s.click(container, slot, 0, ContainerInput::QuickMove);
        s.wait(1);
    }
}
