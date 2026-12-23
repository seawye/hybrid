//! Writes of handlers of an event that lends the world's entities
//! ([`GameHooks::event_entities`](hybrid_game::hooks::GameHooks::event_entities)), such as a
//! player's interaction with an entity: they apply at once, as on Paper.

use hybrid_abi::{Uuid, Vec3};
use hybrid_data::names;
use hybrid_game::hooks::HookWorld;
use hybrid_nbt::Tag;
use hybrid_plugin_host::api::{EntitiesWrite, Owned, Subject};

use crate::LevelView;
use crate::entities::{PersistentData, parse_snbt};

#[test]
fn interact_listeners_move_tag_and_remove_the_clicked_entity() {
    let mut level = crate::test_level::flat_level();
    let pig = parse_snbt(&format!(
        r#"{{id:"{}",Pos:[0.5d,-59.0d,0.5d]}}"#,
        names::entity_type::PIG
    ))
    .expect("pig")
    .with("UUID", Tag::uuid(7));
    assert!(level.load_entity(pig));
    let id = level.entities.store.by_uuid(7).expect("pig");
    let stacks = crate::items::Stacks::default();
    let pig = Uuid::from_u128(7);
    {
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.lent_entities = Some(&mut level.entities);
        assert!(view.owns(&Subject::Entity(pig)));
        // Villager In A Bucket stops the mob before it stores it in the bucket.
        view.set_velocity(
            pig,
            Vec3 {
                x: 0.0,
                y: 0.5,
                z: 0.0,
            },
        )
        .expect("velocity");
        // CoreProtect tags the entity a player used.
        view.persistent_mut(7)
            .expect("persistent data")
            .insert("test:used", Tag::Int(1));
    }
    assert_eq!(
        level.entities.store.get(id).map(|e| e.velocity().y),
        Some(0.5)
    );
    assert_eq!(
        level
            .entities
            .persistent_data(id)
            .and_then(|d| d.get("test:used")),
        Some(&Tag::Int(1))
    );
    {
        // ClickMobs turns the clicked mob into an item.
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.lent_entities = Some(&mut level.entities);
        view.remove(pig).expect("remove");
    }
    assert!(level.entities.store.get(id).is_none());
}

/// Records the `entity_dismount` game events: who got off and where.
#[derive(Default)]
struct Dismounts(std::sync::Mutex<Vec<(u128, [f64; 3])>>);

impl hybrid_game::hooks::GameHooks for Dismounts {
    fn wants(&self, kind: hybrid_game::hooks::EventKind) -> bool {
        kind == hybrid_game::hooks::EventKind::GenericGameEvent
    }

    fn event(&self, _: HookWorld<'_>, event: &mut hybrid_game::hooks::Event) {
        if event.key == "minecraft:entity_dismount" {
            let mut heard = self.0.lock().expect("heard");
            heard.push((event.entity, event.to.pos));
        }
    }
}

/// A ridden vehicle removed in such an event is gone at once and its passengers get off as off
/// a removed vehicle: a living one at the higher of both heights, moved out of the ground, with
/// what rides it still on it; others stay where they are. Each that got off posts one
/// `entity_dismount` at the vehicle once the level has its entities again.
#[test]
fn removing_a_ridden_vehicle_places_its_passengers() {
    let mut level = crate::test_level::flat_level();
    let boat = parse_snbt(&format!(
        r#"{{id:"{}",Pos:[0.5d,-60.3d,0.5d],Passengers:[{{id:"{}",Pos:[0.5d,-60.6d,0.5d],UUID:[I;0,0,0,9],Passengers:[{{id:"{}",Pos:[0.5d,-59.0d,0.5d],UUID:[I;0,0,0,10]}}]}},{{id:"{}",Pos:[0.5d,-60.6d,0.5d],UUID:[I;0,0,0,11]}}]}}"#,
        names::entity_type::OAK_BOAT,
        names::entity_type::ZOMBIE,
        names::entity_type::PIG,
        names::entity_type::TEXT_DISPLAY
    ))
    .expect("boat")
    .with("UUID", Tag::uuid(8));
    assert!(level.load_entity(boat));
    let [boat, zombie, pig, display] =
        [8, 9, 10, 11].map(|uuid| level.entities.store.by_uuid(uuid).expect("entity"));
    for id in [zombie, display] {
        assert_eq!(level.entities.vehicle_of(id), Some(boat));
        let mut e = level.entities.store.get_mut(id).expect("passenger");
        e.set_pos(hybrid_base::Vec3::new(0.5, -60.6, 0.5));
    }
    let heard = std::sync::Arc::new(Dismounts::default());
    level.set_hooks(heard.clone());
    let stacks = crate::items::Stacks::default();
    let mut ents = level.lend_entities();
    {
        let world = HookWorld {
            level: Some(&level),
            ..HookWorld::NONE
        };
        let mut view = LevelView::new(world, 0, 0, &stacks);
        view.lent_entities = Some(&mut ents);
        view.remove(Uuid::from_u128(8)).expect("remove");
    }
    level.return_entities(ents);
    let entities = &level.entities;
    assert!(entities.store.get(boat).is_none());
    for id in [zombie, display] {
        assert_eq!(entities.vehicle_of(id), None);
    }
    assert_eq!(entities.vehicle_of(pig), Some(zombie));
    let y = |id| entities.store.get(id).expect("passenger").pos().y;
    assert!((y(zombie) + 60.0).abs() < 1.0e-3, "zombie at {}", y(zombie));
    assert_eq!(y(display), -60.6);
    level.post_dismounts();
    level.post_dismounts();
    let at = [0.5, -60.3, 0.5];
    assert_eq!(*heard.0.lock().expect("heard"), [(9, at), (11, at)]);
}

