//! Ocean monuments (`OceanMonumentStructure`, `OceanMonumentPieces`): the building with its wings,
//! walls and penthouse, and the rooms of the 5×5×3 room graph inside it.
//!
//! The monument start holds one piece, the [`MonumentBuilding`]; the rooms are its children and
//! are placed by it, as in Vanilla. Elder guardians are recorded as entities (type and position);
//! their `finalizeSpawn` makes its draws from the level's random.

use hybrid_base::jcast;
use hybrid_data::names;
use std::sync::Arc;

use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, ChunkPos, Direction};
use hybrid_chunk::HeightmapKind;
use hybrid_data::block::{BlockState, ids};
use hybrid_nbt::Compound;
use serde_json::Value;

use crate::Error;
use crate::feature::WorldGenRegion;
use crate::feature::kinds::tree::shuffle;
use crate::feature::region::entity_tag;
use crate::structure::piece::PieceContext;
use crate::structure::structure::on_top_of_chunk_center;

use crate::structure::{
    BiomeFilter, GenerationContext, GenerationStub, PieceBase, StructureParser, StructurePiece,
    StructureType, make_bounding_box, random_horizontal_direction,
};
use crate::template::BoundingBox;

mod building;
mod double_rooms;
mod rooms;
pub use building::*;

/// `OceanMonumentPiece.BASE_GRAY`.
fn base_gray() -> BlockState {
    ids::PRISMARINE.default_state()
}

/// `OceanMonumentPiece.BASE_LIGHT` (also `DOT_DECO_DATA`).
fn base_light() -> BlockState {
    ids::PRISMARINE_BRICKS.default_state()
}

/// `OceanMonumentPiece.BASE_BLACK`.
fn base_black() -> BlockState {
    ids::DARK_PRISMARINE.default_state()
}

/// `OceanMonumentPiece.LAMP_BLOCK`.
fn lamp_block() -> BlockState {
    ids::SEA_LANTERN.default_state()
}

/// `OceanMonumentPiece.FILL_BLOCK`.
fn fill_block() -> BlockState {
    ids::WATER.default_state()
}

/// `MonumentBuilding.BIOME_RANGE_CHECK`.
const BIOME_RANGE_CHECK: i32 = 29;

/// `OceanMonumentStructure`.
#[derive(Debug)]
pub struct OceanMonumentStructure {
    /// `BiomeTags.REQUIRED_OCEAN_MONUMENT_SURROUNDING`.
    surrounding: BiomeFilter,
}

impl StructureType for OceanMonumentStructure {
    fn parse(_json: &Value, parser: &mut StructureParser<'_>) -> Result<Self, Error> {
        let tag = Value::String(format!(
            "#{}",
            hybrid_data::tags::biome::REQUIRED_OCEAN_MONUMENT_SURROUNDING.name()
        ));
        Ok(Self {
            surrounding: parser.biome_filter(&tag)?,
        })
    }

    fn find_generation_point<'s>(
        &'s self,
        ctx: &mut GenerationContext<'_>,
    ) -> Option<GenerationStub<'s>> {
        let x = ctx.chunk_pos.min_block_x() + 9;
        let z = ctx.chunk_pos.min_block_z() + 9;
        let y = ctx.generator.sea_level();
        // `biomeResolver().getBiomesWithin(x, seaLevel, z, 29)`: every biome must be in the tag.
        let r = BIOME_RANGE_CHECK;
        let quarts = ((z - r) >> 2..=(z + r) >> 2).flat_map(|quart_z| {
            ((x - r) >> 2..=(x + r) >> 2).flat_map(move |quart_x| {
                ((y - r) >> 2..=(y + r) >> 2).map(move |quart_y| [quart_x, quart_y, quart_z])
            })
        });
        if !ctx.all_noise_biomes(quarts, |biome| self.surrounding.contains(biome)) {
            return None;
        }
        on_top_of_chunk_center(ctx, HeightmapKind::OceanFloorWg, |builder, ctx| {
            // `createTopPiece(chunkPos, random)`.
            let west = ctx.chunk_pos.min_block_x() - 29;
            let north = ctx.chunk_pos.min_block_z() - 29;
            let random = &mut ctx.random.random;
            let orientation = random_horizontal_direction(random);
            builder.add_piece(Box::new(MonumentBuilding::new(
                random,
                west,
                north,
                orientation,
            )));
        })
    }
}

