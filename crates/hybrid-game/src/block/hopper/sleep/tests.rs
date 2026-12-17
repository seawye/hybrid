//! Sleeping hoppers against awake ones: two worlds get the same changes, one with
//! `performance.hoppers.sleep` and one without, and every tick their hoppers, containers and
//! container entities must be the same. One test per wake condition.

use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_data::block::ids;
use hybrid_data::block::property::{ENABLED, FACING};
use hybrid_data::item::ids as items;

use crate::block::container::items_mut;
use crate::item::ItemStack;
use crate::level::tests::flat_level;
use crate::level::{BlockEntity, Level, update};

/// The hopper (facing down), the blocks below and above it, and the block east of it.
const HOPPER: BlockPos = BlockPos::new(4, -59, 4);
const BELOW: BlockPos = BlockPos::new(4, -60, 4);
const ABOVE: BlockPos = BlockPos::new(4, -58, 4);
const EAST: BlockPos = BlockPos::new(5, -59, 4);

/// A world with sleeping hoppers and one without (boxed: a level is large).
struct Twin([Box<Level>; 2]);

impl Twin {
    fn new() -> Twin {
        let mut awake = flat_level();
        awake.settings.hopper_sleep = false;
        let mut twin = Twin([Box::new(flat_level()), Box::new(awake)]);
        twin.apply(|l| place(l, HOPPER, ids::HOPPER));
        twin
    }

    fn apply(&mut self, f: impl Fn(&mut Level)) {
        for level in &mut self.0 {
            f(level.as_mut());
        }
    }

    /// One tick of time and block entities, then both worlds must agree.
    fn tick(&mut self) {
        for level in &mut self.0 {
            level.tick_time();
            level.tick_block_entities();
        }
        let [sleeping, awake] = &self.0;
        for pos in [HOPPER, BELOW, ABOVE, EAST] {
            assert_eq!(sleeping.block(pos), awake.block(pos), "{pos:?}");
            assert_eq!(
                sleeping.block_entity(pos),
                awake.block_entity(pos),
                "{pos:?}"
            );
        }
        assert_eq!(entities(sleeping), entities(awake));
    }

    fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.tick();
        }
    }

    /// Whether the hopper of the sleeping world sleeps.
    fn asleep(&self) -> bool {
        matches!(self.0[0].block_entity(HOPPER), Some(BlockEntity::Hopper(h)) if h.sleep.since.is_some())
    }

    fn hopper_items(&self) -> i32 {
        count(&self.0[0], HOPPER)
    }
}

fn place(level: &mut Level, pos: BlockPos, block: hybrid_data::block::BlockId) {
    level.set_block(pos, block.default_state(), update::ALL);
}

fn put(level: &mut Level, pos: BlockPos, slot: usize, item: hybrid_data::item::ItemId, n: i32) {
    if let Some(s) = items_mut(level, pos).and_then(|s| s.get_mut(slot)) {
        *s = ItemStack::new(item.0, n);
    }
}

fn count(level: &Level, pos: BlockPos) -> i32 {
    crate::block::container::items(level, pos).map_or(0, |s| s.iter().map(|s| s.count).sum())
}

/// The entities around the hopper: their positions, item stacks and container stacks.
fn entities(level: &Level) -> Vec<(Vec3, Option<ItemStack>, Option<Vec<ItemStack>>)> {
    let mut found = Vec::new();
    let around = Aabb::new(0.0, -64.0, 0.0, 9.0, -50.0, 9.0);
    level
        .entities
        .store
        .for_each_in(&around, false, |id| found.push(id));
    found
        .into_iter()
        .map(|id| {
            (
                level
                    .entities
                    .store
                    .get(id)
                    .map_or(Vec3::default(), |e| e.pos()),
                level.entities.item(id).map(|d| d.stack.clone()),
                level
                    .entities
                    .container_items(id)
                    .map(<[ItemStack]>::to_vec),
            )
        })
        .collect()
}

fn load(level: &mut Level, snbt: &str) {
    let nbt = hybrid_nbt::snbt::parse_compound(snbt).expect("snbt");
    assert!(level.load_entity(nbt));
}

