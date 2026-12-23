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
    assert_eq!(saved.get(super::AWARE_KEY), Some(&hybrid_nbt::Tag::Byte(0)));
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
    // `/data get entity` shows it at once.
    let shown = crate::mob::nbt_save_full(None, &level.entities, id).unwrap();
    assert_eq!(
        shown.get("Paper.SpawnReason").and_then(|t| t.as_str()),
        Some("CUSTOM")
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

/// What piglins, allays and chested horses carry drops with the loot: a listener sees it in the
/// drops and still in the mob, what it puts there is gone, and drops it clears stay cleared.
#[test]
fn a_death_listener_sees_and_changes_what_the_mob_carries() {
    use crate::hooks::{Event, EventKind, GameHooks};
    use crate::output::Effect;
    use crate::state::Entities;

    struct Listener(bool);
    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntityDrops
        }

        fn event_entities(&self, _: Option<&Level>, entities: &mut Entities, event: &mut Event) {
            assert_eq!(event.item.matches("minecraft:gold_ingot").count(), 1);
            let id = entities.store.by_uuid(event.entity).expect("dying mob");
            let m = entities.mob_mut(id).expect("mob");
            let held = match crate::mob::inventory_mut(m) {
                Some(slots) => &mut slots[0],
                None => &mut crate::mob::fam::companion::st_mut(m).inventory[0],
            };
            assert_eq!(held.count, 3);
            held.count = 64;
            if self.0 {
                event.item_out = Some("[]".to_owned());
            }
        }
    }

    let gold = r#"{id:"minecraft:gold_ingot",count:3}"#;
    for (mob, chest) in [
        (format!(r#"id:"minecraft:piglin",Inventory:[{gold}]"#), 0),
        (format!(r#"id:"minecraft:allay",Inventory:[{gold}]"#), 0),
        (
            r#"id:"minecraft:donkey",ChestedHorse:1b,Items:[{Slot:0b,id:"minecraft:gold_ingot",count:3}]"#
                .to_owned(),
            1,
        ),
    ] {
        for cleared in [false, true] {
            let mut level = flat_level();
            let id = load(&mut level, &format!("{{{mob},Pos:[4.5d,0d,4.5d]}}"));
            level.set_hooks(std::sync::Arc::new(Listener(cleared)));
            let dropped = with_tick(&mut level, id, 0, |t| {
                let source = crate::state::damage::DamageSource::of(t.env.types.generic);
                crate::mob::combat::blame_and_die(t.level, t.ents, t.env, t.cx, id, source);
                let drops = t.env.out.iter().filter_map(|e| match e {
                    Effect::DropItem { stack, .. } => Some(stack.count),
                    _ => None,
                });
                drops.collect::<Vec<_>>()
            });
            let expected = [3, 1];
            assert_eq!(dropped, if cleared { &[][..] } else { &expected[..=chest] }, "{mob}");
            let m = level.entities.mob(id).expect("still dying");
            assert!(crate::mob::inventory(m).is_none_or(|i| i.iter().all(hybrid_item::ItemStack::is_empty)));
            assert!(crate::menu::mount_chest(m, 0).is_none());
        }
    }
}

/// A mob whose death a plugin cancels lives on with the event's health and exactly what it had,
/// whatever the plugin did to the drops: nothing drops, no death is announced.
#[test]
fn a_cancelled_death_leaves_the_mob_as_it_was() {
    use crate::hooks::{Dying, EventKind, GameHooks, HookWorld};
    use crate::output::Effect;
    use crate::state::Entities;

    struct Listener;
    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            matches!(
                kind,
                EventKind::EntityDying | EventKind::EntityDeath | EventKind::EntityDrops
            )
        }

        fn entity_dying(&self, _: Option<&Level>, entities: &mut Entities, dying: &mut Dying) {
            let id = entities.store.by_uuid(dying.entity).expect("dying mob");
            let kept = |s: &hybrid_item::ItemStack| s.is_empty();
            let m = entities.mob(id).expect("mob");
            assert!(!m.equipment.items.iter().all(kept) || !dying.drops.is_empty());
            dying.drops.clear();
            dying.drops_changed = true;
            dying.revive_health = 7.0;
            dying.cancelled = true;
        }

        fn entity_death(&self, _: HookWorld<'_>, _: u128, _: &str, _: &str, _: Option<u128>) {
            panic!("a cancelled death was announced");
        }

        fn event_entities(&self, _: Option<&Level>, _: &mut Entities, _: &mut crate::hooks::Event) {
            panic!("a cancelled death dropped items");
        }
    }

    let gold = r#"{id:"minecraft:gold_ingot",count:3}"#;
    let helmet = r#"equipment:{head:{id:"minecraft:iron_helmet",count:1}},drop_chances:{head:2f}"#;
    for mob in [
        format!(r#"id:"minecraft:piglin",Inventory:[{gold}]"#),
        format!(r#"id:"minecraft:allay",Inventory:[{gold}]"#),
        format!(r#"id:"minecraft:zombie",{helmet}"#),
        format!(r#"id:"minecraft:fox",equipment:{{mainhand:{gold}}}"#),
        r#"id:"minecraft:donkey",ChestedHorse:1b,Items:[{Slot:0b,id:"minecraft:gold_ingot",count:3}]"#
            .to_owned(),
        r#"id:"minecraft:enderman",carriedBlockState:{Name:"minecraft:dirt"}"#.to_owned(),
    ] {
        let mut level = flat_level();
        let id = load(&mut level, &format!("{{{mob},Pos:[4.5d,0d,4.5d]}}"));
        let before = level.entities.mob(id).expect("mob").equipment.clone();
        let carried = |level: &mut Level| {
            let m = level.entities.mob_mut(id).expect("mob");
            (
                crate::mob::inventory(m).map(<[_]>::to_vec),
                crate::menu::mount_chest(m, 0).cloned(),
                crate::mob::fam::classic::try_enderman_mut(m).map(|e| *e.carried),
            )
        };
        let had = carried(&mut level);
        level.set_hooks(std::sync::Arc::new(Listener));
        with_tick(&mut level, id, 0, |t| {
            let source = crate::state::damage::DamageSource::of(t.env.types.generic);
            t.mob().health = 0.0;
            crate::mob::combat::blame_and_die(t.level, t.ents, t.env, t.cx, id, source);
            assert!(
                !t.env.out.iter().any(|e| matches!(
                    e,
                    Effect::DropItem { .. } | Effect::Experience { .. } | Effect::Died { .. }
                )),
                "{mob}"
            );
        });
        assert_eq!(carried(&mut level), had, "{mob}");
        let m = level.entities.mob(id).expect("alive");
        assert!(!m.dead && m.health == 7.0f32.min(m.max_health()), "{mob}");
        assert_eq!(m.equipment.items, before.items, "{mob}");
    }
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

/// A removed seat on a player (`Entity.setRemoved`): the living rider gets off at the higher
/// of its and the seat's height, as on Paper; a non-living passenger getting off stays where
/// it is (only `LivingEntity.stopRiding` places it).
#[test]
fn removed_seat_drops_living_rider_at_seat_height() {
    let mut level = flat_level();
    let mode = hybrid_config::GameMode::Survival;
    let carrier =
        crate::block::spawner_tests::add_player(&mut level, Vec3::new(4.5, 0.0, 4.5), mode);
    let rider = crate::block::spawner_tests::add_player(&mut level, Vec3::new(4.5, 0.0, 4.5), mode);
    let seat = load(
        &mut level,
        r#"{id:"minecraft:area_effect_cloud",Pos:[4.5d,0d,4.5d],UUID:[I;7,7,7,1],Radius:0f}"#,
    );
    let boat = load(
        &mut level,
        r#"{id:"minecraft:oak_boat",Pos:[8.5d,-60d,8.5d],UUID:[I;7,7,7,2]}"#,
    );
    let display = load(
        &mut level,
        r#"{id:"minecraft:text_display",Pos:[8.5d,-60d,8.5d],UUID:[I;7,7,7,3]}"#,
    );
    with_tick(&mut level, rider, 0, |t| {
        assert!(crate::riding::start_riding(
            t.ents, t.env, seat, carrier, true
        ));
        assert!(crate::riding::start_riding(
            t.ents, t.env, rider, seat, true
        ));
        let data = t.env.data;
        crate::riding::position_riders_of(data, t.ents, carrier);
        crate::riding::position_riders_of(data, t.ents, seat);
        let y = |ents: &crate::state::Entities, id| ents.store.get(id).expect("entity").pos().y;
        let seat_y = y(t.ents, seat);
        assert!(y(t.ents, rider) < seat_y);
        crate::riding::eject_from_removed(t.ents, Some(t.level), seat, true);
        assert_eq!(t.ents.vehicle_of(rider), None);
        assert_eq!(y(t.ents, rider), seat_y);

        assert!(crate::riding::start_riding(
            t.ents, t.env, display, boat, true
        ));
        crate::riding::position_riders_of(data, t.ents, boat);
        let at = t.ents.store.get(display).expect("display").pos();
        assert_eq!(
            crate::riding::stop_riding(t.ents, t.env, display),
            Some(boat)
        );
        assert_eq!(t.ents.store.get(display).expect("display").pos(), at);
    });
}

/// A listener that removes the vehicle in a passenger's exit event: that passenger stays where
/// it is, the other one gets off as off a removed vehicle. Removed again in the other one's
/// (nested) event, the vehicle is gone before that one is placed, as on Paper. Either way each
/// passenger gets one event.
#[test]
fn exit_listener_removing_the_vehicle_places_the_other_passenger() {
    for (always, other_y) in [(false, -55.0), (true, -55.5)] {
        remove_in_exit_event(always, other_y);
    }
}

/// Two pigs lower than their boat, the first gets off: `always` removes the boat in every exit
/// event, else only in the first.
fn remove_in_exit_event(always: bool, other_y: f64) {
    use crate::hooks::{Event, EventKind, GameHooks};
    use crate::state::Entities;
    use std::sync::{Arc, Mutex};

    /// The exits and the `entity_dismount` game events with their positions.
    #[derive(Default)]
    struct Seen(Mutex<Vec<u128>>, Mutex<Vec<(u128, [f64; 3])>>);
    struct Listener(bool, Arc<Seen>);
    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            matches!(kind, EventKind::VehicleExit | EventKind::GenericGameEvent)
        }

        fn event(&self, _: crate::hooks::HookWorld<'_>, event: &mut Event) {
            if event.key == "minecraft:entity_dismount" {
                let mut heard = self.1.1.lock().expect("heard");
                heard.push((event.entity, event.to.pos));
            }
        }

        fn event_entities(&self, level: Option<&Level>, ents: &mut Entities, event: &mut Event) {
            let nested = {
                let mut exits = self.1.0.lock().expect("exits");
                exits.push(event.entity);
                exits.len() > 1
            };
            if nested && !self.0 {
                return;
            }
            let boat = ents.store.by_uuid(event.other).expect("boat");
            assert!(ents.remove_by_plugin_in(level, boat));
            assert!(ents.store.by_uuid(event.other).is_none());
        }
    }

    let mut level = flat_level();
    let mut add = |kind: &str, y: f64, uuid: i32| {
        load(
            &mut level,
            &format!(r#"{{id:"{kind}",Pos:[4.5d,{y}d,4.5d],UUID:[I;0,0,0,{uuid}]}}"#),
        )
    };
    let boat = add("minecraft:oak_boat", -55.0, 1);
    let first = add("minecraft:pig", -55.5, 2);
    let second = add("minecraft:pig", -55.5, 3);
    let seen = Arc::new(Seen::default());
    level.set_hooks(Arc::new(Listener(always, Arc::clone(&seen))));
    with_tick(&mut level, first, 0, |t| {
        for pig in [first, second] {
            assert!(crate::riding::start_riding(t.ents, t.env, pig, boat, true));
        }
        assert_eq!(crate::riding::stop_riding(t.ents, t.env, first), Some(boat));
        let y = |id| t.ents.store.get(id).expect("pig").pos().y;
        assert_eq!((y(first), y(second)), (-55.5, other_y));
        for pig in [first, second] {
            assert_eq!(t.ents.vehicle_of(pig), None);
        }
        assert_eq!(t.ents.take_destroyed(), vec![1]);
        let dismount = crate::game_events::events().entity_dismount;
        assert!(!t.env.out.iter().any(
            |e| matches!(e, crate::output::Effect::GameEvent { event, .. } if *event == dismount)
        ));
    });
    assert_eq!(*seen.0.lock().expect("exits"), [2, 3]);
    level.post_dismounts();
    level.post_dismounts();
    let mut heard = seen.1.lock().expect("heard").clone();
    heard.sort_by_key(|&(passenger, _)| passenger);
    let at = [4.5, -55.0, 4.5];
    assert_eq!(heard, [(2, at), (3, at)]);
}

/// What the exit listener of [`ride_with_exits`] does; all but `Allow` cancel every exit.
#[derive(Clone, Copy, PartialEq)]
enum OnExit {
    Allow,
    Cancel,
    RemovePassenger,
    RemoveVehicle,
}

/// The exits, the `entity_dismount` game events (who, where) and the causes of the teleports a
/// listener saw.
#[derive(Default)]
struct Exits {
    on: std::sync::Mutex<Option<OnExit>>,
    left: std::sync::Mutex<Vec<(u128, u128)>>,
    dismounts: std::sync::Mutex<Vec<(u128, [f64; 3])>>,
    teleports: std::sync::Mutex<Vec<u32>>,
}

impl crate::hooks::GameHooks for Exits {
    fn wants(&self, kind: crate::hooks::EventKind) -> bool {
        use crate::hooks::EventKind;
        matches!(
            kind,
            EventKind::VehicleExit | EventKind::GenericGameEvent | EventKind::PlayerTeleport
        )
    }

    fn event(&self, _: crate::hooks::HookWorld<'_>, event: &mut crate::hooks::Event) {
        if event.key == "minecraft:entity_dismount" {
            let mut dismounts = self.dismounts.lock().expect("dismounts");
            dismounts.push((event.entity, event.to.pos));
        } else if event.kind == crate::hooks::EventKind::PlayerTeleport {
            self.teleports.lock().expect("teleports").push(event.cause);
        }
    }

    fn event_entities(
        &self,
        level: Option<&Level>,
        ents: &mut crate::state::Entities,
        event: &mut crate::hooks::Event,
    ) {
        assert!(
            level.is_some() || ents.removing.is_empty(),
            "the handler of a removal reads blocks"
        );
        let pair = (event.entity, event.other);
        self.left.lock().expect("left").push(pair);
        let on = self.on.lock().expect("on").expect("set");
        event.cancelled = on != OnExit::Allow;
        let gone = match on {
            OnExit::Allow | OnExit::Cancel => return,
            OnExit::RemovePassenger => event.entity,
            OnExit::RemoveVehicle => event.other,
        };
        let id = ents.store.by_uuid(gone).expect("still there");
        if ents.player(id).is_some() {
            return;
        }
        assert!(ents.remove_by_plugin_in(level, id));
        assert!(ents.store.by_uuid(gone).is_none());
    }
}

/// A boat (UUID 1) with a pig (2) that carries a chicken (3).
fn ride_with_exits(on: OnExit) -> (Level, [EntityId; 3], std::sync::Arc<Exits>) {
    let mut level = flat_level();
    let mut add = |kind: &str, uuid: i32| {
        load(
            &mut level,
            &format!(r#"{{id:"{kind}",Pos:[4.5d,-55.0d,4.5d],UUID:[I;0,0,0,{uuid}]}}"#),
        )
    };
    let ids = [
        add("minecraft:oak_boat", 1),
        add("minecraft:pig", 2),
        add("minecraft:chicken", 3),
    ];
    let [boat, pig, chicken] = ids;
    with_tick(&mut level, pig, 0, |t| {
        for (rider, on) in [(pig, boat), (chicken, pig)] {
            assert!(crate::riding::start_riding(t.ents, t.env, rider, on, true));
        }
    });
    let exits = std::sync::Arc::new(Exits::default());
    *exits.on.lock().expect("on") = Some(on);
    level.set_hooks(exits.clone());
    (level, ids, exits)
}

/// A removed passenger gets off first (`Entity.setRemoved`), then what rides it: one exit event
/// and one `entity_dismount` each, whether the handler cancels, removes the same entity again
/// or removes the vehicle. The entity goes once and nothing else is lost.
#[test]
fn a_removed_passenger_leaves_its_vehicle_once() {
    for on in [
        OnExit::Cancel,
        OnExit::RemovePassenger,
        OnExit::RemoveVehicle,
    ] {
        for plugin in [true, false] {
            let (mut level, [boat, pig, chicken], exits) = ride_with_exits(on);
            if plugin {
                assert!(level.remove_by_plugin(pig));
                assert!(!level.remove_by_plugin(pig));
            } else {
                // The end of the death animation.
                level.entities.mob_mut(pig).expect("pig").removed = true;
                let mut ents = level.lend_entities();
                ents.despawn_removed_mob(Some(&level), pig);
                level.return_entities(ents);
            }
            level.post_dismounts();
            let ents = &mut level.entities;
            assert!(!ents.store.contains(pig));
            assert_eq!(ents.store.contains(boat), on != OnExit::RemoveVehicle);
            assert_eq!(ents.store.contains(chicken), on != OnExit::RemovePassenger);
            assert!(ents.riding_is_empty());
            assert!(ents.removing.is_empty() && ents.leaving.is_empty());
            let mut destroyed = ents.take_destroyed();
            destroyed.sort_unstable();
            let expected: &[u128] = match on {
                OnExit::Allow | OnExit::Cancel => &[2],
                OnExit::RemovePassenger => &[2, 3],
                OnExit::RemoveVehicle => &[1, 2],
            };
            assert_eq!(destroyed, expected);
            assert_eq!(*exits.left.lock().expect("left"), [(2, 1), (3, 2)]);
            let dismounts = exits.dismounts.lock().expect("dismounts");
            let who: Vec<u128> = dismounts.iter().map(|&(who, _)| who).collect();
            assert_eq!(who, [2, 3]);
            assert_eq!(dismounts[0].1, [4.5, -55.0, 4.5]);
        }
    }
}

/// Entities unloaded with their chunk stay on their vehicles: no exit event, no game event.
#[test]
fn unloading_a_passenger_fires_no_exit() {
    let (mut level, [_, pig, chicken], exits) = ride_with_exits(OnExit::Cancel);
    for id in [chicken, pig] {
        level.entities.despawn_kept(id);
    }
    level.post_dismounts();
    assert!(exits.left.lock().expect("left").is_empty());
    assert!(exits.dismounts.lock().expect("dismounts").is_empty());
}

/// A cancelled exit puts the passenger back, but `removeVehicle` still posts its
/// `entity_dismount`.
#[test]
fn a_cancelled_exit_still_posts_the_dismount() {
    let (mut level, [boat, pig, _], exits) = ride_with_exits(OnExit::Cancel);
    let at = level.entities.store.get(boat).expect("boat").pos();
    with_tick(&mut level, pig, 0, |t| {
        assert_eq!(crate::riding::stop_riding(t.ents, t.env, pig), None);
        assert_eq!(t.ents.vehicle_of(pig), Some(boat));
    });
    level.post_dismounts();
    let dismounts = exits.dismounts.lock().expect("dismounts");
    assert_eq!(*dismounts, [(2, [at.x, at.y, at.z])]);
}

/// A quitting player takes its vehicle stack along (it is saved with the player): the player
/// and the other passengers get off with their events in Paper's order, asked again by the
/// vehicle's removal where a plugin cancelled it, and nothing of the stack stays behind even when
/// the handlers remove the vehicles. What rides the player gets off before it is saved and stays.
#[test]
fn a_quitting_player_takes_its_whole_vehicle_stack() {
    const PLAYER: u128 = 0xABCD;
    const HAT: (u128, u128) = (4, PLAYER);
    const ON_BOAT: (u128, u128) = (PLAYER, 1);
    type Case = (OnExit, bool, &'static [(u128, u128)]);
    let cases: [Case; 4] = [
        (OnExit::Allow, false, &[HAT, ON_BOAT, (3, 2), (2, 1)]),
        (
            OnExit::Cancel,
            false,
            &[HAT, ON_BOAT, (3, 2), ON_BOAT, (2, 1), HAT],
        ),
        (
            OnExit::RemoveVehicle,
            false,
            &[HAT, ON_BOAT, (2, 1), (3, 2), HAT],
        ),
        (
            OnExit::RemoveVehicle,
            true,
            &[HAT, (PLAYER, 3), (3, 2), (2, 1), HAT],
        ),
    ];
    for (on, on_top, expected) in cases {
        let (mut level, [boat, pig, chicken], exits) = ride_with_exits(on);
        let seat = Vec3::new(4.5, -55.0, 4.5);
        let player = crate::block::spawner_tests::add_player(
            &mut level,
            seat,
            hybrid_config::GameMode::Survival,
        );
        let vehicle = if on_top { chicken } else { boat };
        level.entities.add_passenger(player, vehicle, true);
        let bat = load(
            &mut level,
            r#"{id:"minecraft:bat",Pos:[4.5d,-55.0d,4.5d],UUID:[I;0,0,0,4]}"#,
        );
        level.entities.add_passenger(bat, player, false);
        level.disconnect_riders(player);
        level.remove_root_vehicle(player);
        assert_eq!(*exits.left.lock().expect("left"), expected);
        let allowed = on == OnExit::Allow;
        assert_eq!(level.entities.vehicle_of(player), None);
        assert_eq!(level.entities.vehicle_of(bat).is_some(), !allowed);
        for id in [boat, pig, chicken] {
            assert!(!level.entities.store.contains(id));
        }
        // A cancelled exit places the player nowhere.
        let dismount = crate::hooks::codes::teleport_cause::DISMOUNT;
        let teleports = exits.teleports.lock().expect("teleports").clone();
        assert_eq!(teleports, vec![dismount; usize::from(allowed)]);
        let at = level.entities.store.get(player).expect("player").pos();
        assert_eq!(at != seat, allowed);
        level.despawn(player);
        assert!(level.entities.store.contains(bat));
        assert!(level.entities.riding_is_empty() && level.entities.removing.is_empty());
    }
}

/// A rail or a sinking boat that ejects asks the plugins: a cancelled exit keeps the passenger.
#[test]
fn a_cancelled_exit_survives_an_eject() {
    for on in [OnExit::Allow, OnExit::Cancel] {
        let (mut level, [boat, pig, _], exits) = ride_with_exits(on);
        with_tick(&mut level, pig, 0, |t| {
            crate::riding::eject_passengers(t.ents, t.env, boat);
        });
        let stays = level.entities.vehicle_of(pig) == Some(boat);
        assert_eq!(stays, on == OnExit::Cancel);
        assert_eq!(*exits.left.lock().expect("left"), [(2, 1)]);
    }
}

/// A removed passenger is heard getting off a happy ghast, whose home is cleared, and off a
/// cushion; not off a cushion that is removed itself.
#[test]
fn a_removed_passenger_is_heard_getting_off() {
    use crate::state::entities::LeftBehind;
    use hybrid_data::names::sound_event;

    for (kind, remove_vehicle, expected) in [
        (
            "happy_ghast",
            false,
            Some(sound_event::ENTITY_HAPPY_GHAST_HARNESS_GOGGLES_UP),
        ),
        ("cushion", false, Some(sound_event::ENTITY_CUSHION_GET_UP)),
        ("cushion", true, None),
    ] {
        let mut level = flat_level();
        let vehicle = load(
            &mut level,
            &format!(
                r#"{{id:"minecraft:{kind}",Pos:[4.5d,-55.0d,4.5d],block_pos:[I;4,-55,4],UUID:[I;1,1,1,1]}}"#
            ),
        );
        let pig = load(
            &mut level,
            r#"{id:"minecraft:pig",Pos:[4.5d,-55.0d,4.5d],UUID:[I;1,1,1,2]}"#,
        );
        level.entities.add_passenger(pig, vehicle, false);
        if let Some(m) = level.entities.mob_mut(vehicle) {
            m.restrict_radius = 64;
        }
        let gone = if remove_vehicle { vehicle } else { pig };
        assert!(level.entities.remove_by_plugin(gone));
        if let Some(m) = level.entities.mob(vehicle) {
            assert_eq!(m.restrict_radius, -1);
        }
        let heard = level.entities.left_behind.iter().find_map(|l| match l {
            LeftBehind::Sound { sound, .. } => Some(*sound),
            _ => None,
        });
        let expected = expected.map(crate::decoration::hanging::sound_id);
        assert_eq!(heard, expected, "{kind}");
        level.post_dismounts();
        assert!(level.entities.left_behind.is_empty());
    }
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

/// A transform event's new mob is made before the event (as Paper makes it) but not added:
/// handlers find it with the old one's item while the plugins' entity queries leave it out.
/// Cancelled, it goes without a trace and the old mob keeps its item; otherwise it is the
/// only one left with it, with no item dropped either way.
#[test]
fn cancelled_transform_leaves_one_mob_with_its_item() {
    use crate::hooks::{Event, EventKind, GameHooks, HookWorld};
    use crate::item::{EquipmentSlot, ItemStack};
    use hybrid_data::item::ids::DIAMOND_SWORD;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct Listener(AtomicBool);
    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntityTransform
        }

        fn event(&self, world: HookWorld<'_>, event: &mut Event) {
            let ents = world.entities.expect("the converting mob's entities");
            let new = ents
                .store
                .by_uuid(event.other)
                .expect("the new mob is made");
            assert_eq!(ents.unadded, [new]);
            let item = ents
                .mob(new)
                .expect("drowned")
                .equipment
                .get(EquipmentSlot::MainHand);
            assert_eq!(item.item, DIAMOND_SWORD.0);
            event.cancelled = self.0.load(Ordering::Relaxed);
        }
    }

    let mut level = flat_level();
    let id = zombie(&mut level, 1, Vec3::new(4.5, -60.0, 4.5));
    let sword = ItemStack::new(DIAMOND_SWORD.0, 1);
    let m = level.entities.mob_mut(id).expect("zombie");
    m.equipment.set(EquipmentSlot::MainHand, sword.clone());
    let hooks = std::sync::Arc::new(Listener(AtomicBool::new(true)));
    level.set_hooks(hooks.clone());
    let convert = |level: &mut Level| {
        let mut new = None;
        with_tick(level, id, 0, |t| {
            new = crate::mob::fam::undead::convert_to(
                t,
                Kind::Drowned,
                true,
                true,
                crate::hooks::codes::transform_reason::DROWNED,
                |_| {},
            );
        });
        new
    };
    assert_eq!(convert(&mut level), None);
    assert_eq!(level.entities.unadded, []);
    assert_eq!(level.entities.store.ids().count(), 1, "no new mob, no item");
    let old = level.entities.mob(id).expect("the zombie stays");
    assert!(!old.removed);
    assert_eq!(old.equipment.get(EquipmentSlot::MainHand), &sword);

    hooks.0.store(false, Ordering::Relaxed);
    let new = convert(&mut level).expect("converted");
    assert!(
        level.entities.mob(id).is_none_or(|m| m.removed),
        "the zombie goes"
    );
    let drowned = level.entities.mob(new).expect("the drowned is added");
    assert_eq!(drowned.equipment.get(EquipmentSlot::MainHand), &sword);
    assert_eq!(
        level.entities.store.ids().count(),
        2,
        "the zombie until it is removed, no item"
    );
}

/// A container entity that `/kill` or a plugin removes leaves its contents behind once.
#[test]
fn a_removed_container_drops_its_contents_once() {
    for kind in ["chest_minecart", "hopper_minecart", "oak_chest_boat"] {
        for plugin in [true, false] {
            let mut level = flat_level();
            let id = load(
                &mut level,
                &format!(
                    r#"{{id:"minecraft:{kind}",Pos:[4.5d,-55.0d,4.5d],UUID:[I;0,0,0,1],Items:[{{Slot:0b,id:"minecraft:stone",count:5}}]}}"#
                ),
            );
            if plugin {
                assert!(level.remove_by_plugin(id));
                assert!(!level.remove_by_plugin(id));
            } else {
                level.remove_killed(id);
                level.remove_killed(id);
            }
            let dropped: i32 = (level.entities.all_items())
                .map(|(_, item)| item.stack.count)
                .sum();
            assert_eq!(
                (dropped, level.entities.store.contains(id)),
                (5, false),
                "{kind}"
            );
        }
    }
}

/// Collidable=false disables the possessed mob's pair, independently on both sides.
#[test]
fn possessed_collision_flags_filter_both_sides_for_each_pair() {
    let mut level = flat_level();
    let a = zombie(&mut level, 1, Vec3::new(4.5, -60.0, 4.5));
    let b = zombie(&mut level, 2, Vec3::new(4.8, -60.0, 4.5));
    let a_uuid = level.entities.store.get(a).expect("a").uuid();
    let b_uuid = level.entities.store.get(b).expect("b").uuid();
    for a_collides in [false, true] {
        for b_collides in [false, true] {
            for a_exempts in [false, true] {
                for b_exempts in [false, true] {
                    assert!(level.entities.change_paper(a, |p| {
                        p.collidable = a_collides;
                        p.exemptions = if a_exempts { vec![b_uuid] } else { vec![] };
                    }));
                    assert!(level.entities.change_paper(b, |p| {
                        p.collidable = b_collides;
                        p.exemptions = if b_exempts { vec![a_uuid] } else { vec![] };
                    }));
                    let expected = a_collides && b_collides && !a_exempts && !b_exempts;
                    for (subject, other) in [(a, b), (b, a)] {
                        let mut ids = vec![other];
                        level.entities.retain_collidable(subject, &mut ids);
                        assert_eq!(
                            !ids.is_empty(),
                            expected,
                            "a={a_collides}/{a_exempts}, b={b_collides}/{b_exempts}, subject={subject:?}"
                        );
                    }
                }
            }
        }
    }
}

/// FallenArac's possessed mob has NoAI, NoGravity, no collision and zero velocity.
/// Release restores normal gravity and movement; NoGravity alone does not freeze motion.
#[test]
fn possessed_mob_flags_freeze_then_release_restores_physics() {
    use hybrid_world::entity::EntityFlags;
    for kind in [Kind::Pig, Kind::Zombie, Kind::Spider] {
        let mut level = flat_level();
        let start = Vec3::new(4.5, -55.0, 4.5);
        let id = crate::mob::spawn::add_mob(
            &mut level,
            MobData::new(kind, 1),
            start,
            0.0,
            crate::mob::fam::SpawnReason::Command,
        );
        level.entities.mob_mut(id).expect("mob").no_ai = true;
        assert!(level.entities.change_paper(id, |p| p.collidable = false));
        level
            .entities
            .store
            .get_mut(id)
            .expect("mob")
            .set_flags(EntityFlags::NO_GRAVITY, true);
        level
            .entities
            .store
            .get_mut(id)
            .expect("mob")
            .set_velocity(Vec3::ZERO);
        tick_mob(&mut level, id, 10);
        assert_eq!(level.entities.store.get(id).expect("mob").pos(), start);

        // NoAI is not setAware(false): even with gravity and velocity it stays frozen.
        level
            .entities
            .store
            .get_mut(id)
            .expect("mob")
            .set_flags(EntityFlags::NO_GRAVITY, false);
        level
            .entities
            .store
            .get_mut(id)
            .expect("mob")
            .set_velocity(Vec3::new(0.2, 0.0, 0.0));
        tick_mob(&mut level, id, 3);
        assert_eq!(level.entities.store.get(id).expect("mob").pos(), start);
        level
            .entities
            .store
            .get_mut(id)
            .expect("mob")
            .set_flags(EntityFlags::NO_GRAVITY, true);
        level
            .entities
            .store
            .get_mut(id)
            .expect("mob")
            .set_velocity(Vec3::ZERO);

        // With AI restored but gravity still disabled, a stationary mob remains aloft.
        // Disable awareness to isolate physics from random goals and navigation.
        level.entities.mob_mut(id).expect("mob").no_ai = false;
        assert!(level.entities.set_aware(id, false));
        tick_mob(&mut level, id, 10);
        let before_move = level.entities.store.get(id).expect("mob").pos();
        assert_eq!(before_move.y, start.y);
        level
            .entities
            .store
            .get_mut(id)
            .expect("mob")
            .set_velocity(Vec3::new(0.2, 0.0, 0.0));
        tick_mob(&mut level, id, 1);
        let moved = level.entities.store.get(id).expect("mob").pos();
        assert!(
            moved.x > before_move.x,
            "NoGravity must not disable velocity"
        );
        assert_eq!(moved.y, start.y);

        level
            .entities
            .store
            .get_mut(id)
            .expect("mob")
            .set_flags(EntityFlags::NO_GRAVITY, false);
        assert!(level.entities.change_paper(id, |p| p.collidable = true));
        tick_mob(&mut level, id, 10);
        assert!(level.entities.store.get(id).expect("mob").pos().y < start.y - 1.0);
    }
}