/// `OceanMonumentPiece.getRoomIndex(roomX, roomY, roomZ)`.
const fn room_index(x: i32, y: i32, z: i32) -> i32 {
    y * 25 + z * 5 + x
}

/// `GRIDROOM_SOURCE_INDEX`.
const GRIDROOM_SOURCE_INDEX: i32 = room_index(2, 0, 0);
/// `GRIDROOM_TOP_CONNECT_INDEX`.
const GRIDROOM_TOP_CONNECT_INDEX: i32 = room_index(2, 2, 0);
/// `GRIDROOM_LEFTWING_CONNECT_INDEX`.
const GRIDROOM_LEFTWING_CONNECT_INDEX: i32 = room_index(0, 1, 0);
/// `GRIDROOM_RIGHTWING_CONNECT_INDEX`.
const GRIDROOM_RIGHTWING_CONNECT_INDEX: i32 = room_index(4, 1, 0);

/// `OceanMonumentPieces.RoomDefinition`: a cell of the room graph. Rooms refer to each other by
/// their position in the graph's list.
#[derive(Clone, Debug)]
pub struct RoomDefinition {
    /// `index`: the grid index, or 1001–1003 for the wings and the penthouse.
    index: i32,
    connections: [Option<usize>; 6],
    has_opening: [bool; 6],
    claimed: bool,
    is_source: bool,
    scan_index: i32,
}

impl RoomDefinition {
    fn new(index: i32) -> Self {
        Self {
            index,
            connections: [None; 6],
            has_opening: [false; 6],
            claimed: false,
            is_source: false,
            scan_index: 0,
        }
    }

    /// `hasOpening[direction]`.
    fn opens(&self, direction: Direction) -> bool {
        self.has_opening[direction as usize]
    }

    /// `connections[direction] != null`.
    fn connects(&self, direction: Direction) -> bool {
        self.connections[direction as usize].is_some()
    }

    /// `connections[direction]`, which the room's shape guarantees.
    #[allow(
        clippy::panic,
        reason = "the monument's fixed room graph has this connection"
    )]
    fn connection(&self, direction: Direction) -> usize {
        self.connections[direction as usize].unwrap_or_else(|| {
            panic!(
                "monument room {} has no {direction:?} neighbour",
                self.index
            )
        })
    }

    /// `updateOpenings()`.
    fn update_openings(&mut self) {
        for i in 0..6 {
            self.has_opening[i] = self.connections[i].is_some();
        }
    }

    /// `isSpecial()`.
    fn is_special(&self) -> bool {
        self.index >= 75
    }

    /// `countOpenings()`.
    fn count_openings(&self) -> usize {
        self.has_opening.iter().filter(|&&open| open).count()
    }
}

/// `setConnection(direction, definition)` of room `a`.
fn set_connection(rooms: &mut [RoomDefinition], a: usize, direction: Direction, b: usize) {
    rooms[a].connections[direction as usize] = Some(b);
    rooms[b].connections[direction.opposite() as usize] = Some(a);
}

/// `findSource(scanIndex)` of room `id`.
fn find_source(rooms: &mut [RoomDefinition], id: usize, scan_index: i32) -> bool {
    if rooms[id].is_source {
        return true;
    }
    rooms[id].scan_index = scan_index;
    for i in 0..6 {
        if let Some(next) = rooms[id].connections[i]
            && rooms[id].has_opening[i]
            && rooms[next].scan_index != scan_index
            && find_source(rooms, next, scan_index)
        {
            return true;
        }
    }
    false
}

/// The result of `generateRoomGraph`: the rooms, their order (`roomDefs`: the grid rooms
/// shuffled, then the penthouse and the wings), the source and the core room.
struct RoomGraph {
    rooms: Vec<RoomDefinition>,
    order: Vec<usize>,
    source: usize,
    core: usize,
}