fn move_all(level: &mut Level, to: Vec3) {
    let mut found = Vec::new();
    let around = Aabb::new(0.0, -64.0, 0.0, 9.0, -50.0, 9.0);
    level
        .entities
        .store
        .for_each_in(&around, false, |id| found.push(id));
    for id in found {
        if let Some(mut e) = level.entities.store.get_mut(id) {
            e.set_pos(to);
        }
    }
}

/// Contents of the container above (the source) and below (the target) wake the hopper.
#[test]
fn container_contents_wake() {
    let mut twin = Twin::new();
    twin.apply(|l| {
        place(l, ABOVE, ids::CHEST);
        place(l, BELOW, ids::CHEST);
    });
    twin.ticks(3);
    assert!(twin.asleep());
    twin.apply(|l| put(l, ABOVE, 3, items::STONE, 1));
    twin.tick();
    assert_eq!(twin.hopper_items(), 1, "the hopper pulled at once");
    // The target is full: the hopper keeps its item and sleeps.
    twin.ticks(8);
    twin.apply(|l| {
        for slot in 0..27 {
            put(l, BELOW, slot, items::DIRT, 64);
        }
        put(l, HOPPER, 0, items::STONE, 1);
    });
    twin.ticks(10);
    assert!(twin.asleep());
    twin.apply(|l| put(l, BELOW, 26, items::STONE, 63));
    twin.tick();
    assert_eq!(twin.hopper_items(), 0, "the hopper pushed at once");
}

/// The hopper's own stacks wake it.
#[test]
fn own_contents_wake() {
    let mut twin = Twin::new();
    twin.apply(|l| place(l, BELOW, ids::CHEST));
    twin.ticks(3);
    assert!(twin.asleep());
    twin.apply(|l| put(l, HOPPER, 2, items::STONE, 5));
    twin.tick();
    assert_eq!(count(&twin.0[0], BELOW), 1);
    twin.ticks(40);
    assert_eq!(count(&twin.0[0], BELOW), 5);
}

/// Block changes at the target, the source and the hopper itself wake it.
#[test]
fn block_changes_wake() {
    let mut twin = Twin::new();
    twin.apply(|l| put(l, HOPPER, 0, items::STONE, 2));
    twin.ticks(3);
    assert!(twin.asleep(), "no target, nothing above");
    // A container placed in front.
    twin.apply(|l| place(l, BELOW, ids::BARREL));
    twin.tick();
    assert_eq!(count(&twin.0[0], BELOW), 1);
    // A full block above, then a filled container in its place.
    twin.apply(|l| {
        for slot in 0..27 {
            put(l, BELOW, slot, items::DIRT, 64);
        }
        place(l, ABOVE, ids::STONE);
    });
    twin.ticks(12);
    assert!(twin.asleep());
    twin.apply(|l| {
        place(l, ABOVE, ids::CHEST);
        put(l, ABOVE, 0, items::STONE, 1);
    });
    twin.tick();
    assert_eq!(twin.hopper_items(), 2);
    // The hopper turns east, where an empty chest is (it keeps its block entity).
    twin.apply(|l| place(l, EAST, ids::CHEST));
    twin.ticks(12);
    assert!(twin.asleep());
    twin.apply(|l| {
        let state = l.block(HOPPER).set(FACING, Direction::East);
        l.set_block(HOPPER, state, update::ALL);
    });
    twin.tick();
    assert_eq!(count(&twin.0[0], EAST), 1);
    // Powered and unpowered again without any other change: still nothing to do.
    twin.ticks(40);
    twin.apply(|l| {
        let state = l.block(HOPPER).set(ENABLED, false);
        l.set_block(HOPPER, state, update::CLIENTS);
    });
    twin.ticks(3);
    twin.apply(|l| {
        let state = l.block(HOPPER).set(ENABLED, true);
        l.set_block(HOPPER, state, update::CLIENTS);
    });
    twin.ticks(3);
}

