use hybrid_base::{BlockPos, Vec3};
use hybrid_block::StateExt;
use hybrid_data::block::ids;
use hybrid_world::entity::EntityId;

use crate::level::Level;
use crate::level::tests::{flat_level, tick};
use crate::mob::brain::tests::with_tick;
use crate::mob::{Kind, MobData};

fn load(level: &mut Level, snbt: &str) -> EntityId {
    let before: Vec<EntityId> = level.entities.store.ids().collect();
    let nbt = hybrid_nbt::snbt::parse_compound(snbt).expect("snbt");
    assert!(level.load_entity(nbt));
    level
        .entities
        .store
        .ids()
        .find(|id| !before.contains(id))
        .expect("loaded")
}

fn zombie(level: &mut Level, seed: i64, pos: Vec3) -> EntityId {
    let m = MobData::new(Kind::Zombie, seed);
    crate::mob::spawn::add_mob(level, m, pos, 0.0, crate::mob::fam::SpawnReason::Command)
}

/// Runs `n` mob ticks of `id`.
fn tick_mob(level: &mut Level, id: EntityId, n: i64) {
    for time in 0..n {
        with_tick(level, id, time, |t| {
            crate::mob::tick(t.level, t.ents, t.env, t.cx, t.id);
        });
    }
}

/// A plugin's collidable state (`setCollidable`, `getCollidableExemptions`): a non-collidable
/// entity pushes and is pushed by nobody; an exemption stops both sides of one pair.
#[test]
fn collidable_state_filters_pushes() {
    let mut level = flat_level();
    let [a, b, c] = [1, 2, 3].map(|i| zombie(&mut level, i, Vec3::new(4.5, -60.0, 4.5)));
    let ents = &mut level.entities;
    let mut ids = vec![b, c];
    ents.retain_collidable(a, &mut ids);
    assert_eq!(ids, [b, c], "nothing changed: all collide");
    assert!(ents.change_paper(a, |p| p.collidable = false));
    let mut ids = vec![b, c];
    ents.retain_collidable(a, &mut ids);
    assert_eq!(ids, Vec::<EntityId>::new());
    let mut ids = vec![a, c];
    ents.retain_collidable(b, &mut ids);
    assert_eq!(ids, [c]);
    let c_uuid = ents.store.get(c).expect("c").uuid();
    assert!(ents.change_paper(a, |p| p.collidable = true));
    assert!(ents.change_paper(b, |p| p.exemptions.push(c_uuid)));
    let (mut of_b, mut of_c) = (vec![a, c], vec![a, b]);
    ents.retain_collidable(b, &mut of_b);
    ents.retain_collidable(c, &mut of_c);
    assert_eq!((of_b, of_c), (vec![a], vec![a]));
}

/// An unaware mob (`Mob.setAware(false)`, saved as Paper's `Bukkit.Aware`) runs no goals but
/// still falls.
#[test]
fn unaware_mob_thinks_nothing_but_falls() {
    let mut level = flat_level();
    let id = zombie(&mut level, 1, Vec3::new(4.5, -55.0, 4.5));
    assert!(level.entities.set_aware(id, false));
    assert!(!level.entities.aware(id));
    tick_mob(&mut level, id, 100);
    let m = level.entities.mob(id).expect("zombie");
    assert!(
        !m.goals
            .slots
            .iter()
            .chain(&m.targets.slots)
            .any(|s| s.running)
    );
    let y = level.entities.store.get(id).expect("zombie").pos().y;
    assert!(y < -59.0, "fell to the ground: {y}");
    let saved = level.save_entity(id).expect("saved");
    assert_eq!(
        saved.get(super::AWARE_KEY),
        Some(&hybrid_nbt::Tag::Byte(0))
    );
    assert!(level.entities.set_aware(id, true));
    assert!(level.entities.paper(id).is_none());
    let loaded = load(
        &mut level,
        "{id:\"minecraft:zombie\",Pos:[8.5d,-60.0d,4.5d],UUID:[I;1,2,3,4],\"Bukkit.Aware\":0b}",
    );
    assert!(!level.entities.aware(loaded));
}