/// `MonumentBuilding.generateRoomGraph(random)`.
fn generate_room_graph<R: RandomSource>(random: &mut R) -> RoomGraph {
    let mut rooms = Vec::new();
    let mut grid: [Option<usize>; 75] = [None; 75];
    let mut add = |rooms: &mut Vec<RoomDefinition>, x: i32, y: i32, z: i32| {
        let index = room_index(x, y, z);
        rooms.push(RoomDefinition::new(index));
        grid[jcast::index(index)] = Some(rooms.len() - 1);
    };
    for x in 0..5 {
        for z in 0..4 {
            add(&mut rooms, x, 0, z);
        }
    }
    for x in 0..5 {
        for z in 0..4 {
            add(&mut rooms, x, 1, z);
        }
    }
    for x in 1..4 {
        for z in 0..2 {
            add(&mut rooms, x, 2, z);
        }
    }
    #[allow(
        clippy::expect_used,
        reason = "the monument's fixed grid has a room at every index used"
    )]
    let at = |index: i32| grid[jcast::index(index)].expect("monument grid room");
    let source = at(GRIDROOM_SOURCE_INDEX);
    for x in 0..5 {
        for z in 0..5 {
            for y in 0..3 {
                let Some(room) = grid[jcast::index(room_index(x, y, z))] else {
                    continue;
                };
                for direction in Direction::ALL {
                    let [dx, dy, dz] = direction.normal();
                    let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                    if !(0..5).contains(&nx) || !(0..5).contains(&nz) || !(0..3).contains(&ny) {
                        continue;
                    }
                    if let Some(neighbour) = grid[jcast::index(room_index(nx, ny, nz))] {
                        let direction = if nz == z {
                            direction
                        } else {
                            direction.opposite()
                        };
                        set_connection(&mut rooms, room, direction, neighbour);
                    }
                }
            }
        }
    }
    let roof = rooms.len();
    rooms.push(RoomDefinition::new(1003));
    let left_wing = rooms.len();
    rooms.push(RoomDefinition::new(1001));
    let right_wing = rooms.len();
    rooms.push(RoomDefinition::new(1002));
    set_connection(
        &mut rooms,
        at(GRIDROOM_TOP_CONNECT_INDEX),
        Direction::Up,
        roof,
    );
    set_connection(
        &mut rooms,
        at(GRIDROOM_LEFTWING_CONNECT_INDEX),
        Direction::South,
        left_wing,
    );
    set_connection(
        &mut rooms,
        at(GRIDROOM_RIGHTWING_CONNECT_INDEX),
        Direction::South,
        right_wing,
    );
    rooms[roof].claimed = true;
    rooms[left_wing].claimed = true;
    rooms[right_wing].claimed = true;
    rooms[source].is_source = true;
    let core = at(room_index(random.next_int_bounded(4), 0, 2));
    {
        let east = rooms[core].connection(Direction::East);
        let north = rooms[core].connection(Direction::North);
        let east_north = rooms[east].connection(Direction::North);
        let up = rooms[core].connection(Direction::Up);
        let east_up = rooms[east].connection(Direction::Up);
        let north_up = rooms[north].connection(Direction::Up);
        let east_north_up = rooms[east_north].connection(Direction::Up);
        for id in [
            core,
            east,
            north,
            east_north,
            up,
            east_up,
            north_up,
            east_north_up,
        ] {
            rooms[id].claimed = true;
        }
    }
    let mut order: Vec<usize> = grid.iter().flatten().copied().collect();
    for &id in &order {
        rooms[id].update_openings();
    }
    rooms[roof].update_openings();
    shuffle(&mut order, random);
    let mut scan_index = 1;
    for &id in &order {
        let mut close_count = 0;
        let mut attempt_count = 0;
        while close_count < 2 && attempt_count < 5 {
            attempt_count += 1;
            let f = jcast::index(random.next_int_bounded(6));
            if !rooms[id].has_opening[f] {
                continue;
            }
            let of = Direction::ALL[f].opposite() as usize;
            #[allow(
                clippy::expect_used,
                reason = "the monument's fixed room graph: an opening has a neighbour"
            )]
            let next = rooms[id].connections[f].expect("an opening has a neighbour");
            rooms[id].has_opening[f] = false;
            rooms[next].has_opening[of] = false;
            let first = find_source(&mut rooms, id, scan_index);
            scan_index += 1;
            // `&&`: the second search only runs when the first succeeded.
            let connected = first && {
                let second = find_source(&mut rooms, next, scan_index);
                scan_index += 1;
                second
            };
            if connected {
                close_count += 1;
            } else {
                rooms[id].has_opening[f] = true;
                rooms[next].has_opening[of] = true;
            }
        }
    }
    order.extend([roof, left_wing, right_wing]);
    RoomGraph {
        rooms,
        order,
        source,
        core,
    }
}

