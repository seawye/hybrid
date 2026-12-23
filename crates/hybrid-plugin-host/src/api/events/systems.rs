//! The typed records of the world, block, portal, raid and advancement events
//! ([`hybrid_abi::events::event`]): which field of the generic Rust record goes where, and
//! which changes of the handlers go back. The game fills the generic record as each slot's
//! comment in the game's hook sites says.

use std::fmt::Write as _;

use hybrid_abi::events as ev;
use hybrid_abi::events::event as s;
use hybrid_abi::{BlockPos, Bool, Items, ItemsMut, Uuid, Vec3};

use super::convert::{Conv, from_location};
use super::text::{positions, positions_text};
use crate::events::bus::{Handlers, record};
use crate::events::{GameEvent, NewText, TextSlot};

fn u(id: u128) -> Uuid {
    Uuid::from_u128(id)
}

fn pos([x, y, z]: [i32; 3]) -> BlockPos {
    BlockPos { x, y, z }
}

fn v3([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3 { x, y, z }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "floor of a block coordinate"
)]
fn block_of([x, y, z]: [f64; 3]) -> BlockPos {
    BlockPos {
        x: x.floor() as i32,
        y: y.floor() as i32,
        z: z.floor() as i32,
    }
}

fn int(v: i64) -> i32 {
    i32::try_from(v).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX })
}

fn flag(flags: u32, bit: u32) -> Bool {
    u32::from(flags & bit != 0)
}

fn set_flag(flags: &mut u32, bit: u32, on: Bool) {
    if on == 0 {
        *flags &= !bit;
    } else {
        *flags |= bit;
    }
}

/// Entity ids of a list text (`hex;hex`, as `hybrid_game::hooks::ids_text` writes it).
fn ids(text: &str) -> Vec<u128> {
    text.split(';')
        .filter_map(|p| u128::from_str_radix(p.trim(), 16).ok())
        .collect()
}

fn ids_text(ids: impl Iterator<Item = u128>) -> String {
    let mut out = String::new();
    for id in ids {
        if !out.is_empty() {
            out.push(';');
        }
        let _ = write!(out, "{id:032x}");
    }
    out
}

/// Builds the record of `e.kind` when it is one of these events, runs `h` on it and takes back
/// the handlers' changes; whether it was one.
pub(crate) fn fire(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) -> bool {
    let kind = e.kind;
    match e.kind {
        s::PLAYER_ADVANCEMENT_CRITERION_REVOKE
        | s::PLAYER_ADVANCEMENT_REVOKE
        | s::PLAYER_TRACK_ENTITY
        | s::PLAYER_UNTRACK_ENTITY
        | s::ENTITY_PORTAL_ENTER
        | s::ENTITY_PORTAL_READY
        | s::ENTITY_PORTAL_EXIT => player_entity(e, kind, c, conv, h),
        s::SPAWN_CHANGE
        | s::DIFFICULTY_CHANGE
        | s::GAME_RULE_CHANGE
        | s::BORDER_SIZE_CHANGE
        | s::BORDER_SIZE_FINISH
        | s::BORDER_CENTER_CHANGE
        | s::LIGHTNING_STRIKE
        | s::RAID_TRIGGER
        | s::RAID_SPAWN_WAVE
        | s::RAID_FINISH
        | s::RAID_STOP
        | s::GENERIC_GAME_EVENT
        | s::LOOT_GENERATE
        | s::STRUCTURES_LOCATE => world(e, kind, text, c, conv, h),
        s::WORLD_PREGEN_START
        | s::WORLD_PREGEN_FINISH
        | s::SERVER_RESTART_SCHEDULE
        | s::SERVER_RESTART_CANCEL
        | s::SERVER_BACKUP_START
        | s::SERVER_BACKUP_FINISH => server(e, kind, c, conv, h),
        _ => return block(e, kind, text, c, conv, h) || block_more(e, kind, c, conv, h),
    }
    true
}

