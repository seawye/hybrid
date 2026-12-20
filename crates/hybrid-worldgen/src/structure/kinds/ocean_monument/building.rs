//! The monument building: wings, entrance, roof and walls.

use super::{
    Fitter, MonumentRoom, RoomDefinition, RoomKind, base_black, base_gray, base_light,
    chunk_intersects, generate_room_graph, generate_water_box, lamp_block,
};
use crate::feature::WorldGenRegion;
use crate::structure::piece::PieceContext;
use crate::structure::{PieceBase, StructurePiece, make_bounding_box};
use crate::template::BoundingBox;
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, ChunkPos, Direction};
use hybrid_data::names;
use hybrid_nbt::Compound;
use std::sync::Arc;

/// `OceanMonumentPieces.MonumentBuilding` (`minecraft:omb`).
#[derive(Clone, Debug)]
pub struct MonumentBuilding {
    base: PieceBase,
    /// `childPieces`: the rooms, wings and penthouse, placed by the building.
    pub children: Vec<MonumentRoom>,
}

impl MonumentBuilding {
    /// `new MonumentBuilding(random, west, north, direction)`.
    pub fn new<R: RandomSource>(
        random: &mut R,
        west: i32,
        north: i32,
        direction: Direction,
    ) -> Self {
        let mut base = PieceBase::new(
            names::worldgen::structure_piece::OMB,
            0,
            make_bounding_box(west, 39, north, direction, 58, 23, 58),
        );
        base.set_orientation(Some(direction));
        let graph = generate_room_graph(random);
        let mut claimed: Vec<bool> = graph.rooms.iter().map(|r| r.claimed).collect();
        let rooms: Arc<[RoomDefinition]> = graph.rooms.into();
        claimed[graph.source] = true;
        let mut children = vec![
            MonumentRoom::new(RoomKind::Entry, direction, &rooms, graph.source),
            MonumentRoom::new(RoomKind::Core, direction, &rooms, graph.core),
        ];
        for &id in &graph.order {
            if claimed[id] || rooms[id].is_special() {
                continue;
            }
            if let Some(fitter) = Fitter::ALL
                .into_iter()
                .find(|fitter| fitter.fits(&rooms, &claimed, id))
            {
                children.push(fitter.create(&rooms, &mut claimed, id, direction, random));
            }
        }
        let offset = base.world_pos(9, 0, 22);
        for child in &mut children {
            child
                .base
                .bounding_box
                .translate(offset.x, offset.y, offset.z);
        }
        let left_wing =
            BoundingBox::from_corners(base.world_pos(1, 1, 1), base.world_pos(23, 8, 21));
        let right_wing =
            BoundingBox::from_corners(base.world_pos(34, 1, 1), base.world_pos(56, 8, 21));
        let penthouse =
            BoundingBox::from_corners(base.world_pos(22, 13, 22), base.world_pos(35, 17, 35));
        let wing_random = random.next_int();
        children.push(MonumentRoom::boxed(
            RoomKind::Wing {
                main_design: wing_random & 1,
            },
            direction,
            left_wing,
            &rooms,
        ));
        children.push(MonumentRoom::boxed(
            RoomKind::Wing {
                main_design: wing_random.wrapping_add(1) & 1,
            },
            direction,
            right_wing,
            &rooms,
        ));
        children.push(MonumentRoom::boxed(
            RoomKind::Penthouse,
            direction,
            penthouse,
            &rooms,
        ));
        Self { base, children }
    }

    /// `chunkIntersects(chunkBB, x0, z0, x1, z1)`.
    fn chunk_intersects(&self, chunk_bb: &BoundingBox, x0: i32, z0: i32, x1: i32, z1: i32) -> bool {
        chunk_intersects(&self.base, chunk_bb, x0, z0, x1, z1)
    }

