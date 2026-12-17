//! The double rooms of the monument.

use super::{
    MonumentRoom, RoomDefinition, base_black, base_gray, base_light, generate_box_on_fill_only,
    generate_water_box, lamp_block,
};
use crate::structure::StructurePiece;
use crate::structure::piece::PieceContext;
use crate::template::BoundingBox;
use hybrid_base::Direction;

impl MonumentRoom {
    /// `OceanMonumentDoubleXRoom.postProcess`.
    pub(super) fn double_x_room(&self, ctx: &mut PieceContext<'_, '_>, chunk_bb: &BoundingBox) {
        let (gray, light, lamp) = (base_gray(), base_light(), lamp_block());
        let rooms = &*self.rooms;
        let room = &rooms[self.room];
        let east = &rooms[room.connection(Direction::East)];
        let west = room;
        if room.index / 25 > 0 {
            self.generate_default_floor(ctx.level, chunk_bb, 8, 0, east.opens(Direction::Down));
            self.generate_default_floor(ctx.level, chunk_bb, 0, 0, west.opens(Direction::Down));
        }

        if !west.connects(Direction::Up) {
            generate_box_on_fill_only(self, ctx.level, chunk_bb, 1, 4, 1, 7, 4, 6, gray);
        }

        if !east.connects(Direction::Up) {
            generate_box_on_fill_only(self, ctx.level, chunk_bb, 8, 4, 1, 14, 4, 6, gray);
        }

        self.generate_box(ctx.level, chunk_bb, 0, 3, 0, 0, 3, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 15, 3, 0, 15, 3, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 3, 0, 15, 3, 0, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 3, 7, 14, 3, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 0, 2, 0, 0, 2, 7, gray, gray, false);
        self.generate_box(ctx.level, chunk_bb, 15, 2, 0, 15, 2, 7, gray, gray, false);
        self.generate_box(ctx.level, chunk_bb, 1, 2, 0, 15, 2, 0, gray, gray, false);
        self.generate_box(ctx.level, chunk_bb, 1, 2, 7, 14, 2, 7, gray, gray, false);
        self.generate_box(ctx.level, chunk_bb, 0, 1, 0, 0, 1, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 15, 1, 0, 15, 1, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 1, 0, 15, 1, 0, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 1, 7, 14, 1, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 1, 0, 10, 1, 4, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 6, 2, 0, 9, 2, 3, gray, gray, false);
        self.generate_box(ctx.level, chunk_bb, 5, 3, 0, 10, 3, 4, light, light, false);
        self.place_block(ctx.level, lamp, 6, 2, 3, chunk_bb);
        self.place_block(ctx.level, lamp, 9, 2, 3, chunk_bb);
        if west.opens(Direction::South) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 1, 0, 4, 2, 0);
        }

        if west.opens(Direction::North) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 1, 7, 4, 2, 7);
        }

        if west.opens(Direction::West) {
            generate_water_box(self, ctx.level, chunk_bb, 0, 1, 3, 0, 2, 4);
        }

        if east.opens(Direction::South) {
            generate_water_box(self, ctx.level, chunk_bb, 11, 1, 0, 12, 2, 0);
        }

        if east.opens(Direction::North) {
            generate_water_box(self, ctx.level, chunk_bb, 11, 1, 7, 12, 2, 7);
        }

        if east.opens(Direction::East) {
            generate_water_box(self, ctx.level, chunk_bb, 15, 1, 3, 15, 2, 4);
        }
    }

    /// `OceanMonumentDoubleXYRoom.postProcess`.
    pub(super) fn double_xy_room(&self, ctx: &mut PieceContext<'_, '_>, chunk_bb: &BoundingBox) {
        let (gray, light, lamp) = (base_gray(), base_light(), lamp_block());
        let rooms = &*self.rooms;
        let room = &rooms[self.room];
        let east = &rooms[room.connection(Direction::East)];
        let west = room;
        let west_up = &rooms[west.connection(Direction::Up)];
        let east_up = &rooms[east.connection(Direction::Up)];
        if room.index / 25 > 0 {
            self.generate_default_floor(ctx.level, chunk_bb, 8, 0, east.opens(Direction::Down));
            self.generate_default_floor(ctx.level, chunk_bb, 0, 0, west.opens(Direction::Down));
        }

        if !west_up.connects(Direction::Up) {
            generate_box_on_fill_only(self, ctx.level, chunk_bb, 1, 8, 1, 7, 8, 6, gray);
        }

        if !east_up.connects(Direction::Up) {
            generate_box_on_fill_only(self, ctx.level, chunk_bb, 8, 8, 1, 14, 8, 6, gray);
        }

        for y in 1..=7 {
            let mut block = light;
            if y == 2 || y == 6 {
                block = gray;
            }

            self.generate_box(ctx.level, chunk_bb, 0, y, 0, 0, y, 7, block, block, false);
            self.generate_box(ctx.level, chunk_bb, 15, y, 0, 15, y, 7, block, block, false);
            self.generate_box(ctx.level, chunk_bb, 1, y, 0, 15, y, 0, block, block, false);
            self.generate_box(ctx.level, chunk_bb, 1, y, 7, 14, y, 7, block, block, false);
        }

        self.generate_box(ctx.level, chunk_bb, 2, 1, 3, 2, 7, 4, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 3, 1, 2, 4, 7, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 3, 1, 5, 4, 7, 5, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 13, 1, 3, 13, 7, 4, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 11, 1, 2, 12, 7, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 11, 1, 5, 12, 7, 5, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 1, 3, 5, 3, 4, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 10, 1, 3, 10, 3, 4, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 7, 2, 10, 7, 5, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 5, 2, 5, 7, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 10, 5, 2, 10, 7, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 5, 5, 5, 7, 5, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 10, 5, 5, 10, 7, 5, light, light, false);
        self.place_block(ctx.level, light, 6, 6, 2, chunk_bb);
        self.place_block(ctx.level, light, 9, 6, 2, chunk_bb);
        self.place_block(ctx.level, light, 6, 6, 5, chunk_bb);
        self.place_block(ctx.level, light, 9, 6, 5, chunk_bb);
        self.generate_box(ctx.level, chunk_bb, 5, 4, 3, 6, 4, 4, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 9, 4, 3, 10, 4, 4, light, light, false);
        self.place_block(ctx.level, lamp, 5, 4, 2, chunk_bb);
        self.place_block(ctx.level, lamp, 5, 4, 5, chunk_bb);
        self.place_block(ctx.level, lamp, 10, 4, 2, chunk_bb);
        self.place_block(ctx.level, lamp, 10, 4, 5, chunk_bb);
        if west.opens(Direction::South) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 1, 0, 4, 2, 0);
        }

        if west.opens(Direction::North) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 1, 7, 4, 2, 7);
        }

        if west.opens(Direction::West) {
            generate_water_box(self, ctx.level, chunk_bb, 0, 1, 3, 0, 2, 4);
        }

        if east.opens(Direction::South) {
            generate_water_box(self, ctx.level, chunk_bb, 11, 1, 0, 12, 2, 0);
        }

        if east.opens(Direction::North) {
            generate_water_box(self, ctx.level, chunk_bb, 11, 1, 7, 12, 2, 7);
        }

        if east.opens(Direction::East) {
            generate_water_box(self, ctx.level, chunk_bb, 15, 1, 3, 15, 2, 4);
        }

        if west_up.opens(Direction::South) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 5, 0, 4, 6, 0);
        }

        if west_up.opens(Direction::North) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 5, 7, 4, 6, 7);
        }

        if west_up.opens(Direction::West) {
            generate_water_box(self, ctx.level, chunk_bb, 0, 5, 3, 0, 6, 4);
        }

        if east_up.opens(Direction::South) {
            generate_water_box(self, ctx.level, chunk_bb, 11, 5, 0, 12, 6, 0);
        }

        if east_up.opens(Direction::North) {
            generate_water_box(self, ctx.level, chunk_bb, 11, 5, 7, 12, 6, 7);
        }

        if east_up.opens(Direction::East) {
            generate_water_box(self, ctx.level, chunk_bb, 15, 5, 3, 15, 6, 4);
        }
    }

    /// `OceanMonumentDoubleYRoom.postProcess`.
    pub(super) fn double_y_room(&self, ctx: &mut PieceContext<'_, '_>, chunk_bb: &BoundingBox) {
        let (gray, light) = (base_gray(), base_light());
        let rooms = &*self.rooms;
        let room = &rooms[self.room];
        if room.index / 25 > 0 {
            self.generate_default_floor(ctx.level, chunk_bb, 0, 0, room.opens(Direction::Down));
        }

        let above = &rooms[room.connection(Direction::Up)];
        if !above.connects(Direction::Up) {
            generate_box_on_fill_only(self, ctx.level, chunk_bb, 1, 8, 1, 6, 8, 6, gray);
        }

        self.generate_box(ctx.level, chunk_bb, 0, 4, 0, 0, 4, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 7, 4, 0, 7, 4, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 4, 0, 6, 4, 0, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 4, 7, 6, 4, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 2, 4, 1, 2, 4, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 4, 2, 1, 4, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 4, 1, 5, 4, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 6, 4, 2, 6, 4, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 2, 4, 5, 2, 4, 6, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 4, 5, 1, 4, 5, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 4, 5, 5, 4, 6, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 6, 4, 5, 6, 4, 5, light, light, false);
        let mut definition = room;

        for y in (1..=5).step_by(4) {
            self.double_y_room_walls_ns(ctx, chunk_bb, definition, y);
            self.double_y_room_walls_we(ctx, chunk_bb, definition, y);
            definition = above;
        }
    }

    /// `OceanMonumentDoubleYRoom.postProcess`: the south and north walls of one storey.
    fn double_y_room_walls_ns(
        &self,
        ctx: &mut PieceContext<'_, '_>,
        chunk_bb: &BoundingBox,
        definition: &RoomDefinition,
        y: i32,
    ) {
        let (gray, light) = (base_gray(), base_light());
        let z = 0;
        if definition.opens(Direction::South) {
            self.generate_box(
                ctx.level,
                chunk_bb,
                2,
                y,
                z,
                2,
                y + 2,
                z,
                light,
                light,
                false,
            );
            self.generate_box(
                ctx.level,
                chunk_bb,
                5,
                y,
                z,
                5,
                y + 2,
                z,
                light,
                light,
                false,
            );
            self.generate_box(
                ctx.level,
                chunk_bb,
                3,
                y + 2,
                z,
                4,
                y + 2,
                z,
                light,
                light,
                false,
            );
        } else {
            self.generate_box(
                ctx.level,
                chunk_bb,
                0,
                y,
                z,
                7,
                y + 2,
                z,
                light,
                light,
                false,
            );
            self.generate_box(
                ctx.level,
                chunk_bb,
                0,
                y + 1,
                z,
                7,
                y + 1,
                z,
                gray,
                gray,
                false,
            );
        }

        let z = 7;
        if definition.opens(Direction::North) {
            self.generate_box(
                ctx.level,
                chunk_bb,
                2,
                y,
                z,
                2,
                y + 2,
                z,
                light,
                light,
                false,
            );
            self.generate_box(
                ctx.level,
                chunk_bb,
                5,
                y,
                z,
                5,
                y + 2,
                z,
                light,
                light,
                false,
            );
            self.generate_box(
                ctx.level,
                chunk_bb,
                3,
                y + 2,
                z,
                4,
                y + 2,
                z,
                light,
                light,
                false,
            );
        } else {
            self.generate_box(
                ctx.level,
                chunk_bb,
                0,
                y,
                z,
                7,
                y + 2,
                z,
                light,
                light,
                false,
            );
            self.generate_box(
                ctx.level,
                chunk_bb,
                0,
                y + 1,
                z,
                7,
                y + 1,
                z,
                gray,
                gray,
                false,
            );
        }
    }

    /// `OceanMonumentDoubleYRoom.postProcess`: the west and east walls of one storey.
    fn double_y_room_walls_we(
        &self,
        ctx: &mut PieceContext<'_, '_>,
        chunk_bb: &BoundingBox,
        definition: &RoomDefinition,
        y: i32,
    ) {
        let (gray, light) = (base_gray(), base_light());
        let x = 0;
        if definition.opens(Direction::West) {
            self.generate_box(
                ctx.level,
                chunk_bb,
                x,
                y,
                2,
                x,
                y + 2,
                2,
                light,
                light,
                false,
            );
            self.generate_box(
                ctx.level,
                chunk_bb,
                x,
                y,
                5,
                x,
                y + 2,
                5,
                light,
                light,
                false,
            );
            self.generate_box(
                ctx.level,
                chunk_bb,
                x,
                y + 2,
                3,
                x,
                y + 2,
                4,
                light,
                light,
                false,
            );
        } else {
            self.generate_box(
                ctx.level,
                chunk_bb,
                x,
                y,
                0,
                x,
                y + 2,
                7,
                light,
                light,
                false,
            );
            self.generate_box(
                ctx.level,
                chunk_bb,
                x,
                y + 1,
                0,
                x,
                y + 1,
                7,
                gray,
                gray,
                false,
            );
        }

        let x = 7;
        if definition.opens(Direction::East) {
            self.generate_box(
                ctx.level,
                chunk_bb,
                x,
                y,
                2,
                x,
                y + 2,
                2,
                light,
                light,
                false,
            );
            self.generate_box(
                ctx.level,
                chunk_bb,
                x,
                y,
                5,
                x,
                y + 2,
                5,
                light,
                light,
                false,
            );
            self.generate_box(
                ctx.level,
                chunk_bb,
                x,
                y + 2,
                3,
                x,
                y + 2,
                4,
                light,
                light,
                false,
            );
        } else {
            self.generate_box(
                ctx.level,
                chunk_bb,
                x,
                y,
                0,
                x,
                y + 2,
                7,
                light,
                light,
                false,
            );
            self.generate_box(
                ctx.level,
                chunk_bb,
                x,
                y + 1,
                0,
                x,
                y + 1,
                7,
                gray,
                gray,
                false,
            );
        }
    }

    /// `OceanMonumentDoubleYZRoom.postProcess`.
    pub(super) fn double_yz_room(&self, ctx: &mut PieceContext<'_, '_>, chunk_bb: &BoundingBox) {
        let (gray, light, black, lamp) = (base_gray(), base_light(), base_black(), lamp_block());
        let rooms = &*self.rooms;
        let room = &rooms[self.room];
        let north = &rooms[room.connection(Direction::North)];
        let south = room;
        let north_up = &rooms[north.connection(Direction::Up)];
        let south_up = &rooms[south.connection(Direction::Up)];
        if room.index / 25 > 0 {
            self.generate_default_floor(ctx.level, chunk_bb, 0, 8, north.opens(Direction::Down));
            self.generate_default_floor(ctx.level, chunk_bb, 0, 0, south.opens(Direction::Down));
        }

        if !south_up.connects(Direction::Up) {
            generate_box_on_fill_only(self, ctx.level, chunk_bb, 1, 8, 1, 6, 8, 7, gray);
        }

        if !north_up.connects(Direction::Up) {
            generate_box_on_fill_only(self, ctx.level, chunk_bb, 1, 8, 8, 6, 8, 14, gray);
        }

        for y in 1..=7 {
            let mut block = light;
            if y == 2 || y == 6 {
                block = gray;
            }

            self.generate_box(ctx.level, chunk_bb, 0, y, 0, 0, y, 15, block, block, false);
            self.generate_box(ctx.level, chunk_bb, 7, y, 0, 7, y, 15, block, block, false);
            self.generate_box(ctx.level, chunk_bb, 1, y, 0, 6, y, 0, block, block, false);
            self.generate_box(ctx.level, chunk_bb, 1, y, 15, 6, y, 15, block, block, false);
        }

        for y in 1..=7 {
            let mut block = black;
            if y == 2 || y == 6 {
                block = lamp;
            }

            self.generate_box(ctx.level, chunk_bb, 3, y, 7, 4, y, 8, block, block, false);
        }

        if south.opens(Direction::South) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 1, 0, 4, 2, 0);
        }

        if south.opens(Direction::East) {
            generate_water_box(self, ctx.level, chunk_bb, 7, 1, 3, 7, 2, 4);
        }

        if south.opens(Direction::West) {
            generate_water_box(self, ctx.level, chunk_bb, 0, 1, 3, 0, 2, 4);
        }

        if north.opens(Direction::North) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 1, 15, 4, 2, 15);
        }

        if north.opens(Direction::West) {
            generate_water_box(self, ctx.level, chunk_bb, 0, 1, 11, 0, 2, 12);
        }

        if north.opens(Direction::East) {
            generate_water_box(self, ctx.level, chunk_bb, 7, 1, 11, 7, 2, 12);
        }

        if south_up.opens(Direction::South) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 5, 0, 4, 6, 0);
        }

        if south_up.opens(Direction::East) {
            generate_water_box(self, ctx.level, chunk_bb, 7, 5, 3, 7, 6, 4);
            self.generate_box(ctx.level, chunk_bb, 5, 4, 2, 6, 4, 5, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 6, 1, 2, 6, 3, 2, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 6, 1, 5, 6, 3, 5, light, light, false);
        }

        if south_up.opens(Direction::West) {
            generate_water_box(self, ctx.level, chunk_bb, 0, 5, 3, 0, 6, 4);
            self.generate_box(ctx.level, chunk_bb, 1, 4, 2, 2, 4, 5, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 1, 1, 2, 1, 3, 2, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 1, 1, 5, 1, 3, 5, light, light, false);
        }

        if north_up.opens(Direction::North) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 5, 15, 4, 6, 15);
        }

        if north_up.opens(Direction::West) {
            generate_water_box(self, ctx.level, chunk_bb, 0, 5, 11, 0, 6, 12);
            self.generate_box(ctx.level, chunk_bb, 1, 4, 10, 2, 4, 13, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 1, 1, 10, 1, 3, 10, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 1, 1, 13, 1, 3, 13, light, light, false);
        }

        if north_up.opens(Direction::East) {
            generate_water_box(self, ctx.level, chunk_bb, 7, 5, 11, 7, 6, 12);
            self.generate_box(ctx.level, chunk_bb, 5, 4, 10, 6, 4, 13, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 6, 1, 10, 6, 3, 10, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 6, 1, 13, 6, 3, 13, light, light, false);
        }
    }

    /// `OceanMonumentDoubleZRoom.postProcess`.
    pub(super) fn double_z_room(&self, ctx: &mut PieceContext<'_, '_>, chunk_bb: &BoundingBox) {
        let (gray, light, lamp) = (base_gray(), base_light(), lamp_block());
        let rooms = &*self.rooms;
        let room = &rooms[self.room];
        let north = &rooms[room.connection(Direction::North)];
        let south = room;
        if room.index / 25 > 0 {
            self.generate_default_floor(ctx.level, chunk_bb, 0, 8, north.opens(Direction::Down));
            self.generate_default_floor(ctx.level, chunk_bb, 0, 0, south.opens(Direction::Down));
        }

        if !south.connects(Direction::Up) {
            generate_box_on_fill_only(self, ctx.level, chunk_bb, 1, 4, 1, 6, 4, 7, gray);
        }

        if !north.connects(Direction::Up) {
            generate_box_on_fill_only(self, ctx.level, chunk_bb, 1, 4, 8, 6, 4, 14, gray);
        }

        self.generate_box(ctx.level, chunk_bb, 0, 3, 0, 0, 3, 15, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 7, 3, 0, 7, 3, 15, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 3, 0, 7, 3, 0, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 3, 15, 6, 3, 15, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 0, 2, 0, 0, 2, 15, gray, gray, false);
        self.generate_box(ctx.level, chunk_bb, 7, 2, 0, 7, 2, 15, gray, gray, false);
        self.generate_box(ctx.level, chunk_bb, 1, 2, 0, 7, 2, 0, gray, gray, false);
        self.generate_box(ctx.level, chunk_bb, 1, 2, 15, 6, 2, 15, gray, gray, false);
        self.generate_box(ctx.level, chunk_bb, 0, 1, 0, 0, 1, 15, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 7, 1, 0, 7, 1, 15, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 1, 0, 7, 1, 0, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 1, 15, 6, 1, 15, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 1, 1, 1, 1, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 6, 1, 1, 6, 1, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 3, 1, 1, 3, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 6, 3, 1, 6, 3, 2, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 1, 13, 1, 1, 14, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 6, 1, 13, 6, 1, 14, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 3, 13, 1, 3, 14, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 6, 3, 13, 6, 3, 14, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 2, 1, 6, 2, 3, 6, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 1, 6, 5, 3, 6, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 2, 1, 9, 2, 3, 9, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 1, 9, 5, 3, 9, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 3, 2, 6, 4, 2, 6, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 3, 2, 9, 4, 2, 9, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 2, 2, 7, 2, 2, 8, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 2, 7, 5, 2, 8, light, light, false);
        self.place_block(ctx.level, lamp, 2, 2, 5, chunk_bb);
        self.place_block(ctx.level, lamp, 5, 2, 5, chunk_bb);
        self.place_block(ctx.level, lamp, 2, 2, 10, chunk_bb);
        self.place_block(ctx.level, lamp, 5, 2, 10, chunk_bb);
        self.place_block(ctx.level, light, 2, 3, 5, chunk_bb);
        self.place_block(ctx.level, light, 5, 3, 5, chunk_bb);
        self.place_block(ctx.level, light, 2, 3, 10, chunk_bb);
        self.place_block(ctx.level, light, 5, 3, 10, chunk_bb);
        if south.opens(Direction::South) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 1, 0, 4, 2, 0);
        }

        if south.opens(Direction::East) {
            generate_water_box(self, ctx.level, chunk_bb, 7, 1, 3, 7, 2, 4);
        }

        if south.opens(Direction::West) {
            generate_water_box(self, ctx.level, chunk_bb, 0, 1, 3, 0, 2, 4);
        }

        if north.opens(Direction::North) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 1, 15, 4, 2, 15);
        }

        if north.opens(Direction::West) {
            generate_water_box(self, ctx.level, chunk_bb, 0, 1, 11, 0, 2, 12);
        }

        if north.opens(Direction::East) {
            generate_water_box(self, ctx.level, chunk_bb, 7, 1, 11, 7, 2, 12);
        }
    }
}