fn player_entity(e: &mut GameEvent<'_>, kind: u32, c: &mut bool, conv: &mut Conv, h: Handlers<'_>) {
    match e.kind {
        s::PLAYER_ADVANCEMENT_CRITERION_REVOKE => {
            record!(
                h,
                c,
                kind,
                ev::AdvancementCriterionEvent {
                    player: u(e.entity),
                    advancement: hybrid_abi::Str::new(e.key),
                    criterion: hybrid_abi::Str::new(e.text)
                }
            );
        }
        s::PLAYER_ADVANCEMENT_REVOKE => {
            record!(
                h,
                c,
                kind,
                ev::AdvancementEvent {
                    player: u(e.entity),
                    advancement: hybrid_abi::Str::new(e.key),
                    message: hybrid_abi::Str::new(""),
                    message_out: std::ptr::null()
                }
            );
        }
        s::PLAYER_TRACK_ENTITY | s::PLAYER_UNTRACK_ENTITY => {
            let at = conv.location(e.from);
            record!(
                h,
                c,
                kind,
                ev::TrackEntityEvent {
                    player: u(e.entity),
                    entity: u(e.other),
                    kind: Conv::key(e.other_type),
                    removed: flag(e.flags, 1),
                    network_id: i32::try_from(e.value).unwrap_or(0),
                    at
                }
            );
        }
        _ => {
            let (from, to) = (conv.location(e.from), conv.location(e.to));
            let r = record!(
                h,
                c,
                kind,
                ev::PortalEvent {
                    entity: u(e.entity),
                    portal: e.cause,
                    from,
                    to
                }
            );
            e.to = from_location(r.to);
        }
    }
}

/// The operator tools' events (`/hybrid`): `value` is the switch, the seconds or the
/// chunks done, `text` the reason or the archive; a pregeneration's center is `pos` x and z,
/// its radius `pos` y, `extra` whether it finished.
fn server(e: &mut GameEvent<'_>, kind: u32, c: &mut bool, conv: &mut Conv, h: Handlers<'_>) {
    let on = u32::from(e.value != 0);
    let text = hybrid_abi::Str::new(e.text);
    match e.kind {
        s::WORLD_PREGEN_START | s::WORLD_PREGEN_FINISH => {
            let world = conv.world(e.world);
            record!(
                h,
                c,
                kind,
                ev::PregenEvent {
                    world,
                    center_x: e.pos[0],
                    center_z: e.pos[2],
                    radius: e.pos[1],
                    chunks: u64::try_from(e.value).unwrap_or(0),
                    finished: u32::from(e.extra != 0)
                }
            );
        }
        s::SERVER_RESTART_SCHEDULE | s::SERVER_RESTART_CANCEL => {
            record!(
                h,
                c,
                kind,
                ev::RestartEvent {
                    seconds: u32::try_from(e.value).unwrap_or(0),
                    reason: text
                }
            );
        }
        _ => {
            record!(h, c, kind, ev::BackupEvent { path: text, ok: on });
        }
    }
}

