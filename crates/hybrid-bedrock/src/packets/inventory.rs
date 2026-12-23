//! Item stack requests, inventory transactions and container packets.

use super::{container, read_optional_flag, write_empty_item, write_optional_flag};
use crate::io::{self, Reader, Result};
use crate::version::Version;

/// A slot in an item stack request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotRef {
    pub container: u8,
    /// The id of a dynamic container (0 for none).
    pub dynamic: u32,
    pub slot: u8,
    pub net_id: i32,
}

fn read_slot_ref(r: &mut Reader<'_>) -> Result<SlotRef> {
    let container = r.u8()?;
    let dynamic = if r.bool()? {
        u32::from_le_bytes(r.array::<4>()?)
    } else {
        0
    };
    let slot = r.u8()?;
    let net_id = i32::from_le_bytes(r.array::<4>()?);
    Ok(SlotRef {
        container,
        dynamic,
        slot,
        net_id,
    })
}

/// One action of an item stack request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackAction {
    Take {
        count: u8,
        src: SlotRef,
        dst: SlotRef,
    },
    Place {
        count: u8,
        src: SlotRef,
        dst: SlotRef,
    },
    Swap {
        src: SlotRef,
        dst: SlotRef,
    },
    Drop {
        count: u8,
        src: SlotRef,
    },
    Destroy {
        count: u8,
        src: SlotRef,
    },
    Consume {
        count: u8,
        src: SlotRef,
    },
    Create,
    CraftCreative {
        net_id: u32,
        times: u8,
    },
    CraftRecipe {
        net_id: u32,
        times: u8,
    },
    /// A recipe of the recipe book, placed from the inventory and crafted.
    CraftRecipeAuto {
        net_id: u32,
        times: u8,
    },
    /// An anvil (or cartography table) craft; `filter` indexes the request's filter strings
    /// (the anvil's name field).
    CraftRecipeOptional {
        net_id: u32,
        filter: i32,
    },
    /// A grindstone craft.
    CraftGrindstone,
    /// The beacon's confirm button: Bedrock effect ids (0: none).
    BeaconPayment {
        primary: i32,
        secondary: i32,
    },
    /// A loom craft: the Bedrock banner pattern code (`cre`, `bo`, ...), zero padded.
    CraftLoom {
        pattern: [u8; 4],
    },
    /// Tool durability prediction of block breaking (nothing to do).
    MineBlock,
    /// The deprecated list of crafting results (nothing to do).
    Results,
    /// Anything the frontend does not translate (lab table, beacon, loom, ...).
    Unsupported,
}

/// One item stack request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackRequest {
    pub id: i32,
    pub actions: Vec<StackAction>,
    /// Text the request names (the anvil's name field).
    pub filters: Vec<String>,
}

/// Largest number of actions in one request.
const MAX_STACK_ACTIONS: usize = 64;

fn read_descriptor_count(r: &mut Reader<'_>) -> Result<()> {
    let kind = r.varu32()?;
    r.u8()?;
    match kind {
        0 => {}
        1 => {
            r.string("item name", 256)?;
            r.vari32()?;
        }
        2 => {
            r.string("molang", 4096)?;
            r.array::<2>()?;
        }
        3 => {
            r.string("item tag", 256)?;
        }
        _ => return Err(io::Error::Invalid("item descriptor")),
    }
    r.array::<2>()?;
    Ok(())
}