/// `MonumentRoomFitter`: the room shapes, tried in Vanilla's order.
#[derive(Clone, Copy, Debug)]
enum Fitter {
    DoubleXY,
    DoubleYZ,
    DoubleZ,
    DoubleX,
    DoubleY,
    SimpleTop,
    Simple,
}

impl Fitter {
    const ALL: [Self; 7] = [
        Self::DoubleXY,
        Self::DoubleYZ,
        Self::DoubleZ,
        Self::DoubleX,
        Self::DoubleY,
        Self::SimpleTop,
        Self::Simple,
    ];

    /// `fits(definition)`; `claimed` holds the claimed flags of the rooms.
    fn fits(self, rooms: &[RoomDefinition], claimed: &[bool], id: usize) -> bool {
        use Direction::{East, North, South, Up, West};
        let room = &rooms[id];
        let free = |id: usize, direction: Direction| {
            rooms[id].opens(direction) && !claimed[rooms[id].connection(direction)]
        };
        match self {
            Self::DoubleXY => free(id, East) && free(id, Up) && free(room.connection(East), Up),
            Self::DoubleYZ => free(id, North) && free(id, Up) && free(room.connection(North), Up),
            Self::DoubleZ => free(id, North),
            Self::DoubleX => free(id, East),
            Self::DoubleY => free(id, Up),
            Self::SimpleTop => {
                !room.opens(West)
                    && !room.opens(East)
                    && !room.opens(North)
                    && !room.opens(South)
                    && !room.opens(Up)
            }
            Self::Simple => true,
        }
    }

    /// `create(orientation, definition, random)`: claims the rooms and makes the piece.
    fn create<R: RandomSource>(
        self,
        graph: &Arc<[RoomDefinition]>,
        claimed: &mut [bool],
        id: usize,
        orientation: Direction,
        random: &mut R,
    ) -> MonumentRoom {
        use Direction::{East, North, South, Up};
        let rooms = &**graph;
        let room = &rooms[id];
        let kind = match self {
            Self::DoubleXY => {
                let east = room.connection(East);
                claimed[id] = true;
                claimed[east] = true;
                claimed[room.connection(Up)] = true;
                claimed[rooms[east].connection(Up)] = true;
                RoomKind::DoubleXY
            }
            Self::DoubleYZ => {
                let north = room.connection(North);
                claimed[id] = true;
                claimed[north] = true;
                claimed[room.connection(Up)] = true;
                claimed[rooms[north].connection(Up)] = true;
                RoomKind::DoubleYZ
            }
            Self::DoubleZ => {
                let mut source = id;
                if !room.opens(North) || claimed[room.connection(North)] {
                    source = room.connection(South);
                }
                claimed[source] = true;
                claimed[rooms[source].connection(North)] = true;
                return MonumentRoom::new(RoomKind::DoubleZ, orientation, graph, source);
            }
            Self::DoubleX => {
                claimed[id] = true;
                claimed[room.connection(East)] = true;
                RoomKind::DoubleX
            }
            Self::DoubleY => {
                claimed[id] = true;
                claimed[room.connection(Up)] = true;
                RoomKind::DoubleY
            }
            Self::SimpleTop => {
                claimed[id] = true;
                RoomKind::SimpleTop
            }
            Self::Simple => {
                claimed[id] = true;
                RoomKind::Simple {
                    main_design: random.next_int_bounded(3),
                }
            }
        };
        MonumentRoom::new(kind, orientation, graph, id)
    }
}