fn world(
    e: &mut GameEvent<'_>,
    kind: u32,
    text: &TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) {
    let world = conv.world(e.world);
    match e.kind {
        s::SPAWN_CHANGE => {
            let (from, to) = (conv.location(e.from), conv.location(e.to));
            record!(h, c, kind, ev::SpawnChangeEvent { world, from, to });
        }
        s::DIFFICULTY_CHANGE => {
            record!(
                h,
                c,
                kind,
                ev::DifficultyEvent {
                    world,
                    difficulty: u32::try_from(e.value).unwrap_or(0),
                    previous: u32::try_from(e.extra).unwrap_or(0),
                    by_command: flag(e.flags, 1),
                    player: u(e.player)
                }
            );
        }
        s::GAME_RULE_CHANGE => {
            record!(
                h,
                c,
                kind,
                ev::GameRuleEvent {
                    world,
                    player: u(e.player),
                    rule: hybrid_abi::Str::new(e.key),
                    value: hybrid_abi::Str::new(e.text),
                    value_out: text.out()
                }
            );
        }
        s::BORDER_SIZE_CHANGE | s::BORDER_SIZE_FINISH | s::BORDER_CENTER_CHANGE => {
            let r = record!(
                h,
                c,
                kind,
                ev::BorderEvent {
                    world,
                    old_size: e.from.pos[1],
                    new_size: e.to.pos[1],
                    duration: e.value,
                    old_x: e.from.pos[0],
                    old_z: e.from.pos[2],
                    new_x: e.to.pos[0],
                    new_z: e.to.pos[2]
                }
            );
            e.to.pos = [r.new_x, r.new_size, r.new_z];
            e.value = r.duration;
        }
        // `pos`: origin, `text`: the structure ids separated by spaces, `value`: radius,
        // flag 1: find unexplored. Back: also flag 2: `to` (block) and the key in `extra` are
        // the result, `text_out` the new structures.
        s::STRUCTURES_LOCATE => {
            let structures: Vec<hybrid_abi::Key> =
                e.text.split_ascii_whitespace().map(Conv::key).collect();
            let r = record!(
                h,
                c,
                kind,
                ev::StructuresLocateEvent {
                    world,
                    origin: pos(e.pos),
                    structures: Items::new(&structures),
                    structures_out: text.out(),
                    radius: int(e.value),
                    find_unexplored: flag(e.flags, 1),
                    found: 0,
                    result: pos(e.pos),
                    result_structure: hybrid_abi::key::NONE
                }
            );
            e.value = i64::from(r.radius);
            set_flag(&mut e.flags, 1, r.find_unexplored);
            set_flag(&mut e.flags, 2, r.found);
            let BlockPos { x, y, z } = r.result;
            e.to.pos = [f64::from(x), f64::from(y), f64::from(z)];
            e.extra = i64::from(r.result_structure);
        }
        s::LIGHTNING_STRIKE => {
            record!(
                h,
                c,
                kind,
                ev::LightningEvent {
                    world,
                    bolt: u(e.entity),
                    pos: v3(e.to.pos),
                    visual: flag(e.flags, 1),
                    cause: e.cause
                }
            );
        }
        s::GENERIC_GAME_EVENT => {
            let r = record!(
                h,
                c,
                kind,
                ev::GameSignalEvent {
                    world,
                    event: Conv::key(e.key),
                    at: v3(e.to.pos),
                    entity: u(e.entity),
                    radius: int(e.value)
                }
            );
            e.value = i64::from(r.radius);
        }
        s::LOOT_GENERATE => loot(e, kind, c, conv, h),
        _ => {
            let list: Vec<Uuid> = ids(e.text).into_iter().map(u).collect();
            record!(
                h,
                c,
                kind,
                ev::RaidEvent {
                    world,
                    raid: int(e.value),
                    center: pos(e.pos),
                    player: u(e.player),
                    leader: u(e.other),
                    entities: Items::new(&list),
                    reason: e.cause
                }
            );
        }
    }
}

fn loot(e: &mut GameEvent<'_>, kind: u32, c: &mut bool, conv: &mut Conv, h: Handlers<'_>) {
    let (world, drops, slot) = (conv.world(e.world), conv.items(e.item), conv.items_slot());
    record!(
        h,
        c,
        kind,
        ev::LootEvent {
            world,
            pos: pos(e.pos),
            entity: u(e.entity),
            player: u(e.player),
            loot_table: hybrid_abi::Str::new(e.key),
            drops: Items::new(&drops),
            drops_out: slot.record()
        }
    );
    if let Some(list) = slot.take() {
        e.item_out = Some(list);
    }
}