fn read_stack_action(r: &mut Reader<'_>, v: &Version) -> Result<StackAction> {
    let mut variant = r.varu32()?;
    // 1.26.60 inserted the reserved action 16.
    if v.before_26_60() && variant >= 16 {
        variant = variant.saturating_add(1);
    }
    r.u8()?;
    let transfer = |r: &mut Reader<'_>| -> Result<(u8, SlotRef, SlotRef)> {
        Ok((r.u8()?, read_slot_ref(r)?, read_slot_ref(r)?))
    };
    Ok(match variant {
        0 => {
            let (count, src, dst) = transfer(r)?;
            StackAction::Take { count, src, dst }
        }
        1 => {
            let (count, src, dst) = transfer(r)?;
            StackAction::Place { count, src, dst }
        }
        2 => StackAction::Swap {
            src: read_slot_ref(r)?,
            dst: read_slot_ref(r)?,
        },
        3 => {
            let count = r.u8()?;
            let src = read_slot_ref(r)?;
            r.bool()?;
            StackAction::Drop { count, src }
        }
        4 | 5 => {
            let count = r.u8()?;
            let src = read_slot_ref(r)?;
            if variant == 4 {
                StackAction::Destroy { count, src }
            } else {
                StackAction::Consume { count, src }
            }
        }
        6 => {
            r.u8()?;
            StackAction::Create
        }
        // Lab table combine.
        7 => StackAction::Unsupported,
        8 => StackAction::BeaconPayment {
            primary: r.vari32()?,
            secondary: r.vari32()?,
        },
        9 => {
            r.vari32()?;
            r.vari32()?;
            r.array::<4>()?;
            StackAction::MineBlock
        }
        10 => StackAction::CraftRecipe {
            net_id: r.varu32()?,
            times: r.u8()?,
        },
        11 => {
            let net_id = r.varu32()?;
            let times = r.u8()?;
            let n = r.u8()?;
            for _ in 0..n {
                read_descriptor_count(r)?;
            }
            StackAction::CraftRecipeAuto { net_id, times }
        }
        12 => StackAction::CraftCreative {
            net_id: r.varu32()?,
            times: r.u8()?,
        },
        13 => StackAction::CraftRecipeOptional {
            net_id: r.varu32()?,
            filter: i32::from_le_bytes(r.array::<4>()?),
        },
        14 => {
            r.array::<4>()?;
            r.u8()?;
            r.vari32()?;
            StackAction::CraftGrindstone
        }
        15 => {
            let code = r.string("loom pattern", 256)?;
            r.u8()?;
            let mut pattern = [0u8; 4];
            match code.as_bytes() {
                b if b.len() <= 4 => {
                    for (p, c) in pattern.iter_mut().zip(b) {
                        *p = *c;
                    }
                    StackAction::CraftLoom { pattern }
                }
                _ => StackAction::Unsupported,
            }
        }
        16 => {
            r.string("reserved id", 256)?;
            r.u8()?;
            StackAction::Unsupported
        }
        17 => StackAction::Unsupported,
        18 => {
            let n = r.len("craft results", 64)?;
            for _ in 0..n {
                let kind = r.varu32()?;
                r.u8()?;
                if kind == 1 {
                    r.string("item name", 256)?;
                    r.vari32()?;
                }
                r.array::<2>()?;
                r.varu32()?;
                r.bytes("item user data", 1 << 16)?;
            }
            r.u8()?;
            StackAction::Results
        }
        _ => return Err(io::Error::Invalid("stack request action")),
    })
}

/// Reads one `ItemStackRequest` (also embedded in `player_auth_input`).
pub fn read_stack_request(r: &mut Reader<'_>, v: &Version) -> Result<StackRequest> {
    let id = r.vari32()?;
    let n = r.len("stack actions", MAX_STACK_ACTIONS)?;
    let mut actions = Vec::with_capacity(n);
    for _ in 0..n {
        actions.push(read_stack_action(r, v)?);
    }
    let strings = r.len("filter strings", 64)?;
    let mut filters = Vec::with_capacity(strings);
    for _ in 0..strings {
        filters.push(r.string("filter string", 1024)?.to_owned());
    }
    r.array::<4>()?;
    Ok(StackRequest {
        id,
        actions,
        filters,
    })
}

/// Reads `item_stack_request`.
pub fn read_stack_requests(body: &[u8], v: &Version) -> Result<Vec<StackRequest>> {
    let mut r = Reader::new(body);
    let n = r.len("stack requests", 64)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(read_stack_request(&mut r, v)?);
    }
    Ok(out)
}

/// One slot of an item stack response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResponseSlot {
    pub slot: u8,
    pub count: u8,
    pub net_id: i32,
    pub durability: i32,
}

/// One item stack response: `None` slots = rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackResponse {
    pub id: i32,
    pub containers: Option<Vec<(u8, Vec<ResponseSlot>)>>,
}

