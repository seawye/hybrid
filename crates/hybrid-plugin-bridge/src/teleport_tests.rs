//! `Entity.teleport` of a plugin within a world: what stays of the motion and what comes along
//! (Paper's `CraftEntity.teleport0`).

use hybrid_abi::entities::teleport_flag;
use hybrid_base::Vec3;
use hybrid_command_exec::exec;
use hybrid_data::names::entity_type;
use hybrid_game::level::Level;
use hybrid_nbt::Tag;
use hybrid_world::entity::{EntityFlags, EntityId};

use crate::entities::{parse_snbt, teleport_relatives};

const MOTION: Vec3 = Vec3::new(0.3, 0.2, -0.1);
const TO: Vec3 = Vec3::new(20.5, -40.0, 30.5);

fn spawn(level: &mut Level, uuid: u128, kind: &str) -> EntityId {
    let data = parse_snbt(&format!(
        r#"{{id:"{kind}",Pos:[0.5d,-50.0d,0.5d],Motion:[0.3d,0.2d,-0.1d],Item:{{id:"minecraft:diamond",count:1}}}}"#
    ))
    .expect("entity")
    .with("UUID", Tag::uuid(uuid));
    assert!(level.load_entity(data));
    level.entities.store.by_uuid(uuid).expect("loaded")
}

fn teleport(level: &mut Level, id: EntityId, yaw: f32, flags: u32) {
    let relatives = teleport_relatives(flags).expect("flags");
    assert!(exec::teleport_entity(
        level, id, TO, yaw, 0.0, relatives, false
    ));
}

fn state(level: &Level, id: EntityId) -> (Vec3, Vec3) {
    let e = level.entities.store.get(id).expect("entity");
    (e.pos(), e.velocity())
}

/// Mobs, projectiles, items and vehicles stop; a mob in the air is not put on the ground.
#[test]
fn a_plugin_teleport_ends_the_motion() {
    let mut level = crate::test_level::flat_level();
    let kinds = [
        entity_type::PIG,
        entity_type::ARROW,
        entity_type::ITEM,
        entity_type::MINECART,
    ];
    for (uuid, kind) in (1..).zip(kinds) {
        let id = spawn(&mut level, uuid, kind);
        assert_eq!(state(&level, id).1, MOTION, "{kind}");
        // The yaw stays as given (`Entity.setYRot`), it is not wrapped like the command's.
        teleport(&mut level, id, 180.0, 0);
        assert_eq!(state(&level, id), (TO, Vec3::ZERO), "{kind}");
        let rot = level.entities.store.get(id).expect("entity").rot();
        assert_eq!(rot.y_rot, 180.0, "{kind}");
        let flags = level.entities.store.get(id).expect("entity").flags();
        assert!(!flags.contains(EntityFlags::ON_GROUND), "{kind}");
    }
}

/// The velocity flags keep their axes; `VELOCITY_ROTATION` turns the motion with the entity.
#[test]
fn velocity_flags_keep_the_motion() {
    use teleport_flag::{VELOCITY_ROTATION, VELOCITY_X, VELOCITY_Y, VELOCITY_Z};
    let mut level = crate::test_level::flat_level();
    let pig = spawn(&mut level, 1, entity_type::PIG);
    teleport(&mut level, pig, 0.0, VELOCITY_X | VELOCITY_Y | VELOCITY_Z);
    assert_eq!(state(&level, pig), (TO, MOTION));
    teleport(
        &mut level,
        pig,
        90.0,
        VELOCITY_X | VELOCITY_Y | VELOCITY_Z | VELOCITY_ROTATION,
    );
    // South (+z) turned by 90 degrees is west (-x).
    let v = state(&level, pig).1;
    assert!(
        (v.x - 0.1).abs() < 1e-4 && (v.z - 0.3).abs() < 1e-4,
        "{v:?}"
    );
    assert_eq!(v.y, MOTION.y);
    teleport(
        &mut level,
        pig,
        90.0,
        VELOCITY_Y | teleport_flag::POSITION_X,
    );
    assert_eq!(state(&level, pig), (TO, Vec3::new(0.0, MOTION.y, 0.0)));
    assert!(teleport_relatives(8).is_err());
}

