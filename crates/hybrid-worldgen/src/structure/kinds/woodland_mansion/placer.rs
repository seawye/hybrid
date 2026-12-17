//! Placement of the mansion pieces: floors, walls, roof and rooms.

use super::{
    Floor, MansionGrid, SimpleGrid, Templates, WoodlandMansionPiece, above, cell, is_house,
    relative, rotate_pos, step,
};
use crate::structure::piece::HORIZONTAL;
use crate::template::structure::zero_position_with_transform;
use crate::template::transform::{clockwise, counter_clockwise};
use crate::template::{Mirror, Rotation};
use hybrid_base::jcast;
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Direction};

/// `WoodlandMansionPieces.PlacementData`.
#[derive(Clone, Copy, Debug)]
struct PlacementData {
    rotation: Rotation,
    position: BlockPos,
    wall_type: &'static str,
}

/// `WoodlandMansionPieces.MansionPiecePlacer`.
pub(super) struct MansionPiecePlacer<'a, R> {
    pub(super) templates: &'a Templates,
    pub(super) random: &'a mut R,
    pub(super) start_x: i32,
    pub(super) start_y: i32,
    pub(super) pieces: Vec<WoodlandMansionPiece>,
}

impl<R: RandomSource> MansionPiecePlacer<'_, R> {
    /// Adds `new WoodlandMansionPiece(manager, templateName, position, rotation, mirror)`.
    #[allow(
        clippy::panic,
        reason = "the placer only asks for names of `TEMPLATES`, all loaded in `parse`"
    )]
    fn add(&mut self, name: &str, position: BlockPos, rotation: Rotation, mirror: Mirror) {
        let (&name, template) = self
            .templates
            .get_key_value(name)
            .unwrap_or_else(|| panic!("unknown woodland mansion template {name}"));
        self.pieces.push(WoodlandMansionPiece::new(
            name,
            template.get(),
            position,
            rotation,
            mirror,
        ));
    }

    /// The position of grid cell `(x, y)` relative to `origin` (`relative(SOUTH, 8 + (y -
    /// startY) * 8).relative(EAST, (x - startX) * 8)` rotated by `rotation`).
    fn cell_pos(
        &self,
        origin: BlockPos,
        rotation: Rotation,
        x: i32,
        y: i32,
        east: i32,
    ) -> BlockPos {
        let pos = relative(
            origin,
            rotation.rotate(Direction::South),
            8 + (y - self.start_y) * 8,
        );
        relative(
            pos,
            rotation.rotate(Direction::East),
            east + (x - self.start_x) * 8,
        )
    }

    /// `createMansion(origin, rotation, pieces, mansion)`.
    pub(super) fn create_mansion(
        &mut self,
        origin: BlockPos,
        rotation: Rotation,
        mansion: &MansionGrid,
    ) {
        let mut data = PlacementData {
            rotation,
            position: origin,
            wall_type: "wall_flat",
        };
        self.entrance(&mut data);
        let mut second_data = PlacementData {
            rotation: data.rotation,
            position: above(data.position, 8),
            wall_type: "wall_window",
        };
        let base_grid = &mansion.base_grid;
        let third_grid = &mansion.third_floor_grid;
        self.start_x = mansion.entrance_x + 1;
        self.start_y = mansion.entrance_y + 1;
        let end_x = mansion.entrance_x + 1;
        let end_y = mansion.entrance_y;
        let (start_x, start_y) = (self.start_x, self.start_y);
        self.traverse_outer_walls(
            &mut data,
            base_grid,
            Direction::South,
            start_x,
            start_y,
            end_x,
            end_y,
        );
        self.traverse_outer_walls(
            &mut second_data,
            base_grid,
            Direction::South,
            start_x,
            start_y,
            end_x,
            end_y,
        );
        let mut third_data = PlacementData {
            rotation: data.rotation,
            position: above(data.position, 19),
            wall_type: "wall_window",
        };
        'search: for y in 0..third_grid.height {
            for x in (0..third_grid.width).rev() {
                if is_house(third_grid, x, y) {
                    third_data.position = relative(
                        third_data.position,
                        rotation.rotate(Direction::South),
                        8 + (y - self.start_y) * 8,
                    );
                    third_data.position = relative(
                        third_data.position,
                        rotation.rotate(Direction::East),
                        (x - self.start_x) * 8,
                    );
                    self.traverse_wall_piece(&mut third_data);
                    self.traverse_outer_walls(
                        &mut third_data,
                        third_grid,
                        Direction::South,
                        x,
                        y,
                        x,
                        y,
                    );
                    break 'search;
                }
            }
        }
        self.create_roof(above(origin, 16), rotation, base_grid, Some(third_grid));
        self.create_roof(above(origin, 27), rotation, third_grid, None);
        let floors = [Floor::First, Floor::Upper, Floor::Upper];
        for (floor_num, floor) in floors.into_iter().enumerate() {
            self.place_floor(origin, rotation, mansion, floor_num, floor);
        }
    }

    /// One iteration of `createMansion`'s floor loop: corridors with carpets, inner walls and
    /// doors, and the rooms of floor `floor_num`.
    fn place_floor(
        &mut self,
        origin: BlockPos,
        rotation: Rotation,
        mansion: &MansionGrid,
        floor_num: usize,
        floor: Floor,
    ) {
        let floor_origin = above(
            origin,
            8 * jcast::len(floor_num) + if floor_num == 2 { 3 } else { 0 },
        );
        let rooms = &mansion.floor_rooms[floor_num];
        let grid = if floor_num == 2 {
            &mansion.third_floor_grid
        } else {
            &mansion.base_grid
        };
        self.place_corridors(floor_origin, rotation, grid, rooms, floor_num);
        let r = |direction: Direction| rotation.rotate(direction);
        let wall_piece = if floor_num == 0 {
            "indoors_wall_1"
        } else {
            "indoors_wall_2"
        };
        let door_piece = if floor_num == 0 {
            "indoors_door_1"
        } else {
            "indoors_door_2"
        };
        let mut door_dirs = Vec::new();
        for y in 0..grid.height {
            for x in 0..grid.width {
                let mut third_floor_start_room =
                    floor_num == 2 && grid.get(x, y) == cell::START_ROOM;
                if grid.get(x, y) != cell::ROOM && !third_floor_start_room {
                    continue;
                }
                let room_data = rooms.get(x, y);
                let room_type = room_data & cell::ROOM_TYPE_MASK;
                let room_id = room_data & cell::ROOM_ID_MASK;
                third_floor_start_room = third_floor_start_room
                    && (room_data & cell::ROOM_CORRIDOR_FLAG) == cell::ROOM_CORRIDOR_FLAG;
                door_dirs.clear();
                if (room_data & cell::ROOM_DOOR_FLAG) == cell::ROOM_DOOR_FLAG {
                    for direction in HORIZONTAL {
                        let (dx, dz) = step(direction);
                        if grid.get(x + dx, y + dz) == cell::CORRIDOR {
                            door_dirs.push(direction);
                        }
                    }
                }
                let door_dir = if !door_dirs.is_empty() {
                    Some(
                        door_dirs[jcast::index(
                            self.random.next_int_bounded(jcast::len(door_dirs.len())),
                        )],
                    )
                } else if (room_data & cell::ROOM_ORIGIN_FLAG) == cell::ROOM_ORIGIN_FLAG {
                    Some(Direction::Up)
                } else {
                    None
                };
                let room_pos = self.cell_pos(floor_origin, rotation, x, y, -1);
                let wall_or_door = |direction: Direction| {
                    if door_dir == Some(direction) {
                        door_piece
                    } else {
                        wall_piece
                    }
                };
                if is_house(grid, x - 1, y) && !mansion.is_room_id(x - 1, y, floor_num, room_id) {
                    self.add(
                        wall_or_door(Direction::West),
                        room_pos,
                        rotation,
                        Mirror::None,
                    );
                }
                if grid.get(x + 1, y) == cell::CORRIDOR && !third_floor_start_room {
                    let p = relative(room_pos, r(Direction::East), 8);
                    self.add(wall_or_door(Direction::East), p, rotation, Mirror::None);
                }
                if is_house(grid, x, y + 1) && !mansion.is_room_id(x, y + 1, floor_num, room_id) {
                    let p = relative(room_pos, r(Direction::South), 7);
                    let p = relative(p, r(Direction::East), 7);
                    self.add(
                        wall_or_door(Direction::South),
                        p,
                        rotation.rotated(Rotation::Clockwise90),
                        Mirror::None,
                    );
                }
                if grid.get(x, y - 1) == cell::CORRIDOR && !third_floor_start_room {
                    let p = relative(room_pos, r(Direction::North), 1);
                    let p = relative(p, r(Direction::East), 7);
                    self.add(
                        wall_or_door(Direction::North),
                        p,
                        rotation.rotated(Rotation::Clockwise90),
                        Mirror::None,
                    );
                }
                match (room_type, door_dir) {
                    (cell::ROOM_1X1, _) => self.add_room_1x1(room_pos, rotation, door_dir, floor),
                    (cell::ROOM_1X2, Some(door_dir)) => {
                        let room_dir = mansion.get_1x2_room_direction(x, y, floor_num, room_id);
                        let is_stairs_room =
                            (room_data & cell::ROOM_STAIRS_FLAG) == cell::ROOM_STAIRS_FLAG;
                        self.add_room_1x2(
                            room_pos,
                            rotation,
                            room_dir,
                            door_dir,
                            floor,
                            is_stairs_room,
                        );
                    }
                    (cell::ROOM_2X2, Some(Direction::Up)) => {
                        self.add_room_2x2_secret(room_pos, rotation, floor);
                    }
                    (cell::ROOM_2X2, Some(door_dir)) => {
                        let mut room_dir = clockwise(door_dir);
                        let (dx, dz) = step(room_dir);
                        if !mansion.is_room_id(x + dx, y + dz, floor_num, room_id) {
                            room_dir = room_dir.opposite();
                        }
                        self.add_room_2x2(room_pos, rotation, room_dir, door_dir, floor);
                    }
                    _ => {}
                }
            }
        }
    }

    /// `createMansion`'s floor loop, first part: the corridor floors and their carpets.
    fn place_corridors(
        &mut self,
        floor_origin: BlockPos,
        rotation: Rotation,
        grid: &SimpleGrid,
        rooms: &SimpleGrid,
        floor_num: usize,
    ) {
        let south_piece = if floor_num == 0 {
            "carpet_south_1"
        } else {
            "carpet_south_2"
        };
        let west_piece = if floor_num == 0 {
            "carpet_west_1"
        } else {
            "carpet_west_2"
        };
        let corridor = |x: i32, y: i32| {
            grid.get(x, y) == cell::CORRIDOR
                || (rooms.get(x, y) & cell::ROOM_CORRIDOR_FLAG) == cell::ROOM_CORRIDOR_FLAG
        };
        let r = |direction: Direction| rotation.rotate(direction);
        for y in 0..grid.height {
            for x in 0..grid.width {
                if grid.get(x, y) != cell::CORRIDOR {
                    continue;
                }
                let pos = self.cell_pos(floor_origin, rotation, x, y, 0);
                self.add("corridor_floor", pos, rotation, Mirror::None);
                if corridor(x, y - 1) {
                    let p = above(relative(pos, r(Direction::East), 1), 1);
                    self.add("carpet_north", p, rotation, Mirror::None);
                }
                if corridor(x + 1, y) {
                    let p = relative(pos, r(Direction::South), 1);
                    let p = above(relative(p, r(Direction::East), 5), 1);
                    self.add("carpet_east", p, rotation, Mirror::None);
                }
                if corridor(x, y + 1) {
                    let p = relative(pos, r(Direction::South), 5);
                    let p = relative(p, r(Direction::West), 1);
                    self.add(south_piece, p, rotation, Mirror::None);
                }
                if corridor(x - 1, y) {
                    let p = relative(pos, r(Direction::West), 1);
                    let p = relative(p, r(Direction::North), 1);
                    self.add(west_piece, p, rotation, Mirror::None);
                }
            }
        }
    }

    /// `traverseOuterWalls(pieces, data, grid, gridDirection, startX, startY, endX, endY)`.
    #[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
    fn traverse_outer_walls(
        &mut self,
        data: &mut PlacementData,
        grid: &SimpleGrid,
        mut grid_direction: Direction,
        start_x: i32,
        start_y: i32,
        end_x: i32,
        end_y: i32,
    ) {
        let (mut grid_x, mut grid_y) = (start_x, start_y);
        let start_direction = grid_direction;
        loop {
            let (dx, dz) = step(grid_direction);
            let (ccx, ccz) = step(counter_clockwise(grid_direction));
            if !is_house(grid, grid_x + dx, grid_y + dz) {
                self.traverse_turn(data);
                grid_direction = clockwise(grid_direction);
                if grid_x != end_x || grid_y != end_y || start_direction != grid_direction {
                    self.traverse_wall_piece(data);
                }
            } else if is_house(grid, grid_x + dx + ccx, grid_y + dz + ccz) {
                self.traverse_inner_turn(data);
                grid_x += dx;
                grid_y += dz;
                grid_direction = counter_clockwise(grid_direction);
            } else {
                grid_x += dx;
                grid_y += dz;
                if grid_x != end_x || grid_y != end_y || start_direction != grid_direction {
                    self.traverse_wall_piece(data);
                }
            }
            if grid_x == end_x && grid_y == end_y && start_direction == grid_direction {
                break;
            }
        }
    }

    /// `createRoof(pieces, roofOrigin, rotation, grid, aboveGrid)`.
    fn create_roof(
        &mut self,
        roof_origin: BlockPos,
        rotation: Rotation,
        grid: &SimpleGrid,
        above_grid: Option<&SimpleGrid>,
    ) {
        let r = |direction: Direction| rotation.rotate(direction);
        let none = Mirror::None;
        for y in 0..grid.height {
            for x in 0..grid.width {
                let position = self.cell_pos(roof_origin, rotation, x, y, 0);
                let is_above = above_grid.is_some_and(|g| is_house(g, x, y));
                if !is_house(grid, x, y) || is_above {
                    continue;
                }
                self.add("roof", above(position, 3), rotation, none);
                if !is_house(grid, x + 1, y) {
                    let p = relative(position, r(Direction::East), 6);
                    self.add("roof_front", p, rotation, none);
                }
                if !is_house(grid, x - 1, y) {
                    let p = relative(position, r(Direction::East), 0);
                    let p = relative(p, r(Direction::South), 7);
                    self.add(
                        "roof_front",
                        p,
                        rotation.rotated(Rotation::Clockwise180),
                        none,
                    );
                }
                if !is_house(grid, x, y - 1) {
                    let p = relative(position, r(Direction::West), 1);
                    self.add(
                        "roof_front",
                        p,
                        rotation.rotated(Rotation::Counterclockwise90),
                        none,
                    );
                }
                if !is_house(grid, x, y + 1) {
                    let p = relative(position, r(Direction::East), 6);
                    let p = relative(p, r(Direction::South), 6);
                    self.add(
                        "roof_front",
                        p,
                        rotation.rotated(Rotation::Clockwise90),
                        none,
                    );
                }
            }
        }
        if let Some(above_grid) = above_grid {
            self.create_roof_small_walls(roof_origin, rotation, grid, above_grid);
        }
        for y in 0..grid.height {
            for x in 0..grid.width {
                let position = self.cell_pos(roof_origin, rotation, x, y, 0);
                let is_above = above_grid.is_some_and(|g| is_house(g, x, y));
                if !is_house(grid, x, y) || is_above {
                    continue;
                }
                if !is_house(grid, x + 1, y) {
                    let p2 = relative(position, r(Direction::East), 6);
                    if !is_house(grid, x, y + 1) {
                        let p3 = relative(p2, r(Direction::South), 6);
                        self.add("roof_corner", p3, rotation, none);
                    } else if is_house(grid, x + 1, y + 1) {
                        let p3 = relative(p2, r(Direction::South), 5);
                        self.add("roof_inner_corner", p3, rotation, none);
                    }
                    if !is_house(grid, x, y - 1) {
                        self.add(
                            "roof_corner",
                            p2,
                            rotation.rotated(Rotation::Counterclockwise90),
                            none,
                        );
                    } else if is_house(grid, x + 1, y - 1) {
                        let p3 = relative(position, r(Direction::East), 9);
                        let p3 = relative(p3, r(Direction::North), 2);
                        self.add(
                            "roof_inner_corner",
                            p3,
                            rotation.rotated(Rotation::Clockwise90),
                            none,
                        );
                    }
                }
                if !is_house(grid, x - 1, y) {
                    let p2 = relative(position, r(Direction::East), 0);
                    let p2 = relative(p2, r(Direction::South), 0);
                    if !is_house(grid, x, y + 1) {
                        let p3 = relative(p2, r(Direction::South), 6);
                        self.add(
                            "roof_corner",
                            p3,
                            rotation.rotated(Rotation::Clockwise90),
                            none,
                        );
                    } else if is_house(grid, x - 1, y + 1) {
                        let p3 = relative(p2, r(Direction::South), 8);
                        let p3 = relative(p3, r(Direction::West), 3);
                        self.add(
                            "roof_inner_corner",
                            p3,
                            rotation.rotated(Rotation::Counterclockwise90),
                            none,
                        );
                    }
                    if !is_house(grid, x, y - 1) {
                        self.add(
                            "roof_corner",
                            p2,
                            rotation.rotated(Rotation::Clockwise180),
                            none,
                        );
                    } else if is_house(grid, x - 1, y - 1) {
                        let p3 = relative(p2, r(Direction::South), 1);
                        self.add(
                            "roof_inner_corner",
                            p3,
                            rotation.rotated(Rotation::Clockwise180),
                            none,
                        );
                    }
                }
            }
        }
    }

    /// `createRoof`, the part with a grid above: the small walls and their corners.
    fn create_roof_small_walls(
        &mut self,
        roof_origin: BlockPos,
        rotation: Rotation,
        grid: &SimpleGrid,
        above_grid: &SimpleGrid,
    ) {
        let r = |direction: Direction| rotation.rotate(direction);
        let none = Mirror::None;
        for y in 0..grid.height {
            for x in 0..grid.width {
                let position = self.cell_pos(roof_origin, rotation, x, y, 0);
                if !is_house(grid, x, y) || !is_house(above_grid, x, y) {
                    continue;
                }
                if !is_house(grid, x + 1, y) {
                    let p = relative(position, r(Direction::East), 7);
                    self.add("small_wall", p, rotation, none);
                }
                if !is_house(grid, x - 1, y) {
                    let p = relative(position, r(Direction::West), 1);
                    let p = relative(p, r(Direction::South), 6);
                    self.add(
                        "small_wall",
                        p,
                        rotation.rotated(Rotation::Clockwise180),
                        none,
                    );
                }
                if !is_house(grid, x, y - 1) {
                    let p = relative(position, r(Direction::West), 0);
                    let p = relative(p, r(Direction::North), 1);
                    self.add(
                        "small_wall",
                        p,
                        rotation.rotated(Rotation::Counterclockwise90),
                        none,
                    );
                }
                if !is_house(grid, x, y + 1) {
                    let p = relative(position, r(Direction::East), 6);
                    let p = relative(p, r(Direction::South), 7);
                    self.add(
                        "small_wall",
                        p,
                        rotation.rotated(Rotation::Clockwise90),
                        none,
                    );
                }
                if !is_house(grid, x + 1, y) {
                    if !is_house(grid, x, y - 1) {
                        let p = relative(position, r(Direction::East), 7);
                        let p = relative(p, r(Direction::North), 2);
                        self.add("small_wall_corner", p, rotation, none);
                    }
                    if !is_house(grid, x, y + 1) {
                        let p = relative(position, r(Direction::East), 8);
                        let p = relative(p, r(Direction::South), 7);
                        self.add(
                            "small_wall_corner",
                            p,
                            rotation.rotated(Rotation::Clockwise90),
                            none,
                        );
                    }
                }
                if !is_house(grid, x - 1, y) {
                    if !is_house(grid, x, y - 1) {
                        let p = relative(position, r(Direction::West), 2);
                        let p = relative(p, r(Direction::North), 1);
                        self.add(
                            "small_wall_corner",
                            p,
                            rotation.rotated(Rotation::Counterclockwise90),
                            none,
                        );
                    }
                    if !is_house(grid, x, y + 1) {
                        let p = relative(position, r(Direction::West), 1);
                        let p = relative(p, r(Direction::South), 8);
                        self.add(
                            "small_wall_corner",
                            p,
                            rotation.rotated(Rotation::Clockwise180),
                            none,
                        );
                    }
                }
            }
        }
    }

    /// `entrance(pieces, data)`.
    fn entrance(&mut self, data: &mut PlacementData) {
        let west = data.rotation.rotate(Direction::West);
        self.add(
            "entrance",
            relative(data.position, west, 9),
            data.rotation,
            Mirror::None,
        );
        data.position = relative(data.position, data.rotation.rotate(Direction::South), 16);
    }

    /// `traverseWallPiece(pieces, data)`.
    fn traverse_wall_piece(&mut self, data: &mut PlacementData) {
        let position = relative(data.position, data.rotation.rotate(Direction::East), 7);
        self.add(data.wall_type, position, data.rotation, Mirror::None);
        data.position = relative(data.position, data.rotation.rotate(Direction::South), 8);
    }

    /// `traverseTurn(pieces, data)`.
    fn traverse_turn(&mut self, data: &mut PlacementData) {
        data.position = relative(data.position, data.rotation.rotate(Direction::South), -1);
        self.add("wall_corner", data.position, data.rotation, Mirror::None);
        data.position = relative(data.position, data.rotation.rotate(Direction::South), -7);
        data.position = relative(data.position, data.rotation.rotate(Direction::West), -6);
        data.rotation = data.rotation.rotated(Rotation::Clockwise90);
    }

    /// `traverseInnerTurn(pieces, data)`.
    #[allow(
        clippy::unused_self,
        reason = "Vanilla instance method, kept as a method of its type like in Java"
    )]
    fn traverse_inner_turn(&mut self, data: &mut PlacementData) {
        data.position = relative(data.position, data.rotation.rotate(Direction::South), 6);
        data.position = relative(data.position, data.rotation.rotate(Direction::East), 8);
        data.rotation = data.rotation.rotated(Rotation::Counterclockwise90);
    }

    /// `addRoom1x1(pieces, roomPos, rotation, doorDir, rooms)`.
    fn add_room_1x1(
        &mut self,
        room_pos: BlockPos,
        rotation: Rotation,
        door_dir: Option<Direction>,
        floor: Floor,
    ) {
        let mut piece_rot = Rotation::None;
        let mut room_type = floor.get_1x1(self.random);
        if door_dir != Some(Direction::East) {
            match door_dir {
                Some(Direction::North) => {
                    piece_rot = piece_rot.rotated(Rotation::Counterclockwise90);
                }
                Some(Direction::West) => piece_rot = piece_rot.rotated(Rotation::Clockwise180),
                Some(Direction::South) => piece_rot = piece_rot.rotated(Rotation::Clockwise90),
                _ => room_type = floor.get_1x1_secret(self.random),
            }
        }
        let orientation =
            zero_position_with_transform(BlockPos::new(1, 0, 0), Mirror::None, piece_rot, 7, 7);
        let piece_rot = piece_rot.rotated(rotation);
        let orientation = rotate_pos(orientation, rotation);
        let pos = room_pos.offset(orientation.x, 0, orientation.z);
        self.add(&room_type, pos, piece_rot, Mirror::None);
    }

    /// `addRoom1x2(pieces, roomPos, rotation, roomDir, doorDir, rooms, isStairsRoom)`.
    fn add_room_1x2(
        &mut self,
        room_pos: BlockPos,
        rotation: Rotation,
        room_dir: Option<Direction>,
        door_dir: Direction,
        floor: Floor,
        is_stairs_room: bool,
    ) {
        // (template kind, east offset, south offset, rotation, mirror); the template name is
        // drawn after the position, as in Vanilla.
        enum Kind {
            Side,
            Front,
            Secret,
        }
        use Direction::{East, North, South, Up, West};
        let r = |direction: Direction| rotation.rotate(direction);
        let (east, south) = (r(East), r(South));
        let (kind, pos, rot, mirror) = match (door_dir, room_dir) {
            (East, Some(South)) => (
                Kind::Side,
                relative(room_pos, east, 1),
                rotation,
                Mirror::None,
            ),
            (East, Some(North)) => (
                Kind::Side,
                relative(relative(room_pos, east, 1), south, 6),
                rotation,
                Mirror::LeftRight,
            ),
            (West, Some(North)) => (
                Kind::Side,
                relative(relative(room_pos, east, 7), south, 6),
                rotation.rotated(Rotation::Clockwise180),
                Mirror::None,
            ),
            (West, Some(South)) => (
                Kind::Side,
                relative(room_pos, east, 7),
                rotation,
                Mirror::FrontBack,
            ),
            (South, Some(East)) => (
                Kind::Side,
                relative(room_pos, east, 1),
                rotation.rotated(Rotation::Clockwise90),
                Mirror::LeftRight,
            ),
            (South, Some(West)) => (
                Kind::Side,
                relative(room_pos, east, 7),
                rotation.rotated(Rotation::Clockwise90),
                Mirror::None,
            ),
            (North, Some(West)) => (
                Kind::Side,
                relative(relative(room_pos, east, 7), south, 6),
                rotation.rotated(Rotation::Clockwise90),
                Mirror::FrontBack,
            ),
            (North, Some(East)) => (
                Kind::Side,
                relative(relative(room_pos, east, 1), south, 6),
                rotation.rotated(Rotation::Counterclockwise90),
                Mirror::None,
            ),
            (South, Some(North)) => (
                Kind::Front,
                relative(relative(room_pos, east, 1), r(North), 8),
                rotation,
                Mirror::None,
            ),
            (North, Some(South)) => (
                Kind::Front,
                relative(relative(room_pos, east, 7), south, 14),
                rotation.rotated(Rotation::Clockwise180),
                Mirror::None,
            ),
            (West, Some(East)) => (
                Kind::Front,
                relative(room_pos, east, 15),
                rotation.rotated(Rotation::Clockwise90),
                Mirror::None,
            ),
            (East, Some(West)) => (
                Kind::Front,
                relative(relative(room_pos, r(West), 7), south, 6),
                rotation.rotated(Rotation::Counterclockwise90),
                Mirror::None,
            ),
            (Up, Some(East)) => (
                Kind::Secret,
                relative(room_pos, east, 15),
                rotation.rotated(Rotation::Clockwise90),
                Mirror::None,
            ),
            (Up, Some(South)) => (
                Kind::Secret,
                relative(relative(room_pos, east, 1), r(North), 0),
                rotation,
                Mirror::None,
            ),
            _ => return,
        };
        let name = match kind {
            Kind::Side => floor.get_1x2_side_entrance(self.random, is_stairs_room),
            Kind::Front => floor.get_1x2_front_entrance(self.random, is_stairs_room),
            Kind::Secret => floor.get_1x2_secret(self.random),
        };
        self.add(&name, pos, rot, mirror);
    }

    /// `addRoom2x2(pieces, roomPos, rotation, roomDir, doorDir, rooms)`.
    fn add_room_2x2(
        &mut self,
        room_pos: BlockPos,
        rotation: Rotation,
        room_dir: Direction,
        door_dir: Direction,
        floor: Floor,
    ) {
        use Direction::{East, North, South, West};
        let (east, south, rot, mirror) = match (door_dir, room_dir) {
            (East, South) => (-7, 0, rotation, Mirror::None),
            (East, North) => (-7, 6, rotation, Mirror::LeftRight),
            (North, East) => (
                1,
                14,
                rotation.rotated(Rotation::Counterclockwise90),
                Mirror::None,
            ),
            (North, West) => (
                7,
                14,
                rotation.rotated(Rotation::Counterclockwise90),
                Mirror::LeftRight,
            ),
            (South, West) => (7, -8, rotation.rotated(Rotation::Clockwise90), Mirror::None),
            (South, East) => (
                1,
                -8,
                rotation.rotated(Rotation::Clockwise90),
                Mirror::LeftRight,
            ),
            (West, North) => (
                15,
                6,
                rotation.rotated(Rotation::Clockwise180),
                Mirror::None,
            ),
            (West, South) => (15, 0, rotation, Mirror::FrontBack),
            _ => (0, 0, rotation, Mirror::None),
        };
        let pos = relative(room_pos, rotation.rotate(East), east);
        let pos = relative(pos, rotation.rotate(South), south);
        let name = floor.get_2x2(self.random);
        self.add(&name, pos, rot, mirror);
    }

    /// `addRoom2x2Secret(pieces, roomPos, rotation, rooms)`.
    fn add_room_2x2_secret(&mut self, room_pos: BlockPos, rotation: Rotation, floor: Floor) {
        let pos = relative(room_pos, rotation.rotate(Direction::East), 1);
        self.add(&floor.get_2x2_secret(), pos, rotation, Mirror::None);
    }
}