    /// `generateWing(isFlipped, xoff, level, random, chunkBB)`.
    fn generate_wing(
        &self,
        is_flipped: bool,
        xoff: i32,
        level: &mut WorldGenRegion<'_>,
        chunk_bb: &BoundingBox,
    ) {
        let (gray, light) = (base_gray(), base_light());
        if self.chunk_intersects(chunk_bb, xoff, 0, xoff + 23, 20) {
            self.generate_box(
                level,
                chunk_bb,
                xoff,
                0,
                0,
                xoff + 24,
                0,
                20,
                gray,
                gray,
                false,
            );
            generate_water_box(self, level, chunk_bb, xoff, 1, 0, xoff + 24, 10, 20);

            for i in 0..4 {
                self.generate_box(
                    level,
                    chunk_bb,
                    xoff + i,
                    i + 1,
                    i,
                    xoff + i,
                    i + 1,
                    20,
                    light,
                    light,
                    false,
                );
                self.generate_box(
                    level,
                    chunk_bb,
                    xoff + i + 7,
                    i + 5,
                    i + 7,
                    xoff + i + 7,
                    i + 5,
                    20,
                    light,
                    light,
                    false,
                );
                self.generate_box(
                    level,
                    chunk_bb,
                    xoff + 17 - i,
                    i + 5,
                    i + 7,
                    xoff + 17 - i,
                    i + 5,
                    20,
                    light,
                    light,
                    false,
                );
                self.generate_box(
                    level,
                    chunk_bb,
                    xoff + 24 - i,
                    i + 1,
                    i,
                    xoff + 24 - i,
                    i + 1,
                    20,
                    light,
                    light,
                    false,
                );
                self.generate_box(
                    level,
                    chunk_bb,
                    xoff + i + 1,
                    i + 1,
                    i,
                    xoff + 23 - i,
                    i + 1,
                    i,
                    light,
                    light,
                    false,
                );
                self.generate_box(
                    level,
                    chunk_bb,
                    xoff + i + 8,
                    i + 5,
                    i + 7,
                    xoff + 16 - i,
                    i + 5,
                    i + 7,
                    light,
                    light,
                    false,
                );
            }

            self.generate_wing_interior(is_flipped, xoff, level, chunk_bb);
        }
    }

    /// `generateWing`, second half: the inner floors, the lamps and the central pillar.
    fn generate_wing_interior(
        &self,
        is_flipped: bool,
        xoff: i32,
        level: &mut WorldGenRegion<'_>,
        chunk_bb: &BoundingBox,
    ) {
        let (gray, light) = (base_gray(), base_light());
        self.generate_box(
            level,
            chunk_bb,
            xoff + 4,
            4,
            4,
            xoff + 6,
            4,
            20,
            gray,
            gray,
            false,
        );
        self.generate_box(
            level,
            chunk_bb,
            xoff + 7,
            4,
            4,
            xoff + 17,
            4,
            6,
            gray,
            gray,
            false,
        );
        self.generate_box(
            level,
            chunk_bb,
            xoff + 18,
            4,
            4,
            xoff + 20,
            4,
            20,
            gray,
            gray,
            false,
        );
        self.generate_box(
            level,
            chunk_bb,
            xoff + 11,
            8,
            11,
            xoff + 13,
            8,
            20,
            gray,
            gray,
            false,
        );
        self.place_block(level, light, xoff + 12, 9, 12, chunk_bb);
        self.place_block(level, light, xoff + 12, 9, 15, chunk_bb);
        self.place_block(level, light, xoff + 12, 9, 18, chunk_bb);
        let left_pos = xoff + if is_flipped { 19 } else { 5 };
        let right_pos = xoff + if is_flipped { 5 } else { 19 };

        for z in (5..=20).rev().step_by(3) {
            self.place_block(level, light, left_pos, 5, z, chunk_bb);
        }

        for z in (7..=19).rev().step_by(3) {
            self.place_block(level, light, right_pos, 5, z, chunk_bb);
        }

        for i in 0..4 {
            let pos = if is_flipped {
                xoff + 24 - (17 - i * 3)
            } else {
                xoff + 17 - i * 3
            };
            self.place_block(level, light, pos, 5, 5, chunk_bb);
        }

        self.place_block(level, light, right_pos, 5, 5, chunk_bb);
        self.generate_box(
            level,
            chunk_bb,
            xoff + 11,
            1,
            12,
            xoff + 13,
            7,
            12,
            gray,
            gray,
            false,
        );
        self.generate_box(
            level,
            chunk_bb,
            xoff + 12,
            1,
            11,
            xoff + 12,
            7,
            13,
            gray,
            gray,
            false,
        );
    }

