//! Control lines of the bots (`say` on stdin: chat, commands, block actions) and the
//! `--log-chat` output.

use hybrid_protocol::codec::{Encode, write_str, write_varint};
use hybrid_protocol::ids;
use hybrid_protocol::packets::play::serverbound::{
    Attack, ClientTickEnd, CommandSuggestion, ContainerButtonClick, ContainerClick, ContainerClose,
    ContainerInput, CustomClickAction, CustomPayload, DigAction, Hand, HashedStack, Input,
    Interact, MoveFlags, MovePlayerPosRot, PickItemFromBlock, PlayerAction, PlayerActionPacket,
    PlayerCommand, PlayerInput, Punch, SetCarriedItem, UseItem, UseItemOn,
};
use hybrid_protocol::types::{BlockPos, Identifier, LpVec3, RawBytes, Vec3};

use crate::bot::{BotResult, Conn, body, next};

/// The text of a `say` line for the bot `bot`: all of it, the rest after `@<bot> `, or `None`
/// when it is addressed to another bot.
pub(crate) fn addressed<'a>(bot: &str, text: &'a str) -> Option<&'a str> {
    match text.strip_prefix('@') {
        Some(rest) => {
            let (name, text) = rest.split_once(' ')?;
            (name == bot).then_some(text)
        }
        None => Some(text),
    }
}

/// One `--log-chat` line on stdout.
pub(crate) fn log_text(bot: &str, kind: &str, json: &str, name: Option<&str>) {
    let mut line = serde_json::json!({ "bot": bot, "kind": kind });
    let parse = |s: &str| serde_json::from_str(s).unwrap_or(serde_json::Value::Null);
    line["json"] = parse(json);
    if let Some(name) = name {
        line["name"] = parse(name);
    }
    println!("{line}");
}

/// Clicks a slot of the menu `screen`.
fn menu_click(
    conn: &mut Conn,
    screen: i32,
    slot: i16,
    button: i8,
    input: ContainerInput,
) -> BotResult<()> {
    // State id 0: the server resends the menu, the click counts all the same.
    conn.queue(&ContainerClick {
        container_id: screen,
        state_id: 0,
        slot,
        button,
        input,
        changed: Vec::new(),
        carried: HashedStack { item: None },
    })
}

