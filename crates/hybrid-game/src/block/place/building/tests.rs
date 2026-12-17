use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_data::block::property::{FACING, LAYERS, SLAB_TYPE};
use hybrid_data::block::values::SlabType;

use super::super::tests::*;
use super::super::{can_survive, destroy_extra, placed_extra, state_for_placement};
use super::*;

const GROUND: BlockPos = BlockPos::new(0, 64, 0);
/// A block on the floor, for clicks on side faces.
const PILLAR: BlockPos = BlockPos::new(0, 65, 0);

fn stone_floor() -> TestLevel {
    let mut level = TestLevel::new();
    for x in -3..=3 {
        for z in -3..=3 {
            level.set_block(BlockPos::new(x, 64, z), "stone");
        }
    }
    level
}

#[test]
fn stairs_take_facing_and_half_from_the_click() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = stone_floor();
    // On top of a block, looking north (yaw 180): bottom half facing north.
    let c = ctx(&level, "oak_stairs", GROUND, Direction::Up, 180.0, 30.0);
    assert_state(
        state_for_placement(data, &c, &level),
        "oak_stairs",
        &[
            ("facing", "north"),
            ("half", "bottom"),
            ("shape", "straight"),
        ],
    );
    // On the east side of a block, clicking its upper part, looking west (yaw 90).
    level.set_block(PILLAR, "stone");
    let hit = Vec3::new(1.0, 65.8, 0.5);
    let c = ctx_at(
        &level,
        "oak_stairs",
        PILLAR,
        Direction::East,
        hit,
        90.0,
        0.0,
        false,
    );
    assert_eq!(c.pos, BlockPos::new(1, 65, 0));
    assert_state(
        state_for_placement(data, &c, &level),
        "oak_stairs",
        &[("facing", "west"), ("half", "top")],
    );
    // The lower part of the side gives a bottom stair; the underside a top one.
    let hit = Vec3::new(1.0, 65.2, 0.5);
    let c = ctx_at(
        &level,
        "oak_stairs",
        PILLAR,
        Direction::East,
        hit,
        90.0,
        0.0,
        false,
    );
    assert_state(
        state_for_placement(data, &c, &level),
        "oak_stairs",
        &[("half", "bottom")],
    );
    let c = ctx(&level, "oak_stairs", GROUND, Direction::Down, 0.0, -30.0);
    assert_state(
        state_for_placement(data, &c, &level),
        "oak_stairs",
        &[("facing", "south"), ("half", "top")],
    );
}

#[test]
fn stairs_form_corners_with_neighbours() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = stone_floor();
    // A stair facing east north of the new one, the new one facing north: outer corner.
    let east_stair = block("oak_stairs")
        .default_state()
        .set(FACING, Direction::East);
    level.set(BlockPos::new(0, 65, -1), east_stair);
    let c = ctx(&level, "oak_stairs", GROUND, Direction::Up, 180.0, 30.0);
    assert_state(
        state_for_placement(data, &c, &level),
        "oak_stairs",
        &[("facing", "north"), ("shape", "outer_right")],
    );
}

#[test]
fn slabs_go_top_bottom_and_double() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = stone_floor();
    let c = ctx(&level, "oak_slab", GROUND, Direction::Up, 0.0, 30.0);
    assert_state(
        state_for_placement(data, &c, &level),
        "oak_slab",
        &[("type", "bottom")],
    );
    let side = BlockPos::new(0, 65, 2);
    level.set_block(side, "stone");
    let hit = Vec3::new(1.0, 65.7, 2.5);
    let c = ctx_at(
        &level,
        "oak_slab",
        side,
        Direction::East,
        hit,
        90.0,
        0.0,
        false,
    );
    assert_state(
        state_for_placement(data, &c, &level),
        "oak_slab",
        &[("type", "top")],
    );
    let c = ctx(&level, "oak_slab", GROUND, Direction::Down, 0.0, -30.0);
    assert_state(
        state_for_placement(data, &c, &level),
        "oak_slab",
        &[("type", "top")],
    );

    // Clicking the top of a bottom slab replaces it with a double slab.
    let slab_pos = BlockPos::new(0, 65, 0);
    level.set(
        slab_pos,
        block("oak_slab")
            .default_state()
            .set(SLAB_TYPE, SlabType::Bottom),
    );
    let hit = Vec3::new(0.5, 65.5, 0.5);
    let c = ctx_at(
        &level,
        "oak_slab",
        slab_pos,
        Direction::Up,
        hit,
        0.0,
        60.0,
        false,
    );
    assert!(c.replace_clicked);
    assert_eq!(c.pos, slab_pos);
    assert_state(
        state_for_placement(data, &c, &level),
        "oak_slab",
        &[("type", "double"), ("waterlogged", "false")],
    );
    // Another slab type does not merge: it goes above.
    let c = ctx_at(
        &level,
        "stone_slab",
        slab_pos,
        Direction::Up,
        hit,
        0.0,
        60.0,
        false,
    );
    assert!(!c.replace_clicked);
    assert_eq!(c.pos, BlockPos::new(0, 66, 0));
    // Clicking a side of the slab on its lower part does not merge.
    let hit = Vec3::new(1.0, 65.2, 0.5);
    let c = ctx_at(
        &level,
        "oak_slab",
        slab_pos,
        Direction::East,
        hit,
        90.0,
        0.0,
        false,
    );
    assert!(!c.replace_clicked);
}