/// The block events with a block, its state and the old and new state; whether `e.kind` was
/// one of them.
fn block(
    e: &mut GameEvent<'_>,
    kind: u32,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) -> bool {
    let (world, at) = (conv.world(e.world), pos(e.pos));
    match e.kind {
        s::BLOCK_REDSTONE => {
            let state = conv.state_or(e.block_state, e.state);
            let r = record!(
                h,
                c,
                kind,
                ev::RedstoneEvent {
                    world,
                    pos: at,
                    state,
                    old_power: int(e.value),
                    new_power: int(e.extra)
                }
            );
            e.extra = i64::from(r.new_power.clamp(0, 15));
        }
        s::NOTE_PLAY => {
            let r = record!(
                h,
                c,
                kind,
                ev::NotePlayEvent {
                    world,
                    pos: at,
                    instrument: hybrid_abi::Str::new(e.key),
                    note: int(e.value)
                }
            );
            e.value = i64::from(r.note.clamp(0, 24));
        }
        s::BELL_RING => {
            record!(
                h,
                c,
                kind,
                ev::BellRingEvent {
                    world,
                    pos: at,
                    face: e.cause,
                    entity: u(e.entity)
                }
            );
        }
        s::BELL_RESONATE => {
            let raiders = ids(e.text);
            let list: Vec<Uuid> = raiders.iter().map(|&id| u(id)).collect();
            let mut reveal: Vec<Bool> = vec![1; list.len()];
            record!(
                h,
                c,
                kind,
                ev::BellResonateEvent {
                    world,
                    pos: at,
                    raiders: Items::new(&list),
                    reveal: ItemsMut {
                        ptr: reveal.as_mut_ptr(),
                        len: reveal.len()
                    }
                }
            );
            if reveal.contains(&0) {
                let kept = raiders.iter().zip(&reveal).filter(|&(_, &r)| r != 0);
                text.set(NewText::Plain(ids_text(kept.map(|(&id, _)| id))));
            }
        }
        s::TNT_PRIME => {
            record!(
                h,
                c,
                kind,
                ev::TntPrimeEvent {
                    world,
                    pos: at,
                    cause: e.cause,
                    entity: u(e.entity),
                    has_source: flag(e.flags, 1),
                    source: block_of(e.from.pos)
                }
            );
        }
        s::SPONGE_ABSORB => {
            let blocks = positions(e.text);
            let mut keep: Vec<Bool> = vec![1; blocks.len()];
            record!(
                h,
                c,
                kind,
                ev::SpongeAbsorbEvent {
                    world,
                    pos: at,
                    blocks: Items::new(&blocks),
                    keep: ItemsMut {
                        ptr: keep.as_mut_ptr(),
                        len: keep.len()
                    }
                }
            );
            if keep.contains(&0) {
                let kept = blocks.iter().zip(&keep).filter(|&(_, &k)| k != 0);
                text.set(NewText::Plain(positions_text(kept.map(|(b, _)| *b))));
            }
        }
        _ => return block_changes(e, kind, c, conv, h),
    }
    true
}

/// The block events of a block's state changes; whether `e.kind` was one of them.
fn block_changes(
    e: &mut GameEvent<'_>,
    kind: u32,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) -> bool {
    let (world, at) = (conv.world(e.world), pos(e.pos));
    match e.kind {
        s::MOISTURE_CHANGE | s::FLUID_LEVEL_CHANGE | s::DRAGON_EGG_FORM => {
            let (old_state, new_state) = (
                conv.state_or(e.key_state, e.key),
                conv.state_or(e.block_state, e.state),
            );
            record!(
                h,
                c,
                kind,
                ev::BlockChangeEvent {
                    world,
                    pos: at,
                    old_state,
                    new_state
                }
            );
        }
        s::CAULDRON_LEVEL_CHANGE => {
            let (old_state, new_state) = (
                conv.state_or(e.key_state, e.key),
                conv.state_or(e.block_state, e.state),
            );
            record!(
                h,
                c,
                kind,
                ev::CauldronEvent {
                    world,
                    pos: at,
                    old_state,
                    new_state,
                    entity: u(e.entity),
                    reason: e.cause
                }
            );
        }
        s::BLOCK_PHYSICS => {
            let (state, source_state) = (
                conv.state_or(e.block_state, e.state),
                conv.state_or(e.key_state, e.key),
            );
            record!(
                h,
                c,
                kind,
                ev::PhysicsEvent {
                    world,
                    pos: at,
                    state,
                    source: block_of(e.from.pos),
                    source_state
                }
            );
        }
        s::ENTITY_BLOCK_FORM => {
            let (old_state, new_state) = (
                conv.state_or(e.key_state, e.key),
                conv.state_or(e.block_state, e.state),
            );
            record!(
                h,
                c,
                kind,
                ev::EntityBlockFormEvent {
                    world,
                    pos: at,
                    old_state,
                    new_state,
                    entity: u(e.entity)
                }
            );
        }
        s::VAULT_CHANGE_STATE => {
            let (old_state, new_state) = (
                conv.state_or(e.key_state, e.key),
                conv.state_or(e.block_state, e.state),
            );
            record!(
                h,
                c,
                kind,
                ev::PlayerBlockChangeEvent {
                    world,
                    player: u(e.player),
                    pos: at,
                    old_state,
                    new_state
                }
            );
        }
        s::BLOCK_DESTROY => {
            let (old_state, new_state) = (
                conv.state_or(e.key_state, e.key),
                conv.state_or(e.block_state, e.state),
            );
            let r = record!(
                h,
                c,
                kind,
                ev::BlockDestroyEvent {
                    world,
                    pos: at,
                    old_state,
                    new_state,
                    drops: flag(e.flags, 1),
                    effect: flag(e.flags, 2)
                }
            );
            set_flag(&mut e.flags, 1, r.drops);
            set_flag(&mut e.flags, 2, r.effect);
        }
        _ => return false,
    }
    true
}