/// A dying villager's offers are read from the entities its death event lends next to the
/// level (a block logger reads them in `EntityDeathEvent`), not from the level they are out of.
#[test]
fn merchant_offers_read_from_the_lent_entities() {
    use hybrid_abi::inventories::{Holder, holder};
    use hybrid_plugin_host::api::InventoriesRead;

    let mut level = crate::test_level::flat_level();
    let villager = parse_snbt(&format!(
        r#"{{id:"{}",Pos:[0.5d,-59.0d,0.5d]}}"#,
        names::entity_type::VILLAGER
    ))
    .expect("villager")
    .with("UUID", Tag::uuid(9));
    assert!(level.load_entity(villager));
    let stacks = crate::items::Stacks::default();
    let merchant = Holder {
        size: hybrid_abi::size_of::<Holder>(),
        kind: holder::ENTITY,
        entity: Uuid::from_u128(9),
        pos: hybrid_abi::BlockPos { x: 0, y: 0, z: 0 },
        world: hybrid_abi::WorldHandle {
            index: 0,
            generation: 0,
        },
        container: 0,
    };
    let mut ents = level.lend_entities();
    {
        let mut view = LevelView::new(
            HookWorld {
                level: Some(&level),
                ..HookWorld::NONE
            },
            0,
            0,
            &stacks,
        );
        view.lent_entities = Some(&mut ents);
        let mut offers = 0;
        view.offers(&merchant, &mut |_| offers += 1)
            .expect("offers of the lent villager");
        assert_eq!(offers, 0);
    }
    level.return_entities(ents);
}

/// Villager In A Bucket forgets the clicked villager's home (`setMemory(..., null)`) in its
/// `PlayerInteractAtEntityEvent`: written as outside events, not refused as a number.
#[test]
fn interact_listeners_forget_a_memory_of_the_clicked_villager() {
    use hybrid_abi::entities::prop;
    use hybrid_abi::value_tag;
    use hybrid_game::mob::MemoryType;
    use hybrid_plugin_host::api::keys;

    let mut level = crate::test_level::flat_level();
    let villager = parse_snbt(&format!(
        r#"{{id:"{}",Pos:[0.5d,-59.0d,0.5d],Brain:{{memories:{{"minecraft:home":{{value:{{dimension:"minecraft:overworld",pos:[I;1,-60,2]}}}}}}}}}}"#,
        names::entity_type::VILLAGER
    ))
    .expect("villager")
    .with("UUID", Tag::uuid(11));
    assert!(level.load_entity(villager));
    let id = level.entities.store.by_uuid(11).expect("villager");
    let has_home = |level: &hybrid_game::level::Level| {
        level
            .entities
            .mob(id)
            .and_then(|m| m.brain.as_deref())
            .is_some_and(|b| b.has(MemoryType::Home))
    };
    assert!(has_home(&level));
    let stacks = crate::items::Stacks::default();
    {
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.lent_entities = Some(&mut level.entities);
        let mut home = super::entity_gaps::float(0.0);
        home.tag = value_tag::KEY;
        home.key = keys::intern("minecraft:home").expect("key");
        view.set(Uuid::from_u128(11), prop::FORGET_MEMORY, &home)
            .expect("forget home");
    }
    assert!(!has_home(&level));
}

