//! The `gamemodes` family: every game mode (and survival in a hardcore world) doing every
//! kind of thing a player does, by a client player that sends a real client's packets
//! (`gen_gamemodes_<action>_<mode>`), with what its client receives (abilities, game events,
//! inventory slots, block changes, respawns), its inventory, food, advancements and the
//! commands' feedback in every frame.
//!
//! Modes ([`modes`]): every [`GameMode`] by its name, and `hardcore` (survival in a hardcore
//! world: hard difficulty that cannot change, a death respawns as a spectator).
//!
//! Actions ([`ACTIONS`]): `break` (by hand, with a sword, with a pickaxe that may break stone
//! in adventure), `place` (a block, one that may be placed on grass in adventure, a bucket of
//! water and back), `use_block` (lever, chest, crafting table, note block), `use_item`
//! (snowball, golden apple, bow, ender pearl), `interact` (milk and breed a cow), `attack`
//! (a cow by hand and with a sword; a spectator spectates it), `pickup` (an item and an
//! experience orb), `drop` (one, a stack, a thrown slot), `inventory` (armour, off hand,
//! creative slots and drops), `menu` (a chest and a crafting table worked), `damage` (damage
//! types, poison, a fall), `death` (killed with items and levels, respawned), `flight` (the
//! client asks to fly, rises and stops), `noclip` (moves into stone and the ground),
//! `spectate` (`spectator_action` and `teleport_to_entity` on a cow), `difficulty` (commands
//! and the options screen's packets as an operator) and `gamemode` (`/gamemode` to every mode
//! and back, and the F3+F4 switcher as an operator).

use hybrid_config::GameMode;
use hybrid_protocol::item::ItemStack;
use hybrid_protocol::packets::play::serverbound::{
    Attack, ChangeDifficultyServerbound, ChangeGameMode, ClientCommand, ClientCommandAction,
    ContainerInput, DigAction, Hand, Interact, LockDifficulty, MoveFlags, MovePlayerPos,
    PlayerAbilitiesServerbound, PlayerActionPacket, SetCarriedItem, SetCreativeModeSlot,
    SpectatorAction, TeleportToEntity, UseItem,
};
use hybrid_protocol::types::{BlockPos as WirePos, LpVec3, Vec3};
use serde_json::{Value, json};

use super::client::{PLAYER, STATION, Script};

/// The actions every mode does.
pub(super) const ACTIONS: &[&str] = &[
    "break",
    "place",
    "use_block",
    "use_item",
    "interact",
    "attack",
    "pickup",
    "drop",
    "inventory",
    "menu",
    "damage",
    "death",
    "flight",
    "noclip",
    "spectate",
    "difficulty",
    "gamemode",
];

/// Where the player stands (it looks south, 30° down: at the ground around (2, -61, 5)).
const AT: [f64; 3] = [2.5, -60.0, 2.5];

/// A mode the family plays: the player's game mode and whether the world is hardcore.
struct Variant {
    name: &'static str,
    game_mode: GameMode,
    hardcore: bool,
}

/// Every game mode, then survival in a hardcore world.
fn modes() -> Vec<Variant> {
    let mut out: Vec<Variant> = GameMode::ALL
        .iter()
        .map(|&game_mode| Variant {
            name: game_mode.name(),
            game_mode,
            hardcore: false,
        })
        .collect();
    out.push(Variant {
        name: "hardcore",
        game_mode: GameMode::Survival,
        hardcore: true,
    });
    out
}

pub(super) fn gamemodes() -> Result<Vec<(String, Value)>, String> {
    let mut out = Vec::new();
    for mode in modes() {
        for action in ACTIONS {
            out.push((
                format!("gen_gamemodes_{action}_{}", mode.name),
                scenario(&mode, action)?,
            ));
        }
    }
    Ok(out)
}