    /// `generateEntranceArchs(level, random, chunkBB)`.
    fn generate_entrance_archs(&self, level: &mut WorldGenRegion<'_>, chunk_bb: &BoundingBox) {
        let (gray, light, lamp) = (base_gray(), base_light(), lamp_block());
        if self.chunk_intersects(chunk_bb, 22, 5, 35, 17) {
            generate_water_box(self, level, chunk_bb, 25, 0, 0, 32, 8, 20);

            for i in 0..4 {
                self.generate_box(
                    level,
                    chunk_bb,
                    24,
                    2,
                    5 + i * 4,
                    24,
                    4,
                    5 + i * 4,
                    light,
                    light,
                    false,
                );
                self.generate_box(
                    level,
                    chunk_bb,
                    22,
                    4,
                    5 + i * 4,
                    23,
                    4,
                    5 + i * 4,
                    light,
                    light,
                    false,
                );
                self.place_block(level, light, 25, 5, 5 + i * 4, chunk_bb);
                self.place_block(level, light, 26, 6, 5 + i * 4, chunk_bb);
                self.place_block(level, lamp, 26, 5, 5 + i * 4, chunk_bb);
                self.generate_box(
                    level,
                    chunk_bb,
                    33,
                    2,
                    5 + i * 4,
                    33,
                    4,
                    5 + i * 4,
                    light,
                    light,
                    false,
                );
                self.generate_box(
                    level,
                    chunk_bb,
                    34,
                    4,
                    5 + i * 4,
                    35,
                    4,
                    5 + i * 4,
                    light,
                    light,
                    false,
                );
                self.place_block(level, light, 32, 5, 5 + i * 4, chunk_bb);
                self.place_block(level, light, 31, 6, 5 + i * 4, chunk_bb);
                self.place_block(level, lamp, 31, 5, 5 + i * 4, chunk_bb);
                self.generate_box(
                    level,
                    chunk_bb,
                    27,
                    6,
                    5 + i * 4,
                    30,
                    6,
                    5 + i * 4,
                    gray,
                    gray,
                    false,
                );
            }
        }
    }

    /// `generateEntranceWall(level, random, chunkBB)`.
    fn generate_entrance_wall(&self, level: &mut WorldGenRegion<'_>, chunk_bb: &BoundingBox) {
        let (gray, light, black) = (base_gray(), base_light(), base_black());
        if self.chunk_intersects(chunk_bb, 15, 20, 42, 21) {
            self.generate_box(level, chunk_bb, 15, 0, 21, 42, 0, 21, gray, gray, false);
            generate_water_box(self, level, chunk_bb, 26, 1, 21, 31, 3, 21);
            self.generate_box(level, chunk_bb, 21, 12, 21, 36, 12, 21, gray, gray, false);
            self.generate_box(level, chunk_bb, 17, 11, 21, 40, 11, 21, gray, gray, false);
            self.generate_box(level, chunk_bb, 16, 10, 21, 41, 10, 21, gray, gray, false);
            self.generate_box(level, chunk_bb, 15, 7, 21, 42, 9, 21, gray, gray, false);
            self.generate_box(level, chunk_bb, 16, 6, 21, 41, 6, 21, gray, gray, false);
            self.generate_box(level, chunk_bb, 17, 5, 21, 40, 5, 21, gray, gray, false);
            self.generate_box(level, chunk_bb, 21, 4, 21, 36, 4, 21, gray, gray, false);
            self.generate_box(level, chunk_bb, 22, 3, 21, 26, 3, 21, gray, gray, false);
            self.generate_box(level, chunk_bb, 31, 3, 21, 35, 3, 21, gray, gray, false);
            self.generate_box(level, chunk_bb, 23, 2, 21, 25, 2, 21, gray, gray, false);
            self.generate_box(level, chunk_bb, 32, 2, 21, 34, 2, 21, gray, gray, false);
            self.generate_box(level, chunk_bb, 28, 4, 20, 29, 4, 21, light, light, false);
            self.place_block(level, light, 27, 3, 21, chunk_bb);
            self.place_block(level, light, 30, 3, 21, chunk_bb);
            self.place_block(level, light, 26, 2, 21, chunk_bb);
            self.place_block(level, light, 31, 2, 21, chunk_bb);
            self.place_block(level, light, 25, 1, 21, chunk_bb);
            self.place_block(level, light, 32, 1, 21, chunk_bb);

            for i in 0..7 {
                self.place_block(level, black, 28 - i, 6 + i, 21, chunk_bb);
                self.place_block(level, black, 29 + i, 6 + i, 21, chunk_bb);
            }

            for i in 0..4 {
                self.place_block(level, black, 28 - i, 9 + i, 21, chunk_bb);
                self.place_block(level, black, 29 + i, 9 + i, 21, chunk_bb);
            }

            self.place_block(level, black, 28, 12, 21, chunk_bb);
            self.place_block(level, black, 29, 12, 21, chunk_bb);

            for i in 0..3 {
                self.place_block(level, black, 22 - i * 2, 8, 21, chunk_bb);
                self.place_block(level, black, 22 - i * 2, 9, 21, chunk_bb);
                self.place_block(level, black, 35 + i * 2, 8, 21, chunk_bb);
                self.place_block(level, black, 35 + i * 2, 9, 21, chunk_bb);
            }

            generate_water_box(self, level, chunk_bb, 15, 13, 21, 42, 15, 21);
            generate_water_box(self, level, chunk_bb, 15, 1, 21, 15, 6, 21);
            generate_water_box(self, level, chunk_bb, 16, 1, 21, 16, 5, 21);
            generate_water_box(self, level, chunk_bb, 17, 1, 21, 20, 4, 21);
            generate_water_box(self, level, chunk_bb, 21, 1, 21, 21, 3, 21);
            generate_water_box(self, level, chunk_bb, 22, 1, 21, 22, 2, 21);
            generate_water_box(self, level, chunk_bb, 23, 1, 21, 24, 1, 21);
            generate_water_box(self, level, chunk_bb, 42, 1, 21, 42, 6, 21);
            generate_water_box(self, level, chunk_bb, 41, 1, 21, 41, 5, 21);
            generate_water_box(self, level, chunk_bb, 37, 1, 21, 40, 4, 21);
            generate_water_box(self, level, chunk_bb, 36, 1, 21, 36, 3, 21);
            generate_water_box(self, level, chunk_bb, 33, 1, 21, 34, 1, 21);
            generate_water_box(self, level, chunk_bb, 35, 1, 21, 35, 2, 21);
        }
    }