/// Loads a mob of `kind` with `uuid` at the level's floor.
fn load_mob(level: &mut hybrid_game::level::Level, kind: &str, uuid: u128) {
    let data = parse_snbt(&format!(r#"{{id:"{kind}",Pos:[0.5d,-59.0d,0.5d]}}"#))
        .expect("mob")
        .with("UUID", Tag::uuid(uuid));
    assert!(level.load_entity(data));
}

/// Writes of a mob's own state that need more than a number (an allay's jukebox, a vex's
/// owner, a slime's wandering) apply at once in an event that lends the entities, as on Paper.
#[test]
fn interact_listeners_set_mob_states_of_each_group() {
    use hybrid_abi::entities::prop;
    use hybrid_abi::value_tag;

    let mut level = crate::test_level::flat_level();
    load_mob(&mut level, names::entity_type::ALLAY, 21);
    load_mob(&mut level, names::entity_type::VEX, 22);
    load_mob(&mut level, names::entity_type::PIG, 23);
    load_mob(&mut level, names::entity_type::SLIME, 24);
    let stacks = crate::items::Stacks::default();
    let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
    view.lent_entities = Some(&mut level.entities);
    let jukebox = super::entity_gaps::block(hybrid_base::BlockPos::new(3, -60, 4));
    let owner = super::entity_gaps::uuid(23);
    let wander = super::entity_gaps::flag(true);
    for (entity, p, value) in [
        (21, prop::ALLAY_JUKEBOX, &jukebox),
        (22, prop::VEX_OWNER, &owner),
        (24, prop::CUBE_WANDER, &wander),
    ] {
        view.set(Uuid::from_u128(entity), p, value)
            .unwrap_or_else(|e| panic!("property {p}: {e:?}"));
    }
    let read = |p: u32, entity: u128| {
        super::entity_gaps::get(&view, entity, p)
            .or_else(|| super::mob_state_props::get(&view, entity, p))
            .or_else(|| super::mob_more_props::get(&view, entity, p))
            .expect("a property of the groups")
            .expect("readable")
    };
    let pos = read(prop::ALLAY_JUKEBOX, 21);
    assert_eq!((pos.tag, pos.v.x, pos.v.z), (value_tag::VEC3, 3.0, 4.0));
    assert_eq!(read(prop::VEX_OWNER, 22).uuid.to_u128(), 23);
    assert_eq!(read(prop::CUBE_WANDER, 24).i, 1);
}

/// The player whose own action the event is (a `PlayerInteractEntityEvent` of its packets),
/// with its data out of the level: `setKiller` on it waits for the world's next apply point
/// (`WRONG_OWNER` queues it) instead of being refused, then applies once.
#[test]
fn acting_player_sets_its_killer_at_the_next_apply_point() {
    use hybrid_abi::entities::prop;
    use hybrid_game::hooks::{DamageWorld, LentPlay, Place};
    use hybrid_game::inventory::PlayerInventory;
    use hybrid_game::level::Level;
    use hybrid_game::player::PlayerData;
    use hybrid_game::survival::Survival;
    use hybrid_plugin_host::api::write_behind::WriteBehind;
    use hybrid_world::entity::Rotation;

    struct Acting<'l, 'p> {
        level: &'l mut Level,
        uuid: u128,
        inventory: &'p mut PlayerInventory,
        survival: &'p mut Survival,
    }
    impl LentPlay for Acting<'_, '_> {
        fn world(&self) -> HookWorld<'_> {
            HookWorld {
                level: Some(&*self.level),
                ..HookWorld::NONE
            }
            .with_player(self.uuid, self.inventory)
        }
        fn level_mut(&mut self) -> Option<&mut Level> {
            Some(self.level)
        }
        fn inventory_mut(&mut self) -> &mut PlayerInventory {
            self.inventory
        }
        fn level_and_inventory(&mut self) -> Option<(&mut Level, &mut PlayerInventory)> {
            Some((self.level, self.inventory))
        }
        fn survival_mut(&mut self) -> Option<&mut Survival> {
            Some(self.survival)
        }
        fn add_effect(&mut self, _: hybrid_game::effect::EffectInstance) -> Option<bool> {
            None
        }
        fn with_survival(
            &mut self,
            f: &mut dyn FnMut(&hybrid_game::entities::Entities, &mut Survival),
        ) -> bool {
            f(&self.level.entities, self.survival);
            true
        }
        fn teleport(&mut self, _: Place) -> bool {
            false
        }
        fn discover(&mut self, _: &str, _: bool) -> Option<bool> {
            None
        }
        fn known_recipes(&self, _: &mut dyn FnMut(&str)) {}
        fn break_block(&mut self, _: u128, _: hybrid_base::BlockPos) -> Option<bool> {
            None
        }
    }

    let mut level = crate::test_level::flat_level();
    let ids = std::sync::Arc::clone(level.network_ids_arc());
    let mut spawn = |uuid| {
        level.entities.spawn_player(
            &ids,
            uuid,
            hybrid_base::Vec3::ZERO,
            Rotation::default(),
            PlayerData::placeholder(),
        )
    };
    let me = spawn(1);
    spawn(2);
    let stacks = crate::items::Stacks::default();
    let behind = WriteBehind::new(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(
        false,
    )));
    let killer = || super::entity_gaps::uuid(2);
    {
        let row = level.entities.player_row(me).expect("row");
        let mut players = level.entities.lend_players();
        let data = players.get_mut(row).expect("player");
        let mut acting = Acting {
            level: &mut level,
            uuid: 1,
            inventory: &mut data.inventory,
            survival: &mut data.survival,
        };
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.play = Some(&mut acting);
        assert_eq!(
            view.set(Uuid::from_u128(1), prop::KILLER, &killer())
                .map_err(|e| e.code),
            Err(hybrid_abi::status::WRONG_OWNER)
        );
        // What the host does with it: the write waits in the world's queue.
        behind.push(
            Subject::Entity(Uuid::from_u128(1)),
            None,
            Vec::new(),
            Box::new(move |w| EntitiesWrite::set(w, Uuid::from_u128(1), prop::KILLER, &killer())),
        );
        let level = acting.level;
        level.entities.restore_players(players);
    }
    // The apply point lends the whole level again.
    let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
    view.damage = Some(DamageWorld::Level(&mut level));
    behind.apply(&mut view, false, None);
    assert!(!behind.is_pending());
    let survival = &level.entities.player(me).expect("player").survival;
    assert_eq!(survival.last_hurt_by_player_uuid, 2);
    assert!(survival.last_hurt_by_player.is_some());
}

