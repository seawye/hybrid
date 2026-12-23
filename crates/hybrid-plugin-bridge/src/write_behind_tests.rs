//! Writes of handlers whose hook site lends the world read-only: the view refuses them whole
//! (`WRONG_OWNER`), the world's queue ([`WriteBehind`]) takes them and applies them at its next
//! apply point, and a taking write whose subject changed since is dropped with the rest of its
//! callback, so nothing is taken twice.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hybrid_abi::entities::SpawnSpec;
use hybrid_abi::inventories::{Holder, holder};
use hybrid_abi::{BlockPos, Location, Str, Uuid, Vec3, WorldHandle, item_stack, status};
use hybrid_data::block::BlockId;
use hybrid_data::names;
use hybrid_game::hooks::{DamageWorld, HookWorld};
use hybrid_game::level::Level;
use hybrid_nbt::Tag;
use hybrid_plugin_host::api::write_behind::{Aspect, QueuedWrite, Seen, Take, WriteBehind};
use hybrid_plugin_host::api::{
    BlocksWrite, EntitiesWrite, InventoriesRead, InventoriesWrite, Owned, Subject, keys,
};

use crate::LevelView;
use crate::entities::parse_snbt;
use crate::items::Stacks;

const WORLD: WorldHandle = WorldHandle {
    index: 0,
    generation: 0,
};
const PIG: u128 = 7;
const ITEM: u128 = 8;

fn level_with(entities: &[(u128, &str)]) -> Level {
    let mut level = crate::test_level::flat_level();
    for &(uuid, kind) in entities {
        let data = parse_snbt(&format!(
            r#"{{id:"{kind}",Pos:[0.5d,-59.0d,0.5d],Item:{{id:"minecraft:diamond",count:1}}}}"#
        ))
        .expect("entity")
        .with("UUID", Tag::uuid(uuid));
        assert!(level.load_entity(data));
    }
    level
}

fn velocity(y: f64) -> Vec3 {
    Vec3 { x: 0.0, y, z: 0.0 }
}

fn set_velocity(entity: u128, y: f64) -> QueuedWrite {
    Box::new(move |w| w.set_velocity(Uuid::from_u128(entity), velocity(y)))
}

fn velocity_of(level: &Level, entity: u128) -> Option<f64> {
    let id = level.entities.store.by_uuid(entity)?;
    level.entities.store.get(id).map(|e| e.velocity().y)
}

/// Applies `behind` on the level's entities, lent writable as an apply point lends them.
fn apply(level: &mut Level, stacks: &Stacks, behind: &WriteBehind, held: Option<u128>) {
    let mut view = LevelView::new(HookWorld::NONE, 0, 0, stacks);
    view.lent_entities = Some(&mut level.entities);
    behind.apply(&mut view, false, held);
}

/// No write of a read-only view changes anything before it answers `WRONG_OWNER`: the queue
/// then makes the whole write once.
#[test]
fn read_only_view_refuses_writes_whole() {
    let level = level_with(&[(PIG, names::entity_type::PIG)]);
    let stacks = Stacks::default();
    let stone = u32::from(
        BlockId::by_name("minecraft:stone")
            .expect("block")
            .default_state()
            .0,
    );
    let pos = BlockPos { x: 2, y: -59, z: 2 };
    let before = level.block(hybrid_base::BlockPos::new(2, -59, 2));
    let count = level.entities.store.ids().count();
    let mut view = LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
    let pig = Uuid::from_u128(PIG);
    let refused = [
        view.set_velocity(pig, velocity(0.5)).map(drop),
        view.remove(pig).map(drop),
        BlocksWrite::set(&mut view, WORLD, pos, stone, 0).map(drop),
        view.merge_nbt(pig, "{NoAI:1b}").map(drop),
    ];
    for result in refused {
        assert_eq!(result.map_err(|e| e.code), Err(status::WRONG_OWNER));
    }
    assert_eq!(velocity_of(&level, PIG), Some(0.0));
    assert_eq!(level.block(hybrid_base::BlockPos::new(2, -59, 2)), before);
    assert_eq!(level.entities.store.ids().count(), count);
}