/// A plugin's maximum air caps what a mob breathes back out of water and is saved as Paper's
/// `Bukkit.MaxAirSupply`.
#[test]
fn maximum_air_caps_refilling() {
    let mut level = flat_level();
    let id = zombie(&mut level, 1, Vec3::new(4.5, -60.0, 4.5));
    level.entities.mob_mut(id).expect("zombie").air = 0;
    assert!(level.entities.set_max_air(id, 100));
    tick_mob(&mut level, id, 60);
    assert_eq!(level.entities.mob(id).expect("zombie").air, 100);
    let saved = level.save_entity(id).expect("saved");
    assert_eq!(
        saved.get(super::MAX_AIR_KEY),
        Some(&hybrid_nbt::Tag::Int(100))
    );
    assert!(level.entities.set_max_air(id, 300));
    assert!(level.entities.paper(id).is_none());
    assert_eq!(
        level
            .save_entity(id)
            .expect("saved")
            .get(super::MAX_AIR_KEY),
        None
    );
}

/// Incendiary primed TNT (`Explosive.setIsIncendiary`) sets fire to the crater; Vanilla's does
/// not.
#[test]
fn incendiary_tnt_sets_fire() {
    let fires = |incendiary: Option<bool>| {
        let mut level = flat_level();
        let tnt = load(
            &mut level,
            "{id:\"minecraft:tnt\",Pos:[4.5d,-60.0d,4.5d],fuse:1s}",
        );
        level
            .entities
            .change_paper(tnt, |p| p.incendiary = incendiary);
        for _ in 0..3 {
            tick(&mut level);
        }
        let mut n = 0;
        for x in -2..12 {
            for z in -2..12 {
                for y in -64..-56 {
                    n += usize::from(level.block(BlockPos::new(x, y, z)).is(ids::FIRE));
                }
            }
        }
        n
    };
    assert_eq!(fires(None), 0);
    assert!(fires(Some(true)) > 0);
}

/// An armor stand that may not tick (`setCanTick(false)`, saved as Paper's
/// `Paper.CanTickOverride`) or not move (`setCanMove(false)`) stays in the air.
#[test]
fn stopped_armor_stand_stays_in_the_air() {
    let mut level = flat_level();
    let stand = |level: &mut Level, extra: &str| {
        load(
            level,
            &format!(
                "{{id:\"minecraft:armor_stand\",Pos:[4.5d,-55.0d,4.5d],UUID:[I;11,1,1,1]{extra}}}"
            ),
        )
    };
    let y = |level: &Level, id| level.entities.store.get(id).expect("stand").pos().y;
    let frozen = stand(&mut level, ",\"Paper.CanTickOverride\":0b");
    tick_mob(&mut level, frozen, 40);
    assert!((y(&level, frozen) + 55.0).abs() < 1e-9);
    assert_eq!(
        level
            .save_entity(frozen)
            .expect("saved")
            .get(super::CAN_TICK_KEY),
        Some(&hybrid_nbt::Tag::Byte(0))
    );
    assert!(level.entities.set_stand_ticks(frozen, true));
    assert!(level.entities.change_paper(frozen, |p| p.moves = false));
    tick_mob(&mut level, frozen, 40);
    assert!((y(&level, frozen) + 55.0).abs() < 1e-9);
    assert!(level.entities.change_paper(frozen, |p| p.moves = true));
    tick_mob(&mut level, frozen, 40);
    assert!(y(&level, frozen) < -59.0, "fell: {}", y(&level, frozen));
}

/// A horse's maximum temper from Paper's `Bukkit.MaxDomestication`; the type's own is no entry.
#[test]
fn max_domestication_loads_and_saves() {
    let mut level = flat_level();
    let horse = load(
        &mut level,
        "{id:\"minecraft:horse\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;12,1,1,1],\"Bukkit.MaxDomestication\":5}",
    );
    assert_eq!(level.entities.max_temper(horse, Kind::Horse), 5);
    let llama = load(
        &mut level,
        "{id:\"minecraft:llama\",Pos:[8.5d,-60.0d,4.5d],UUID:[I;13,1,1,1],\"Bukkit.MaxDomestication\":30}",
    );
    assert!(level.entities.paper(llama).is_none());
    assert!(level.entities.set_max_domestication(horse, 100));
    assert!(level.entities.paper(horse).is_none());
    assert_eq!(
        level
            .save_entity(horse)
            .expect("saved")
            .get(super::MAX_DOMESTICATION_KEY),
        None
    );
}