/// Sends one `say` text: a block action (`!dig`, `!use`, `!slot`, `!pick <x> <y> <z>`: a
/// middle click on the block), a click into the menu
/// `screen` opened last (`!click <slot> [button]`, `!clicks <slot> ...` at once,
/// `!button <id>`, `!shift <slot>`, `!drag <slot> ...` of
/// the stack on the cursor, `!close`), a tab completion
/// request (`!tab <line>`, the answer in the view's effects), a dialog's custom click
/// (`!customclick <id> [key=value ...]`, see [`click_payload`]), a plugin message
/// (`!payload <channel> [hex]`), the end of the connection (`!leave`), a player action
/// (see [`player_action`]), a command or chat.
pub(crate) fn say(conn: &mut Conn, text: &str, sequence: &mut i32, screen: i32) -> BotResult<()> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let num = |i: usize| words.get(i).and_then(|w| w.parse::<i32>().ok());
    if player_action(conn, &words, sequence)? {
        return Ok(());
    }
    let pos = || {
        Some(BlockPos {
            x: num(1)?,
            y: num(2)?,
            z: num(3)?,
        })
    };
    match words.first().copied() {
        Some("!dig") => {
            if let Some(pos) = pos() {
                conn.queue(&PlayerActionPacket {
                    action: DigAction::StartDestroyBlock,
                    pos,
                    direction: 1,
                    sequence: next(sequence),
                })?;
            }
        }
        Some("!pick") => {
            if let Some(pos) = pos() {
                conn.queue(&PickItemFromBlock {
                    pos,
                    include_data: false,
                })?;
            }
        }
        Some("!use") => {
            if let Some(pos) = pos() {
                conn.queue(&UseItemOn {
                    hand: Hand::MainHand,
                    pos,
                    face: num(4).unwrap_or(1),
                    cursor_x: 0.5,
                    cursor_y: 1.0,
                    cursor_z: 0.5,
                    inside: false,
                    world_border_hit: false,
                    sequence: next(sequence),
                })?;
            }
        }
        Some("!slot") => {
            if let Some(slot) = num(1).and_then(|n| i16::try_from(n).ok()) {
                conn.queue(&SetCarriedItem { slot })?;
            }
        }
        Some("!click") => {
            if let Some(slot) = num(1).and_then(|n| i16::try_from(n).ok()) {
                let button = num(2).and_then(|n| i8::try_from(n).ok()).unwrap_or(0);
                menu_click(conn, screen, slot, button, ContainerInput::Pickup)?;
            }
        }
        Some("!clicks") => {
            for slot in words.iter().skip(1).filter_map(|w| w.parse().ok()) {
                menu_click(conn, screen, slot, 0, ContainerInput::Pickup)?;
            }
        }
        Some("!button") => {
            if let Some(button_id) = num(1) {
                conn.queue(&ContainerButtonClick {
                    container_id: screen,
                    button_id,
                })?;
            }
        }
        Some("!shift") => {
            if let Some(slot) = num(1).and_then(|n| i16::try_from(n).ok()) {
                // A shift-click: the stack moves to the other part of the menu.
                menu_click(conn, screen, slot, 0, ContainerInput::QuickMove)?;
            }
        }
        Some("!drag") => {
            // A left drag: start, each slot, end (the button's lower bits).
            menu_click(conn, screen, -999, 0, ContainerInput::QuickCraft)?;
            for slot in words.iter().skip(1).filter_map(|w| w.parse().ok()) {
                menu_click(conn, screen, slot, 1, ContainerInput::QuickCraft)?;
            }
            menu_click(conn, screen, -999, 2, ContainerInput::QuickCraft)?;
        }
        Some("!tab") => conn.queue(&CommandSuggestion {
            id: 1,
            command: text.strip_prefix("!tab ").unwrap_or_default().to_owned(),
        })?,
        Some("!close") => conn.queue(&ContainerClose {
            container_id: screen,
        })?,
        Some("!leave") => return Err("left as told".to_owned()),
        Some("!customclick") => {
            if let Some(id) = words.get(1).and_then(|id| Identifier::new(id).ok()) {
                conn.queue(&CustomClickAction {
                    id,
                    payload: RawBytes(click_payload(words.get(2..).unwrap_or_default())),
                })?;
            }
        }
        Some("!payload") => {
            let data = words.get(2).map_or(Some(Vec::new()), |hex| hex_bytes(hex));
            if let (Some(channel), Some(data)) =
                (words.get(1).and_then(|c| Identifier::new(c).ok()), data)
            {
                conn.queue(&CustomPayload {
                    channel,
                    data: RawBytes(data),
                })?;
            }
        }
        _ => match text.strip_prefix('/') {
            Some(command) => {
                let mut b = body(ids::play::serverbound::CHAT_COMMAND);
                write_str(&mut b, command);
                conn.queue_body(&b)?;
            }
            None => conn.queue_body(&chat_body(text))?,
        },
    }
    Ok(())
}