/// The block events with items, players and entities.
fn block_more(
    e: &mut GameEvent<'_>,
    kind: u32,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) -> bool {
    let (world, at) = (conv.world(e.world), pos(e.pos));
    match e.kind {
        s::BLOCK_DAMAGE | s::BLOCK_DAMAGE_ABORT => {
            let (state, item) = (conv.state_or(e.block_state, e.state), conv.item(e.item));
            let r = record!(
                h,
                c,
                kind,
                ev::BlockDamageEvent {
                    world,
                    player: u(e.player),
                    pos: at,
                    state,
                    face: e.cause,
                    item,
                    insta_break: flag(e.flags, 1)
                }
            );
            set_flag(&mut e.flags, 1, r.insta_break);
        }
        s::BLOCK_CAN_BUILD => {
            let state = conv.state_or(e.block_state, e.state);
            let r = record!(
                h,
                c,
                kind,
                ev::CanBuildEvent {
                    world,
                    player: u(e.player),
                    pos: at,
                    state,
                    hand: e.cause,
                    buildable: flag(e.flags, 1)
                }
            );
            set_flag(&mut e.flags, 1, r.buildable);
        }
        s::BLOCK_DISPENSE_ARMOR | s::BLOCK_SHEAR_ENTITY => {
            let (state, item, drops) = (
                conv.state_or(e.block_state, e.state),
                conv.item(e.other_item),
                conv.items(e.item),
            );
            let slot = conv.items_slot();
            record!(
                h,
                c,
                kind,
                ev::DispenseEntityEvent {
                    world,
                    pos: at,
                    state,
                    item,
                    entity: u(e.entity),
                    drops: Items::new(&drops),
                    drops_out: slot.record()
                }
            );
            if let Some(list) = slot.take() {
                e.item_out = Some(list);
            }
        }
        s::BLOCK_DISPENSE_LOOT => loot(e, kind, c, conv, h),
        s::SCULK_BLOOM => {
            let r = record!(
                h,
                c,
                kind,
                ev::SculkBloomEvent {
                    world,
                    pos: at,
                    charge: int(e.value)
                }
            );
            e.value = i64::from(r.charge.max(0));
        }
        s::VAULT_DISPLAY_ITEM => {
            let (state, item) = (conv.state_or(e.block_state, e.state), conv.item(e.item));
            let before = conv.snbt(item);
            let r = record!(
                h,
                c,
                kind,
                ev::BlockItemEvent {
                    world,
                    pos: at,
                    state,
                    item
                }
            );
            let now = conv.snbt(r.item);
            if now != before {
                e.item_out = Some(now.unwrap_or_else(|| "{}".to_owned()));
            }
        }
        s::BEACON_ACTIVATE | s::BEACON_DEACTIVATE | s::BLOCK_FAILED_DISPENSE => {
            let state = conv.state_or(e.block_state, e.state);
            record!(
                h,
                c,
                kind,
                ev::PlayerBlockEvent {
                    world,
                    player: u(e.player),
                    pos: at,
                    state,
                    against: at,
                    hand: 0,
                    experience: 0,
                    drop_items: 1,
                    item: hybrid_abi::item_stack::EMPTY
                }
            );
        }
        s::BEACON_APPLY_EFFECT => {
            let r = record!(
                h,
                c,
                kind,
                ev::BeaconApplyEvent {
                    world,
                    pos: at,
                    player: u(e.player),
                    effect: Conv::key(e.key),
                    amplifier: int(e.value),
                    duration: int(e.extra),
                    primary: flag(e.flags, 1)
                }
            );
            e.value = i64::from(r.amplifier.clamp(0, 255));
            e.extra = i64::from(r.duration.max(0));
        }
        _ => return block_items(e, kind, c, conv, h),
    }
    true
}