/// The view of an apply point (the level lent with its entities, as a handover of a step lends
/// it) refuses a write that needs the world's ports before it changes anything: the handover
/// then runs the write once on the whole world.
#[test]
fn step_view_refuses_port_writes_whole() {
    let mut level = level_with(&[(PIG, names::entity_type::PIG)]);
    let count = level.entities.store.ids().count();
    let stacks = Stacks::default();
    let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
    view.damage = Some(DamageWorld::Level(&mut level));
    let zombie = SpawnSpec {
        size: u32::try_from(size_of::<SpawnSpec>()).expect("size"),
        kind: keys::intern(names::entity_type::ZOMBIE).expect("key"),
        pos: Vec3 {
            x: 0.5,
            y: -59.0,
            z: 0.5,
        },
        yaw: 0.0,
        pitch: 0.0,
        nbt: Str::new(""),
    };
    let elsewhere = Location {
        world: WorldHandle {
            index: 0,
            generation: 0,
        },
        pos: Vec3 {
            x: 40.5,
            y: -59.0,
            z: 40.5,
        },
        yaw: 0.0,
        pitch: 0.0,
    };
    let pig = Uuid::from_u128(PIG);
    let refused = [
        EntitiesWrite::spawn(&mut view, WORLD, &zombie).map(drop),
        EntitiesWrite::teleport(&mut view, pig, &elsewhere).map(drop),
    ];
    for result in refused {
        assert_eq!(result.map_err(|e| e.code), Err(status::WRONG_OWNER));
    }
    assert_eq!(level.entities.store.ids().count(), count);
    let id = level.entities.store.by_uuid(PIG).expect("pig");
    let pos = level.entities.store.get(id).expect("pig").pos();
    assert_eq!((pos.x, pos.z), (0.5, 0.5));
}

/// Queued writes apply in the order the handlers made them; until then reads see the last
/// queued value; the held player's writes wait with every write after them.
#[test]
fn queued_writes_apply_in_order_after_the_held_entity_returns() {
    let mut level = level_with(&[(PIG, names::entity_type::PIG), (9, names::entity_type::PIG)]);
    let stacks = Stacks::default();
    let due = Arc::new(AtomicBool::new(false));
    let behind = WriteBehind::new(Arc::clone(&due));
    let aspect = Aspect::Velocity(PIG);
    for y in [0.5, 1.0] {
        behind.push(
            Subject::Entity(Uuid::from_u128(PIG)),
            None,
            vec![(aspect.clone(), Seen::Vec3(velocity(y)))],
            set_velocity(PIG, y),
        );
    }
    behind.push(
        Subject::Entity(Uuid::from_u128(9)),
        None,
        Vec::new(),
        set_velocity(9, 2.0),
    );
    assert!(due.load(Ordering::Relaxed));
    let seen = |behind: &WriteBehind| {
        behind.seen(&aspect, |s| match s {
            Seen::Vec3(v) => v.y,
            _ => f64::NAN,
        })
    };
    assert_eq!(seen(&behind), Some(1.0));
    // The pig is held out of the world: nothing applies yet, not even the later write.
    apply(&mut level, &stacks, &behind, Some(PIG));
    assert_eq!(velocity_of(&level, PIG), Some(0.0));
    assert_eq!(velocity_of(&level, 9), Some(0.0));
    assert!(behind.is_pending());
    assert_eq!(seen(&behind), Some(1.0));
    apply(&mut level, &stacks, &behind, None);
    assert_eq!(velocity_of(&level, PIG), Some(1.0));
    assert_eq!(velocity_of(&level, 9), Some(2.0));
    assert!(!behind.is_pending());
    assert_eq!(seen(&behind), None);
}