/// What rides the entity comes along and stops too; the entity itself gets off its vehicle.
#[test]
fn passengers_come_along_and_riders_get_off() {
    let mut level = crate::test_level::flat_level();
    let cart = spawn(&mut level, 1, entity_type::MINECART);
    let pig = spawn(&mut level, 2, entity_type::PIG);
    let chicken = spawn(&mut level, 3, entity_type::CHICKEN);
    level.entities.add_passenger(pig, cart, false);
    level.entities.add_passenger(chicken, pig, false);
    teleport(&mut level, cart, 0.0, 0);
    assert_eq!(level.entities.passengers_of(cart), [pig]);
    assert_eq!(level.entities.passengers_of(pig), [chicken]);
    for id in [cart, pig, chicken] {
        let (pos, v) = state(&level, id);
        assert!((pos.x, pos.z) == (TO.x, TO.z) && pos.y >= TO.y, "{pos:?}");
        assert_eq!(v, Vec3::ZERO);
    }

    let away = Vec3::new(5.5, -40.0, 5.5);
    // `teleport_flag::VEHICLE`: a seated player's `connection.teleport` leaves it on its seat.
    assert!(exec::teleport_entity(
        &mut level, pig, away, 0.0, 0.0, 0, true
    ));
    assert_eq!(level.entities.vehicle_of(pig), Some(cart));
    assert!(exec::teleport_entity(
        &mut level, pig, away, 0.0, 0.0, 0, false
    ));
    assert_eq!(level.entities.vehicle_of(pig), None);
    assert_eq!(level.entities.vehicle_of(chicken), Some(pig));
    assert_eq!(state(&level, pig).0, away);
    assert_eq!(state(&level, cart).0, TO);
}

#[test]
fn dead_mob_teleport_does_not_move_its_stack() {
    let mut level = crate::test_level::flat_level();
    let pig = spawn(&mut level, 1, entity_type::PIG);
    let chicken = spawn(&mut level, 2, entity_type::CHICKEN);
    level.entities.add_passenger(chicken, pig, false);
    level.entities.mob_mut(pig).expect("pig").health = 0.0;
    let before = [pig, chicken].map(|id| state(&level, id));
    assert!(!exec::teleport_entity(
        &mut level, pig, TO, 20.0, 10.0, 0, false
    ));
    assert_eq!([pig, chicken].map(|id| state(&level, id)), before);
}

#[test]
fn teleport_clamps_pitch_before_rotation_and_preserves_rider_yaw() {
    let mut level = crate::test_level::flat_level();
    let boat = spawn(&mut level, 1, entity_type::OAK_BOAT);
    let pig = spawn(&mut level, 2, entity_type::PIG);
    teleport(&mut level, pig, 40.0, 0);
    level.entities.add_passenger(pig, boat, false);
    assert!(exec::teleport_entity(
        &mut level, boat, TO, 30.0, 370.0, 0, false
    ));
    let rot = level.entities.store.get(pig).expect("pig").rot();
    assert_eq!((rot.y_rot, rot.y_head_rot, rot.x_rot), (70.0, 70.0, 90.0));
}

#[test]
fn repeated_mob_teleports_in_a_live_level_take_effect_in_the_callback() {
    use hybrid_abi::{Location, Uuid, WorldHandle};
    use hybrid_game::hooks::HookWorld;
    use hybrid_plugin_host::api::EntitiesWrite;
    let mut level = crate::test_level::flat_level();
    let pig = spawn(&mut level, 1, entity_type::PIG);
    let stacks = crate::items::Stacks::default();
    for tick in 1..=20 {
        let x = 0.5 + f64::from(tick) * 0.25;
        let to = Location {
            world: WorldHandle {
                index: 0,
                generation: 0,
            },
            pos: hybrid_abi::Vec3 {
                x,
                y: -50.0,
                z: 0.5,
            },
            yaw: 45.0,
            pitch: -370.0,
        };
        let mut view = crate::LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.peers = Some(&mut level);
        view.teleport(Uuid::from_u128(1), &to).expect("teleport");
        let e = level.entities.store.get(pig).expect("pig");
        assert_eq!(e.pos(), Vec3::new(x, -50.0, 0.5));
        assert_eq!(e.velocity(), Vec3::ZERO);
        assert_eq!(e.rot().x_rot, -90.0);
    }
}