fn scenario(mode: &Variant, action: &str) -> Result<Value, String> {
    let mut s = Script::new();
    // The cow stays where it is.
    s.command("data merge entity @e[type=minecraft:cow,limit=1] {NoAI:1b}");
    s.wait(1);
    let operator = match action {
        "break" => breaking(&mut s),
        "place" => place(&mut s),
        "use_block" => use_block(&mut s),
        "use_item" => use_item(&mut s),
        "interact" => interact(&mut s),
        "attack" => attack(&mut s),
        "pickup" => pickup(&mut s),
        "drop" => drop(&mut s),
        "inventory" => inventory(&mut s)?,
        "menu" => menu(&mut s),
        "damage" => damage(&mut s),
        "death" => death(&mut s),
        "flight" => flight(&mut s),
        "noclip" => noclip(&mut s),
        "spectate" => spectate(&mut s),
        "difficulty" => difficulty(&mut s),
        "gamemode" => gamemode(&mut s, mode),
        other => return Err(format!("game mode action {other}: unknown")),
    };
    let mut player = json!({"name": PLAYER, "type": "minecraft:player", "client": true,
        "pos": AT, "rot": [0, 30], "game_mode": mode.game_mode.name()});
    if operator {
        player["op"] = json!(true);
    }
    Ok(json!({
        "description": format!("Generated: a {} player does {action}.", mode.name),
        "tier": "bulk",
        "dimensions": true,
        "hardcore": mode.hardcore,
        "client_view": true,
        "player_state": true,
        "progress_state": true,
        "block_entities": true,
        "feedback": true,
        // Vanilla spreads respawns with an unseeded random (`PlayerSpawnFinder`): none.
        "rules": {"spawn_monsters": "false", "respawn_radius": "0"},
        "region": [[-4, -62, -4], [9, -50, 9]],
        "ticks": s.tick + 10,
        "setup": [
            {"op": "set", "pos": STATION, "block": "minecraft:chest[facing=west]"},
            {"op": "set", "pos": [0, -60, 2], "block": "minecraft:lever[face=floor]"},
            {"op": "set", "pos": [3, -60, 4], "block": "minecraft:dirt"},
            {"op": "set", "pos": [3, -60, 3], "block": "minecraft:dirt"},
            {"op": "set", "pos": [2, -60, 4], "block": "minecraft:stone"},
            {"op": "set", "pos": [1, -60, 4], "block": "minecraft:crafting_table"},
            {"op": "set", "pos": [4, -60, 4], "block": "minecraft:note_block"},
        ],
        "entities": [
            player,
            {"name": "cow", "type": "minecraft:cow", "pos": [0.5, -60.0, 5.5], "seed": 3},
        ],
        "actions": s.actions,
    }))
}

fn dig(s: &mut Script, action: DigAction, pos: [i32; 3]) {
    let sequence = s.next_sequence();
    let [x, y, z] = pos;
    s.packet(
        &PlayerActionPacket {
            action,
            pos: WirePos { x, y, z },
            direction: 1,
            sequence,
        },
        None,
    );
}

/// Starts to break the block at `pos`, then stops after `ticks`.
fn mine(s: &mut Script, pos: [i32; 3], ticks: u32) {
    dig(s, DigAction::StartDestroyBlock, pos);
    s.wait(ticks);
    dig(s, DigAction::StopDestroyBlock, pos);
    s.wait(2);
}

fn select(s: &mut Script, slot: i16) {
    s.packet(&SetCarriedItem { slot }, None);
    s.wait(1);
}

fn use_item(s: &mut Script) -> bool {
    s.give(0, "minecraft:snowball", 4);
    s.give(1, "minecraft:golden_apple", 2);
    s.give(2, "minecraft:bow", 1);
    s.give(9, "minecraft:arrow", 8);
    s.give(3, "minecraft:ender_pearl", 2);
    s.wait(1);
    click_air(s);
    s.wait(5);
    select(s, 1);
    click_air(s);
    s.wait(40);
    select(s, 2);
    click_air(s);
    s.wait(20);
    dig_release(s);
    s.wait(5);
    select(s, 3);
    click_air(s);
    s.wait(30);
    false
}

/// `use_item` with the main hand where the player looks.
fn click_air(s: &mut Script) {
    let sequence = s.next_sequence();
    s.packet(
        &UseItem {
            hand: Hand::MainHand,
            sequence,
            y_rot: 0.0,
            x_rot: 30.0,
        },
        None,
    );
}

fn dig_release(s: &mut Script) {
    s.packet(
        &PlayerActionPacket {
            action: DigAction::ReleaseUseItem,
            pos: WirePos { x: 0, y: 0, z: 0 },
            direction: 0,
            sequence: 0,
        },
        None,
    );
}

fn breaking(s: &mut Script) -> bool {
    s.give(1, "minecraft:diamond_sword", 1);
    s.give(
        2,
        "minecraft:diamond_pickaxe[can_break={blocks:\"minecraft:stone\"}]",
        1,
    );
    s.wait(1);
    mine(s, [3, -60, 4], 25);
    select(s, 1);
    mine(s, [3, -60, 3], 25);
    select(s, 2);
    mine(s, [2, -60, 4], 30);
    false
}

fn place(s: &mut Script) -> bool {
    s.give(0, "minecraft:dirt", 4);
    s.give(
        1,
        "minecraft:stone[can_place_on={blocks:\"minecraft:grass_block\"}]",
        4,
    );
    s.give(2, "minecraft:water_bucket", 1);
    s.give(3, "minecraft:bucket", 1);
    s.wait(1);
    s.use_on([4, -61, 3]);
    s.wait(3);
    select(s, 1);
    s.use_on([1, -61, 3]);
    s.wait(3);
    select(s, 2);
    click_air(s);
    s.wait(10);
    select(s, 3);
    click_air(s);
    s.wait(10);
    false
}