    /// `generateRoofPiece(level, random, chunkBB)`.
    fn generate_roof_piece(&self, level: &mut WorldGenRegion<'_>, chunk_bb: &BoundingBox) {
        let (gray, light, lamp) = (base_gray(), base_light(), lamp_block());
        if self.chunk_intersects(chunk_bb, 21, 21, 36, 36) {
            self.generate_box(level, chunk_bb, 21, 0, 22, 36, 0, 36, gray, gray, false);
            generate_water_box(self, level, chunk_bb, 21, 1, 22, 36, 23, 36);

            for i in 0..4 {
                self.generate_box(
                    level,
                    chunk_bb,
                    21 + i,
                    13 + i,
                    21 + i,
                    36 - i,
                    13 + i,
                    21 + i,
                    light,
                    light,
                    false,
                );
                self.generate_box(
                    level,
                    chunk_bb,
                    21 + i,
                    13 + i,
                    36 - i,
                    36 - i,
                    13 + i,
                    36 - i,
                    light,
                    light,
                    false,
                );
                self.generate_box(
                    level,
                    chunk_bb,
                    21 + i,
                    13 + i,
                    22 + i,
                    21 + i,
                    13 + i,
                    35 - i,
                    light,
                    light,
                    false,
                );
                self.generate_box(
                    level,
                    chunk_bb,
                    36 - i,
                    13 + i,
                    22 + i,
                    36 - i,
                    13 + i,
                    35 - i,
                    light,
                    light,
                    false,
                );
            }

            self.generate_box(level, chunk_bb, 25, 16, 25, 32, 16, 32, gray, gray, false);
            self.generate_box(level, chunk_bb, 25, 17, 25, 25, 19, 25, light, light, false);
            self.generate_box(level, chunk_bb, 32, 17, 25, 32, 19, 25, light, light, false);
            self.generate_box(level, chunk_bb, 25, 17, 32, 25, 19, 32, light, light, false);
            self.generate_box(level, chunk_bb, 32, 17, 32, 32, 19, 32, light, light, false);
            self.place_block(level, light, 26, 20, 26, chunk_bb);
            self.place_block(level, light, 27, 21, 27, chunk_bb);
            self.place_block(level, lamp, 27, 20, 27, chunk_bb);
            self.place_block(level, light, 26, 20, 31, chunk_bb);
            self.place_block(level, light, 27, 21, 30, chunk_bb);
            self.place_block(level, lamp, 27, 20, 30, chunk_bb);
            self.place_block(level, light, 31, 20, 31, chunk_bb);
            self.place_block(level, light, 30, 21, 30, chunk_bb);
            self.place_block(level, lamp, 30, 20, 30, chunk_bb);
            self.place_block(level, light, 31, 20, 26, chunk_bb);
            self.place_block(level, light, 30, 21, 27, chunk_bb);
            self.place_block(level, lamp, 30, 20, 27, chunk_bb);
            self.generate_box(level, chunk_bb, 28, 21, 27, 29, 21, 27, gray, gray, false);
            self.generate_box(level, chunk_bb, 27, 21, 28, 27, 21, 29, gray, gray, false);
            self.generate_box(level, chunk_bb, 28, 21, 30, 29, 21, 30, gray, gray, false);
            self.generate_box(level, chunk_bb, 30, 21, 28, 30, 21, 29, gray, gray, false);
        }
    }