/// `item_stack_response`.
pub fn item_stack_response(responses: &[StackResponse], v: &Version) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_len(&mut out, responses.len());
    for resp in responses {
        out.push(u8::from(resp.containers.is_none()));
        io::write_vari32(&mut out, resp.id);
        match &resp.containers {
            Some(containers) if !containers.is_empty() => {
                write_optional_flag(&mut out, true, v);
                io::write_len(&mut out, containers.len());
                for (container, slots) in containers {
                    out.push(*container);
                    out.push(0); // not dynamic
                    io::write_len(&mut out, slots.len());
                    for s in slots {
                        out.push(s.slot);
                        out.push(s.slot);
                        out.push(s.count);
                        write_optional_flag(&mut out, s.net_id > 0, v);
                        if s.net_id > 0 {
                            io::write_vari32(&mut out, s.net_id);
                        }
                        io::write_str(&mut out, "");
                        out.push(0);
                        io::write_vari32(&mut out, s.durability);
                    }
                }
            }
            _ => write_optional_flag(&mut out, false, v),
        }
    }
    out
}

/// `inventory_content` from pre-encoded `ItemInstance`s.
pub fn inventory_content(window: u32, count: usize, items: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(items.len().saturating_add(16));
    io::write_varu32(&mut out, window);
    io::write_len(&mut out, count);
    out.extend_from_slice(items);
    out.extend_from_slice(&[0, 0]); // container name: none, not dynamic
    write_empty_item(&mut out); // storage item
    out
}

/// `inventory_content` of a dynamic container (bundle contents) with its storage item.
pub fn dynamic_content(
    window: u32,
    count: usize,
    items: &[u8],
    dynamic: u32,
    storage: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(items.len().saturating_add(storage.len()).saturating_add(16));
    io::write_varu32(&mut out, window);
    io::write_len(&mut out, count);
    out.extend_from_slice(items);
    out.push(container::DYNAMIC);
    out.push(1);
    out.extend_from_slice(&dynamic.to_le_bytes());
    out.extend_from_slice(storage);
    out
}

/// Actions of a locator bar waypoint.
pub mod waypoint {
    pub const ADD: u8 = 1;
    pub const REMOVE: u8 = 2;
    pub const UPDATE: u8 = 3;
}

/// `locator_bar` with one waypoint: shown at a position (and dimension) with an optional ARGB
/// colour, or removed.
pub fn locator_bar(
    handle: u128,
    action: u8,
    at: Option<([f32; 3], i32)>,
    colour: Option<i32>,
) -> Vec<u8> {
    const VISIBLE: u32 = 1;
    const POSITION: u32 = 2;
    const COLOUR: u32 = 8;
    let mut out = Vec::with_capacity(48);
    io::write_varu32(&mut out, 1);
    io::write_uuid(&mut out, handle);
    let mut flags = 0u32;
    if action != waypoint::REMOVE {
        flags |= VISIBLE;
        if at.is_some() {
            flags |= POSITION;
        }
        if colour.is_some() {
            flags |= COLOUR;
        }
    }
    out.extend_from_slice(&flags.to_le_bytes());
    let show = action != waypoint::REMOVE;
    // Visible, world position, texture, icon size, colour, client authority, actor.
    if show {
        out.extend_from_slice(&[1, 1]);
    } else {
        out.push(0);
    }
    match at.filter(|_| show) {
        Some((pos, dimension)) => {
            out.push(1);
            io::write_vec3(&mut out, pos);
            io::write_vari32(&mut out, dimension);
        }
        None => out.push(0),
    }
    out.extend_from_slice(&[0, 0]);
    match colour.filter(|_| show) {
        Some(c) => {
            out.push(1);
            out.extend_from_slice(&c.to_le_bytes());
        }
        None => out.push(0),
    }
    out.extend_from_slice(&[0, 0]);
    out.push(action);
    out
}

/// `container_registry_cleanup`: dynamic containers the client forgets.
pub fn container_registry_cleanup(dynamic: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(dynamic.len().saturating_mul(6).saturating_add(4));
    io::write_len(&mut out, dynamic.len());
    for &d in dynamic {
        out.push(container::DYNAMIC);
        out.push(1);
        out.extend_from_slice(&d.to_le_bytes());
    }
    out
}

/// `inventory_slot` from a pre-encoded `ItemInstance`.
pub fn inventory_slot(window: u32, slot: u32, item: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(item.len().saturating_add(8));
    io::write_varu32(&mut out, window);
    io::write_varu32(&mut out, slot);
    out.push(0); // no container name
    out.push(0); // no storage item
    out.extend_from_slice(item);
    out
}

/// `mob_equipment` (held item) from a pre-encoded `ItemInstance`.
pub fn mob_equipment(runtime_id: u64, item: &[u8], slot: u8, window: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(item.len().saturating_add(12));
    io::write_varu64(&mut out, runtime_id);
    out.extend_from_slice(item);
    out.push(slot);
    out.push(slot);
    out.push(window);
    out
}