fn use_block(s: &mut Script) -> bool {
    s.use_on([0, -60, 2]);
    s.wait(3);
    let chest = s.open(STATION);
    s.wait(3);
    s.close(chest);
    s.wait(1);
    let table = s.open([1, -60, 4]);
    s.wait(3);
    s.close(table);
    s.wait(1);
    s.use_on([4, -60, 4]);
    s.wait(2);
    dig(s, DigAction::StartDestroyBlock, [4, -60, 4]);
    s.wait(1);
    dig(s, DigAction::AbortDestroyBlock, [4, -60, 4]);
    s.wait(3);
    false
}

fn interact_cow(s: &mut Script) {
    s.packet(
        &Interact {
            entity_id: 0,
            hand: Hand::MainHand,
            location: LpVec3(Vec3 {
                x: 0.0,
                y: 0.7,
                z: 0.0,
            }),
            using_secondary_action: false,
        },
        Some("cow"),
    );
}

fn interact(s: &mut Script) -> bool {
    s.give(0, "minecraft:bucket", 1);
    s.give(1, "minecraft:wheat", 3);
    s.wait(1);
    interact_cow(s);
    s.wait(3);
    select(s, 1);
    interact_cow(s);
    s.wait(5);
    false
}

fn attack(s: &mut Script) -> bool {
    s.give(1, "minecraft:diamond_sword", 1);
    s.wait(1);
    s.packet(&Attack { entity_id: 0 }, Some("cow"));
    s.wait(12);
    select(s, 1);
    s.packet(&Attack { entity_id: 0 }, Some("cow"));
    s.wait(12);
    false
}

fn pickup(s: &mut Script) -> bool {
    s.command("summon minecraft:item 2.5 -60 3.0 {Item:{id:\"minecraft:apple\",count:3}}");
    s.command("summon minecraft:experience_orb 2.5 -60 2.0 {Value:7}");
    s.wait(20);
    false
}

fn drop(s: &mut Script) -> bool {
    s.give(0, "minecraft:dirt", 10);
    s.give(1, "minecraft:diamond_sword", 1);
    s.give(2, "minecraft:apple", 5);
    s.wait(1);
    dig(s, DigAction::DropItem, [0, 0, 0]);
    s.wait(2);
    dig(s, DigAction::DropAllItems, [0, 0, 0]);
    s.wait(2);
    select(s, 1);
    dig(s, DigAction::DropItem, [0, 0, 0]);
    s.wait(2);
    // The apples thrown out of the inventory screen (hotbar slot 2 is menu slot 38).
    s.click(0, 38, 1, ContainerInput::Throw);
    s.wait(10);
    false
}

fn creative_slot(s: &mut Script, slot: i16, item: &str, count: i32) -> Result<(), String> {
    let id = hybrid_data::item::ItemId::by_name(item).ok_or(format!("no item {item}"))?;
    s.packet(
        &SetCreativeModeSlot {
            slot,
            item: ItemStack::new(id.0, count),
        },
        None,
    );
    Ok(())
}

fn inventory(s: &mut Script) -> Result<bool, String> {
    s.give(9, "minecraft:diamond_helmet", 1);
    s.give(0, "minecraft:apple", 5);
    s.wait(1);
    // The helmet shift-clicked onto the head, the apples into the off hand.
    s.click(0, 9, 0, ContainerInput::QuickMove);
    s.wait(1);
    s.click(0, 36, 0, ContainerInput::Pickup);
    s.click(0, 45, 0, ContainerInput::Pickup);
    s.wait(1);
    // The creative inventory: a stack into a hotbar slot, one into the armour, one dropped.
    creative_slot(s, 37, "minecraft:diamond", 3)?;
    creative_slot(s, 6, "minecraft:iron_chestplate", 1)?;
    creative_slot(s, -1, "minecraft:stone", 2)?;
    s.wait(10);
    Ok(false)
}

fn menu(s: &mut Script) -> bool {
    s.command(format!(
        "item replace block {} {} {} container.0 with minecraft:apple 5",
        STATION[0], STATION[1], STATION[2]
    ));
    s.give(0, "minecraft:oak_log", 2);
    s.wait(1);
    let chest = s.open(STATION);
    s.wait(2);
    s.click(chest, 0, 0, ContainerInput::QuickMove);
    s.wait(1);
    // Hotbar slot 0 is slot 54 of a single chest's menu.
    s.place_one(chest, 54, 1);
    s.wait(1);
    s.close(chest);
    s.wait(1);
    let table = s.open([1, -60, 4]);
    s.wait(2);
    // Hotbar slot 0 is slot 37 of the crafting table's menu.
    s.place_one(table, 37, 1);
    s.wait(1);
    s.click(table, 0, 0, ContainerInput::QuickMove);
    s.wait(1);
    s.close(table);
    s.wait(3);
    false
}

