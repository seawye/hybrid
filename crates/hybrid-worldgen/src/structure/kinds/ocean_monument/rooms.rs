//! The entry, penthouse, simple and wing rooms of the monument.

use super::{
    MonumentRoom, base_black, base_gray, base_light, generate_box_on_fill_only, generate_water_box,
    lamp_block,
};
use crate::structure::StructurePiece;
use crate::structure::piece::PieceContext;
use crate::template::BoundingBox;
use hybrid_base::Direction;
use hybrid_base::random::RandomSource;
use hybrid_data::block::ids;

impl MonumentRoom {
    /// `OceanMonumentEntryRoom.postProcess`.
    pub(super) fn entry_room(&self, ctx: &mut PieceContext<'_, '_>, chunk_bb: &BoundingBox) {
        let light = base_light();
        let room = &self.rooms[self.room];
        self.generate_box(ctx.level, chunk_bb, 0, 3, 0, 2, 3, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 3, 0, 7, 3, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 0, 2, 0, 1, 2, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 6, 2, 0, 7, 2, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 0, 1, 0, 0, 1, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 7, 1, 0, 7, 1, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 0, 1, 7, 7, 3, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 1, 0, 2, 3, 0, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 5, 1, 0, 6, 3, 0, light, light, false);
        if room.opens(Direction::North) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 1, 7, 4, 2, 7);
        }

        if room.opens(Direction::West) {
            generate_water_box(self, ctx.level, chunk_bb, 0, 1, 3, 1, 2, 4);
        }

        if room.opens(Direction::East) {
            generate_water_box(self, ctx.level, chunk_bb, 6, 1, 3, 7, 2, 4);
        }
    }

    /// `OceanMonumentPenthouse.postProcess`.
    pub(super) fn penthouse(&self, ctx: &mut PieceContext<'_, '_>, chunk_bb: &BoundingBox) {
        let (gray, light, black, lamp) = (base_gray(), base_light(), base_black(), lamp_block());
        self.generate_box(
            ctx.level, chunk_bb, 2, -1, 2, 11, -1, 11, light, light, false,
        );
        self.generate_box(ctx.level, chunk_bb, 0, -1, 0, 1, -1, 11, gray, gray, false);
        self.generate_box(
            ctx.level, chunk_bb, 12, -1, 0, 13, -1, 11, gray, gray, false,
        );
        self.generate_box(ctx.level, chunk_bb, 2, -1, 0, 11, -1, 1, gray, gray, false);
        self.generate_box(
            ctx.level, chunk_bb, 2, -1, 12, 11, -1, 13, gray, gray, false,
        );
        self.generate_box(ctx.level, chunk_bb, 0, 0, 0, 0, 0, 13, light, light, false);
        self.generate_box(
            ctx.level, chunk_bb, 13, 0, 0, 13, 0, 13, light, light, false,
        );
        self.generate_box(ctx.level, chunk_bb, 1, 0, 0, 12, 0, 0, light, light, false);
        self.generate_box(
            ctx.level, chunk_bb, 1, 0, 13, 12, 0, 13, light, light, false,
        );

        for i in (2..=11).step_by(3) {
            self.place_block(ctx.level, lamp, 0, 0, i, chunk_bb);
            self.place_block(ctx.level, lamp, 13, 0, i, chunk_bb);
            self.place_block(ctx.level, lamp, i, 0, 0, chunk_bb);
        }

        self.generate_box(ctx.level, chunk_bb, 2, 0, 3, 4, 0, 9, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 9, 0, 3, 11, 0, 9, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 4, 0, 9, 9, 0, 11, light, light, false);
        self.place_block(ctx.level, light, 5, 0, 8, chunk_bb);
        self.place_block(ctx.level, light, 8, 0, 8, chunk_bb);
        self.place_block(ctx.level, light, 10, 0, 10, chunk_bb);
        self.place_block(ctx.level, light, 3, 0, 10, chunk_bb);
        self.generate_box(ctx.level, chunk_bb, 3, 0, 3, 3, 0, 7, black, black, false);
        self.generate_box(ctx.level, chunk_bb, 10, 0, 3, 10, 0, 7, black, black, false);
        self.generate_box(ctx.level, chunk_bb, 6, 0, 10, 7, 0, 10, black, black, false);
        let mut x = 3;

        for _ in 0..2 {
            for z in (2..=8).step_by(3) {
                self.generate_box(ctx.level, chunk_bb, x, 0, z, x, 2, z, light, light, false);
            }

            x = 10;
        }

        self.generate_box(ctx.level, chunk_bb, 5, 0, 10, 5, 2, 10, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 8, 0, 10, 8, 2, 10, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 6, -1, 7, 7, -1, 8, black, black, false);
        generate_water_box(self, ctx.level, chunk_bb, 6, -1, 3, 7, -1, 4);
        self.spawn_elder(ctx.level, chunk_bb, 6, 1, 6);
    }

    /// `OceanMonumentSimpleRoom.postProcess`.
    pub(super) fn simple_room(
        &self,
        ctx: &mut PieceContext<'_, '_>,
        chunk_bb: &BoundingBox,
        main_design: i32,
    ) {
        let (gray, light, black, lamp) = (base_gray(), base_light(), base_black(), lamp_block());
        let room = &self.rooms[self.room];
        if room.index / 25 > 0 {
            self.generate_default_floor(ctx.level, chunk_bb, 0, 0, room.opens(Direction::Down));
        }

        if !room.connects(Direction::Up) {
            generate_box_on_fill_only(self, ctx.level, chunk_bb, 1, 4, 1, 6, 4, 6, gray);
        }

        let center_pillar = main_design != 0
            && ctx.random.next_boolean()
            && !room.opens(Direction::Down)
            && !room.opens(Direction::Up)
            && room.count_openings() > 1;
        if main_design == 0 {
            self.generate_box(ctx.level, chunk_bb, 0, 1, 0, 2, 1, 2, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 0, 3, 0, 2, 3, 2, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 0, 2, 0, 0, 2, 2, gray, gray, false);
            self.generate_box(ctx.level, chunk_bb, 1, 2, 0, 2, 2, 0, gray, gray, false);
            self.place_block(ctx.level, lamp, 1, 2, 1, chunk_bb);
            self.generate_box(ctx.level, chunk_bb, 5, 1, 0, 7, 1, 2, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 5, 3, 0, 7, 3, 2, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 7, 2, 0, 7, 2, 2, gray, gray, false);
            self.generate_box(ctx.level, chunk_bb, 5, 2, 0, 6, 2, 0, gray, gray, false);
            self.place_block(ctx.level, lamp, 6, 2, 1, chunk_bb);
            self.generate_box(ctx.level, chunk_bb, 0, 1, 5, 2, 1, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 0, 3, 5, 2, 3, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 0, 2, 5, 0, 2, 7, gray, gray, false);
            self.generate_box(ctx.level, chunk_bb, 1, 2, 7, 2, 2, 7, gray, gray, false);
            self.place_block(ctx.level, lamp, 1, 2, 6, chunk_bb);
            self.generate_box(ctx.level, chunk_bb, 5, 1, 5, 7, 1, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 5, 3, 5, 7, 3, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 7, 2, 5, 7, 2, 7, gray, gray, false);
            self.generate_box(ctx.level, chunk_bb, 5, 2, 7, 6, 2, 7, gray, gray, false);
            self.place_block(ctx.level, lamp, 6, 2, 6, chunk_bb);
            if room.opens(Direction::South) {
                self.generate_box(ctx.level, chunk_bb, 3, 3, 0, 4, 3, 0, light, light, false);
            } else {
                self.generate_box(ctx.level, chunk_bb, 3, 3, 0, 4, 3, 1, light, light, false);
                self.generate_box(ctx.level, chunk_bb, 3, 2, 0, 4, 2, 0, gray, gray, false);
                self.generate_box(ctx.level, chunk_bb, 3, 1, 0, 4, 1, 1, light, light, false);
            }

            if room.opens(Direction::North) {
                self.generate_box(ctx.level, chunk_bb, 3, 3, 7, 4, 3, 7, light, light, false);
            } else {
                self.generate_box(ctx.level, chunk_bb, 3, 3, 6, 4, 3, 7, light, light, false);
                self.generate_box(ctx.level, chunk_bb, 3, 2, 7, 4, 2, 7, gray, gray, false);
                self.generate_box(ctx.level, chunk_bb, 3, 1, 6, 4, 1, 7, light, light, false);
            }

            if room.opens(Direction::West) {
                self.generate_box(ctx.level, chunk_bb, 0, 3, 3, 0, 3, 4, light, light, false);
            } else {
                self.generate_box(ctx.level, chunk_bb, 0, 3, 3, 1, 3, 4, light, light, false);
                self.generate_box(ctx.level, chunk_bb, 0, 2, 3, 0, 2, 4, gray, gray, false);
                self.generate_box(ctx.level, chunk_bb, 0, 1, 3, 1, 1, 4, light, light, false);
            }

            if room.opens(Direction::East) {
                self.generate_box(ctx.level, chunk_bb, 7, 3, 3, 7, 3, 4, light, light, false);
            } else {
                self.generate_box(ctx.level, chunk_bb, 6, 3, 3, 7, 3, 4, light, light, false);
                self.generate_box(ctx.level, chunk_bb, 7, 2, 3, 7, 2, 4, gray, gray, false);
                self.generate_box(ctx.level, chunk_bb, 6, 1, 3, 7, 1, 4, light, light, false);
            }
        } else if main_design == 1 {
            self.generate_box(ctx.level, chunk_bb, 2, 1, 2, 2, 3, 2, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 2, 1, 5, 2, 3, 5, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 5, 1, 5, 5, 3, 5, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 5, 1, 2, 5, 3, 2, light, light, false);
            self.place_block(ctx.level, lamp, 2, 2, 2, chunk_bb);
            self.place_block(ctx.level, lamp, 2, 2, 5, chunk_bb);
            self.place_block(ctx.level, lamp, 5, 2, 5, chunk_bb);
            self.place_block(ctx.level, lamp, 5, 2, 2, chunk_bb);
            self.generate_box(ctx.level, chunk_bb, 0, 1, 0, 1, 3, 0, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 0, 1, 1, 0, 3, 1, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 0, 1, 7, 1, 3, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 0, 1, 6, 0, 3, 6, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 6, 1, 7, 7, 3, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 7, 1, 6, 7, 3, 6, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 6, 1, 0, 7, 3, 0, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 7, 1, 1, 7, 3, 1, light, light, false);
            self.place_block(ctx.level, gray, 1, 2, 0, chunk_bb);
            self.place_block(ctx.level, gray, 0, 2, 1, chunk_bb);
            self.place_block(ctx.level, gray, 1, 2, 7, chunk_bb);
            self.place_block(ctx.level, gray, 0, 2, 6, chunk_bb);
            self.place_block(ctx.level, gray, 6, 2, 7, chunk_bb);
            self.place_block(ctx.level, gray, 7, 2, 6, chunk_bb);
            self.place_block(ctx.level, gray, 6, 2, 0, chunk_bb);
            self.place_block(ctx.level, gray, 7, 2, 1, chunk_bb);
            if !room.opens(Direction::South) {
                self.generate_box(ctx.level, chunk_bb, 1, 3, 0, 6, 3, 0, light, light, false);
                self.generate_box(ctx.level, chunk_bb, 1, 2, 0, 6, 2, 0, gray, gray, false);
                self.generate_box(ctx.level, chunk_bb, 1, 1, 0, 6, 1, 0, light, light, false);
            }

            if !room.opens(Direction::North) {
                self.generate_box(ctx.level, chunk_bb, 1, 3, 7, 6, 3, 7, light, light, false);
                self.generate_box(ctx.level, chunk_bb, 1, 2, 7, 6, 2, 7, gray, gray, false);
                self.generate_box(ctx.level, chunk_bb, 1, 1, 7, 6, 1, 7, light, light, false);
            }

            if !room.opens(Direction::West) {
                self.generate_box(ctx.level, chunk_bb, 0, 3, 1, 0, 3, 6, light, light, false);
                self.generate_box(ctx.level, chunk_bb, 0, 2, 1, 0, 2, 6, gray, gray, false);
                self.generate_box(ctx.level, chunk_bb, 0, 1, 1, 0, 1, 6, light, light, false);
            }

            if !room.opens(Direction::East) {
                self.generate_box(ctx.level, chunk_bb, 7, 3, 1, 7, 3, 6, light, light, false);
                self.generate_box(ctx.level, chunk_bb, 7, 2, 1, 7, 2, 6, gray, gray, false);
                self.generate_box(ctx.level, chunk_bb, 7, 1, 1, 7, 1, 6, light, light, false);
            }
        } else if main_design == 2 {
            self.generate_box(ctx.level, chunk_bb, 0, 1, 0, 0, 1, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 7, 1, 0, 7, 1, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 1, 1, 0, 6, 1, 0, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 1, 1, 7, 6, 1, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 0, 2, 0, 0, 2, 7, black, black, false);
            self.generate_box(ctx.level, chunk_bb, 7, 2, 0, 7, 2, 7, black, black, false);
            self.generate_box(ctx.level, chunk_bb, 1, 2, 0, 6, 2, 0, black, black, false);
            self.generate_box(ctx.level, chunk_bb, 1, 2, 7, 6, 2, 7, black, black, false);
            self.generate_box(ctx.level, chunk_bb, 0, 3, 0, 0, 3, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 7, 3, 0, 7, 3, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 1, 3, 0, 6, 3, 0, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 1, 3, 7, 6, 3, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 0, 1, 3, 0, 2, 4, black, black, false);
            self.generate_box(ctx.level, chunk_bb, 7, 1, 3, 7, 2, 4, black, black, false);
            self.generate_box(ctx.level, chunk_bb, 3, 1, 0, 4, 2, 0, black, black, false);
            self.generate_box(ctx.level, chunk_bb, 3, 1, 7, 4, 2, 7, black, black, false);
            if room.opens(Direction::South) {
                generate_water_box(self, ctx.level, chunk_bb, 3, 1, 0, 4, 2, 0);
            }

            if room.opens(Direction::North) {
                generate_water_box(self, ctx.level, chunk_bb, 3, 1, 7, 4, 2, 7);
            }

            if room.opens(Direction::West) {
                generate_water_box(self, ctx.level, chunk_bb, 0, 1, 3, 0, 2, 4);
            }

            if room.opens(Direction::East) {
                generate_water_box(self, ctx.level, chunk_bb, 7, 1, 3, 7, 2, 4);
            }
        }

        if center_pillar {
            self.generate_box(ctx.level, chunk_bb, 3, 1, 3, 4, 1, 4, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 3, 2, 3, 4, 2, 4, gray, gray, false);
            self.generate_box(ctx.level, chunk_bb, 3, 3, 3, 4, 3, 4, light, light, false);
        }
    }

    /// `OceanMonumentSimpleTopRoom.postProcess`.
    pub(super) fn simple_top_room(&self, ctx: &mut PieceContext<'_, '_>, chunk_bb: &BoundingBox) {
        let (gray, light, black) = (base_gray(), base_light(), base_black());
        let room = &self.rooms[self.room];
        if room.index / 25 > 0 {
            self.generate_default_floor(ctx.level, chunk_bb, 0, 0, room.opens(Direction::Down));
        }

        if !room.connects(Direction::Up) {
            generate_box_on_fill_only(self, ctx.level, chunk_bb, 1, 4, 1, 6, 4, 6, gray);
        }

        for x in 1..=6 {
            for z in 1..=6 {
                if ctx.random.next_int_bounded(3) != 0 {
                    let y0 = 2 + i32::from(ctx.random.next_int_bounded(4) != 0);
                    let wet_sponge = ids::WET_SPONGE.default_state();
                    self.generate_box(
                        ctx.level, chunk_bb, x, y0, z, x, 3, z, wet_sponge, wet_sponge, false,
                    );
                }
            }
        }

        self.generate_box(ctx.level, chunk_bb, 0, 1, 0, 0, 1, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 7, 1, 0, 7, 1, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 1, 0, 6, 1, 0, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 1, 7, 6, 1, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 0, 2, 0, 0, 2, 7, black, black, false);
        self.generate_box(ctx.level, chunk_bb, 7, 2, 0, 7, 2, 7, black, black, false);
        self.generate_box(ctx.level, chunk_bb, 1, 2, 0, 6, 2, 0, black, black, false);
        self.generate_box(ctx.level, chunk_bb, 1, 2, 7, 6, 2, 7, black, black, false);
        self.generate_box(ctx.level, chunk_bb, 0, 3, 0, 0, 3, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 7, 3, 0, 7, 3, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 3, 0, 6, 3, 0, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 1, 3, 7, 6, 3, 7, light, light, false);
        self.generate_box(ctx.level, chunk_bb, 0, 1, 3, 0, 2, 4, black, black, false);
        self.generate_box(ctx.level, chunk_bb, 7, 1, 3, 7, 2, 4, black, black, false);
        self.generate_box(ctx.level, chunk_bb, 3, 1, 0, 4, 2, 0, black, black, false);
        self.generate_box(ctx.level, chunk_bb, 3, 1, 7, 4, 2, 7, black, black, false);
        if room.opens(Direction::South) {
            generate_water_box(self, ctx.level, chunk_bb, 3, 1, 0, 4, 2, 0);
        }
    }

    /// `OceanMonumentWingRoom.postProcess`.
    pub(super) fn wing_room(
        &self,
        ctx: &mut PieceContext<'_, '_>,
        chunk_bb: &BoundingBox,
        main_design: i32,
    ) {
        let (light, black, lamp) = (base_light(), base_black(), lamp_block());
        if main_design == 0 {
            for i in 0..4 {
                self.generate_box(
                    ctx.level,
                    chunk_bb,
                    10 - i,
                    3 - i,
                    20 - i,
                    12 + i,
                    3 - i,
                    20,
                    light,
                    light,
                    false,
                );
            }

            self.generate_box(ctx.level, chunk_bb, 7, 0, 6, 15, 0, 16, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 6, 0, 6, 6, 3, 20, light, light, false);
            self.generate_box(
                ctx.level, chunk_bb, 16, 0, 6, 16, 3, 20, light, light, false,
            );
            self.generate_box(ctx.level, chunk_bb, 7, 1, 7, 7, 1, 20, light, light, false);
            self.generate_box(
                ctx.level, chunk_bb, 15, 1, 7, 15, 1, 20, light, light, false,
            );
            self.generate_box(ctx.level, chunk_bb, 7, 1, 6, 9, 3, 6, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 13, 1, 6, 15, 3, 6, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 8, 1, 7, 9, 1, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 13, 1, 7, 14, 1, 7, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 9, 0, 5, 13, 0, 5, light, light, false);
            self.generate_box(ctx.level, chunk_bb, 10, 0, 7, 12, 0, 7, black, black, false);
            self.generate_box(ctx.level, chunk_bb, 8, 0, 10, 8, 0, 12, black, black, false);
            self.generate_box(
                ctx.level, chunk_bb, 14, 0, 10, 14, 0, 12, black, black, false,
            );

            for z in (7..=18).rev().step_by(3) {
                self.place_block(ctx.level, lamp, 6, 3, z, chunk_bb);
                self.place_block(ctx.level, lamp, 16, 3, z, chunk_bb);
            }

            self.place_block(ctx.level, lamp, 10, 0, 10, chunk_bb);
            self.place_block(ctx.level, lamp, 12, 0, 10, chunk_bb);
            self.place_block(ctx.level, lamp, 10, 0, 12, chunk_bb);
            self.place_block(ctx.level, lamp, 12, 0, 12, chunk_bb);
            self.place_block(ctx.level, lamp, 8, 3, 6, chunk_bb);
            self.place_block(ctx.level, lamp, 14, 3, 6, chunk_bb);
            self.place_block(ctx.level, light, 4, 2, 4, chunk_bb);
            self.place_block(ctx.level, lamp, 4, 1, 4, chunk_bb);
            self.place_block(ctx.level, light, 4, 0, 4, chunk_bb);
            self.place_block(ctx.level, light, 18, 2, 4, chunk_bb);
            self.place_block(ctx.level, lamp, 18, 1, 4, chunk_bb);
            self.place_block(ctx.level, light, 18, 0, 4, chunk_bb);
            self.place_block(ctx.level, light, 4, 2, 18, chunk_bb);
            self.place_block(ctx.level, lamp, 4, 1, 18, chunk_bb);
            self.place_block(ctx.level, light, 4, 0, 18, chunk_bb);
            self.place_block(ctx.level, light, 18, 2, 18, chunk_bb);
            self.place_block(ctx.level, lamp, 18, 1, 18, chunk_bb);
            self.place_block(ctx.level, light, 18, 0, 18, chunk_bb);
            self.place_block(ctx.level, light, 9, 7, 20, chunk_bb);
            self.place_block(ctx.level, light, 13, 7, 20, chunk_bb);
            self.generate_box(ctx.level, chunk_bb, 6, 0, 21, 7, 4, 21, light, light, false);
            self.generate_box(
                ctx.level, chunk_bb, 15, 0, 21, 16, 4, 21, light, light, false,
            );
            self.spawn_elder(ctx.level, chunk_bb, 11, 2, 16);
        } else if main_design == 1 {
            self.generate_box(
                ctx.level, chunk_bb, 9, 3, 18, 13, 3, 20, light, light, false,
            );
            self.generate_box(ctx.level, chunk_bb, 9, 0, 18, 9, 2, 18, light, light, false);
            self.generate_box(
                ctx.level, chunk_bb, 13, 0, 18, 13, 2, 18, light, light, false,
            );
            let mut x = 9;

            for _ in 0..2 {
                self.place_block(ctx.level, light, x, 6, 20, chunk_bb);
                self.place_block(ctx.level, lamp, x, 5, 20, chunk_bb);
                self.place_block(ctx.level, light, x, 4, 20, chunk_bb);
                x = 13;
            }

            self.generate_box(ctx.level, chunk_bb, 7, 3, 7, 15, 3, 14, light, light, false);
            let mut pillar_x = 10;

            for _ in 0..2 {
                self.generate_box(
                    ctx.level, chunk_bb, pillar_x, 0, 10, pillar_x, 6, 10, light, light, false,
                );
                self.generate_box(
                    ctx.level, chunk_bb, pillar_x, 0, 12, pillar_x, 6, 12, light, light, false,
                );
                self.place_block(ctx.level, lamp, pillar_x, 0, 10, chunk_bb);
                self.place_block(ctx.level, lamp, pillar_x, 0, 12, chunk_bb);
                self.place_block(ctx.level, lamp, pillar_x, 4, 10, chunk_bb);
                self.place_block(ctx.level, lamp, pillar_x, 4, 12, chunk_bb);
                pillar_x = 12;
            }

            pillar_x = 8;

            for _ in 0..2 {
                self.generate_box(
                    ctx.level, chunk_bb, pillar_x, 0, 7, pillar_x, 2, 7, light, light, false,
                );
                self.generate_box(
                    ctx.level, chunk_bb, pillar_x, 0, 14, pillar_x, 2, 14, light, light, false,
                );
                pillar_x = 14;
            }

            self.generate_box(ctx.level, chunk_bb, 8, 3, 8, 8, 3, 13, black, black, false);
            self.generate_box(
                ctx.level, chunk_bb, 14, 3, 8, 14, 3, 13, black, black, false,
            );
            self.spawn_elder(ctx.level, chunk_bb, 11, 5, 13);
        }
    }
}