#[test]
fn slabs_in_water_are_waterlogged() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = stone_floor();
    level.set_block(BlockPos::new(0, 65, 0), "water");
    let c = ctx(&level, "oak_slab", GROUND, Direction::Up, 0.0, 30.0);
    assert!(c.replace_clicked || c.pos == BlockPos::new(0, 65, 0));
    assert_state(
        state_for_placement(data, &c, &level),
        "oak_slab",
        &[("type", "bottom"), ("waterlogged", "true")],
    );
}

#[test]
fn logs_follow_the_clicked_face() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = stone_floor();
    level.set_block(PILLAR, "stone");
    for (face, axis) in [
        (Direction::Up, "y"),
        (Direction::East, "x"),
        (Direction::North, "z"),
    ] {
        let c = ctx(&level, "oak_log", PILLAR, face, 0.0, 0.0);
        assert_state(
            state_for_placement(data, &c, &level),
            "oak_log",
            &[("axis", axis)],
        );
    }
}

#[test]
fn doors_face_the_player_and_add_the_upper_half() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = stone_floor();
    // Looking south, the hinge follows the click: east part left, west part right.
    let hit = Vec3::new(0.8, 65.0, 0.5);
    let c = ctx_at(
        &level,
        "oak_door",
        GROUND,
        Direction::Up,
        hit,
        0.0,
        30.0,
        false,
    );
    let state = state_for_placement(data, &c, &level);
    assert_state(
        state,
        "oak_door",
        &[("facing", "south"), ("half", "lower"), ("hinge", "left")],
    );
    let hit = Vec3::new(0.2, 65.0, 0.5);
    let c = ctx_at(
        &level,
        "oak_door",
        GROUND,
        Direction::Up,
        hit,
        0.0,
        30.0,
        false,
    );
    assert_state(
        state_for_placement(data, &c, &level),
        "oak_door",
        &[("hinge", "right")],
    );

    // A solid block on the left side (east, looking south) puts the hinge left.
    level.set_block(BlockPos::new(1, 65, 0), "stone");
    level.set_block(BlockPos::new(1, 66, 0), "stone");
    let c = ctx_at(
        &level,
        "oak_door",
        GROUND,
        Direction::Up,
        hit,
        0.0,
        30.0,
        false,
    );
    let state = state_for_placement(data, &c, &level);
    assert_state(state, "oak_door", &[("hinge", "left")]);

    let mut extra = Vec::new();
    let state = state.unwrap_or(BlockState::AIR);
    placed_extra(state, c.pos, &c, &level, &mut extra);
    assert_eq!(extra.len(), 1);
    assert_eq!(extra[0].0, BlockPos::new(0, 66, 0));
    assert_state(
        Some(extra[0].1),
        "oak_door",
        &[("half", "upper"), ("facing", "south"), ("hinge", "left")],
    );

    // Breaking the upper half in creative removes the lower one.
    level.set(c.pos, state);
    level.set(extra[0].0, extra[0].1);
    let mut removed = Vec::new();
    destroy_extra(extra[0].1, extra[0].0, &level, true, &mut removed);
    assert_eq!(removed, vec![(c.pos, BlockState::AIR)]);
    removed.clear();
    destroy_extra(extra[0].1, extra[0].0, &level, false, &mut removed);
    assert!(removed.is_empty(), "{removed:?}");

    // No door without a floor or room above.
    let c = ctx(
        &level,
        "oak_door",
        BlockPos::new(1, 66, 0),
        Direction::Up,
        0.0,
        30.0,
    );
    level.set_block(BlockPos::new(1, 68, 0), "stone");
    assert_eq!(state_for_placement(data, &c, &level), None);
    assert!(!can_survive(data, state, BlockPos::new(5, 80, 5), &level));
}

#[test]
fn beds_add_the_head() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = stone_floor();
    let c = ctx(&level, "red_bed", GROUND, Direction::Up, 270.0, 30.0);
    let state = state_for_placement(data, &c, &level);
    assert_state(state, "red_bed", &[("facing", "east"), ("part", "foot")]);
    let state = state.unwrap_or(BlockState::AIR);
    let mut extra = Vec::new();
    placed_extra(state, c.pos, &c, &level, &mut extra);
    assert_eq!(extra.len(), 1);
    assert_eq!(extra[0].0, BlockPos::new(1, 65, 0));
    assert_state(
        Some(extra[0].1),
        "red_bed",
        &[("part", "head"), ("facing", "east")],
    );

    level.set(c.pos, state);
    level.set(extra[0].0, extra[0].1);
    let mut removed = Vec::new();
    destroy_extra(state, c.pos, &level, true, &mut removed);
    assert_eq!(removed, vec![(BlockPos::new(1, 65, 0), BlockState::AIR)]);

    // A blocked head position fails.
    level.set_block(BlockPos::new(1, 65, 0), "stone");
    level.set(c.pos, BlockState::AIR);
    assert_eq!(state_for_placement(data, &c, &level), None);
}