/// Dupe scenario of `remove`: a handler removes an item entity and moves its item elsewhere
/// in the same callback; the step picks the item up before the apply point. The remove finds
/// the entity gone, so the callback's other writes are dropped too: the item is not given twice.
#[test]
fn remove_of_a_taken_entity_drops_its_callback() {
    let mut level = level_with(&[
        (ITEM, names::entity_type::ITEM),
        (PIG, names::entity_type::PIG),
    ]);
    let stacks = Stacks::default();
    let behind = WriteBehind::new(Arc::new(AtomicBool::new(false)));
    let take = Take::Entity(Uuid::from_u128(ITEM));
    let stamp = {
        let view = LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
        view.stamp(&take).expect("stamp")
    };
    behind.push(
        Subject::Entity(Uuid::from_u128(ITEM)),
        Some((take.clone(), stamp)),
        vec![(Aspect::Location(ITEM), Seen::Removed)],
        Box::new(|w| w.remove(Uuid::from_u128(ITEM))),
    );
    // The rest of the callback: what it does with the taken item.
    behind.push(
        Subject::Entity(Uuid::from_u128(PIG)),
        None,
        Vec::new(),
        set_velocity(PIG, 1.0),
    );
    // A player picks the item up within the step.
    let id = level.entities.store.by_uuid(ITEM).expect("item");
    assert!(level.entities.remove_by_plugin(id));
    apply(&mut level, &stacks, &behind, None);
    assert_eq!(velocity_of(&level, PIG), Some(0.0));
    assert!(!behind.is_pending());

    // Unchanged, the same remove applies.
    let mut level = level_with(&[(ITEM, names::entity_type::ITEM)]);
    let stamp = LevelView::new(HookWorld::of(&level), 0, 0, &stacks)
        .stamp(&take)
        .expect("stamp");
    behind.push(
        Subject::Entity(Uuid::from_u128(ITEM)),
        Some((take, stamp)),
        Vec::new(),
        Box::new(|w| w.remove(Uuid::from_u128(ITEM))),
    );
    apply(&mut level, &stacks, &behind, None);
    assert!(level.entities.store.by_uuid(ITEM).is_none());
}

