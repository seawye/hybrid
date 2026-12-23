//! The typed records of the events the server fires as a [`GameEvent`]: per kind, which
//! field of the generic Rust record goes where (as the game fills it per kind), and which
//! changes of the handlers go back.

use hybrid_abi::events::{self as ev, event};
use hybrid_abi::{BlockPos, Items, ItemsMut, Uuid, Vec3, item_stack};

use super::convert::{Conv, ItemsSlot, from_location};
use super::text::{json_numbers, json_strings, positions, positions_text};
use crate::events::bus::{Handlers, record};
use crate::events::{GameEvent, NewText, TextSlot};

fn u(id: u128) -> Uuid {
    Uuid::from_u128(id)
}

fn v3([x, y, z]: [f64; 3]) -> Vec3 {
    Vec3 { x, y, z }
}

fn pos([x, y, z]: [i32; 3]) -> BlockPos {
    BlockPos { x, y, z }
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

fn count(v: i64) -> u32 {
    u32::try_from(v).unwrap_or(0)
}

/// Builds the record of `e.kind`, runs `h` on it and takes back the handlers' changes.
pub(crate) fn fire(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) {
    if super::systems::fire(e, text, c, conv, h) {
        return;
    }
    // The kinds of each area (`kind >> 8`) handled here come first.
    let handled = match e.kind >> 8 {
        1 => player(e, text, c, conv, h),
        // Entities, projectiles and vehicles.
        2..=4 => entity(e, text, c, conv, h),
        5 => block(e, text, c, conv, h),
        6 => inventory(e, text, c, conv, h),
        7 => world(e, c, conv, h),
        _ => false,
    };
    if !handled {
        match e.kind >> 8 {
            // Vehicles, menus, crafting and containers.
            4 | 6 => super::containers::fire(e, text, c, conv, h),
            _ => super::extra::fire(e, text, c, conv, h),
        }
    }
}

fn player(
    e: &mut GameEvent<'_>,
    text: &TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) -> bool {
    use hybrid_abi::events::event as k;
    let player = u(e.entity);
    match e.kind {
        k::PLAYER_MOVE => {
            let (from, to) = (conv.location(e.from), conv.location(e.to));
            let r = record!(
                h,
                c,
                event::PLAYER_MOVE,
                ev::PlayerMoveEvent {
                    player,
                    from,
                    to,
                    flags: e.flags
                }
            );
            e.from = from_location(r.from);
            e.to = from_location(r.to);
        }
        k::PLAYER_TELEPORT => {
            let (from, to) = (conv.location(e.from), conv.location(e.to));
            let r = record!(
                h,
                c,
                event::PLAYER_TELEPORT,
                ev::PlayerTeleportEvent {
                    player,
                    cause: e.cause,
                    from,
                    to
                }
            );
            e.to = from_location(r.to);
        }
        k::PLAYER_INTERACT_ENTITY | k::PLAYER_ATTACK_ENTITY => {
            let kind = if e.kind == k::PLAYER_ATTACK_ENTITY {
                event::PLAYER_ATTACK_ENTITY
            } else {
                event::PLAYER_INTERACT_ENTITY
            };
            // The whole stack where the game gives it, else one of the item.
            let item = if e.item.is_empty() {
                conv.item_of(e.key)
            } else {
                conv.item(e.item)
            };
            record!(
                h,
                c,
                kind,
                ev::InteractEntityEvent {
                    player,
                    entity: u(e.other),
                    hand: e.cause,
                    item,
                    point: v3(e.to.pos)
                }
            );
        }
        k::PLAYER_DROP_ITEM | k::PLAYER_ITEM_CONSUME => {
            let kind = if e.kind == k::PLAYER_DROP_ITEM {
                event::PLAYER_DROP_ITEM
            } else {
                event::PLAYER_ITEM_CONSUME
            };
            let hand = if e.kind == k::PLAYER_DROP_ITEM {
                0
            } else {
                e.cause
            };
            let item = conv.item(e.item);
            let entity = u(e.other);
            record!(
                h,
                c,
                kind,
                ev::PlayerItemEvent {
                    player,
                    item,
                    hand,
                    entity
                }
            );
        }
        k::PLAYER_TOGGLE_SNEAK | k::PLAYER_TOGGLE_SPRINT | k::PLAYER_TOGGLE_FLIGHT => {
            let kind = e.kind;
            record!(
                h,
                c,
                kind,
                ev::PlayerToggleEvent {
                    player,
                    on: e.flags
                }
            );
        }
        k::PLAYER_ITEM_HELD => {
            record!(
                h,
                c,
                event::PLAYER_ITEM_HELD,
                ev::ItemHeldEvent {
                    player,
                    slot: count(e.value),
                    previous: count(e.extra)
                }
            );
        }
        _ => return player_more(e, text, c, conv, h),
    }
    true
}

fn player_more(
    e: &mut GameEvent<'_>,
    text: &TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) -> bool {
    use hybrid_abi::events::event as k;
    let player = u(e.entity);
    match e.kind {
        k::PLAYER_KICK => {
            record!(
                h,
                c,
                event::PLAYER_KICK,
                ev::KickEvent {
                    player,
                    reason: e2_str(e.text),
                    reason_out: text.out()
                }
            );
        }
        k::PLAYER_STATISTIC => {
            let r = record!(
                h,
                c,
                event::PLAYER_STATISTIC,
                ev::StatisticEvent {
                    player,
                    statistic: e2_str(e.key),
                    value: int(e.value),
                    previous: int(e.extra)
                }
            );
            e.value = i64::from(r.value);
        }
        k::PLAYER_RESOURCE_PACK => {
            let pack = u(parse_uuid(e.key).unwrap_or(0));
            record!(
                h,
                c,
                event::PLAYER_RESOURCE_PACK,
                ev::ResourcePackEvent {
                    player,
                    pack,
                    status: e.cause
                }
            );
        }
        k::PLAYER_SWAP_HANDS => {
            let (main_hand, off_hand) = (conv.item(e.item), conv.item(e.other_item));
            record!(
                h,
                c,
                event::PLAYER_SWAP_HANDS,
                ev::SwapHandsEvent {
                    player,
                    main_hand,
                    off_hand
                }
            );
        }
        k::PLAYER_EXP_CHANGE => {
            let r = record!(
                h,
                c,
                event::PLAYER_EXP_CHANGE,
                ev::ExpChangeEvent {
                    player,
                    orb: u(e.other),
                    amount: int(e.value)
                }
            );
            e.value = i64::from(r.amount);
        }
        k::PLAYER_LAUNCH_PROJECTILE => {
            record!(
                h,
                c,
                event::PLAYER_LAUNCH_PROJECTILE,
                ev::LaunchProjectileEvent {
                    player,
                    projectile: Conv::key(e.key)
                }
            );
        }
        k::PLAYER_FISH => {
            // Since 1.4: `other` the bobber, `source` the catch, `flags` the hand, `value` the
            // experience (in and out), `item` the item caught.
            let item = conv.item(e.item);
            let r = record!(
                h,
                c,
                event::PLAYER_FISH,
                ev::FishEvent {
                    player,
                    state: e.cause,
                    hook: u(e.other),
                    caught: u(e.source),
                    hand: e.flags,
                    experience: int(e.value),
                    item,
                }
            );
            e.value = i64::from(r.experience);
        }
        _ => return false,
    }
    true
}

fn entity(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) -> bool {
    use hybrid_abi::events::event as k;
    let (entity, kind) = (u(e.entity), Conv::key(e.entity_type));
    match e.kind {
        k::ENTITY_SPAWN => {
            let at = conv.location(e.to);
            record!(
                h,
                c,
                event::ENTITY_SPAWN,
                ev::EntitySpawnEvent {
                    entity,
                    kind,
                    reason: e.cause,
                    at,
                    parent: u(e.other)
                }
            );
        }
        k::ENTITY_DROPS => {
            let (world, drops) = (conv.world(e.world), conv.items(e.item));
            let slot = conv.items_slot();
            let r = record!(
                h,
                c,
                event::ENTITY_DROPS,
                ev::EntityDropsEvent {
                    world,
                    entity,
                    kind,
                    killer: u(e.other),
                    damage_type: Conv::key(e.key),
                    drops: Items::new(&drops),
                    drops_out: slot.record(),
                    experience: int(e.value),
                }
            );
            e.value = i64::from(r.experience);
            take_items(e, slot);
        }
        k::ENTITY_TARGET => {
            record!(
                h,
                c,
                event::ENTITY_TARGET,
                ev::EntityTargetEvent {
                    entity,
                    target: u(e.other),
                    reason: e.cause
                }
            );
        }
        k::ENTITY_EXPLODE => explode(e, text, c, conv, h),
        k::ENTITY_PICKUP_ITEM => {
            let item = conv.item(e.item);
            record!(
                h,
                c,
                event::ENTITY_PICKUP_ITEM,
                ev::PickupEvent {
                    entity,
                    item_entity: u(e.other),
                    item,
                    count: count(e.value)
                }
            );
        }
        k::ENTITY_TAME => {
            record!(
                h,
                c,
                event::ENTITY_TAME,
                ev::TameEvent {
                    entity,
                    owner: u(e.other)
                }
            );
        }
        k::ENTITY_BREED => {
            let r = record!(
                h,
                c,
                event::ENTITY_BREED,
                ev::BreedEvent {
                    child: entity,
                    mother: u(e.other),
                    father: u(e.source),
                    breeder: u(e.player),
                    experience: int(e.value),
                }
            );
            e.value = i64::from(r.experience);
        }
        k::ENTITY_PORTAL => {
            let (from, to) = (conv.location(e.from), conv.location(e.to));
            let r = record!(
                h,
                c,
                event::ENTITY_PORTAL,
                ev::PortalEvent {
                    entity,
                    portal: e.cause,
                    from,
                    to
                }
            );
            e.to = from_location(r.to);
        }
        _ => return entity_more(e, c, conv, h),
    }
    true
}

fn entity_more(e: &mut GameEvent<'_>, c: &mut bool, conv: &mut Conv, h: Handlers<'_>) -> bool {
    use hybrid_abi::events::event as k;
    let (entity, kind) = (u(e.entity), Conv::key(e.entity_type));
    match e.kind {
        k::ENTITY_TRANSFORM => {
            record!(
                h,
                c,
                event::ENTITY_TRANSFORM,
                ev::TransformEvent {
                    entity,
                    kind,
                    new_entity: u(e.other),
                    new_kind: Conv::key(e.key),
                    reason: e.cause,
                }
            );
        }
        k::ENTITY_RESURRECT => {
            record!(
                h,
                c,
                event::ENTITY_RESURRECT,
                ev::EntityEvent { entity, kind }
            );
        }
        k::SHEEP_DYE_WOOL => {
            record!(
                h,
                c,
                event::SHEEP_DYE_WOOL,
                ev::SheepDyeEvent {
                    entity,
                    player: u(e.player),
                    color: e2_str(e.key)
                }
            );
        }
        k::ENTITY_DROP_ITEM => {
            record!(
                h,
                c,
                event::ENTITY_DROP_ITEM,
                ev::EntityDropItemEvent {
                    entity,
                    kind,
                    item: Conv::key(e.key),
                    drop: u(e.other)
                }
            );
        }
        k::ENTITY_ATTRIBUTE_CHANGE => {
            record!(
                h,
                c,
                event::ENTITY_ATTRIBUTE_CHANGE,
                ev::AttributeChangeEvent {
                    entity,
                    kind,
                    attribute: Conv::key(e.key),
                    change: e.cause,
                    modifier: e2_str(e.text),
                    amount: e.amount,
                    operation: count(e.value),
                }
            );
        }
        k::PROJECTILE_LAUNCH => {
            record!(
                h,
                c,
                event::PROJECTILE_LAUNCH,
                ev::ProjectileLaunchEvent {
                    projectile: entity,
                    kind,
                    shooter: u(e.other)
                }
            );
        }
        k::PROJECTILE_HIT => {
            let state = conv.state_or(e.block_state, e.state);
            record!(
                h,
                c,
                event::PROJECTILE_HIT,
                ev::ProjectileHitEvent {
                    projectile: entity,
                    shooter: u(e.source),
                    entity: u(e.other),
                    pos: pos(e.pos),
                    state,
                    face: e.cause,
                }
            );
        }
        k::VEHICLE_ENTER | k::VEHICLE_EXIT => {
            let kind = if e.kind == k::VEHICLE_ENTER {
                event::VEHICLE_ENTER
            } else {
                event::VEHICLE_EXIT
            };
            record!(
                h,
                c,
                kind,
                ev::VehicleEvent {
                    passenger: entity,
                    vehicle: u(e.other)
                }
            );
        }
        _ => return false,
    }
    true
}

/// `ENTITY_EXPLODE`: the blocks as a list with a keep flag each; a cleared flag is read back into
/// the generic record's block list.
fn explode(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) {
    let blocks = positions(e.text);
    let mut destroy = vec![1u8; blocks.len()];
    let (world, source_state) = (conv.world(e.world), conv.state_or(e.block_state, e.state));
    #[allow(clippy::cast_possible_truncation, reason = "an explosion radius")]
    let radius = e.amount as f32;
    let r = record!(
        h,
        c,
        event::ENTITY_EXPLODE,
        ev::ExplodeEvent {
            world,
            source: u(e.entity),
            source_pos: pos(e.pos),
            source_state,
            center: v3(e.to.pos),
            radius,
            flags: e.flags,
            blocks: Items::new(&blocks),
            destroy: ItemsMut {
                ptr: destroy.as_mut_ptr(),
                len: destroy.len()
            },
        }
    );
    e.amount = f64::from(r.radius);
    e.flags = r.flags;
    if destroy.contains(&0) {
        let kept = blocks
            .iter()
            .zip(&destroy)
            .filter(|&(_, &d)| d != 0)
            .map(|(b, _)| *b);
        text.set(NewText::Plain(positions_text(kept)));
    }
}

fn block(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) -> bool {
    use hybrid_abi::events::event as k;
    let (world, at) = (conv.world(e.world), pos(e.pos));
    match e.kind {
        k::BLOCK_BREAK => {
            let r = record!(
                h,
                c,
                event::BLOCK_BREAK,
                ev::PlayerBlockEvent {
                    world,
                    player: u(e.player),
                    pos: at,
                    state: conv.state_or(e.block_state, e.state),
                    against: at,
                    hand: 0,
                    item: hybrid_abi::item_stack::EMPTY,
                    experience: int(e.value),
                    drop_items: u32::from(e.flags != 0),
                }
            );
            e.value = i64::from(r.experience);
            e.flags = u32::from(r.drop_items != 0);
        }
        k::BLOCK_DROP => {
            let (state, drops) = (conv.state_or(e.block_state, e.state), conv.items(e.item));
            let slot = conv.items_slot();
            let entities: Vec<Uuid> = e.entities.iter().map(|&id| u(id)).collect();
            let mut add = vec![1u8; entities.len()];
            let r = record!(
                h,
                c,
                event::BLOCK_DROP,
                ev::BlockDropEvent {
                    world,
                    player: u(e.player),
                    pos: at,
                    state,
                    block_entity: hybrid_abi::Str::new(e.text),
                    drops: Items::new(&drops),
                    drops_out: slot.record(),
                    experience: int(e.value),
                    entities: Items::new(&entities),
                    add: ItemsMut {
                        ptr: add.as_mut_ptr(),
                        len: add.len()
                    },
                }
            );
            e.value = i64::from(r.experience);
            if add.contains(&0) {
                let add = add.iter().map(|&a| if a == 0 { '0' } else { '1' });
                text.set(NewText::Plain(add.collect()));
            }
            take_items(e, slot);
        }
        k::BLOCK_GROW
        | k::BLOCK_FORM
        | k::BLOCK_SPREAD
        | k::BLOCK_FADE
        | k::LEAVES_DECAY
        | k::BLOCK_BURN => {
            let kind = e.kind;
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
        k::BLOCK_FLUID_FLOW => {
            let (old_state, new_state) = (
                conv.state_or(e.key_state, e.key),
                conv.state_or(e.block_state, e.state),
            );
            record!(
                h,
                c,
                event::BLOCK_FLUID_FLOW,
                ev::FluidFlowEvent {
                    world,
                    from: block_of(e.from.pos),
                    pos: at,
                    old_state,
                    new_state
                }
            );
        }
        k::BLOCK_IGNITE => {
            record!(
                h,
                c,
                event::BLOCK_IGNITE,
                ev::IgniteEvent {
                    world,
                    pos: at,
                    cause: e.cause,
                    entity: u(e.entity),
                    player: u(e.player)
                }
            );
        }
        k::BLOCK_FERTILIZE => {
            let state = conv.state_or(e.block_state, e.state);
            record!(
                h,
                c,
                event::BLOCK_FERTILIZE,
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
        k::STRUCTURE_GROW => {
            let state = conv.state_or(e.key_state, e.key);
            record!(
                h,
                c,
                event::STRUCTURE_GROW,
                ev::StructureGrowEvent {
                    world,
                    pos: at,
                    state,
                    player: u(e.player)
                }
            );
        }
        _ => return block_more(e, text, c, conv, h),
    }
    true
}

fn block_more(
    e: &mut GameEvent<'_>,
    text: &TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) -> bool {
    use hybrid_abi::events::event as k;
    let (world, at) = (conv.world(e.world), pos(e.pos));
    match e.kind {
        k::BLOCK_PISTON => {
            let (state, all) = (conv.state_or(e.block_state, e.state), positions(e.text));
            // The game lists the moved blocks first, `extra` of them, then the broken ones.
            let (moved, broken) =
                all.split_at(usize::try_from(e.extra).unwrap_or(0).min(all.len()));
            record!(
                h,
                c,
                event::BLOCK_PISTON,
                ev::PistonEvent {
                    world,
                    pos: at,
                    state,
                    extending: e.cause,
                    facing: count(e.value),
                    moved: Items::new(moved),
                    broken: Items::new(broken),
                }
            );
        }
        k::SIGN_CHANGE => {
            let lines = json_strings(e.text);
            let strs: Vec<hybrid_abi::Str> =
                lines.iter().map(|l| hybrid_abi::Str::new(l)).collect();
            record!(
                h,
                c,
                event::SIGN_CHANGE,
                ev::SignChangeEvent {
                    world,
                    player: u(e.player),
                    pos: at,
                    front: e.flags & 1,
                    lines: Items::new(&strs),
                    lines_out: text.out(),
                }
            );
        }
        k::BLOCK_DISPENSE => {
            let (state, item) = (conv.state_or(e.block_state, e.state), conv.item(e.item));
            let before = conv.snbt(item);
            let r = record!(
                h,
                c,
                event::BLOCK_DISPENSE,
                ev::DispenseEvent {
                    world,
                    pos: at,
                    state,
                    item
                }
            );
            take_item(e, conv, before.as_deref(), r.item);
        }
        _ => return false,
    }
    true
}

fn world(e: &mut GameEvent<'_>, c: &mut bool, conv: &mut Conv, h: Handlers<'_>) -> bool {
    use hybrid_abi::events::event as k;
    let world = conv.world(e.world);
    match e.kind {
        k::CHUNK_LOAD | k::CHUNK_UNLOAD => {
            let kind = if e.kind == k::CHUNK_LOAD {
                event::CHUNK_LOAD
            } else {
                event::CHUNK_UNLOAD
            };
            record!(
                h,
                c,
                kind,
                ev::ChunkEvent {
                    world,
                    x: e.pos[0],
                    z: e.pos[2],
                    generated: e.flags & 1
                }
            );
        }
        k::WORLD_SAVE => {
            record!(h, c, event::WORLD_SAVE, ev::WorldEvent { world });
        }
        k::ENTITIES_LOAD | k::ENTITIES_UNLOAD => {
            let ids: Vec<Uuid> = e.entities.iter().map(|&u| Uuid::from_u128(u)).collect();
            record!(
                h,
                c,
                e.kind,
                ev::ChunkEntitiesEvent {
                    world,
                    x: e.pos[0],
                    z: e.pos[2],
                    entities: Items::new(&ids)
                }
            );
        }
        k::WEATHER_CHANGE => {
            record!(
                h,
                c,
                event::WEATHER_CHANGE,
                ev::WeatherChangeEvent {
                    world,
                    to: e.cause,
                    from: count(e.extra),
                    cause: u32::try_from(e.value).unwrap_or(0),
                    thunder: e.flags
                }
            );
        }
        k::TIME_SKIP => {
            let r = record!(
                h,
                c,
                event::TIME_SKIP,
                ev::TimeSkipEvent {
                    world,
                    ticks: e.value,
                    reason: e.cause
                }
            );
            e.value = r.ticks;
        }
        k::PORTAL_CREATE => {
            let (blocks, states) = super::text::blocks_with_states(e.text);
            record!(
                h,
                c,
                event::PORTAL_CREATE,
                ev::PortalCreateEvent {
                    world,
                    pos: pos(e.pos),
                    entity: u(e.entity),
                    blocks: Items::new(&blocks),
                    states: Items::new(&states)
                }
            );
        }
        k::WORLD_INIT | k::WORLD_LOAD | k::WORLD_UNLOAD => {
            let kind = match e.kind {
                k::WORLD_INIT => event::WORLD_INIT,
                k::WORLD_LOAD => event::WORLD_LOAD,
                _ => event::WORLD_UNLOAD,
            };
            record!(
                h,
                c,
                kind,
                ev::WorldLoadEvent {
                    world,
                    dimension: e2_str(e.key),
                    folder: e2_str(e.text),
                    save: e.flags & 1
                }
            );
        }
        k::WORLD_OVERLOAD => {
            record!(
                h,
                c,
                event::WORLD_OVERLOAD,
                ev::OverloadEvent {
                    world,
                    level: count(e.value),
                    previous: count(e.extra),
                    mspt: e.amount,
                    sheds: e2_str(e.text),
                }
            );
        }
        _ => return false,
    }
    true
}

fn inventory(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) -> bool {
    use hybrid_abi::events::event as k;
    let (player, menu_type) = (u(e.entity), e2_str(e.key));
    match e.kind {
        k::INVENTORY_OPEN | k::INVENTORY_CLOSE => {
            let kind = if e.kind == k::INVENTORY_OPEN {
                event::INVENTORY_OPEN
            } else {
                event::INVENTORY_CLOSE
            };
            record!(
                h,
                c,
                kind,
                ev::MenuEvent {
                    player,
                    menu_type,
                    container: count(e.value),
                    title: e2_str(e.text),
                    pos: pos(e.pos),
                    has_pos: u32::from(e.extra != 0),
                    flags: e.flags,
                }
            );
        }
        k::INVENTORY_CLICK => {
            let (item, cursor) = (conv.item(e.item), conv.item(e.other_item));
            record!(
                h,
                c,
                event::INVENTORY_CLICK,
                ev::ClickEvent {
                    player,
                    menu_type,
                    slot: int(e.value),
                    button: int(e.extra),
                    click: e.cause,
                    item,
                    cursor,
                    flags: e.flags,
                }
            );
        }
        k::INVENTORY_DRAG => {
            let (slots, cursor) = (json_numbers(e.text), conv.item(e.other_item));
            // The slots' stacks, then what is left on the cursor.
            let mut results = conv.items(e.item);
            let rest = if results.len() > slots.len() {
                results.pop().unwrap_or(item_stack::EMPTY)
            } else {
                item_stack::EMPTY
            };
            let before = conv.snbt(rest);
            let r = record!(
                h,
                c,
                event::INVENTORY_DRAG,
                ev::DragEvent {
                    player,
                    menu_type,
                    slots: Items::new(&slots),
                    drag: count(e.extra),
                    cursor,
                    flags: e.flags,
                    results: Items::new(&results),
                    rest,
                }
            );
            take_item(e, conv, before.as_deref(), r.rest);
        }
        k::CRAFT_PREPARE => {
            let result = conv.item(e.item);
            let before = conv.snbt(result);
            let r = record!(
                h,
                c,
                event::CRAFT_PREPARE,
                ev::CraftPrepareEvent {
                    player,
                    recipe: e2_str(e.key),
                    result,
                    flags: e.flags
                }
            );
            take_item(e, conv, before.as_deref(), r.result);
        }
        k::CRAFT_ITEM => {
            let result = conv.item(e.item);
            record!(
                h,
                c,
                event::CRAFT_ITEM,
                ev::CraftEvent {
                    player,
                    recipe: e2_str(e.key),
                    result,
                    click: e.cause,
                    button: int(e.extra)
                }
            );
        }
        k::ANVIL_PREPARE => {
            let result = conv.item(e.item);
            let before = conv.snbt(result);
            let r = record!(
                h,
                c,
                event::ANVIL_PREPARE,
                ev::AnvilPrepareEvent {
                    player,
                    result,
                    cost: int(e.value),
                    name: e2_str(e.text)
                }
            );
            e.value = i64::from(r.cost);
            take_item(e, conv, before.as_deref(), r.result);
        }
        _ => return furnace(e, text, c, conv, h),
    }
    true
}

fn furnace(
    e: &mut GameEvent<'_>,
    text: &mut TextSlot,
    c: &mut bool,
    conv: &mut Conv,
    h: Handlers<'_>,
) -> bool {
    use hybrid_abi::events::event as k;
    let (world, at, player) = (conv.world(e.world), pos(e.pos), u(e.entity));
    match e.kind {
        k::FURNACE_SMELT => {
            let (state, input, result) = (
                conv.state_or(e.block_state, e.state),
                conv.item(e.other_item),
                conv.item(e.item),
            );
            let before = conv.snbt(result);
            let r = record!(
                h,
                c,
                event::FURNACE_SMELT,
                ev::SmeltEvent {
                    world,
                    pos: at,
                    state,
                    input,
                    result
                }
            );
            take_item(e, conv, before.as_deref(), r.result);
        }
        k::FURNACE_BURN => {
            let (state, fuel) = (conv.state_or(e.block_state, e.state), conv.item(e.item));
            let r = record!(
                h,
                c,
                event::FURNACE_BURN,
                ev::FuelBurnEvent {
                    world,
                    pos: at,
                    state,
                    fuel,
                    burn_ticks: int(e.value)
                }
            );
            e.value = i64::from(r.burn_ticks);
        }
        k::FURNACE_EXTRACT => {
            let item = conv.item(e.item);
            let r = record!(
                h,
                c,
                event::FURNACE_EXTRACT,
                ev::FurnaceExtractEvent {
                    player,
                    pos: at,
                    item,
                    experience: int(e.value)
                }
            );
            e.value = i64::from(r.experience);
        }
        k::INVENTORY_MOVE_ITEM => {
            let item = conv.item(e.item);
            let r = record!(
                h,
                c,
                event::INVENTORY_MOVE_ITEM,
                ev::ItemMoveEvent {
                    world,
                    from: v3(e.from.pos),
                    to: v3(e.to.pos),
                    minecart: player,
                    item
                }
            );
            // Only another stack counts: hoppers fire this too often to compare SNBT.
            if r.item != item {
                e.item_out = Some(conv.snbt(r.item).unwrap_or_else(|| "{}".to_owned()));
            }
        }
        k::ENCHANT_ITEM => {
            let item = conv.item(e.item);
            let before = conv.snbt(item);
            let r = record!(
                h,
                c,
                event::ENCHANT_ITEM,
                ev::EnchantEvent {
                    player,
                    pos: at,
                    item,
                    cost: int(e.value),
                    enchantments: e2_str(e.text),
                    button: int(e.extra),
                    enchantments_out: text.out(),
                }
            );
            e.value = i64::from(r.cost);
            take_item(e, conv, before.as_deref(), r.item);
        }
        k::BREW => {
            let results = conv.items(e.item);
            let slot = conv.items_slot();
            record!(
                h,
                c,
                event::BREW,
                ev::BrewEvent {
                    world,
                    pos: at,
                    results: Items::new(&results),
                    results_out: slot.record()
                }
            );
            take_items(e, slot);
        }
        _ => return false,
    }
    true
}

fn e2_str(s: &str) -> hybrid_abi::Str {
    hybrid_abi::Str::new(s)
}

/// Takes back a list of stacks a handler set.
fn take_items(e: &mut GameEvent<'_>, slot: ItemsSlot) {
    if let Some(list) = slot.take() {
        e.item_out = Some(list);
    }
}

/// Takes back a stack a handler replaced or changed: a stack other than the one handed out, or
/// the one handed out with other SNBT than before.
fn take_item(
    e: &mut GameEvent<'_>,
    conv: &Conv,
    before: Option<&str>,
    after: hybrid_abi::ItemStack,
) {
    let now = conv.snbt(after);
    if now.as_deref() != before {
        // `{}` is the empty stack.
        e.item_out = Some(now.unwrap_or_else(|| "{}".to_owned()));
    }
}

fn parse_uuid(s: &str) -> Option<u128> {
    let hex: String = s.chars().filter(|&c| c != '-').collect();
    (hex.len() == 32)
        .then(|| u128::from_str_radix(&hex, 16).ok())
        .flatten()
}