/// `PlayerDeathEvent` lends the world as the damage event does: one handler's `setKiller`
/// applies at once, and every later handler of the event reads the new killer.
#[test]
fn death_handlers_read_the_killer_another_set() {
    use hybrid_abi::entities::prop;
    use hybrid_game::hooks::DamageWorld;
    use hybrid_game::player::PlayerData;
    use hybrid_world::entity::Rotation;

    let mut level = crate::test_level::flat_level();
    let ids = std::sync::Arc::clone(level.network_ids_arc());
    for uuid in [1, 2] {
        level.entities.spawn_player(
            &ids,
            uuid,
            hybrid_base::Vec3::ZERO,
            Rotation::default(),
            PlayerData::placeholder(),
        );
    }
    let stacks = crate::items::Stacks::default();
    let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
    view.damage = Some(DamageWorld::Split(None, &mut *level.entities));
    view.set(
        Uuid::from_u128(1),
        prop::KILLER,
        &super::entity_gaps::uuid(2),
    )
    .expect("set the killer");
    let seen = super::entity_gaps::get(&view, 1, prop::KILLER)
        .expect("a property of the group")
        .expect("readable");
    assert_eq!(seen.uuid.to_u128(), 2);
}

/// `Player.isCollidable()` in `PlayerMoveEvent`: the players' data is out of the level while one
/// of them acts, and the player still collides.
#[test]
fn acting_players_read_whether_they_collide() {
    use hybrid_abi::entities::prop;
    use hybrid_game::player::PlayerData;
    use hybrid_world::entity::Rotation;

    let mut level = crate::test_level::flat_level();
    let ids = std::sync::Arc::clone(level.network_ids_arc());
    let me = level.entities.spawn_player(
        &ids,
        1,
        hybrid_base::Vec3::ZERO,
        Rotation::default(),
        PlayerData::placeholder(),
    );
    let players = level.entities.lend_players();
    let seen = super::paper_props::get(&level.entities, me, prop::COLLIDABLE);
    level.entities.restore_players(players);
    assert_eq!(seen.map(Result::ok), Some(Some(1.0)));
}