/// Dupe scenario of `set_slots` (and so of `set_slot` and `set_slot_contents`, which take the
/// same way): a handler reads a chest's stack and writes it doubled; a hopper moves the stack
/// out within the step. The write finds the slot changed and is dropped: the hopper's items
/// are not made again.
#[test]
fn slot_write_over_moved_items_is_dropped() {
    let mut level = crate::test_level::flat_level();
    let stacks = Stacks::default();
    let chest = Holder {
        size: hybrid_abi::size_of::<Holder>(),
        kind: holder::BLOCK,
        entity: Uuid::from_u128(0),
        pos: BlockPos { x: 2, y: -59, z: 2 },
        world: WORLD,
        container: 0,
    };
    level.set_block(
        hybrid_base::BlockPos::new(2, -59, 2),
        hybrid_data::block::ids::CHEST.default_state(),
        3,
    );
    let stone = |count: u8| {
        let data = parse_snbt(&format!(r#"{{id:"minecraft:stone",count:{count}}}"#)).expect("item");
        stacks
            .insert(crate::items::stack_of(&data).expect("stack"))
            .expect("handle")
    };
    let slot = |level: &mut Level| {
        let mut out = [item_stack::EMPTY];
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.level_mut = Some(level);
        view.slots(&chest, 0, &mut out).expect("slots");
        (out[0] != item_stack::EMPTY).then(|| stacks.get(out[0]).expect("stack").count)
    };
    let write = |level: &mut Level, handle| {
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.level_mut = Some(level);
        view.set_slots(&chest, 0, &[handle]).expect("set");
    };
    write(&mut level, stone(12));
    let behind = WriteBehind::new(Arc::new(AtomicBool::new(false)));
    let take = Take::Slots(chest, 0, 1);
    let stamp = LevelView::new(HookWorld::of(&level), 0, 0, &stacks)
        .stamp(&take)
        .expect("stamp");
    let doubled = stone(24);
    behind.push(
        Subject::from(&chest),
        Some((take, stamp)),
        Vec::new(),
        Box::new(move |w| w.set_slots(&chest, 0, &[doubled])),
    );
    // A hopper takes the stack within the step.
    write(&mut level, item_stack::EMPTY);
    let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
    view.level_mut = Some(&mut level);
    behind.apply(&mut view, false, None);
    assert_eq!(slot(&mut level), None);
}

/// Stamps of a player's stacks: equal for equal stacks, 0 for a slot a queued write changes.
#[test]
fn player_stamps_name_changed_slots() {
    use hybrid_game::item::ItemStack;
    let stone = |n| ItemStack::new(hybrid_data::item::ids::STONE.0, n);
    let mut inventory = hybrid_game::inventory::PlayerInventory::default();
    let stamps = |inventory: &hybrid_game::inventory::PlayerInventory| {
        let mut out = [0; crate::inventories::STAMPED];
        crate::inventories::stamp_player(inventory, |_| None, &mut out).expect("stamps");
        out
    };
    let empty = stamps(&inventory);
    assert!(empty.iter().all(|&s| s != 0 && s == empty[0]));
    *inventory.get_mut(5).expect("slot") = stone(3);
    *inventory.get_mut(40).expect("off hand") = stone(3);
    *inventory.carried_mut() = stone(4);
    inventory.craft[1] = stone(5);
    inventory.ender_chest[26] = stone(6);
    let now = stamps(&inventory);
    let changed: Vec<usize> = (0..now.len()).filter(|&i| now[i] != empty[i]).collect();
    assert_eq!(changed, [5, 40, 41, 43, 72]);
    assert_eq!(now[5], now[40]);
    assert_ne!(now[5], now[41]);
    let mut long = [0; crate::inventories::STAMPED + 1];
    assert!(crate::inventories::stamp_player(&inventory, |_| None, &mut long).is_err());
}

/// A queued destroy answers from the fluid the block becomes: a block changes, air and a water
/// source stay as they are.
#[test]
fn destroy_answers_from_the_fluid_it_leaves() {
    let level = crate::test_level::flat_level();
    let stacks = Stacks::default();
    let view = LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
    let state = |name: &str| u32::from(BlockId::by_name(name).expect("block").default_state().0);
    let air = state("minecraft:air");
    assert_eq!(view.destroyed(state("minecraft:stone")), Some(air));
    assert_eq!(view.destroyed(air), Some(air));
    let water = state("minecraft:water");
    assert_eq!(view.destroyed(water), Some(water));
}

/// Writes a step's level cannot make wait for the phase boundary: its flag is set, and the
/// boundary applies them on the whole world.
#[test]
fn writes_the_level_cannot_make_wait_for_the_phase() {
    let mut level = level_with(&[(PIG, names::entity_type::PIG)]);
    let stacks = Stacks::default();
    let slots = crate::world_slots::WorldSlots::default();
    let slot = slots.open(hybrid_server_state::WorldId(0), "overworld", 0);
    slot.writes.push(
        Subject::Entity(Uuid::from_u128(PIG)),
        None,
        Vec::new(),
        set_velocity(PIG, 1.0),
    );
    assert!(slot.due().load(Ordering::Relaxed));
    // A step's apply point on a view that cannot write the entity keeps the write.
    slot.safe_point(
        &mut LevelView::new(HookWorld::of(&level), 0, 0, &stacks),
        false,
        None,
    );
    assert!(!slot.due().load(Ordering::Relaxed));
    assert!(slot.phase().load(Ordering::Relaxed));
    let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
    view.lent_entities = Some(&mut level.entities);
    slot.safe_point(&mut view, true, None);
    assert!(!slot.phase().load(Ordering::Relaxed));
    assert_eq!(velocity_of(&level, PIG), Some(1.0));
}

/// Reads that are `[write]` only for the ABI answer from a read-only view: the rod search and
/// a respawn point in loaded chunks; the search around a column may draw from the level's
/// random and needs the world.
#[test]
fn read_only_view_serves_world_reads() {
    use hybrid_plugin_host::api::WorldsWrite;
    let level = crate::test_level::flat_level();
    let stacks = Stacks::default();
    let mut view = LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
    let pos = BlockPos { x: 2, y: -60, z: 2 };
    let rod = view.lightning_target(WORLD, pos, true).expect("rod search");
    assert_eq!(rod.tag, hybrid_abi::value_tag::NONE);
    assert_eq!(
        view.lightning_target(WORLD, pos, false)
            .map_err(|e| e.code)
            .err(),
        Some(status::WRONG_OWNER)
    );
    let at = hybrid_abi::Location {
        world: WORLD,
        pos: velocity(-59.0),
        yaw: 0.0,
        pitch: 0.0,
    };
    let respawn = view
        .respawn_position(WORLD, &at, true)
        .expect("forced respawn");
    assert_eq!(respawn.pos.y, -59.0 + 0.1);
    let stone = u32::from(
        BlockId::by_name("minecraft:stone")
            .expect("block")
            .default_state()
            .0,
    );
    let dropper = u32::from(
        BlockId::by_name("minecraft:dropper")
            .expect("block")
            .default_state()
            .0,
    );
    assert_eq!(
        (view.dispenses(stone), view.dispenses(dropper)),
        (Some(false), Some(true))
    );
}

/// A structure search reads the level and the registry tags a hook view holds.
#[test]
fn read_only_view_locates_structures_with_the_tags() {
    use hybrid_plugin_host::api::WorldsWrite;
    let level = crate::test_level::flat_level();
    let stacks = Stacks::default();
    let tags = hybrid_command_exec::systems::GameSystems::new(
        std::path::PathBuf::new(),
        2,
        Arc::new(std::sync::Mutex::new(
            hybrid_game::random_sequences::RandomSequences::new(0),
        )),
    )
    .shared_tags();
    let mut view = LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
    let from = BlockPos { x: 0, y: -60, z: 0 };
    let search = |view: &mut LevelView<'_>| {
        view.locate_structure(WORLD, from, "minecraft:village_plains", 4, false)
            .map_err(|e| e.code)
            .err()
    };
    assert_eq!(search(&mut view), Some(status::WRONG_OWNER));
    view.tags = Some(&tags);
    // The flat test level generates no structures.
    assert_eq!(search(&mut view), Some(status::NOT_FOUND));
}

/// A plugin's block write in an event within a step (a fluid spreading, a piston moving) loses
/// to what the step changes afterwards, as on Paper the write comes first: a write of the state
/// the block has is no write at all, and one the step overwrites before the apply point is
/// dropped.
#[test]
fn block_writes_lose_to_the_step_after_them() {
    use hybrid_plugin_host::api::write_behind::Queued;
    let mut level = crate::test_level::flat_level();
    let stacks = Stacks::default();
    let pos = BlockPos { x: 2, y: -59, z: 2 };
    let at = hybrid_base::BlockPos::new(2, -59, 2);
    let state = |name: &str| BlockId::by_name(name).expect("block").default_state();
    let id = |name: &str| u32::from(state(name).0);
    let set = |s: u32| -> Queued {
        (
            None,
            vec![(Aspect::block(pos), Seen::Block(s))],
            Box::new(move |w| BlocksWrite::set(w, WORLD, pos, s, 1).map(drop)),
        )
    };
    let behind = WriteBehind::new(Arc::new(AtomicBool::new(false)));
    let queue = |level: &Level, s: u32| {
        let view = LevelView::new(HookWorld::of(level), 0, 0, &stacks);
        behind
            .queue(&view, Subject::Block(WORLD, pos), set(s))
            .expect("queue");
    };
    let apply = |level: &mut Level| {
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.level_mut = Some(level);
        behind.apply(&mut view, false, None);
    };
    // `Block.setBlockData(same, false)` in the event: nothing is queued.
    queue(&level, id("minecraft:air"));
    assert!(!behind.is_pending());
    // A change, and the fluid flows into the block within the step: the fluid stays.
    queue(&level, id("minecraft:stone"));
    assert!(behind.is_pending());
    level.set_block(at, state("minecraft:water"), 3);
    apply(&mut level);
    assert_eq!(level.block(at), state("minecraft:water"));
    assert!(!behind.is_pending());
    // Without a change by the step, the write applies.
    queue(&level, id("minecraft:stone"));
    apply(&mut level);
    assert_eq!(level.block(at), state("minecraft:stone"));
}

/// `setFireTicks(same)` while the entity burns is no write; a change of the fire ticks the
/// burning overwrites before the apply point loses to it.
#[test]
fn fire_ticks_writes_lose_to_burning() {
    use hybrid_abi::entities::prop;
    use hybrid_plugin_host::api::EntitiesRead;
    use hybrid_plugin_host::api::write_behind::Queued;
    use hybrid_plugin_host::api::write_behind::keep::{Keep, KeptValue};
    let mut level = level_with(&[(PIG, names::entity_type::PIG)]);
    let stacks = Stacks::default();
    let pig = Uuid::from_u128(PIG);
    let fire = |level: &mut Level, ticks: i64| {
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.lent_entities = Some(&mut level.entities);
        let mut value = EntitiesRead::get(&view, pig, prop::FIRE_TICKS).expect("fire ticks");
        value.i = ticks;
        EntitiesWrite::set(&mut view, pig, prop::FIRE_TICKS, &value).expect("set fire ticks");
        value
    };
    let ticks = |level: &Level| {
        let view = LevelView::new(HookWorld::of(level), 0, 0, &stacks);
        EntitiesRead::get(&view, pig, prop::FIRE_TICKS)
            .expect("fire ticks")
            .i
    };
    let set = |value: hybrid_abi::Value| -> Queued {
        let seen = KeptValue::plain(&value).expect("a number");
        let kept = KeptValue::plain(&value).expect("a number");
        (
            None,
            vec![(Aspect::Prop(PIG, prop::FIRE_TICKS), Seen::Value(seen))],
            Box::new(move |w| EntitiesWrite::set(w, pig, prop::FIRE_TICKS, &Keep::lend(&kept))),
        )
    };
    let behind = WriteBehind::new(Arc::new(AtomicBool::new(false)));
    let burning = fire(&mut level, 50);
    let view = LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
    behind
        .queue(&view, Subject::Entity(pig), set(burning))
        .expect("queue");
    assert!(!behind.is_pending());
    let more = hybrid_abi::Value { i: 100, ..burning };
    behind
        .queue(&view, Subject::Entity(pig), set(more))
        .expect("queue");
    assert!(behind.is_pending());
    // The entity burns on within the step.
    fire(&mut level, 49);
    apply(&mut level, &stacks, &behind, None);
    assert_eq!(ticks(&level), 49);
}

/// An entity removed in an event is gone although the step moves it after that (a seat carried
/// by a player who gets off a vehicle); a teleport queued in the same event loses to the move.
#[test]
fn removal_applies_after_the_step_moved_the_entity() {
    use hybrid_plugin_host::api::write_behind::Queued;
    let mut level = level_with(&[(PIG, names::entity_type::PIG), (9, names::entity_type::PIG)]);
    let stacks = Stacks::default();
    let behind = WriteBehind::new(Arc::new(AtomicBool::new(false)));
    let to = Location {
        world: WORLD,
        pos: velocity(-59.0),
        yaw: 0.0,
        pitch: 0.0,
    };
    let (removed, moved) = (Uuid::from_u128(PIG), Uuid::from_u128(9));
    let writes: [(Uuid, Queued); 2] = [
        (
            removed,
            (
                Some(Take::Entity(removed)),
                vec![(Aspect::Location(PIG), Seen::Removed)],
                Box::new(move |w| EntitiesWrite::remove(w, removed)),
            ),
        ),
        (
            moved,
            (
                None,
                vec![(Aspect::Location(9), Seen::Location(to))],
                Box::new(move |_| panic!("the game's move wins")),
            ),
        ),
    ];
    for (entity, write) in writes {
        let view = LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
        behind
            .queue(&view, Subject::Entity(entity), write)
            .expect("queue");
    }
    for entity in [PIG, 9] {
        let id = level.entities.store.by_uuid(entity).expect("pig");
        let mut pig = level.entities.store.get_mut(id).expect("pig");
        pig.set_pos(hybrid_base::Vec3::new(1.5, -59.0, 0.5));
    }
    apply(&mut level, &stacks, &behind, None);
    assert!(level.entities.store.by_uuid(PIG).is_none());
    assert!(level.entities.store.by_uuid(9).is_some());
}