/// The kind of a [`MonumentRoom`], with its own state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomKind {
    /// `OceanMonumentEntryRoom` (`minecraft:omentry`).
    Entry,
    /// `OceanMonumentCoreRoom` (`minecraft:omcr`).
    Core,
    /// `OceanMonumentDoubleXRoom` (`minecraft:omdxr`).
    DoubleX,
    /// `OceanMonumentDoubleXYRoom` (`minecraft:omdxyr`).
    DoubleXY,
    /// `OceanMonumentDoubleYRoom` (`minecraft:omdyr`).
    DoubleY,
    /// `OceanMonumentDoubleYZRoom` (`minecraft:omdyzr`).
    DoubleYZ,
    /// `OceanMonumentDoubleZRoom` (`minecraft:omdzr`).
    DoubleZ,
    /// `OceanMonumentSimpleRoom` (`minecraft:omsimple`).
    Simple { main_design: i32 },
    /// `OceanMonumentSimpleTopRoom` (`minecraft:omsimplet`).
    SimpleTop,
    /// `OceanMonumentWingRoom` (`minecraft:omwr`).
    Wing { main_design: i32 },
    /// `OceanMonumentPenthouse` (`minecraft:ompenthouse`).
    Penthouse,
}

impl RoomKind {
    /// The `StructurePieceType` id.
    fn id(self) -> &'static str {
        match self {
            Self::Entry => names::worldgen::structure_piece::OMENTRY,
            Self::Core => names::worldgen::structure_piece::OMCR,
            Self::DoubleX => names::worldgen::structure_piece::OMDXR,
            Self::DoubleXY => names::worldgen::structure_piece::OMDXYR,
            Self::DoubleY => names::worldgen::structure_piece::OMDYR,
            Self::DoubleYZ => names::worldgen::structure_piece::OMDYZR,
            Self::DoubleZ => names::worldgen::structure_piece::OMDZR,
            Self::Simple { .. } => names::worldgen::structure_piece::OMSIMPLE,
            Self::SimpleTop => names::worldgen::structure_piece::OMSIMPLET,
            Self::Wing { .. } => names::worldgen::structure_piece::OMWR,
            Self::Penthouse => names::worldgen::structure_piece::OMPENTHOUSE,
        }
    }

    /// The room's size in grid cells (`roomWidth`, `roomHeight`, `roomDepth`).
    fn size(self) -> (i32, i32, i32) {
        match self {
            Self::Core => (2, 2, 2),
            Self::DoubleX => (2, 1, 1),
            Self::DoubleXY => (2, 2, 1),
            Self::DoubleY => (1, 2, 1),
            Self::DoubleYZ => (1, 2, 2),
            Self::DoubleZ => (1, 1, 2),
            _ => (1, 1, 1),
        }
    }
}

/// An `OceanMonumentPiece` below the building: a room of the graph, a wing or the penthouse.
#[derive(Clone, Debug)]
pub struct MonumentRoom {
    base: PieceBase,
    pub kind: RoomKind,
    /// The room graph (shared by the building's rooms).
    rooms: Arc<[RoomDefinition]>,
    /// `roomDefinition`: the room's index in `rooms` (unused by wings and the penthouse).
    room: usize,
}

impl MonumentRoom {
    /// `new OceanMonumentPiece(type, 1, orientation, roomDefinition, width, height, depth)`.
    fn new(
        kind: RoomKind,
        orientation: Direction,
        rooms: &Arc<[RoomDefinition]>,
        room: usize,
    ) -> Self {
        // `makeBoundingBox(orientation, roomDefinition, roomWidth, roomHeight, roomDepth)`.
        let index = rooms[room].index;
        let (room_x, room_z, room_y) = (index % 5, index / 5 % 5, index / 25);
        let (width, height, depth) = kind.size();
        let mut bounding_box =
            make_bounding_box(0, 0, 0, orientation, width * 8, height * 4, depth * 8);
        match orientation {
            Direction::North => {
                bounding_box.translate(room_x * 8, room_y * 4, -(room_z + depth) * 8 + 1);
            }
            Direction::South => bounding_box.translate(room_x * 8, room_y * 4, room_z * 8),
            Direction::West => {
                bounding_box.translate(-(room_z + depth) * 8 + 1, room_y * 4, room_x * 8);
            }
            _ => bounding_box.translate(room_z * 8, room_y * 4, room_x * 8),
        }
        let mut base = PieceBase::new(kind.id(), 1, bounding_box);
        base.set_orientation(Some(orientation));
        Self {
            base,
            kind,
            rooms: Arc::clone(rooms),
            room,
        }
    }