    /// `generateLowerWall(level, random, chunkBB)`.
    fn generate_lower_wall(&self, level: &mut WorldGenRegion<'_>, chunk_bb: &BoundingBox) {
        let (gray, light) = (base_gray(), base_light());
        if self.chunk_intersects(chunk_bb, 0, 21, 6, 58) {
            self.generate_box(level, chunk_bb, 0, 0, 21, 6, 0, 57, gray, gray, false);
            generate_water_box(self, level, chunk_bb, 0, 1, 21, 6, 7, 57);
            self.generate_box(level, chunk_bb, 4, 4, 21, 6, 4, 53, gray, gray, false);

            for i in 0..4 {
                self.generate_box(
                    level,
                    chunk_bb,
                    i,
                    i + 1,
                    21,
                    i,
                    i + 1,
                    57 - i,
                    light,
                    light,
                    false,
                );
            }

            for z in (23..53).step_by(3) {
                self.place_block(level, light, 5, 5, z, chunk_bb);
            }

            self.place_block(level, light, 5, 5, 52, chunk_bb);

            for i in 0..4 {
                self.generate_box(
                    level,
                    chunk_bb,
                    i,
                    i + 1,
                    21,
                    i,
                    i + 1,
                    57 - i,
                    light,
                    light,
                    false,
                );
            }

            self.generate_box(level, chunk_bb, 4, 1, 52, 6, 3, 52, gray, gray, false);
            self.generate_box(level, chunk_bb, 5, 1, 51, 5, 3, 53, gray, gray, false);
        }

        if self.chunk_intersects(chunk_bb, 51, 21, 58, 58) {
            self.generate_box(level, chunk_bb, 51, 0, 21, 57, 0, 57, gray, gray, false);
            generate_water_box(self, level, chunk_bb, 51, 1, 21, 57, 7, 57);
            self.generate_box(level, chunk_bb, 51, 4, 21, 53, 4, 53, gray, gray, false);

            for i in 0..4 {
                self.generate_box(
                    level,
                    chunk_bb,
                    57 - i,
                    i + 1,
                    21,
                    57 - i,
                    i + 1,
                    57 - i,
                    light,
                    light,
                    false,
                );
            }

            for z in (23..53).step_by(3) {
                self.place_block(level, light, 52, 5, z, chunk_bb);
            }

            self.place_block(level, light, 52, 5, 52, chunk_bb);
            self.generate_box(level, chunk_bb, 51, 1, 52, 53, 3, 52, gray, gray, false);
            self.generate_box(level, chunk_bb, 52, 1, 51, 52, 3, 53, gray, gray, false);
        }

        if self.chunk_intersects(chunk_bb, 0, 51, 57, 57) {
            self.generate_box(level, chunk_bb, 7, 0, 51, 50, 0, 57, gray, gray, false);
            generate_water_box(self, level, chunk_bb, 7, 1, 51, 50, 10, 57);

            for i in 0..4 {
                self.generate_box(
                    level,
                    chunk_bb,
                    i + 1,
                    i + 1,
                    57 - i,
                    56 - i,
                    i + 1,
                    57 - i,
                    light,
                    light,
                    false,
                );
            }
        }
    }