/// Reads `mob_equipment` from the client: the selected hotbar slot and window.
pub fn read_mob_equipment(body: &[u8]) -> Result<(u8, u8)> {
    let mut r = Reader::new(body);
    r.varu64()?;
    crate::items::read_instance(&mut r)?;
    let _inventory_slot = r.u8()?;
    let hotbar = r.u8()?;
    let window = r.u8()?;
    Ok((hotbar, window))
}

/// `mob_armour_equipment` from pre-encoded `ItemInstance`s (head, chest, legs, feet, body).
pub fn mob_armour_equipment(runtime_id: u64, items: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(items.len().saturating_add(10));
    io::write_varu64(&mut out, runtime_id);
    out.extend_from_slice(items);
    out
}

/// `player_hotbar`: select a hotbar slot.
pub fn player_hotbar(slot: u32) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_varu32(&mut out, slot);
    out.push(0);
    out.push(1);
    out
}

/// `container_open`.
pub fn container_open(window: u8, kind: i8, pos: [i32; 3], entity: i64) -> Vec<u8> {
    let mut out = vec![window, kind.to_le_bytes()[0]];
    io::write_block_pos(&mut out, pos);
    io::write_vari64(&mut out, entity);
    out
}

/// `container_set_data`.
/// One option of `player_enchant_options`: the shown enchantment and its level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnchantOption {
    pub cost: u8,
    pub enchantment: u8,
    pub level: u8,
    pub net_id: u32,
}

/// `player_enchant_options`: the options of the enchanting table.
pub fn player_enchant_options(options: &[EnchantOption]) -> Vec<u8> {
    const NAMES: [&str; 3] = ["hybrid ", "fire light ", "free elder "];
    let mut out = Vec::new();
    io::write_len(&mut out, options.len());
    for (i, o) in options.iter().enumerate() {
        out.push(o.cost);
        out.extend_from_slice(&0i32.to_le_bytes());
        io::write_len(&mut out, 1);
        out.extend_from_slice(&[o.enchantment, o.level]);
        io::write_len(&mut out, 0);
        io::write_len(&mut out, 0);
        io::write_str(&mut out, NAMES.get(i).copied().unwrap_or(""));
        io::write_varu32(&mut out, o.net_id);
    }
    out
}

pub fn container_set_data(window: u8, key: i32, value: i32) -> Vec<u8> {
    let mut out = vec![window];
    io::write_vari32(&mut out, key);
    io::write_vari32(&mut out, value);
    out
}

/// `block_event` (type 1: chest lid, data 1 open / 0 closed).
pub fn block_event(pos: [i32; 3], kind: i32, data: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(20);
    io::write_block_pos(&mut out, pos);
    io::write_vari32(&mut out, kind);
    io::write_vari32(&mut out, data);
    out
}

/// `block_actor_data` from a network NBT compound.
pub fn block_actor_data(pos: [i32; 3], nbt: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nbt.len().saturating_add(16));
    io::write_block_pos(&mut out, pos);
    out.extend_from_slice(nbt);
    out
}

/// `open_sign`.
pub fn open_sign(pos: [i32; 3], front: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    io::write_block_pos(&mut out, pos);
    out.push(u8::from(front));
    out
}

/// `set_display_objective` (`slot`: `sidebar`, `list` or `belowname`; descending order).
pub fn set_display_objective(slot: &str, name: &str, display: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len().saturating_add(display.len()).saturating_add(24));
    io::write_str(&mut out, slot);
    io::write_str(&mut out, name);
    io::write_str(&mut out, display);
    io::write_str(&mut out, "dummy");
    io::write_vari32(&mut out, 1);
    out
}

/// `remove_objective`.
pub fn remove_objective(name: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len().saturating_add(2));
    io::write_str(&mut out, name);
    out
}

/// `set_score` of fake-player entries: entry id, objective, score and shown name.
pub fn set_score<'a>(
    entries: impl ExactSizeIterator<Item = (i64, &'a str, i32, &'a str)>,
) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_len(&mut out, entries.len());
    for (id, objective, score, name) in entries {
        io::write_varu32(&mut out, 3);
        io::write_str(&mut out, "changefakeplayer");
        io::write_vari64(&mut out, id);
        io::write_str(&mut out, objective);
        out.extend_from_slice(&score.to_le_bytes());
        io::write_str(&mut out, name);
    }
    out
}