/// An item entity added to or moving into the pick-up area wakes the hopper.
#[test]
fn item_entities_wake() {
    let mut twin = Twin::new();
    twin.apply(|l| place(l, BELOW, ids::CHEST));
    twin.ticks(3);
    assert!(twin.asleep());
    twin.apply(|l| {
        load(
            l,
            "{id:\"minecraft:item\",Pos:[4.5d,-57.9d,4.5d],Item:{id:\"minecraft:stone\",count:3}}",
        );
    });
    twin.tick();
    assert_eq!(twin.hopper_items(), 3, "picked up at once");
    twin.ticks(40);
    assert!(twin.asleep());
    // Far above: the hopper sleeps on; moved into the area: it wakes.
    twin.apply(|l| {
        load(
            l,
            "{id:\"minecraft:item\",Pos:[4.5d,-53.0d,4.5d],Item:{id:\"minecraft:dirt\",count:1}}",
        );
    });
    twin.ticks(2);
    assert!(twin.asleep());
    twin.apply(|l| move_all(l, Vec3::new(4.5, -57.5, 4.5)));
    twin.tick();
    assert_eq!(twin.hopper_items(), 1);
}

/// A container minecart in front wakes the hopper; one that leaves lets it sleep again.
#[test]
fn container_entities_wake() {
    let mut twin = Twin::new();
    twin.apply(|l| put(l, HOPPER, 0, items::STONE, 2));
    twin.ticks(3);
    assert!(twin.asleep());
    twin.apply(|l| {
        load(
            l,
            "{id:\"minecraft:chest_minecart\",UUID:[I;1,2,3,4],Pos:[4.5d,-60.0d,4.5d]}",
        );
    });
    twin.tick();
    assert_eq!(twin.hopper_items(), 1, "pushed into the minecart at once");
    assert!(!twin.asleep());
    twin.apply(|l| move_all(l, Vec3::new(1.5, -60.0, 1.5)));
    twin.ticks(10);
    assert!(twin.asleep(), "the minecart left");
    twin.apply(|l| move_all(l, Vec3::new(4.5, -60.0, 4.5)));
    twin.tick();
    assert_eq!(twin.hopper_items(), 0);
}

/// A sleeping hopper counts its cooldown down like an idle one (also with a check
/// cooldown), and a hopper above that fills it sets its cooldown and wakes it.
#[test]
fn cooldowns_run_on() {
    let mut twin = Twin::new();
    twin.apply(|l| {
        l.settings.hopper_check_cooldown = 3;
        place(l, BELOW, ids::CHEST);
        place(l, ABOVE, ids::HOPPER);
    });
    twin.ticks(5);
    assert!(twin.asleep());
    twin.apply(|l| put(l, ABOVE, 0, items::STONE, 3));
    twin.ticks(60);
    assert_eq!(count(&twin.0[0], BELOW), 3);
    assert!(twin.asleep());
}

/// Neighbours that tick without changing a slot (a burning furnace above, a shulker box lid
/// below) let the hopper sleep; the furnace's next result wakes it.
#[test]
fn busy_neighbours_let_it_sleep() {
    let data = crate::menu::tests::install_data();
    let mut twin = Twin::new();
    twin.apply(|l| l.set_game_data(Some(std::sync::Arc::clone(&data))));
    twin.apply(|l| {
        place(l, BELOW, ids::SHULKER_BOX);
        place(l, ABOVE, ids::FURNACE);
        put(l, ABOVE, 0, items::COBBLESTONE, 2);
        put(l, ABOVE, 1, items::COAL, 1);
    });
    // Set without its cook time, the first item is done at once and goes through.
    twin.ticks(20);
    let moved = |twin: &Twin| count(&twin.0[0], BELOW) + twin.hopper_items();
    assert_eq!(moved(&twin), 1);
    assert!(twin.asleep(), "the furnace burns, nothing to pull yet");
    twin.ticks(100);
    assert!(twin.asleep(), "the furnace still burns");
    twin.ticks(100);
    assert_eq!(moved(&twin), 2, "the next result went through");
    twin.ticks(20);
    assert!(twin.asleep());
}

/// A mob standing on the hopper (neither a container nor an item) lets it sleep.
#[test]
fn mobs_let_it_sleep() {
    let mut twin = Twin::new();
    twin.apply(|l| {
        place(l, BELOW, ids::CHEST);
        load(
            l,
            "{id:\"minecraft:cow\",UUID:[I;1,2,3,5],Pos:[4.5d,-58.0d,4.5d]}",
        );
    });
    twin.ticks(5);
    assert!(twin.asleep());
}