/// `load_nbt_bytes` replaces an entity's whole data: what the compound leaves out goes back to
/// its default, the UUID in it is ignored and the `id` of another type changes nothing.
#[test]
fn loaded_data_replaces_the_entitys() {
    let mut level = crate::test_level::flat_level();
    let pig = parse_snbt(&format!(
        r#"{{id:"{}",Pos:[0.5d,-59.0d,0.5d],CustomName:"A",Silent:1b,Tags:["a"]}}"#,
        names::entity_type::PIG
    ))
    .expect("pig")
    .with("UUID", Tag::uuid(7));
    assert!(level.load_entity(pig));
    let id = level.entities.store.by_uuid(7).expect("pig");
    let stacks = crate::items::Stacks::default();
    let load = |level: &mut hybrid_game::level::Level, snbt: &str| {
        let nbt = parse_snbt(snbt).expect("snbt").with("UUID", Tag::uuid(8));
        let mut bytes = Vec::new();
        hybrid_nbt::write::write_named("", &nbt, &mut bytes).expect("nbt");
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.lent_entities = Some(&mut level.entities);
        view.load_nbt_bytes(Uuid::from_u128(7), &bytes)
    };
    let read = |level: &hybrid_game::level::Level| {
        let nbt = hybrid_command_exec::entity_nbt(None, &level.entities, id).expect("pig");
        let x = level.entities.store.get(id).map(|e| e.pos().x);
        let set = |k: &str| nbt.get(k).is_some();
        (set("CustomName"), set("Silent"), set("Tags"), x)
    };
    let before = read(&level);
    assert_eq!(before, (true, true, true, Some(0.5)));
    assert!(load(&mut level, r#"{id:"minecraft:cow",Pos:[4.5d,-59.0d,0.5d]}"#).is_err());
    assert_eq!(read(&level), before);
    load(&mut level, "{Pos:[1e30d,-59.0d,0.5d]}").expect("a position far out is clamped");
    load(&mut level, "{Pos:[4.5d,-59.0d,0.5d],Silent:1b}").expect("load");
    assert_eq!(read(&level), (false, true, false, Some(4.5)));
    assert_eq!(level.entities.store.by_uuid(7), Some(id));
    assert_eq!(level.entities.store.by_uuid(8), None);
}

/// `FallenArac` releases a possessed pig from `EntityDamageEvent` while its `MobData` is lent
/// to the damage routine. Its live identity and Paper side state still belong to this world.
#[test]
fn fallen_damage_release_restores_collidable_with_mob_data_lent() {
    use hybrid_abi::entities::prop;
    use hybrid_game::hooks::DamageWorld;

    let mut level = crate::test_level::flat_level();
    let pig = parse_snbt(r#"{id:"minecraft:pig",Pos:[0.5d,-59.0d,0.5d]}"#)
        .expect("pig")
        .with("UUID", Tag::uuid(7));
    assert!(level.load_entity(pig));
    let id = level.entities.store.by_uuid(7).expect("pig");
    crate::paper_props::set_in(&mut level.entities, id, prop::COLLIDABLE, 0.0)
        .expect("possession disables collision");
    let row = level.entities.store.loc(id).expect("live").kind_row;
    let (mob, moved) = level
        .entities
        .split_kinds()
        .1
        .mobs
        .swap_remove(row)
        .expect("lend mob");
    assert!(moved.is_none());
    assert!(level.entities.mob(id).is_none());
    assert!(level.entities.store.contains(id));
    let stacks = crate::items::Stacks::default();
    {
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.damage = Some(DamageWorld::Level(&mut level));
        view.set(
            Uuid::from_u128(7),
            prop::COLLIDABLE,
            &crate::entity_gaps::float(1.0),
        )
        .expect("release restores collision during damage");
    }
    assert_eq!(
        crate::paper_props::get(&level.entities, id, prop::COLLIDABLE),
        Some(Ok(1.0)),
        "get also works while the mob component is lent"
    );
    level
        .entities
        .split_kinds()
        .1
        .mobs
        .restore_row(row, id, mob);
    assert_eq!(
        crate::paper_props::get(&level.entities, id, prop::COLLIDABLE),
        Some(Ok(1.0))
    );
    // Restoring the default must really update the engine state, not just return OK.
    assert!(level.entities.paper(id).is_none());
    assert_eq!(
        crate::paper_props::set_in(&mut level.entities, id, prop::COLLIDABLE, 2.0),
        Err(hybrid_abi::status::INVALID_ARGUMENT)
    );
}

/// The uploaded source already offers the direct UUID property used by the Java layer;
/// keep the logged `command/WRONG_OWNER` failure from returning on the interaction path.
#[test]
fn fallen_interact_possession_sets_and_clears_camera_without_commands() {
    use hybrid_abi::{Value, entities::prop, value_tag};
    use hybrid_config::GameMode;
    use hybrid_game::player::PlayerData;
    use hybrid_world::entity::Rotation;

    let mut level = crate::test_level::flat_level();
    let ids = std::sync::Arc::clone(level.network_ids_arc());
    let player = level.entities.spawn_player(
        &ids,
        1,
        hybrid_base::Vec3::ZERO,
        Rotation::default(),
        PlayerData::placeholder(),
    );
    level.entities.player_mut(player).expect("player").game_mode = GameMode::Spectator;
    assert!(
        level.load_entity(
            parse_snbt(r#"{id:"minecraft:pig",Pos:[0.5d,-59.0d,0.5d]}"#)
                .expect("pig")
                .with("UUID", Tag::uuid(7))
        )
    );
    let pig = level.entities.store.by_uuid(7).expect("pig");
    let target = |uuid| Value {
        uuid: Uuid::from_u128(uuid),
        ..crate::entity_gaps::value(value_tag::UUID)
    };
    let stacks = crate::items::Stacks::default();
    let set = |level: &mut hybrid_game::level::Level, uuid| {
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.lent_entities = Some(&mut level.entities);
        view.set(
            Uuid::from_u128(1),
            prop::PLAYER_SPECTATOR_TARGET,
            &target(uuid),
        )
    };
    // The supplied FallenArac jar clears an already-self camera before switching
    // to survival mode; this must be a successful no-op in the interaction callback.
    set(&mut level, 0).expect("initial null clear from FallenArac");
    set(&mut level, 7).expect("possess clicked pig");
    assert_eq!(
        level
            .entities
            .player(player)
            .expect("player")
            .connection
            .camera,
        Some(pig)
    );
    assert_eq!(
        level.entities.store.get(player).expect("player").pos(),
        level.entities.store.get(pig).expect("pig").pos()
    );
    set(&mut level, 0).expect("release to own camera");
    assert_eq!(
        level
            .entities
            .player(player)
            .expect("player")
            .connection
            .camera,
        None
    );
    set(&mut level, 7).expect("possess again");
    set(&mut level, 1).expect("self means own camera");
    assert_eq!(
        level
            .entities
            .player(player)
            .expect("player")
            .connection
            .camera,
        None
    );
    assert_eq!(
        set(&mut level, 99).map_err(|e| e.code),
        Err(hybrid_abi::status::NOT_FOUND),
        "unknown target is not silently accepted"
    );
    level.entities.player_mut(player).expect("player").game_mode = GameMode::Survival;
    assert_eq!(
        set(&mut level, 7).map_err(|e| e.code),
        Err(hybrid_abi::status::INVALID_ARGUMENT),
        "survival must not acquire a spectator camera"
    );
    let mut unowned = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
    assert_eq!(
        unowned.set(
            Uuid::from_u128(1),
            prop::PLAYER_SPECTATOR_TARGET,
            &target(7)
        ),
        Err(hybrid_plugin_host::api::Error::wrong_owner())
    );
}

#[test]
fn fallen_collidable_does_not_accept_nonliving_or_unowned_entities() {
    use hybrid_abi::entities::prop;
    let mut level = crate::test_level::flat_level();
    assert!(level.load_entity(
        parse_snbt(r#"{id:"minecraft:item",Pos:[0.5d,-59.0d,0.5d],Item:{id:"minecraft:stone",count:1}}"#)
            .expect("item")
            .with("UUID", Tag::uuid(9))
    ));
    let id = level.entities.store.by_uuid(9).expect("item");
    assert_eq!(
        crate::paper_props::set_in(&mut level.entities, id, prop::COLLIDABLE, 0.0),
        Err(hybrid_abi::status::INVALID_ARGUMENT)
    );
    let stacks = crate::items::Stacks::default();
    let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
    assert_eq!(
        view.set(
            Uuid::from_u128(9),
            prop::COLLIDABLE,
            &crate::entity_gaps::float(0.0)
        ),
        Err(hybrid_plugin_host::api::Error::wrong_owner())
    );
}

/// A player interaction lends entities, not the whole world. A mode write must wait, and
/// a later allow-flight must not overtake it, even if spectator already grants flight.
#[test]
fn flight_after_queued_survival_respects_callback_order() {
    use hybrid_abi::{entities::prop, game_mode};
    use hybrid_config::GameMode;
    use hybrid_game::player::{PlayerData, set_game_mode};
    use hybrid_plugin_host::api::write_behind::{Aspect, WriteBehind, overlay};
    use hybrid_world::entity::Rotation;

    // Permission without take-off, then both writes made by the possession callback
    // for a flying and a ground mob respectively.
    for (grant, flying) in [(true, false), (true, true), (false, false)] {
        let mut level = crate::test_level::flat_level();
        let ids = std::sync::Arc::clone(level.network_ids_arc());
        let id = level.entities.spawn_player(
            &ids,
            1,
            hybrid_base::Vec3::ZERO,
            Rotation::default(),
            PlayerData::placeholder(),
        );
        let player = level.entities.player_mut(id).expect("player");
        set_game_mode(player, GameMode::Spectator, false, || {});
        let stacks = crate::items::Stacks::default();
        let behind = WriteBehind::new(std::sync::Arc::default());
        let uuid = Uuid::from_u128(1);
        {
            let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
            view.lent_entities = Some(&mut level.entities);
            view.behind = Some(&behind);
            let same = crate::entity_gaps::float(f64::from(game_mode::SPECTATOR));
            let seen = overlay::seen_of_set(uuid, prop::PLAYER_GAME_MODE, &same);
            behind
                .queue(
                    &view,
                    Subject::Entity(uuid),
                    (None, seen, Box::new(|_| Ok(()))),
                )
                .expect("same mode");
            assert!(
                !behind.is_pending(),
                "the Java FLOAT value equals the current INT mode"
            );
            let mode = crate::entity_gaps::float(f64::from(game_mode::SURVIVAL));
            assert_eq!(
                view.set(uuid, prop::PLAYER_GAME_MODE, &mode),
                Err(hybrid_plugin_host::api::Error::wrong_owner())
            );
            // The level view cannot run the mode change. Supply its actual state change
            // below at the apply point, in place of the whole world's command frame.
            let seen = overlay::seen_of_set(uuid, prop::PLAYER_GAME_MODE, &mode);
            behind.push(Subject::Entity(uuid), None, seen, Box::new(|_| Ok(())));
            for (key, on) in [(prop::PLAYER_MAY_FLY, grant), (prop::PLAYER_FLYING, flying)] {
                // VPlayer.setFlying skips the call if the visible state already matches.
                if key == prop::PLAYER_FLYING && !on {
                    continue;
                }
                let flag = crate::entity_gaps::float(f64::from(u8::from(on)));
                let result = view.set(uuid, key, &flag);
                if result == Err(hybrid_plugin_host::api::Error::wrong_owner()) {
                    let seen = overlay::seen_of_set(uuid, key, &flag);
                    behind
                        .queue(
                            &view,
                            Subject::Entity(uuid),
                            (
                                None,
                                seen,
                                Box::new(move |w| {
                                    EntitiesWrite::set(
                                        w,
                                        uuid,
                                        key,
                                        &crate::entity_gaps::float(f64::from(u8::from(on))),
                                    )
                                }),
                            ),
                        )
                        .expect("queue flight");
                } else {
                    result.expect("flight");
                }
            }
        }
        let player = level.entities.player_mut(id).expect("player");
        set_game_mode(player, GameMode::Survival, false, || {});
        {
            let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
            view.lent_entities = Some(&mut level.entities);
            behind.apply(&mut view, true, None);
        }
        let s = &level.entities.player(id).expect("player").survival;
        assert_eq!((s.abilities.mayfly, s.flying), (grant, flying));
        assert!(!behind.changed(&Aspect::Prop(1, prop::PLAYER_MAY_FLY)));
    }
}

#[test]
fn flight_overlay_tracks_revocation_and_mode_changes() {
    use hybrid_abi::{Value, entities::prop, game_mode};
    use hybrid_plugin_host::api::write_behind::{Aspect, Seen, keep::Keep, overlay};
    let check = |property, value: Value, expected| {
        let seen = overlay::seen_of_set(Uuid::from_u128(1), property, &value);
        let read = |key| {
            seen.iter().find_map(|(a, s)| match s {
                Seen::Value(v) if *a == Aspect::Prop(1, key) => Some(Value::lend(v).i != 0),
                _ => None,
            })
        };
        assert_eq!(
            (read(prop::PLAYER_MAY_FLY), read(prop::PLAYER_FLYING)),
            expected
        );
    };
    check(
        prop::PLAYER_MAY_FLY,
        crate::entity_gaps::flag(false),
        (Some(false), Some(false)),
    );
    check(
        prop::PLAYER_MAY_FLY,
        crate::entity_gaps::flag(true),
        (Some(true), None),
    );
    for (mode, expected) in [
        (game_mode::SURVIVAL, false),
        (game_mode::ADVENTURE, false),
        (game_mode::SPECTATOR, true),
    ] {
        check(
            prop::PLAYER_GAME_MODE,
            crate::entity_gaps::int(i64::from(mode)),
            (Some(expected), Some(expected)),
        );
    }
}

#[test]
fn flight_permission_and_flying_are_distinct_live_properties() {
    use hybrid_abi::entities::prop;
    use hybrid_game::player::PlayerData;
    use hybrid_plugin_host::api::EntitiesRead;
    use hybrid_world::entity::Rotation;

    let mut level = crate::test_level::flat_level();
    let ids = std::sync::Arc::clone(level.network_ids_arc());
    level.entities.spawn_player(
        &ids,
        1,
        hybrid_base::Vec3::ZERO,
        Rotation::default(),
        PlayerData::placeholder(),
    );
    let stacks = crate::items::Stacks::default();
    let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
    view.lent_entities = Some(&mut level.entities);
    let id = Uuid::from_u128(1);
    let on = crate::entity_gaps::flag(true);
    let off = crate::entity_gaps::flag(false);
    let state = |view: &LevelView<'_>| {
        [prop::PLAYER_MAY_FLY, prop::PLAYER_FLYING]
            .map(|key| EntitiesRead::get(view, id, key).expect("flight flag").i != 0)
    };
    view.set(id, prop::PLAYER_MAY_FLY, &on).expect("allow");
    assert_eq!(state(&view), [true, false]);
    view.set(id, prop::PLAYER_FLYING, &on).expect("take off");
    assert_eq!(state(&view), [true, true]);
    view.set(id, prop::PLAYER_MAY_FLY, &off).expect("land");
    assert_eq!(state(&view), [false, false]);
    assert_eq!(
        view.set(id, prop::PLAYER_FLYING, &on).map_err(|e| e.code),
        Err(hybrid_abi::status::INVALID_ARGUMENT)
    );
    assert_eq!(state(&view), [false, false]);
}

/// Possession repeatedly disables AI and gravity through an event's borrowed entities.
#[test]
fn fallen_borrowed_mob_flags_apply_once_and_release() {
    use hybrid_abi::{Value, entities::prop, value_tag};
    use hybrid_world::entity::EntityFlags;
    for lent in [false, true] {
        let mut level = crate::test_level::flat_level();
        let pig = parse_snbt(r#"{id:"minecraft:pig",Pos:[0.5d,-59.0d,0.5d]}"#)
            .expect("pig")
            .with("UUID", Tag::uuid(7));
        assert!(level.load_entity(pig));
        let id = level.entities.store.by_uuid(7).expect("pig");
        let stacks = crate::items::Stacks::default();
        let boolean = |on| Value {
            i: i64::from(on),
            ..crate::entity_gaps::value(value_tag::BOOL)
        };
        for prop in [prop::NO_GRAVITY, prop::NO_AI, prop::INVULNERABLE] {
            for on in [false, true, true, false, false] {
                let before = match prop {
                    prop::NO_AI => level.entities.mob(id).expect("pig").no_ai,
                    prop::NO_GRAVITY => level
                        .entities
                        .store
                        .get(id)
                        .expect("pig")
                        .flags()
                        .contains(EntityFlags::NO_GRAVITY),
                    _ => level
                        .entities
                        .store
                        .get(id)
                        .expect("pig")
                        .flags()
                        .contains(EntityFlags::INVULNERABLE),
                };
                level
                    .entities
                    .store
                    .get_mut(id)
                    .expect("pig")
                    .set_flags(EntityFlags::DATA_DIRTY, false);
                {
                    let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
                    if lent {
                        view.lent_entities = Some(&mut level.entities);
                    } else {
                        view.damage = Some(hybrid_game::hooks::DamageWorld::Level(&mut level));
                    }
                    view.set(Uuid::from_u128(7), prop, &boolean(on))
                        .expect("borrowed mob flag");
                }
                let e = level.entities.store.get(id).expect("pig");
                let actual = match prop {
                    prop::NO_AI => level.entities.mob(id).expect("pig").no_ai,
                    prop::NO_GRAVITY => e.flags().contains(EntityFlags::NO_GRAVITY),
                    _ => e.flags().contains(EntityFlags::INVULNERABLE),
                };
                assert_eq!(actual, on, "flag {prop}");
                assert_eq!(
                    e.flags().contains(EntityFlags::DATA_DIRTY),
                    prop != prop::INVULNERABLE && before != on,
                    "dirty for {prop}={on}"
                );
            }
            let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
            if lent {
                view.lent_entities = Some(&mut level.entities);
            } else {
                view.damage = Some(hybrid_game::hooks::DamageWorld::Level(&mut level));
            }
            assert!(
                view.set(
                    Uuid::from_u128(7),
                    prop,
                    &Value {
                        i: 2,
                        ..crate::entity_gaps::value(value_tag::BOOL)
                    }
                )
                .is_err()
            );
        }
        // The calls following those flags in FallenArac must still apply normally.
        {
            let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
            if lent {
                view.lent_entities = Some(&mut level.entities);
            } else {
                view.damage = Some(hybrid_game::hooks::DamageWorld::Level(&mut level));
            }
            view.set_velocity(
                Uuid::from_u128(7),
                Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
            )
            .expect("stop velocity");
            view.set(
                Uuid::from_u128(7),
                prop::FALL_DISTANCE,
                &crate::entity_gaps::float(0.0),
            )
            .expect("clear fall distance");
        }
        assert_eq!(
            level.entities.store.get(id).expect("pig").velocity(),
            hybrid_base::Vec3::ZERO
        );
        assert_eq!(level.entities.mob(id).expect("pig").fall_distance, 0.0);
        assert!(level.entities.mob(id).expect("pig").target.is_none());
        for prop in [prop::NO_GRAVITY, prop::NO_AI, prop::INVULNERABLE] {
            let mut read_only = LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
            assert_eq!(
                read_only
                    .set(Uuid::from_u128(7), prop, &boolean(true))
                    .map_err(|e| e.code),
                Err(hybrid_abi::status::WRONG_OWNER),
            );
        }
    }
}

#[test]
fn fallen_repeated_no_ai_does_not_dirty_unchanged_metadata() {
    use hybrid_abi::entities::prop;
    use hybrid_world::entity::EntityFlags;
    let mut level = crate::test_level::flat_level();
    let pig = parse_snbt(r#"{id:"minecraft:pig",Pos:[0.5d,-59.0d,0.5d]}"#)
        .expect("pig")
        .with("UUID", Tag::uuid(7));
    assert!(level.load_entity(pig));
    let id = level.entities.store.by_uuid(7).expect("pig");
    crate::entity_props::set_live_mob(&mut level.entities, id, prop::NO_AI, 1.0, true)
        .expect("disable AI");
    level
        .entities
        .store
        .get_mut(id)
        .expect("pig")
        .set_flags(EntityFlags::DATA_DIRTY, false);
    crate::entity_props::set_live_mob(&mut level.entities, id, prop::NO_AI, 1.0, true)
        .expect("disable again");
    assert!(
        !level
            .entities
            .store
            .get(id)
            .expect("pig")
            .flags()
            .contains(EntityFlags::DATA_DIRTY)
    );
    level
        .entities
        .store
        .get_mut(id)
        .expect("pig")
        .mark_data_dirty();
    crate::entity_props::set_live_mob(&mut level.entities, id, prop::NO_AI, 1.0, true)
        .expect("repeat must preserve pending dirty data");
    assert!(
        level
            .entities
            .store
            .get(id)
            .expect("pig")
            .flags()
            .contains(EntityFlags::DATA_DIRTY)
    );
}

#[test]
fn fallen_borrowed_invulnerable_uses_the_requested_value() {
    use hybrid_abi::{Value, entities::prop, value_tag};
    use hybrid_world::entity::EntityFlags;
    let mut level = crate::test_level::flat_level();
    let pig = parse_snbt(r#"{id:"minecraft:pig",Pos:[0.5d,-59.0d,0.5d]}"#)
        .expect("pig")
        .with("UUID", Tag::uuid(7));
    assert!(level.load_entity(pig));
    let id = level.entities.store.by_uuid(7).expect("pig");
    let stacks = crate::items::Stacks::default();
    {
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.lent_entities = Some(&mut level.entities);
        view.set(
            Uuid::from_u128(7),
            prop::INVULNERABLE,
            &Value {
                i: 1,
                ..crate::entity_gaps::value(value_tag::BOOL)
            },
        )
        .expect("set invulnerable");
    }
    assert!(
        level
            .entities
            .store
            .get(id)
            .expect("pig")
            .flags()
            .contains(EntityFlags::INVULNERABLE)
    );
}