#[test]
fn fences_connect_to_sturdy_neighbours() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = stone_floor();
    level.set_block(BlockPos::new(1, 65, 0), "stone");
    level.set_block(BlockPos::new(0, 65, -1), "oak_fence");
    level.set_block(BlockPos::new(-1, 65, 0), "nether_brick_fence");
    let c = ctx(&level, "oak_fence", GROUND, Direction::Up, 0.0, 30.0);
    assert_state(
        state_for_placement(data, &c, &level),
        "oak_fence",
        &[
            ("east", "true"),
            ("north", "true"),
            ("west", "false"),
            ("south", "false"),
        ],
    );
}

#[test]
fn walls_and_panes_connect() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = stone_floor();
    level.set_block(BlockPos::new(1, 65, 0), "stone");
    level.set_block(BlockPos::new(-1, 65, 0), "stone");
    let c = ctx(&level, "cobblestone_wall", GROUND, Direction::Up, 0.0, 30.0);
    assert_state(
        state_for_placement(data, &c, &level),
        "cobblestone_wall",
        &[
            ("east", "low"),
            ("west", "low"),
            ("north", "none"),
            ("up", "false"),
        ],
    );
    // A full block above makes the sides tall.
    level.set_block(BlockPos::new(0, 66, 0), "stone");
    assert_state(
        state_for_placement(data, &c, &level),
        "cobblestone_wall",
        &[("east", "tall"), ("west", "tall"), ("up", "false")],
    );
    let c = ctx(&level, "glass_pane", GROUND, Direction::Up, 0.0, 30.0);
    assert_state(
        state_for_placement(data, &c, &level),
        "glass_pane",
        &[("east", "true"), ("west", "true"), ("north", "false")],
    );
}

#[test]
fn chests_pair_with_a_neighbour() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = stone_floor();
    // Looking north: the chest faces south; a south-facing chest to the west (its clockwise
    // side) pairs as left.
    let neighbour = block("chest").default_state().set(FACING, Direction::South);
    level.set(BlockPos::new(-1, 65, 0), neighbour);
    let c = ctx(&level, "chest", GROUND, Direction::Up, 180.0, 30.0);
    assert_state(
        state_for_placement(data, &c, &level),
        "chest",
        &[("facing", "south"), ("type", "left")],
    );
}

#[test]
fn lanterns_hang_or_stand() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = stone_floor();
    let c = ctx(&level, "lantern", GROUND, Direction::Up, 0.0, 60.0);
    assert_state(
        state_for_placement(data, &c, &level),
        "lantern",
        &[("hanging", "false")],
    );
    level.set_block(BlockPos::new(0, 70, 0), "stone");
    let c = ctx(
        &level,
        "lantern",
        BlockPos::new(0, 70, 0),
        Direction::Down,
        0.0,
        -60.0,
    );
    assert_state(
        state_for_placement(data, &c, &level),
        "lantern",
        &[("hanging", "true")],
    );
}

#[test]
fn snow_layers_stack() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = stone_floor();
    let pos = BlockPos::new(0, 65, 0);
    level.set(pos, block("snow").default_state().set(LAYERS, 3));
    let c = ctx(&level, "snow", pos, Direction::Up, 0.0, 60.0);
    assert!(c.replace_clicked);
    assert_state(
        state_for_placement(data, &c, &level),
        "snow",
        &[("layers", "4")],
    );
    assert!(!can_survive(
        data,
        block("snow").default_state(),
        pos,
        &TestLevel::new()
    ));
}

#[test]
fn concrete_of_matches_names() {
    for colour in ["white", "orange", "black", "light_gray"] {
        assert_eq!(
            concrete_of(block(&format!("{colour}_concrete_powder"))),
            block(&format!("{colour}_concrete"))
        );
    }
}

#[test]
fn leaves_are_persistent_with_a_distance() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = stone_floor();
    level.set_block(BlockPos::new(1, 65, 0), "oak_log");
    let c = ctx(&level, "oak_leaves", GROUND, Direction::Up, 0.0, 60.0);
    assert_state(
        state_for_placement(data, &c, &level),
        "oak_leaves",
        &[("persistent", "true"), ("distance", "1")],
    );
}

#[test]
fn scaffolding_needs_support() {
    let level = stone_floor();
    assert_eq!(scaffolding_distance(&level, BlockPos::new(0, 65, 0)), 0);
    assert_eq!(scaffolding_distance(&level, BlockPos::new(0, 70, 0)), 7);
}