    /// `new OceanMonumentPiece(type, orientation, 1, boundingBox)`: a wing or the penthouse.
    fn boxed(
        kind: RoomKind,
        orientation: Direction,
        bounding_box: BoundingBox,
        rooms: &Arc<[RoomDefinition]>,
    ) -> Self {
        let mut base = PieceBase::new(kind.id(), 1, bounding_box);
        base.set_orientation(Some(orientation));
        Self {
            base,
            kind,
            rooms: Arc::clone(rooms),
            room: 0,
        }
    }

    /// `generateDefaultFloor(level, chunkBB, xOff, zOff, downOpening)`.
    fn generate_default_floor(
        &self,
        level: &mut WorldGenRegion<'_>,
        chunk_bb: &BoundingBox,
        x_off: i32,
        z_off: i32,
        down_opening: bool,
    ) {
        let (gray, light) = (base_gray(), base_light());
        if down_opening {
            self.generate_box(
                level,
                chunk_bb,
                x_off,
                0,
                z_off,
                x_off + 2,
                0,
                z_off + 8 - 1,
                gray,
                gray,
                false,
            );
            self.generate_box(
                level,
                chunk_bb,
                x_off + 5,
                0,
                z_off,
                x_off + 8 - 1,
                0,
                z_off + 8 - 1,
                gray,
                gray,
                false,
            );
            self.generate_box(
                level,
                chunk_bb,
                x_off + 3,
                0,
                z_off,
                x_off + 4,
                0,
                z_off + 2,
                gray,
                gray,
                false,
            );
            self.generate_box(
                level,
                chunk_bb,
                x_off + 3,
                0,
                z_off + 5,
                x_off + 4,
                0,
                z_off + 8 - 1,
                gray,
                gray,
                false,
            );
            self.generate_box(
                level,
                chunk_bb,
                x_off + 3,
                0,
                z_off + 2,
                x_off + 4,
                0,
                z_off + 2,
                light,
                light,
                false,
            );
            self.generate_box(
                level,
                chunk_bb,
                x_off + 3,
                0,
                z_off + 5,
                x_off + 4,
                0,
                z_off + 5,
                light,
                light,
                false,
            );
            self.generate_box(
                level,
                chunk_bb,
                x_off + 2,
                0,
                z_off + 3,
                x_off + 2,
                0,
                z_off + 4,
                light,
                light,
                false,
            );
            self.generate_box(
                level,
                chunk_bb,
                x_off + 5,
                0,
                z_off + 3,
                x_off + 5,
                0,
                z_off + 4,
                light,
                light,
                false,
            );
        } else {
            self.generate_box(
                level,
                chunk_bb,
                x_off,
                0,
                z_off,
                x_off + 8 - 1,
                0,
                z_off + 8 - 1,
                gray,
                gray,
                false,
            );
        }
    }

    /// `spawnElder(level, chunkBB, x, y, z)`: an elder guardian at the bottom centre of the
    /// block (`finalizeSpawn` draws from the level's random).
    fn spawn_elder(
        &self,
        level: &mut WorldGenRegion<'_>,
        chunk_bb: &BoundingBox,
        x: i32,
        y: i32,
        z: i32,
    ) {
        let pos = self.world_pos(x, y, z);
        if chunk_bb.is_inside(pos) {
            mob_finalize_spawn(level.random());
            level.add_fresh_entity(entity_tag(
                names::entity_type::ELDER_GUARDIAN,
                f64::from(pos.x) + 0.5,
                f64::from(pos.y),
                f64::from(pos.z) + 0.5,
            ));
        }
    }