/// The player actions of `say`: `!useitem` (a click into the air), `!swing` (punch), `!drop [all]`,
/// `!swap` (hands), `!release` (stop using an item), `!finish x y z` (stop digging),
/// `!abort x y z` (give up digging),
/// `!attack <entity id>`, `!interact <entity id> [sneak]` (`sneak`: as a sneaking player, whose
/// interaction the server takes as sneaking), `!rightclick <entity id>` (both hands at once, as a
/// client clicks an entity that does nothing for the first hand), `!sneak`/`!unsneak`, `!sprint`/`!unsprint`
/// and `!move x y z [yaw pitch]` (one position update). `false` for other texts.
fn player_action(conn: &mut Conn, words: &[&str], sequence: &mut i32) -> BotResult<bool> {
    let num = |i: usize| words.get(i).and_then(|w| w.parse::<i32>().ok());
    let real = |i: usize| words.get(i).and_then(|w| w.parse::<f64>().ok());
    let dig = |conn: &mut Conn, action, pos, sequence: &mut i32| {
        conn.queue(&PlayerActionPacket {
            action,
            pos,
            direction: 1,
            sequence: next(sequence),
        })
    };
    let origin = BlockPos { x: 0, y: 0, z: 0 };
    let input = |shift| Input {
        shift,
        ..Input::default()
    };
    let command = |action| PlayerCommand {
        entity_id: 0,
        action,
        data: 0,
    };
    match words.first().copied() {
        Some("!useitem") => conn.queue(&UseItem {
            hand: Hand::MainHand,
            sequence: next(sequence),
            y_rot: 0.0,
            x_rot: 0.0,
        })?,
        Some("!swing") => conn.queue(&Punch)?,
        Some("!drop") if words.get(1) == Some(&"all") => {
            dig(conn, DigAction::DropAllItems, origin, sequence)?;
        }
        Some("!drop") => dig(conn, DigAction::DropItem, origin, sequence)?,
        Some("!swap") => dig(conn, DigAction::SwapItemWithOffhand, origin, sequence)?,
        Some("!release") => dig(conn, DigAction::ReleaseUseItem, origin, sequence)?,
        Some(word @ ("!finish" | "!abort")) => {
            if let (Some(x), Some(y), Some(z)) = (num(1), num(2), num(3)) {
                let action = if word == "!finish" {
                    DigAction::StopDestroyBlock
                } else {
                    DigAction::AbortDestroyBlock
                };
                dig(conn, action, BlockPos { x, y, z }, sequence)?;
            }
        }
        Some("!attack") => {
            if let Some(entity_id) = num(1) {
                conn.queue(&Attack { entity_id })?;
            }
        }
        Some(click @ ("!interact" | "!rightclick")) => {
            if let Some(entity_id) = num(1) {
                let hands: &[Hand] = if click == "!interact" {
                    &[Hand::MainHand]
                } else {
                    &[Hand::MainHand, Hand::OffHand]
                };
                for &hand in hands {
                    conn.queue(&Interact {
                        entity_id,
                        hand,
                        location: LpVec3(Vec3 {
                            x: 0.0,
                            y: 0.5,
                            z: 0.0,
                        }),
                        using_secondary_action: words.get(2) == Some(&"sneak"),
                    })?;
                }
            }
        }
        Some("!sneak") => conn.queue(&PlayerInput(input(true)))?,
        Some("!unsneak") => conn.queue(&PlayerInput(input(false)))?,
        Some("!sprint") => conn.queue(&command(PlayerAction::StartSprinting))?,
        Some("!unsprint") => conn.queue(&command(PlayerAction::StopSprinting))?,
        Some("!move") => {
            if let (Some(x), Some(y), Some(z)) = (real(1), real(2), real(3)) {
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "angles are f32 on the wire"
                )]
                let (y_rot, x_rot) = (real(4).unwrap_or(0.0) as f32, real(5).unwrap_or(0.0) as f32);
                conn.queue(&MovePlayerPosRot {
                    x,
                    y,
                    z,
                    y_rot,
                    x_rot,
                    flags: MoveFlags {
                        on_ground: true,
                        horizontal_collision: false,
                    },
                })?;
                // The move is a client tick of its own: two positions in one client tick (with
                // the bot's position reminder) are an invalid movement to the server.
                conn.queue(&ClientTickEnd)?;
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// The bytes of a hex string (two digits each); `None` for anything else.
fn hex_bytes(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
        .collect()
}

/// The payload of a custom click as the client sends a dialog's inputs: a network NBT compound
/// of `key=value` pairs (`true`/`false` a byte as a boolean input, a number ending in `f` a
/// float as a number range, anything else a string as a text input).
fn click_payload(pairs: &[&str]) -> Vec<u8> {
    let mut b = vec![10];
    for (key, value) in pairs.iter().filter_map(|p| p.split_once('=')) {
        let float = value.strip_suffix('f').and_then(|v| v.parse::<f32>().ok());
        let tag: u8 = match (value, float) {
            ("true" | "false", _) => 1,
            (_, Some(_)) => 5,
            _ => 8,
        };
        b.push(tag);
        nbt_str(&mut b, key);
        match (tag, float) {
            (1, _) => b.push(u8::from(value == "true")),
            (5, Some(f)) => b.extend_from_slice(&f.to_be_bytes()),
            _ => nbt_str(&mut b, value),
        }
    }
    b.push(0);
    b
}

/// A string as NBT writes it: its length as an unsigned short, then its (ASCII) bytes.
fn nbt_str(b: &mut Vec<u8>, s: &str) {
    let len = u16::try_from(s.len()).unwrap_or(u16::MAX);
    b.extend_from_slice(&len.to_be_bytes());
    b.extend_from_slice(&s.as_bytes()[..usize::from(len)]);
}

/// An unsigned `chat` message: message, timestamp, salt, no signature, no acknowledgements.
pub(crate) fn chat_body(message: &str) -> Vec<u8> {
    let mut b = body(ids::play::serverbound::CHAT);
    write_str(&mut b, message);
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0));
    millis.encode(&mut b);
    0i64.encode(&mut b);
    false.encode(&mut b);
    write_varint(&mut b, 0);
    b.extend_from_slice(&[0, 0, 0]);
    b.push(0);
    b
}