/// A zombie that may pick up loot leaves an item mobs may not pick up (`setCanMobPickup`).
#[test]
fn mobs_leave_items_they_may_not_pick_up() {
    let left = |blocked: bool| {
        let mut level = flat_level();
        let zombie = load(
            &mut level,
            "{id:\"minecraft:zombie\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;14,1,1,1],CanPickUpLoot:1b}",
        );
        let item = load(
            &mut level,
            "{id:\"minecraft:item\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;15,1,1,1],PickupDelay:0s,\
             Item:{id:\"minecraft:diamond_sword\",count:1}}",
        );
        level
            .entities
            .change_paper(item, |p| p.mob_pickup = !blocked);
        tick_mob(&mut level, zombie, 5);
        let zombie = level.entities.mob(zombie).expect("zombie");
        zombie
            .equipment
            .get(crate::item::EquipmentSlot::MainHand)
            .is_empty()
    };
    assert!(!left(false));
    assert!(left(true));
}

/// Bukkit's derailed velocity modifier scales a minecart's motion off rails on the ground.
#[test]
fn derailed_modifier_scales_motion() {
    let moved = |stop: bool| {
        let mut level = flat_level();
        let cart = load(
            &mut level,
            "{id:\"minecraft:minecart\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;16,1,1,1],Motion:[0.3d,0.0d,0.0d],OnGround:1b}",
        );
        if stop {
            level
                .entities
                .change_paper(cart, |p| p.cart.derailed = Vec3::ZERO);
        }
        for time in 0..2 {
            with_tick(&mut level, cart, time, |t| {
                crate::minecart::tick(t.level, t.ents, t.env, t.cx, t.id);
            });
        }
        level.entities.store.get(cart).expect("cart").pos().x - 4.5
    };
    assert!(moved(false) > 0.1);
    assert!(moved(true).abs() < 1e-9);
}

/// Paper's spawn reason and origin come in with an entity and are saved with it again; a
/// reason without a counterpart here stays with the other server's keys as it was.
#[test]
fn spawn_reason_and_origin_round_trip() {
    let mut level = flat_level();
    let id = load(
        &mut level,
        "{id:\"minecraft:zombie\",Pos:[8.5d,-60.0d,4.5d],UUID:[I;1,2,3,4],\
         \"Paper.SpawnReason\":\"SPAWNER\",\"Paper.Origin\":[1.0d,2.0d,3.0d]}",
    );
    let info = level.entities.spawn_info(id).expect("spawn info");
    assert_eq!(info.reason, 3);
    assert_eq!(info.origin, Some(Vec3::new(1.0, 2.0, 3.0)));
    assert!(
        level.entities.foreign_data(id).is_none(),
        "taken out of the foreign keys"
    );
    let saved = level.save_entity(id).expect("saved");
    assert_eq!(
        saved.get("Paper.SpawnReason").and_then(|t| t.as_str()),
        Some("SPAWNER")
    );
    assert!(saved.get("Paper.Origin").is_some());
    let other = load(
        &mut level,
        "{id:\"minecraft:zombie\",Pos:[8.5d,-60.0d,4.5d],UUID:[I;5,6,7,8],\
         \"Paper.SpawnReason\":\"INFECTION\"}",
    );
    assert!(level.entities.spawn_info(other).is_none());
    let saved = level.save_entity(other).expect("saved");
    assert_eq!(
        saved.get("Paper.SpawnReason").and_then(|t| t.as_str()),
        Some("INFECTION")
    );
}

/// Per spawn event: the spawn reason the event's entity reads (Paper's
/// `getEntitySpawnReason`), as the event's cause and as recorded on the entity.
#[derive(Default)]
struct SpawnReasons(std::sync::Mutex<Vec<(u32, Option<u8>)>>);

impl crate::hooks::GameHooks for SpawnReasons {
    fn wants(&self, kind: crate::hooks::EventKind) -> bool {
        kind == crate::hooks::EventKind::EntitySpawn
    }

    fn event(&self, world: crate::hooks::HookWorld<'_>, event: &mut crate::hooks::Event) {
        let entities = world.entities.or(world.level.map(|l| &*l.entities));
        let recorded = entities.and_then(|e| {
            let id = e.store.by_uuid(event.entity)?;
            e.spawn_info(id).map(|i| i.reason)
        });
        self.0.lock().unwrap().push((event.cause, recorded));
    }
}