    /// `OceanMonumentCoreRoom.postProcess`.
    fn core_room(&self, ctx: &mut PieceContext<'_, '_>, chunk_bb: &BoundingBox) {
        let (gray, light, black, lamp) = (base_gray(), base_light(), base_black(), lamp_block());
        generate_box_on_fill_only(self, ctx.level, chunk_bb, 1, 8, 0, 14, 8, 14, gray);
        let mut block = light;
        self.generate_box(ctx.level, chunk_bb, 0, 7, 0, 0, 7, 15, block, block, false);
        self.generate_box(
            ctx.level, chunk_bb, 15, 7, 0, 15, 7, 15, block, block, false,
        );
        self.generate_box(ctx.level, chunk_bb, 1, 7, 0, 15, 7, 0, block, block, false);
        self.generate_box(
            ctx.level, chunk_bb, 1, 7, 15, 14, 7, 15, block, block, false,
        );

        for yx in 1..=6 {
            block = light;
            if yx == 2 || yx == 6 {
                block = gray;
            }

            for x in (0..=15).step_by(15) {
                self.generate_box(ctx.level, chunk_bb, x, yx, 0, x, yx, 1, block, block, false);
                self.generate_box(ctx.level, chunk_bb, x, yx, 6, x, yx, 9, block, block, false);
                self.generate_box(
                    ctx.level, chunk_bb, x, yx, 14, x, yx, 15, block, block, false,
                );
            }

            self.generate_box(ctx.level, chunk_bb, 1, yx, 0, 1, yx, 0, block, block, false);
            self.generate_box(ctx.level, chunk_bb, 6, yx, 0, 9, yx, 0, block, block, false);
            self.generate_box(
                ctx.level, chunk_bb, 14, yx, 0, 14, yx, 0, block, block, false,
            );
            self.generate_box(
                ctx.level, chunk_bb, 1, yx, 15, 14, yx, 15, block, block, false,
            );
        }

        self.generate_box(ctx.level, chunk_bb, 6, 3, 6, 9, 6, 9, black, black, false);
        self.generate_box(
            ctx.level,
            chunk_bb,
            7,
            4,
            7,
            8,
            5,
            8,
            ids::GOLD_BLOCK.default_state(),
            ids::GOLD_BLOCK.default_state(),
            false,
        );

        for yx in (3..=6).step_by(3) {
            for x in (6..=9).step_by(3) {
                self.place_block(ctx.level, lamp, x, yx, 6, chunk_bb);
                self.place_block(ctx.level, lamp, x, yx, 9, chunk_bb);
            }
        }

        self.generate_box(ctx.level, chunk_bb, 5, 1, 6, 5, 2, 6, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 1, 9, 5, 2, 9, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 10, 1, 6, 10, 2, 6, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 10, 1, 9, 10, 2, 9, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 6, 1, 5, 6, 2, 5, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 9, 1, 5, 9, 2, 5, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 6, 1, 10, 6, 2, 10, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 9, 1, 10, 9, 2, 10, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 2, 5, 5, 6, 5, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 2, 10, 5, 6, 10, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 10, 2, 5, 10, 6, 5, light, light, false);
        self.generate_box(
            ctx.level, chunk_bb, 10, 2, 10, 10, 6, 10, light, light, false,
        );
        self.generate_box(ctx.level, chunk_bb, 5, 7, 1, 5, 7, 6, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 10, 7, 1, 10, 7, 6, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 7, 9, 5, 7, 14, light, light, false);
        self.generate_box(
            ctx.level, chunk_bb, 10, 7, 9, 10, 7, 14, light, light, false,
        );
        self.generate_box(ctx.level, chunk_bb, 1, 7, 5, 6, 7, 5, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 7, 10, 6, 7, 10, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 9, 7, 5, 14, 7, 5, light, light, false);
        self.generate_box(
            ctx.level, chunk_bb, 9, 7, 10, 14, 7, 10, light, light, false,
        );
        self.generate_box(ctx.level, chunk_bb, 2, 1, 2, 2, 1, 3, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 3, 1, 2, 3, 1, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 13, 1, 2, 13, 1, 3, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 12, 1, 2, 12, 1, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 2, 1, 12, 2, 1, 13, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 3, 1, 13, 3, 1, 13, light, light, false);
        self.generate_box(
            ctx.level, chunk_bb, 13, 1, 12, 13, 1, 13, light, light, false,
        );
        self.generate_box(
            ctx.level, chunk_bb, 12, 1, 13, 12, 1, 13, light, light, false,
        );
    }
}

impl StructurePiece for MonumentRoom {
    fn base(&self) -> &PieceBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut PieceBase {
        &mut self.base
    }

    /// `OceanMonumentPiece.addAdditionalSaveData`: writes nothing.
    fn additional_save_data(&self) -> Option<Compound> {
        Some(Compound::new())
    }