    /// `generateMiddleWall(level, random, chunkBB)`.
    fn generate_middle_wall(&self, level: &mut WorldGenRegion<'_>, chunk_bb: &BoundingBox) {
        let (gray, light) = (base_gray(), base_light());
        if self.chunk_intersects(chunk_bb, 7, 21, 13, 50) {
            self.generate_box(level, chunk_bb, 7, 0, 21, 13, 0, 50, gray, gray, false);
            generate_water_box(self, level, chunk_bb, 7, 1, 21, 13, 10, 50);
            self.generate_box(level, chunk_bb, 11, 8, 21, 13, 8, 53, gray, gray, false);

            for i in 0..4 {
                self.generate_box(
                    level,
                    chunk_bb,
                    i + 7,
                    i + 5,
                    21,
                    i + 7,
                    i + 5,
                    54,
                    light,
                    light,
                    false,
                );
            }

            for z in (21..=45).step_by(3) {
                self.place_block(level, light, 12, 9, z, chunk_bb);
            }
        }

        if self.chunk_intersects(chunk_bb, 44, 21, 50, 54) {
            self.generate_box(level, chunk_bb, 44, 0, 21, 50, 0, 50, gray, gray, false);
            generate_water_box(self, level, chunk_bb, 44, 1, 21, 50, 10, 50);
            self.generate_box(level, chunk_bb, 44, 8, 21, 46, 8, 53, gray, gray, false);

            for i in 0..4 {
                self.generate_box(
                    level,
                    chunk_bb,
                    50 - i,
                    i + 5,
                    21,
                    50 - i,
                    i + 5,
                    54,
                    light,
                    light,
                    false,
                );
            }

            for z in (21..=45).step_by(3) {
                self.place_block(level, light, 45, 9, z, chunk_bb);
            }
        }

        if self.chunk_intersects(chunk_bb, 8, 44, 49, 54) {
            self.generate_box(level, chunk_bb, 14, 0, 44, 43, 0, 50, gray, gray, false);
            generate_water_box(self, level, chunk_bb, 14, 1, 44, 43, 10, 50);

            for x in (12..=45).step_by(3) {
                self.place_block(level, light, x, 9, 45, chunk_bb);
                self.place_block(level, light, x, 9, 52, chunk_bb);
                if x == 12 || x == 18 || x == 24 || x == 33 || x == 39 || x == 45 {
                    self.place_block(level, light, x, 9, 47, chunk_bb);
                    self.place_block(level, light, x, 9, 50, chunk_bb);
                    self.place_block(level, light, x, 10, 45, chunk_bb);
                    self.place_block(level, light, x, 10, 46, chunk_bb);
                    self.place_block(level, light, x, 10, 51, chunk_bb);
                    self.place_block(level, light, x, 10, 52, chunk_bb);
                    self.place_block(level, light, x, 11, 47, chunk_bb);
                    self.place_block(level, light, x, 11, 50, chunk_bb);
                    self.place_block(level, light, x, 12, 48, chunk_bb);
                    self.place_block(level, light, x, 12, 49, chunk_bb);
                }
            }

            for i in 0..3 {
                self.generate_box(
                    level,
                    chunk_bb,
                    8 + i,
                    5 + i,
                    54,
                    49 - i,
                    5 + i,
                    54,
                    gray,
                    gray,
                    false,
                );
            }

            self.generate_box(level, chunk_bb, 11, 8, 54, 46, 8, 54, light, light, false);
            self.generate_box(level, chunk_bb, 14, 8, 44, 43, 8, 53, gray, gray, false);
        }
    }