/// As on Paper, a plugin's spawn reads its reason (`PLUGIN`, Bukkit's `CUSTOM`) in its
/// spawn event already, and keeps it after.
#[test]
fn spawn_reason_is_readable_in_the_spawn_event() {
    use crate::hooks::codes::spawn_reason;
    let mut level = flat_level();
    let hooks = std::sync::Arc::new(SpawnReasons::default());
    level.set_hooks(hooks.clone());
    let at = Vec3::new(0.5, -59.0, 0.5);
    let mob = crate::mob::prepare_mob(
        &mut level,
        None,
        crate::mob::Kind::Zombie,
        at,
        crate::survival::Difficulty::Normal,
        true,
        None,
    );
    let id = mob.spawn(&mut level, at, spawn_reason::PLUGIN, |_, _| {});
    crate::block::tnt::spawn_primed(&mut level, at, None, Some(|_| 80));
    let plugin = u8::try_from(spawn_reason::PLUGIN).unwrap();
    assert_eq!(
        *hooks.0.lock().unwrap(),
        vec![
            (spawn_reason::PLUGIN, Some(plugin)),
            (spawn_reason::DEFAULT, Some(0))
        ]
    );
    assert_eq!(
        level.entities.spawn_info(id).map(|i| i.reason),
        Some(plugin)
    );
}

/// An entity a plugin made not persistent (`Entity.setPersistent(false)`) is left out when its
/// chunk's entities are written; the others stay.
#[test]
fn unsaved_entity_is_not_written() {
    let mut level = flat_level();
    let kept = load(
        &mut level,
        "{id:\"minecraft:block_display\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;14,1,1,1]}",
    );
    let gone = load(
        &mut level,
        "{id:\"minecraft:block_display\",Pos:[5.5d,-60.0d,4.5d],UUID:[I;15,1,1,1]}",
    );
    assert!(level.entities.saved(gone));
    assert!(level.entities.change_paper(gone, |p| p.saved = false));
    assert!(!level.entities.saved(gone));
    assert!(level.entities.saved(kept));
    level.save(false);
    let stored = level
        .chunks
        .stored_entities(hybrid_base::ChunkPos::new(0, 0));
    assert_eq!(stored.len(), 1);
}

/// Paper's trader drinks and Bukkit's piglin item lists come in with an entity, change its
/// state and are saved again; back at the default the key is gone.
#[test]
fn trader_drinks_and_piglin_items_round_trip() {
    use crate::plugin_state::more::{DRINK_MILK_KEY, INTEREST_KEY, PiglinItems};
    let mut level = flat_level();
    let trader = load(
        &mut level,
        "{id:\"minecraft:wandering_trader\",Pos:[4.5d,-60.0d,4.5d],UUID:[I;16,1,1,1],\
         \"Paper.CanDrinkMilk\":0b}",
    );
    let more = level.entities.paper(trader).expect("state").more.clone();
    assert!(!more.trader_milk);
    assert!(more.trader_potion);
    let saved = level.save_entity(trader).expect("saved");
    assert!(matches!(
        saved.get(DRINK_MILK_KEY),
        Some(hybrid_nbt::Tag::Byte(0))
    ));
    assert!(level.entities.set_trader_drinks(trader, true, true));
    assert!(level.entities.paper(trader).is_none());
    let saved = level.save_entity(trader).expect("saved");
    assert!(saved.get(DRINK_MILK_KEY).is_none());

    let piglin = load(
        &mut level,
        "{id:\"minecraft:piglin\",Pos:[8.5d,-60.0d,4.5d],UUID:[I;17,1,1,1],\
         \"Bukkit.BarterList\":[\"minecraft:diamond\",\"minecraft:no_such_item\"]}",
    );
    let diamond = hybrid_data::item::ItemId::by_name("minecraft:diamond")
        .expect("diamond")
        .0;
    let items = |level: &Level, list| level.entities.piglin_items(piglin, list);
    assert_eq!(items(&level, PiglinItems::Barter), vec![diamond]);
    assert_eq!(items(&level, PiglinItems::Interest), Vec::<u16>::new());
    assert!(
        level
            .entities
            .set_piglin_items(piglin, PiglinItems::Interest, vec![diamond])
    );
    let saved = level.save_entity(piglin).expect("saved");
    assert!(saved.get(INTEREST_KEY).is_some());
    assert!(
        !level
            .entities
            .set_piglin_items(trader, PiglinItems::Barter, vec![diamond])
    );
}