    fn post_process(
        &mut self,
        ctx: &mut PieceContext<'_, '_>,
        chunk_bb: &mut BoundingBox,
        _chunk_pos: ChunkPos,
        _reference: BlockPos,
    ) {
        let chunk_bb: &BoundingBox = chunk_bb;
        match self.kind {
            RoomKind::Entry => self.entry_room(ctx, chunk_bb),
            RoomKind::Core => self.core_room(ctx, chunk_bb),
            RoomKind::DoubleX => self.double_x_room(ctx, chunk_bb),
            RoomKind::DoubleXY => self.double_xy_room(ctx, chunk_bb),
            RoomKind::DoubleY => self.double_y_room(ctx, chunk_bb),
            RoomKind::DoubleYZ => self.double_yz_room(ctx, chunk_bb),
            RoomKind::DoubleZ => self.double_z_room(ctx, chunk_bb),
            RoomKind::Simple { main_design } => self.simple_room(ctx, chunk_bb, main_design),
            RoomKind::SimpleTop => self.simple_top_room(ctx, chunk_bb),
            RoomKind::Wing { main_design } => self.wing_room(ctx, chunk_bb, main_design),
            RoomKind::Penthouse => self.penthouse(ctx, chunk_bb),
        }
    }
}

/// `OceanMonumentPiece.generateWaterBox(level, chunkBB, x0, y0, z0, x1, y1, z1)`: water below
/// the sea level and air above it, keeping water and ice.
#[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
fn generate_water_box(
    piece: &dyn StructurePiece,
    level: &mut WorldGenRegion<'_>,
    chunk_bb: &BoundingBox,
    x0: i32,
    y0: i32,
    z0: i32,
    x1: i32,
    y1: i32,
    z1: i32,
) {
    let fill = fill_block();
    for y in y0..=y1 {
        for x in x0..=x1 {
            for z in z0..=z1 {
                let block = piece.get_block(level, x, y, z, chunk_bb);
                // `FILL_KEEP`.
                if matches!(
                    block.block(),
                    ids::ICE | ids::PACKED_ICE | ids::BLUE_ICE | ids::WATER
                ) {
                    continue;
                }
                if piece.base().world_y(y) >= level.sea_level() && block != fill {
                    piece.place_block(level, BlockState::AIR, x, y, z, chunk_bb);
                } else {
                    piece.place_block(level, fill, x, y, z, chunk_bb);
                }
            }
        }
    }
}

/// `OceanMonumentPiece.generateBoxOnFillOnly(level, chunkBB, x0, y0, z0, x1, y1, z1,
/// targetBlock)`: replaces only water.
#[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
fn generate_box_on_fill_only(
    piece: &dyn StructurePiece,
    level: &mut WorldGenRegion<'_>,
    chunk_bb: &BoundingBox,
    x0: i32,
    y0: i32,
    z0: i32,
    x1: i32,
    y1: i32,
    z1: i32,
    target: BlockState,
) {
    let fill = fill_block();
    for y in y0..=y1 {
        for x in x0..=x1 {
            for z in z0..=z1 {
                if piece.get_block(level, x, y, z, chunk_bb) == fill {
                    piece.place_block(level, target, x, y, z, chunk_bb);
                }
            }
        }
    }
}

/// `OceanMonumentPiece.chunkIntersects(chunkBB, x0, z0, x1, z1)`.
fn chunk_intersects(
    base: &PieceBase,
    chunk_bb: &BoundingBox,
    x0: i32,
    z0: i32,
    x1: i32,
    z1: i32,
) -> bool {
    let wx0 = base.world_x(x0, z0);
    let wz0 = base.world_z(x0, z0);
    let wx1 = base.world_x(x1, z1);
    let wz1 = base.world_z(x1, z1);
    chunk_bb.intersects_xz(wx0.min(wx1), wz0.min(wz1), wx0.max(wx1), wz0.max(wz1))
}

/// The random draws of `Mob.finalizeSpawn` (from the level's random) for a mob spawned by a
/// structure: the follow range bonus (`triangle(0, 0.11485)`) and the left-handedness roll.
pub(crate) fn mob_finalize_spawn<R: RandomSource + ?Sized>(random: &mut R) {
    random.triangle(0.0, 0.114_850_000_000_000_01);
    random.next_float();
}
