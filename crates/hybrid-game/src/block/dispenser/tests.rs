//! Dispenser behaviour tests on the flat test world (grass at Y -61).

use hybrid_base::{BlockPos, Direction};
use hybrid_block::{PosExt, StateExt};
use hybrid_data::block::ids;
use hybrid_data::block::property::{AGE, CHARGES, DOUBLE_BLOCK_HALF, FACING, HONEY_LEVEL};
use hybrid_data::block::values::DoubleBlockHalf;
use hybrid_data::item::ids as items;

use super::{Behaviour, behaviour_of, tick};
use crate::block::container;
use crate::item::{self, ItemStack};
use crate::level::tests::flat_level;
use crate::level::{Level, update};

const DISPENSER: BlockPos = BlockPos::new(0, -60, 0);
/// The block in front (the dispenser faces east).
const TARGET: BlockPos = BlockPos::new(1, -60, 0);

fn stack(item: hybrid_data::item::ItemId, count: i32) -> ItemStack {
    ItemStack::new(item.0, count)
}

/// A flat level with an east-facing dispenser holding `contents` from slot 0 on.
fn level_with(contents: &[ItemStack]) -> Level {
    let mut level = flat_level();
    let state = ids::DISPENSER.default_state().set(FACING, Direction::East);
    assert!(level.set_block(DISPENSER, state, update::ALL));
    let items = container::items_mut(&mut level, DISPENSER).expect("dispenser block entity");
    for (slot, stack) in items.iter_mut().zip(contents) {
        *slot = stack.clone();
    }
    level
}

/// Runs one dispense.
fn fire(level: &mut Level) {
    let state = level.block(DISPENSER);
    tick(level, state, DISPENSER);
}

fn contents(level: &Level) -> Vec<ItemStack> {
    container::items(level, DISPENSER)
        .expect("dispenser block entity")
        .iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect()
}

fn events(level: &mut Level) -> Vec<i32> {
    level
        .output()
        .level_events
        .iter()
        .map(|e| e.event)
        .collect()
}

fn items_on_ground(level: &Level) -> usize {
    level.entities.all_items().count()
}

#[test]
fn registry_matches_bootstrap() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    assert_eq!(
        behaviour_of(data, &stack(items::ARROW, 1)),
        Behaviour::Projectile
    );
    assert_eq!(
        behaviour_of(data, &stack(items::FIRE_CHARGE, 1)),
        Behaviour::Projectile
    );
    assert_eq!(
        behaviour_of(data, &stack(items::OAK_BOAT, 1)),
        Behaviour::Boat
    );
    assert_eq!(
        behaviour_of(data, &stack(items::HOPPER_MINECART, 1)),
        Behaviour::Minecart
    );
    assert_eq!(
        behaviour_of(data, &stack(items::COD_BUCKET, 1)),
        Behaviour::FilledBucket
    );
    assert_eq!(
        behaviour_of(data, &stack(items::PIG_SPAWN_EGG, 1)),
        Behaviour::SpawnEgg
    );
    assert_eq!(
        behaviour_of(data, &stack(items::WATER_BUCKET, 1)),
        Behaviour::FilledBucket
    );
    assert_eq!(
        behaviour_of(data, &stack(items::RED_SHULKER_BOX, 1)),
        Behaviour::ShulkerBox
    );
    assert_eq!(
        behaviour_of(data, &stack(items::IRON_HELMET, 1)),
        Behaviour::Equipment
    );
    assert_eq!(
        behaviour_of(data, &stack(items::SADDLE, 1)),
        Behaviour::Equipment
    );
    assert_eq!(
        behaviour_of(data, &stack(items::STONE, 1)),
        Behaviour::Default
    );
}

#[test]
fn fallback_items_drop() {
    let mut level = level_with(&[stack(items::OAK_BOAT, 2)]);
    fire(&mut level);
    assert_eq!(contents(&level), vec![stack(items::OAK_BOAT, 1)]);
    assert_eq!(items_on_ground(&level), 1);
    // 26.4 `place_boat` without water fails and `drop_item` drops it: the smoke, then the
    // dispense sound, once.
    assert_eq!(events(&mut level), vec![2000, 1000]);
}

#[test]
fn water_bucket_places_water_and_keeps_the_bucket() {
    let mut level = level_with(&[stack(items::WATER_BUCKET, 1)]);
    fire(&mut level);
    assert!(level.block(TARGET).is(ids::WATER));
    assert_eq!(contents(&level), vec![stack(items::BUCKET, 1)]);
}