fn move_to(s: &mut Script, pos: [f64; 3], on_ground: bool) {
    let [x, y, z] = pos;
    s.packet(
        &MovePlayerPos {
            x,
            y,
            z,
            flags: MoveFlags {
                on_ground,
                horizontal_collision: false,
            },
        },
        None,
    );
    s.wait(1);
}

fn damage(s: &mut Script) -> bool {
    for kind in ["generic", "in_fire", "out_of_world", "starve"] {
        s.command(format!("damage {PLAYER} 2 minecraft:{kind}"));
        s.wait(12);
    }
    s.command(format!("effect give {PLAYER} minecraft:poison 3"));
    s.wait(40);
    // A fall of eight blocks.
    let [x, y, z] = AT;
    move_to(s, [x, y + 4.0, z], false);
    move_to(s, [x, y + 8.0, z], false);
    move_to(s, [x, y + 4.0, z], false);
    move_to(s, [x, y, z], true);
    s.wait(10);
    false
}

fn death(s: &mut Script) -> bool {
    s.give(0, "minecraft:dirt", 5);
    s.command(format!("experience add {PLAYER} 5 levels"));
    s.wait(1);
    s.command(format!("kill {PLAYER}"));
    s.wait(5);
    s.packet(
        &ClientCommand {
            action: ClientCommandAction::PerformRespawn,
        },
        None,
    );
    s.wait(5);
    for mode in GameMode::ALL {
        s.command(format!("execute if entity @a[gamemode={}]", mode.name()));
    }
    s.wait(5);
    false
}

fn abilities(s: &mut Script, flying: bool) {
    s.packet(
        &PlayerAbilitiesServerbound {
            flags: if flying { 2 } else { 0 },
        },
        None,
    );
    s.wait(1);
}

fn flight(s: &mut Script) -> bool {
    let [x, y, z] = AT;
    abilities(s, true);
    move_to(s, [x, y + 1.0, z], false);
    move_to(s, [x, y + 2.0, z], false);
    s.wait(10);
    abilities(s, false);
    s.wait(10);
    move_to(s, [x, y, z], true);
    s.wait(5);
    false
}

fn noclip(s: &mut Script) -> bool {
    let [x, y, z] = AT;
    // Into the dirt south of the player, then into the ground.
    move_to(s, [x + 0.5, y, z + 1.5], false);
    s.wait(3);
    move_to(s, [x, y - 1.5, z], false);
    s.wait(3);
    move_to(s, [x, y, z], true);
    s.wait(5);
    false
}

fn spectate(s: &mut Script) -> bool {
    s.packet(
        &TeleportToEntity {
            uuid: hybrid_protocol::types::Uuid(0),
        },
        Some("cow"),
    );
    s.wait(5);
    s.packet(
        &SpectatorAction {
            spectate_entity_id: None,
        },
        Some("cow"),
    );
    s.wait(10);
    s.packet(
        &SpectatorAction {
            spectate_entity_id: None,
        },
        Some("none"),
    );
    s.wait(5);
    false
}

fn difficulty(s: &mut Script) -> bool {
    for level in ["peaceful", "easy", "hard"] {
        s.command(format!("difficulty {level}"));
        s.command("difficulty");
        s.wait(2);
    }
    // The options screen: normal, then the lock, then easy (refused once locked).
    s.packet(&ChangeDifficultyServerbound { difficulty: 2 }, None);
    s.wait(1);
    s.command("difficulty");
    s.packet(&LockDifficulty { locked: true }, None);
    s.wait(1);
    s.packet(&ChangeDifficultyServerbound { difficulty: 1 }, None);
    s.wait(1);
    s.command("difficulty");
    s.wait(2);
    true
}

fn gamemode(s: &mut Script, mode: &Variant) -> bool {
    for to in GameMode::ALL {
        s.command(format!("gamemode {} {PLAYER}", to.name()));
        s.wait(3);
    }
    s.command(format!("gamemode {} {PLAYER}", mode.game_mode.name()));
    s.wait(3);
    // The F3+F4 switcher, every mode's id, then back.
    for id in 0..4 {
        s.packet(&ChangeGameMode { mode: id }, None);
        s.wait(3);
    }
    s.command(format!("gamemode {} {PLAYER}", mode.game_mode.name()));
    s.wait(3);
    true
}