fn block_items(
    e: &mut GameEvent<'_>,
    kind: u32,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) -> bool {
    let (world, at) = (conv.world(e.world), pos(e.pos));
    match e.kind {
        s::BLOCK_BREAK_BLOCK => {
            let (state, drops, slot) = (
                conv.state_or(e.block_state, e.state),
                conv.items(e.item),
                conv.items_slot(),
            );
            record!(
                h,
                c,
                kind,
                ev::BlockBreakBlockEvent {
                    world,
                    pos: at,
                    state,
                    source: block_of(e.from.pos),
                    drops: Items::new(&drops),
                    drops_out: slot.record()
                }
            );
            if let Some(list) = slot.take() {
                e.item_out = Some(list);
            }
        }
        s::BLOCK_BREAK_PROGRESS => {
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a progress between 0 and 1"
            )]
            let progress = e.amount as f32;
            record!(
                h,
                c,
                kind,
                ev::BreakProgressEvent {
                    world,
                    pos: at,
                    entity: u(e.entity),
                    progress
                }
            );
        }
        s::BLOCK_PRE_DISPENSE => {
            let (state, item) = (conv.state_or(e.block_state, e.state), conv.item(e.item));
            record!(
                h,
                c,
                kind,
                ev::PreDispenseEvent {
                    world,
                    pos: at,
                    state,
                    item,
                    slot: int(e.value)
                }
            );
        }
        s::PLAYER_SHEAR_BLOCK => {
            let (state, item, drops) = (
                conv.state_or(e.block_state, e.state),
                conv.item(e.other_item),
                conv.items(e.item),
            );
            let slot = conv.items_slot();
            record!(
                h,
                c,
                kind,
                ev::ShearBlockEvent {
                    world,
                    player: u(e.player),
                    pos: at,
                    state,
                    item,
                    hand: e.cause,
                    drops: Items::new(&drops),
                    drops_out: slot.record()
                }
            );
            if let Some(list) = slot.take() {
                e.item_out = Some(list);
            }
        }
        s::TARGET_HIT => {
            let r = record!(
                h,
                c,
                kind,
                ev::TargetHitEvent {
                    world,
                    pos: at,
                    projectile: u(e.entity),
                    face: e.cause,
                    signal: int(e.value)
                }
            );
            e.value = i64::from(r.signal.clamp(0, 15));
        }
        s::COMPOST_ITEM => {
            let item = conv.item(e.item);
            let r = record!(
                h,
                c,
                kind,
                ev::CompostEvent {
                    world,
                    pos: at,
                    entity: u(e.entity),
                    item,
                    raise: Bool::from(e.value > 0),
                    levels: int(e.value)
                }
            );
            // `raise` alone says no, or one level where none was due.
            e.value = i64::from(match (e.value > 0, r.raise != 0) {
                (true, false) => 0,
                (false, true) => r.levels.max(1),
                _ => r.levels,
            });
        }
        _ => return false,
    }
    true
}