#[test]
fn mob_rotation_is_writable_with_just_the_lent_entities() {
    use hybrid_abi::{Uuid, Value, entities::prop, value_tag};
    use hybrid_game::hooks::HookWorld;
    use hybrid_plugin_host::api::EntitiesWrite;
    let mut level = crate::test_level::flat_level();
    let pig = spawn(&mut level, 1, entity_type::PIG);
    let before = state(&level, pig);
    let stacks = crate::items::Stacks::default();
    let mut view = crate::LevelView::new(HookWorld::NONE, 0, 0, &stacks);
    view.lent_entities = Some(&mut level.entities);
    for (property, f) in [
        (prop::YAW, 240.0),
        (prop::PITCH, 95.0),
        (prop::HEAD_YAW, 240.0),
    ] {
        let value = Value {
            f,
            ..crate::entity_gaps::value(value_tag::FLOAT)
        };
        view.set(Uuid::from_u128(1), property, &value)
            .expect("turn");
    }
    let rot = level.entities.store.get(pig).expect("pig").rot();
    assert_eq!(
        (rot.y_rot, rot.y_head_rot, rot.x_rot),
        (-120.0, -120.0, 90.0)
    );
    assert_eq!(state(&level, pig), before);
}

/// ServerEntity.sendChanges: setting zero velocity every tick sends motion, but neither
/// that nor reapplying the same `NoAI` bit restarts a walking mob's interpolation.
#[test]
fn mob_follow_stream_keeps_the_position_interval_and_latest_head_rotation() {
    use hybrid_abi::entities::prop;
    use hybrid_base::{ChunkPos, math::pack_degrees};
    use hybrid_config::{Profile, RuleSet, WorldRules};
    use hybrid_game::player::PlayerData;
    use hybrid_world::entity::Rotation;
    use hybrid_world::tracking::{
        ChunkTracker, EntityTracker, EntityUpdate, PathStep, SeenBy, TrackerInput, TrackerOutput,
        TrackerSettings, Viewer, inline_fork,
    };

    let mut level = crate::test_level::flat_level();
    let ids = std::sync::Arc::clone(level.network_ids_arc());
    let viewer = level.entities.spawn_player(
        &ids,
        1,
        Vec3::new(0.0, -50.0, 0.0),
        Rotation::default(),
        PlayerData::placeholder(),
    );
    let pig = spawn(&mut level, 2, entity_type::PIG);
    let settings =
        TrackerSettings::new(4, 100, &WorldRules::for_profile(Profile::Vanilla).tracking);
    let mut tracker = ChunkTracker::new(settings);
    let mut seen = SeenBy::default();
    let viewers = [Viewer {
        entity: viewer,
        view_center: ChunkPos::new(0, 0),
        view_distance: 4,
        sent_radius: 4,
    }];
    for tick in 0_i16..=6 {
        let target = Vec3::new(0.5 + 0.25 * f64::from(tick), -50.0, 0.5);
        let yaw = f32::from(tick) * 15.0;
        crate::entity_props::set_live_mob(&mut level.entities, pig, prop::NO_AI, 1.0, true)
            .expect("no ai");
        crate::entity_ops::set_entity_velocity(&mut level.entities, 2, [0.0; 3]).expect("stop");
        assert!(exec::teleport_entity(
            &mut level, pig, target, yaw, 0.0, 0, false
        ));
        let input = TrackerInput {
            entities: &level.entities.store,
            viewers: &viewers,
            chunk_pending: &|_, _| false,
            moved_viewers: &[],
            shown: &|_, _| None,
            update_scale: 1,
            threads: 1,
            fork: &inline_fork,
        };
        let mut out = TrackerOutput::default();
        tracker.update(&input, &mut seen, &mut out);
        tracker.send_changes(&input, &seen, &mut out);
        let updates: Vec<_> = out
            .messages()
            .iter()
            .filter(|m| m.entity == pig && out.viewers_of(m, &seen).contains(&viewer))
            .map(|m| m.update)
            .collect();
        level.entities.store.clear_sync_flags();
        if tick == 0 {
            continue;
        }
        let motion = EntityUpdate::Motion(Vec3::ZERO);
        if tick % 3 == 0 {
            assert_eq!(
                updates,
                [
                    EntityUpdate::PosRot {
                        dx: 3072,
                        dy: 0,
                        dz: 0,
                        y_rot: pack_degrees(yaw),
                        x_rot: 0,
                        on_ground: false,
                        step: Some(PathStep {
                            ticks: 3,
                            start_immediately: false
                        })
                    },
                    EntityUpdate::HeadRot(pack_degrees(yaw)),
                    motion
                ],
                "tick {tick}"
            );
        } else {
            assert_eq!(updates, [motion], "tick {tick}");
        }
    }
}