#[test]
fn death_listener_can_remove_the_falling_mob_during_its_tick() {
    use crate::hooks::{Event, EventKind, GameHooks};
    use crate::output::Effect;
    use crate::state::Entities;

    struct Listener;
    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntityDrops
        }

        fn event_entities(&self, _: Option<&Level>, entities: &mut Entities, event: &mut Event) {
            let id = entities.store.by_uuid(event.entity).expect("dying mob");
            assert!(entities.remove_by_plugin(id));
            assert!(entities.store.by_uuid(event.entity).is_none());
            assert!(!entities.remove_by_plugin(id));
            event.value = 7;
        }
    }

    let mut level = flat_level();
    let id = load(&mut level, r#"{id:"minecraft:pig",Pos:[4.5d,0d,4.5d]}"#);
    let uuid = level.entities.store.get(id).expect("pig").uuid();
    level.set_hooks(std::sync::Arc::new(Listener));
    let mut xp = 0;
    for time in 0..100 {
        with_tick(&mut level, id, time, |t| {
            crate::mob::tick(t.level, t.ents, t.env, t.cx, t.id);
            for effect in t.env.out.iter() {
                match effect {
                    Effect::Experience { amount, cause, .. } => {
                        assert_eq!(cause.source, uuid);
                        xp += amount;
                    }
                    Effect::DyingPose(_) => panic!("removed mob received a dying pose"),
                    _ => {}
                }
            }
        });
        if !level.entities.store.contains(id) {
            break;
        }
    }
    assert_eq!(xp, 7);
    assert!(!level.entities.store.contains(id));
    assert_eq!(level.entities.take_destroyed(), vec![uuid]);
}

#[test]
fn dismount_listener_removes_seat_once() {
    use crate::hooks::{Event, EventKind, GameHooks};
    use crate::state::Entities;
    use hybrid_world::entity::EntityFlags;

    struct Listener;
    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::VehicleExit
        }

        fn event_entities(&self, _: Option<&Level>, entities: &mut Entities, event: &mut Event) {
            let seat = entities.store.by_uuid(event.other).expect("seat");
            let rider = entities.store.by_uuid(event.entity).expect("rider");
            assert_eq!(entities.vehicle_of(rider), Some(seat));
            assert!(entities.remove_by_plugin(seat));
            assert!(!entities.remove_by_plugin(seat));
        }
    }

    let mut level = flat_level();
    let seat = load(
        &mut level,
        r#"{id:"minecraft:armor_stand",Pos:[4.5d,0d,4.5d]}"#,
    );
    let uuid = level.entities.store.get(seat).expect("seat").uuid();
    let rider = crate::block::spawner_tests::add_player(
        &mut level,
        Vec3::new(4.5, 0.0, 4.5),
        hybrid_config::GameMode::Survival,
    );
    level.set_hooks(std::sync::Arc::new(Listener));
    with_tick(&mut level, rider, 0, |t| {
        assert!(crate::riding::start_riding(
            t.ents, t.env, rider, seat, true
        ));
        assert_eq!(crate::riding::stop_riding(t.ents, t.env, rider), Some(seat));
        assert_eq!(crate::riding::stop_riding(t.ents, t.env, rider), None);
        assert!(!t.ents.store.contains(seat));
        assert_eq!(t.ents.take_destroyed(), vec![uuid]);
        assert!(
            !t.ents
                .player(rider)
                .expect("player")
                .connection
                .movement
                .passenger
        );
        assert!(
            !t.ents
                .store
                .get(rider)
                .expect("rider")
                .flags()
                .contains(EntityFlags::PASSENGER)
        );
    });
}

/// A pickup listener that removes the item (a plugin that takes it itself): the mob gets
/// nothing, so the item exists nowhere twice.
#[test]
fn pickup_listener_that_removes_the_item_leaves_the_mob_empty_handed() {
    use crate::hooks::{Event, EventKind, GameHooks};
    use crate::state::Entities;

    struct Listener;
    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntityPickupItem
        }

        fn event_entities(&self, _: Option<&Level>, entities: &mut Entities, event: &mut Event) {
            let item = entities.store.by_uuid(event.other).expect("item");
            assert!(entities.remove_by_plugin(item));
        }
    }

    let mut level = flat_level();
    let zombie = load(
        &mut level,
        r#"{id:"minecraft:zombie",Pos:[4.5d,0d,4.5d],CanPickUpLoot:1b}"#,
    );
    let item = load(
        &mut level,
        r#"{id:"minecraft:item",Pos:[4.5d,0d,4.5d],PickupDelay:0s,Item:{id:"minecraft:iron_sword",count:1}}"#,
    );
    level.set_hooks(std::sync::Arc::new(Listener));
    with_tick(&mut level, zombie, 0, |t| {
        let rules = crate::mob::equipment::PickupRules::default();
        crate::mob::equipment::pick_up_items(t, &rules, None, (1.0, 0.0, 1.0));
    });
    assert!(!level.entities.store.contains(item));
    let held = &level.entities.mob(zombie).expect("zombie").equipment.items;
    assert!(held.iter().all(crate::item::ItemStack::is_empty));
}