/// `container_close` (`server_side`: the server closes it, not an answer to the client).
pub fn container_close(window: u8, kind: i8, server_side: bool) -> Vec<u8> {
    vec![window, kind.to_le_bytes()[0], u8::from(server_side)]
}

/// Reads `container_close`: the window id.
pub fn read_container_close(body: &[u8]) -> Result<u8> {
    Reader::new(body).u8()
}

/// What an `inventory_transaction` (or the item interaction of `player_auth_input`) asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Transaction {
    /// Click on a block (0), in the air (1) or break a block (2).
    UseItem {
        action: u32,
        pos: [i32; 3],
        face: i32,
        hotbar: i32,
        click: [f32; 3],
        /// Bedrock runtime id of the block as the client sees it.
        block: u32,
        /// Sent because the button is still held, not for a new click.
        repeat: bool,
        /// The item the client holds.
        held: crate::items::Instance,
    },
    /// Interact (0) with or attack (1) an entity.
    UseItemOnEntity {
        target: u64,
        action: u32,
        hotbar: i32,
    },
    /// Release a used item (bow, food).
    Release { action: u32 },
    /// Legacy inventory actions (dropping from the hotbar outside a screen) and anything else.
    Other,
}

pub(super) fn read_block_pos(r: &mut Reader<'_>) -> Result<[i32; 3]> {
    Ok([r.vari32()?, r.vari32()?, r.vari32()?])
}

pub(super) fn read_legacy_slots(r: &mut Reader<'_>) -> Result<()> {
    let _legacy_id = r.vari32()?;
    if r.bool()? {
        let n = r.len("legacy slots", 64)?;
        for _ in 0..n {
            r.u8()?;
            r.bytes("legacy slot list", 256)?;
        }
    }
    Ok(())
}

pub(super) fn read_inventory_actions(r: &mut Reader<'_>, v: &Version) -> Result<()> {
    let n = r.len("inventory actions", 64)?;
    for _ in 0..n {
        r.varu32()?;
        if read_optional_flag(r, v)? {
            r.u8()?;
        }
        if read_optional_flag(r, v)? {
            r.varu32()?;
        }
        r.varu32()?;
        crate::items::read_instance(r)?;
        crate::items::read_instance(r)?;
    }
    Ok(())
}

pub(super) fn read_use_item(r: &mut Reader<'_>, v: &Version) -> Result<Transaction> {
    let action = u32::try_from(r.vari32()?).map_err(|_| io::Error::Invalid("use item action"))?;
    // 1: a click, 2: a simulation tick with the button held.
    let repeat = r.u8()? == 2;
    let pos = read_block_pos(r)?;
    let face = i32::from(r.u8()?);
    let hotbar = r.vari32()?;
    if !v.before_26_50() {
        let _hand = r.u8()?;
    }
    let held = crate::items::read_instance(r)?;
    let _player = r.vec3()?;
    let click = r.vec3()?;
    let block = r.varu32()?;
    let _prediction = r.u8()?;
    let _cooldown = r.u8()?;
    if !click.iter().all(|v| v.is_finite()) {
        return Err(io::Error::Invalid("click position"));
    }
    Ok(Transaction::UseItem {
        action,
        pos,
        face,
        hotbar,
        click,
        block,
        repeat,
        held,
    })
}

/// Reads `inventory_transaction`.
pub fn read_inventory_transaction(body: &[u8], v: &Version) -> Result<Transaction> {
    let mut r = Reader::new(body);
    read_legacy_slots(&mut r)?;
    // Before 1.26.50 the type and the actions carry an (always set) presence flag.
    if v.before_26_50() {
        r.bool()?;
    }
    let kind = r.varu32()?;
    if v.before_26_50() {
        r.bool()?;
    }
    read_inventory_actions(&mut r, v)?;
    Ok(match kind {
        2 => read_use_item(&mut r, v)?,
        3 => {
            let target = r.varu64()?;
            let action = u32::try_from(r.vari32()?).unwrap_or(u32::MAX);
            let hotbar = r.vari32()?;
            Transaction::UseItemOnEntity {
                target,
                action,
                hotbar,
            }
        }
        4 => Transaction::Release {
            action: u32::try_from(r.vari32()?).unwrap_or(u32::MAX),
        },
        _ => Transaction::Other,
    })
}