    /// `generateUpperWall(level, random, chunkBB)`.
    fn generate_upper_wall(&self, level: &mut WorldGenRegion<'_>, chunk_bb: &BoundingBox) {
        let (gray, light) = (base_gray(), base_light());
        if self.chunk_intersects(chunk_bb, 14, 21, 20, 43) {
            self.generate_box(level, chunk_bb, 14, 0, 21, 20, 0, 43, gray, gray, false);
            generate_water_box(self, level, chunk_bb, 14, 1, 22, 20, 14, 43);
            self.generate_box(level, chunk_bb, 18, 12, 22, 20, 12, 39, gray, gray, false);
            self.generate_box(level, chunk_bb, 18, 12, 21, 20, 12, 21, light, light, false);

            for i in 0..4 {
                self.generate_box(
                    level,
                    chunk_bb,
                    i + 14,
                    i + 9,
                    21,
                    i + 14,
                    i + 9,
                    43 - i,
                    light,
                    light,
                    false,
                );
            }

            for z in (23..=39).step_by(3) {
                self.place_block(level, light, 19, 13, z, chunk_bb);
            }
        }

        if self.chunk_intersects(chunk_bb, 37, 21, 43, 43) {
            self.generate_box(level, chunk_bb, 37, 0, 21, 43, 0, 43, gray, gray, false);
            generate_water_box(self, level, chunk_bb, 37, 1, 22, 43, 14, 43);
            self.generate_box(level, chunk_bb, 37, 12, 22, 39, 12, 39, gray, gray, false);
            self.generate_box(level, chunk_bb, 37, 12, 21, 39, 12, 21, light, light, false);

            for i in 0..4 {
                self.generate_box(
                    level,
                    chunk_bb,
                    43 - i,
                    i + 9,
                    21,
                    43 - i,
                    i + 9,
                    43 - i,
                    light,
                    light,
                    false,
                );
            }

            for z in (23..=39).step_by(3) {
                self.place_block(level, light, 38, 13, z, chunk_bb);
            }
        }

        if self.chunk_intersects(chunk_bb, 15, 37, 42, 43) {
            self.generate_box(level, chunk_bb, 21, 0, 37, 36, 0, 43, gray, gray, false);
            generate_water_box(self, level, chunk_bb, 21, 1, 37, 36, 14, 43);
            self.generate_box(level, chunk_bb, 21, 12, 37, 36, 12, 39, gray, gray, false);

            for i in 0..4 {
                self.generate_box(
                    level,
                    chunk_bb,
                    15 + i,
                    i + 9,
                    43 - i,
                    42 - i,
                    i + 9,
                    43 - i,
                    light,
                    light,
                    false,
                );
            }

            for x in (21..=36).step_by(3) {
                self.place_block(level, light, x, 13, 38, chunk_bb);
            }
        }
    }
}

impl StructurePiece for MonumentBuilding {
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
        chunk_pos: ChunkPos,
        reference: BlockPos,
    ) {
        let light = base_light();
        {
            let chunk_bb: &BoundingBox = chunk_bb;
            let level = &mut *ctx.level;
            let water_height = level.sea_level().max(64) - self.base.bounding_box.min_y();
            generate_water_box(self, level, chunk_bb, 0, 0, 0, 58, water_height, 58);
            self.generate_wing(false, 0, level, chunk_bb);
            self.generate_wing(true, 33, level, chunk_bb);
            self.generate_entrance_archs(level, chunk_bb);
            self.generate_entrance_wall(level, chunk_bb);
            self.generate_roof_piece(level, chunk_bb);
            self.generate_lower_wall(level, chunk_bb);
            self.generate_middle_wall(level, chunk_bb);
            self.generate_upper_wall(level, chunk_bb);
            for pillar_x in 0..7 {
                let mut pillar_z = 0;
                while pillar_z < 7 {
                    if pillar_z == 0 && pillar_x == 3 {
                        pillar_z = 6;
                    }
                    let bx = pillar_x * 9;
                    let bz = pillar_z * 9;
                    for w in 0..4 {
                        for d in 0..4 {
                            self.place_block(level, light, bx + w, 0, bz + d, chunk_bb);
                            self.fill_column_down(level, light, bx + w, -1, bz + d, chunk_bb);
                        }
                    }
                    if pillar_x != 0 && pillar_x != 6 {
                        pillar_z += 6;
                    } else {
                        pillar_z += 1;
                    }
                }
            }
            for i in 0..5 {
                generate_water_box(
                    self,
                    level,
                    chunk_bb,
                    -1 - i,
                    i * 2,
                    -1 - i,
                    -1 - i,
                    23,
                    58 + i,
                );
                generate_water_box(
                    self,
                    level,
                    chunk_bb,
                    58 + i,
                    i * 2,
                    -1 - i,
                    58 + i,
                    23,
                    58 + i,
                );
                generate_water_box(self, level, chunk_bb, -i, i * 2, -1 - i, 57 + i, 23, -1 - i);
                generate_water_box(self, level, chunk_bb, -i, i * 2, 58 + i, 57 + i, 23, 58 + i);
            }
        }
        for child in &mut self.children {
            if child.bounding_box().intersects(chunk_bb) {
                child.post_process(ctx, chunk_bb, chunk_pos, reference);
            }
        }
    }
}