#[test]
fn empty_bucket_picks_up_a_source_into_a_free_slot() {
    let mut level = level_with(&[stack(items::BUCKET, 2)]);
    level.set_block(TARGET, ids::WATER.default_state(), update::ALL);
    fire(&mut level);
    assert!(level.block(TARGET).is_air());
    assert_eq!(
        contents(&level),
        vec![stack(items::BUCKET, 1), stack(items::WATER_BUCKET, 1)]
    );

    // Nothing to pick up: the bucket drops.
    let mut level = level_with(&[stack(items::BUCKET, 1)]);
    fire(&mut level);
    assert_eq!(items_on_ground(&level), 1);
    let got = &contents(&level);
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn tnt_is_primed_in_front() {
    let mut level = level_with(&[stack(items::TNT, 1)]);
    fire(&mut level);
    let got = &contents(&level);
    assert!(got.is_empty(), "{got:?}");
    assert_eq!(level.entities.all_tnts().count(), 1);

    let mut level = level_with(&[stack(items::TNT, 1)]);
    level.settings.tnt_explodes = false;
    fire(&mut level);
    assert_eq!(contents(&level), vec![stack(items::TNT, 1)]);
    assert_eq!(events(&mut level), vec![1001, 2000]);
}

#[test]
fn bone_meal_grows_crops_and_fails_on_stone() {
    let mut level = level_with(&[stack(items::BONE_MEAL, 2)]);
    level.set_block(TARGET.below(), ids::FARMLAND.default_state(), update::ALL);
    level.set_block(TARGET, ids::WHEAT.default_state(), update::ALL);
    fire(&mut level);
    let age = level.block(TARGET).get(AGE).unwrap_or(0);
    assert!((2..=5).contains(&age), "age {age}");
    assert_eq!(contents(&level), vec![stack(items::BONE_MEAL, 1)]);
    assert!(events(&mut level).contains(&1505));

    level.set_block(TARGET, ids::STONE.default_state(), update::ALL);
    level.output().level_events.clear();
    fire(&mut level);
    assert_eq!(contents(&level), vec![stack(items::BONE_MEAL, 1)]);
    assert_eq!(events(&mut level), vec![1001, 2000]);
}

#[test]
fn bone_meal_turns_grass_into_tall_grass() {
    let mut level = level_with(&[stack(items::BONE_MEAL, 1)]);
    level.set_block(TARGET, ids::SHORT_GRASS.default_state(), update::ALL);
    fire(&mut level);
    assert!(level.block(TARGET).is(ids::TALL_GRASS));
    assert!(level.block(TARGET.above()).is(ids::TALL_GRASS));
    assert_eq!(
        level.block(TARGET.above()).get(DOUBLE_BLOCK_HALF),
        Some(DoubleBlockHalf::Upper)
    );
}

#[test]
fn flint_and_steel_lights_fire_and_wears_out() {
    let mut level = level_with(&[stack(items::FLINT_AND_STEEL, 1)]);
    fire(&mut level);
    assert!(level.block(TARGET).is(ids::FIRE));
    let left = contents(&level);
    assert_eq!(item::damage(&left[0]), 1);
}

#[test]
fn shears_harvest_a_full_beehive() {
    let mut level = level_with(&[stack(items::SHEARS, 1)]);
    let hive = ids::BEEHIVE.default_state().set(HONEY_LEVEL, 5);
    level.set_block(TARGET, hive, update::ALL);
    fire(&mut level);
    assert_eq!(level.block(TARGET).get(HONEY_LEVEL), Some(0));
    assert_eq!(items_on_ground(&level), 1);
    assert_eq!(item::damage(&contents(&level)[0]), 1);
    // An empty hive: the shears fail and keep their durability.
    level.output().level_events.clear();
    fire(&mut level);
    assert_eq!(item::damage(&contents(&level)[0]), 1);
    assert_eq!(events(&mut level), vec![1001, 2000]);
}

#[test]
fn honeycomb_waxes_copper_and_glowstone_charges_anchors() {
    let mut level = level_with(&[stack(items::HONEYCOMB, 1)]);
    let stairs = ids::EXPOSED_CUT_COPPER_STAIRS
        .default_state()
        .set(FACING, Direction::South);
    level.set_block(TARGET, stairs, update::ALL);
    fire(&mut level);
    let got = &contents(&level);
    assert!(got.is_empty(), "{got:?}");
    let waxed = level.block(TARGET);
    assert!(waxed.is(ids::WAXED_EXPOSED_CUT_COPPER_STAIRS));
    assert_eq!(waxed.get(FACING), Some(Direction::South));

    let mut level = level_with(&[stack(items::GLOWSTONE, 1)]);
    level.set_block(TARGET, ids::RESPAWN_ANCHOR.default_state(), update::ALL);
    fire(&mut level);
    assert_eq!(level.block(TARGET).get(CHARGES), Some(1));
    let got = &contents(&level);
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn glass_bottle_fills_with_water() {
    let mut level = level_with(&[stack(items::GLASS_BOTTLE, 2)]);
    level.set_block(TARGET, ids::WATER.default_state(), update::ALL);
    fire(&mut level);
    let left = contents(&level);
    assert_eq!(left.len(), 2);
    assert_eq!(left[0], stack(items::GLASS_BOTTLE, 1));
    assert_eq!(item::item_id(&left[1]), items::POTION);
    assert_eq!(
        crate::recipe::potion_of(&left[1]),
        hybrid_data::registry::POTION.id("minecraft:water")
    );
    // The water stays.
    assert!(level.block(TARGET).is(ids::WATER));
}

#[test]
fn shulker_box_is_placed_with_its_name() {
    let mut boxed = stack(items::BLUE_SHULKER_BOX, 1);
    let name = hybrid_protocol::text::Component::text("Loot");
    let mut bytes = Vec::new();
    hybrid_protocol::codec::Encode::encode(&name, &mut bytes);
    boxed.patch_mut().set(
        hybrid_protocol::components::ids::CUSTOM_NAME,
        bytes.into(),
    );
    let mut level = level_with(&[boxed]);
    fire(&mut level);
    let placed = level.block(TARGET);
    assert!(placed.is(ids::BLUE_SHULKER_BOX));
    // The block below the target is not empty: the box is placed on the up face.
    assert_eq!(placed.get(FACING), Some(Direction::Up));
    let got = &contents(&level);
    assert!(got.is_empty(), "{got:?}");
    match level.block_entity(TARGET) {
        Some(crate::level::BlockEntity::Container(c)) => assert!(c.custom_name.is_some()),
        other => panic!("no shulker box block entity: {other:?}"),
    }
    // Occupied target: the next box fails and stays.
    container::items_mut(&mut level, DISPENSER).unwrap()[0] = stack(items::BLUE_SHULKER_BOX, 1);
    level.output().level_events.clear();
    fire(&mut level);
    assert_eq!(contents(&level).len(), 1);
    assert_eq!(events(&mut level), vec![1001, 2000]);
}

#[test]
fn water_potion_makes_mud() {
    let mut potion = stack(items::POTION, 1);
    let water = hybrid_data::registry::POTION
        .id("minecraft:water")
        .unwrap();
    potion.patch_mut().set(
        hybrid_protocol::components::ids::POTION_CONTENTS,
        crate::recipe::potion_contents(water),
    );
    let mut level = level_with(&[potion]);
    level.set_block(TARGET, ids::DIRT.default_state(), update::ALL);
    fire(&mut level);
    assert!(level.block(TARGET).is(ids::MUD));
    assert_eq!(contents(&level), vec![stack(items::GLASS_BOTTLE, 1)]);
}

#[test]
fn copper_chests_keep_their_contents_when_waxed() {
    let mut level = flat_level();
    let pos = BlockPos::new(3, -60, 3);
    level.set_block(pos, ids::COPPER_CHEST.default_state(), update::ALL);
    container::items_mut(&mut level, pos).unwrap()[0] = stack(items::DIAMOND, 3);
    let waxed = super::waxed(level.block(pos)).unwrap();
    level.set_block_and_update(pos, waxed);
    assert!(level.block(pos).is(ids::WAXED_COPPER_CHEST));
    assert_eq!(
        container::items(&level, pos).unwrap()[0],
        stack(items::DIAMOND, 3)
    );
    assert_eq!(items_on_ground(&level), 0);
}

/// A `BLOCK_DISPENSE` handler that runs `write` on the lent level, counting it as a plugin
/// write (as the server's write path does).
struct OnDispense(fn(&mut Level));

impl crate::hooks::GameHooks for OnDispense {
    fn wants(&self, kind: crate::hooks::EventKind) -> bool {
        kind == crate::hooks::EventKind::BlockDispense
    }

    fn event_level(&self, lent: &mut crate::hooks::LentLevel<'_>, _: &mut crate::hooks::Event) {
        (self.0)(lent.level);
        lent.level.note_plugin_write();
    }
}

/// A handler that takes the stack out of the dispenser: nothing is dispensed from the copy read
/// before the event, and the slot stays as the handler left it.
#[test]
fn dispense_handler_that_takes_the_stack_dispenses_nothing() {
    let mut level = level_with(&[stack(items::STONE, 5)]);
    level.set_hooks(std::sync::Arc::new(OnDispense(|level| {
        if let Some(slot) = container::items_mut(level, DISPENSER).and_then(|s| s.first_mut()) {
            *slot = ItemStack::EMPTY;
        }
    })));
    fire(&mut level);
    assert_eq!(contents(&level), Vec::new());
    assert_eq!(items_on_ground(&level), 0);
}

/// A handler that writes a block elsewhere: the dispense goes on as without the write.
#[test]
fn dispense_handler_that_writes_elsewhere_dispenses() {
    let mut level = level_with(&[stack(items::STONE, 5)]);
    level.set_hooks(std::sync::Arc::new(OnDispense(|level| {
        level.set_block(
            BlockPos::new(5, -60, 5),
            ids::STONE.default_state(),
            update::ALL,
        );
    })));
    fire(&mut level);
    assert_eq!(contents(&level), vec![stack(items::STONE, 4)]);
    assert_eq!(items_on_ground(&level), 1);
}
