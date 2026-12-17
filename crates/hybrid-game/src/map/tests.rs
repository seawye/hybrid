//! Tests of [`super`].

use super::data::clamp_map_coordinate;
use super::*;

/// `clampMapCoordinate` adds 0.5 in double (#272 I5-10): just below a half pixel the
/// marker stays on the lower pixel.
#[test]
fn clamp_map_coordinate_adds_in_double() {
    assert_eq!(
        clamp_map_coordinate(f32::from_bits(0.25_f32.to_bits() - 1)),
        0
    );
    assert_eq!(clamp_map_coordinate(0.25), 1);
    assert_eq!(clamp_map_coordinate(-10.3), -20);
    assert_eq!(clamp_map_coordinate(63.0), 127);
}

fn carrier(uuid: u128, x: f64) -> Carrier {
    Carrier {
        uuid,
        name: format!("p{uuid}"),
        dimension: "minecraft:overworld".into(),
        x,
        z: 0.0,
        y_rot: 0.0,
        has_map: true,
        invisible: false,
    }
}

/// A map in a floor or ceiling frame (`get2DDataValue() * 90` = -90, #272 I5-07): the
/// frame marker gets rotation `(byte)(-98 * 16 / 360) & 15` = 12.
#[test]
fn floor_frame_marker_rotation() {
    let mut data = MapData::fresh(0.0, 0.0, 0, true, false, "minecraft:overworld".into());
    let frame = Frame {
        pos: BlockPos::new(3, 64, 5),
        rotation: -90,
        entity_id: 7,
    };
    data.tick_carried_in(&carrier(1, 0.0), &[], 0, Some(frame));
    let rots: Vec<i8> = data
        .decorations()
        .filter(|d| d.kind == decoration_type("minecraft:frame"))
        .map(|d| d.rot)
        .collect();
    assert_eq!(rots, vec![12]);
}

#[test]
fn carriers_get_player_decorations_and_lose_them() {
    let mut data = MapData::fresh(0.0, 0.0, 0, true, false, "minecraft:overworld".into());
    data.tick_carried_by(&carrier(1, 0.0), &[], 0);
    data.tick_carried_by(&carrier(2, 200.0), &[], 0);
    let kinds: Vec<u16> = data.decorations().map(|d| d.kind).collect();
    assert_eq!(
        kinds,
        vec![
            decoration_type("minecraft:player"),
            decoration_type("minecraft:player_off_map")
        ]
    );
    data.carrier_gone(2);
    data.tick_carried_by(&carrier(1, 0.0), &[], 0);
    assert_eq!(data.decorations().count(), 1);
}

#[test]
fn first_packet_has_all_colors_and_decorations() {
    let mut data = MapData::fresh(0.0, 0.0, 0, true, false, "minecraft:overworld".into());
    data.tick_carried_by(&carrier(1, 0.0), &[], 0);
    let p = data.next_update_packet(1, 7).expect("packet");
    let patch = p.patch.expect("patch");
    assert_eq!((patch.width, patch.height), (128, 128));
    assert_eq!(p.decorations.map(|d| d.len()), Some(1));
    assert!(data.next_update_packet(1, 7).is_none());
    data.update_color(3, 4, 5);
    let p = data.next_update_packet(1, 7).expect("packet");
    let patch = p.patch.expect("patch");
    assert_eq!((patch.start_x, patch.start_y, patch.width), (3, 4, 1));
}

#[test]
fn saves_banners() {
    let mut data = MapData::fresh(0.0, 0.0, 0, true, false, "minecraft:overworld".into());
    data.banners.push(Banner {
        pos: BlockPos::new(1, 2, 3),
        color: 14,
        name: None,
    });
    let loaded = MapData::load(&data.save()).expect("loads");
    assert_eq!(loaded.banners, data.banners);
    assert_eq!(loaded.decorations().count(), 1);
}
