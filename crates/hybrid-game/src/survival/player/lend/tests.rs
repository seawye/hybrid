//! The plugins' events of a hurt player read it in the world: every event of the damage path
//! (a mob's hit with knockback, velocity and armour durability, an effect, a lightning strike
//! with burning, the death and its drops), with a plugin listening to that kind alone, finds
//! the player with its position, health and inventory where its world is lent
//! ([`super::lend_player`]); none answers `WRONG_OWNER`. So do the events of a ticking
//! player's own path (air, swimming, gliding, jumps, statistics, portals, the blocks it is
//! inside) and of an effect added outside its tick.

use std::sync::{Arc, Mutex};

use crate::hooks::EventKind;
use hybrid_base::Vec3;
use hybrid_config::GameMode;

use crate::hooks::{Death, Event, GameHooks, HookWorld};
use crate::item::ItemStack;
use crate::mob::fam::SpawnReason;
use crate::mob::{Kind, MobData};
use crate::survival::damage::{
    DamageSource, DamageType, DamageTypes, DeathMessageType, Effects, Scaling, tag,
};

const NAME: &str = "Victim";
const AT: Vec3 = Vec3::new(0.5, -60.0, 0.5);

/// Listens to one event kind (`None`: every kind) and records, per event of the hurt player, whether a plugin
/// could read its position, health and inventory.
struct Witness {
    kind: Option<crate::hooks::EventKind>,
    player: u128,
    /// Whether the player holds an item (else its main hand must read empty).
    armed: bool,
    seen: Mutex<Vec<(crate::hooks::EventKind, bool)>>,
}

impl Witness {
    fn read(&self, world: HookWorld<'_>, kind: crate::hooks::EventKind, entity: u128) {
        if entity != self.player {
            return;
        }
        let entities = world.entities.or(world.level.map(|l| &*l.entities));
        let readable = entities.is_some_and(|e| {
            let Some(id) = e.store.by_uuid(self.player) else {
                return false;
            };
            let at = e.store.get(id).map(|p| p.pos());
            e.player(id).is_some_and(|p| {
                p.profile.name == NAME
                    && p.survival.health.is_finite()
                    && (self.armed || p.inventory.selected_item().is_empty())
            }) && at.is_some_and(|at| (at.x - AT.x).abs() < 8.0)
        });
        self.seen.lock().unwrap().push((kind, readable));
    }
}

impl GameHooks for Witness {
    fn wants(&self, kind: crate::hooks::EventKind) -> bool {
        self.kind.is_none_or(|k| k == kind)
    }

    fn event(&self, world: HookWorld<'_>, event: &mut Event) {
        self.read(world, event.kind, event.entity);
    }

    fn entity_damage(
        &self,
        world: crate::hooks::DamageWorld<'_>,
        entity: u128,
        _entity_type: &str,
        _damage_type: &str,
        amount: f32,
        _reductions: &crate::hooks::DamageReductions,
        _attacker: Option<u128>,
        _direct: Option<u128>,
    ) -> Option<f32> {
        self.read(world.read(), EventKind::EntityDamage, entity);
        Some(amount)
    }

    fn player_death(
        &self,
        world: crate::hooks::DamageWorld<'_>,
        player: u128,
        _damage_type: &str,
        _killer: Option<u128>,
        _death: &mut Death,
    ) {
        self.read(world.read(), EventKind::PlayerDeath, player);
    }
}

/// The damage types of the path (the built-in ones of tests lack them).
fn types() -> &'static DamageTypes {
    static TYPES: std::sync::OnceLock<DamageTypes> = std::sync::OnceLock::new();
    TYPES.get_or_init(|| {
        let t = |id: &str, tags: u64| DamageType {
            id: id.to_owned(),
            msg_id: id.to_owned(),
            scaling: Scaling::Never,
            exhaustion: 0.1,
            effects: Effects::Hurt,
            death_message_type: DeathMessageType::Default,
            tags,
        };
        DamageTypes::new(vec![
            t("minecraft:generic", tag::BYPASSES_ARMOR),
            t("minecraft:mob_attack", 0),
            t("minecraft:lightning_bolt", 0),
            t("minecraft:magic", tag::BYPASSES_ARMOR),
        ])
    })
}

/// The damage path of an armoured player with a plugin listening to `kind` (`None`: every
/// kind): the events seen, with whether the player was readable.
fn damage_path(kind: Option<crate::hooks::EventKind>) -> Vec<(crate::hooks::EventKind, bool)> {
    let mut level = crate::level::tests::flat_level();
    let id = crate::block::spawner_tests::add_player(&mut level, AT, GameMode::Survival);
    let zombie_at = AT + Vec3::new(1.0, 0.0, 0.0);
    let zombie = crate::mob::spawn::add_mob(
        &mut level,
        MobData::new(Kind::Zombie, 1),
        zombie_at,
        0.0,
        SpawnReason::Natural,
    );
    let uuid = level.entities.store.get(id).map(|e| e.uuid()).unwrap();
    if let Some(p) = level.entities.player_mut(id) {
        p.profile.name = NAME.to_owned();
        p.connection.movement.mark_client_loaded();
        let chestplate = hybrid_data::registry::ITEM.id("minecraft:iron_chestplate");
        if let (Some(chestplate), Some(slot)) = (chestplate, p.inventory.get_mut(38)) {
            *slot = ItemStack::new(chestplate, 1);
        }
        p.survival.fire_ticks = -1;
    }
    let hooks = Arc::new(Witness {
        kind,
        player: uuid,
        armed: false,
        seen: Mutex::new(Vec::new()),
    });
    level.set_hooks(hooks.clone());
    crate::level::mob_env::with_mob_env(&mut level, |level, ents, env, cx| {
        env.types = types();
        let hit = DamageSource {
            cause: Some(zombie),
            direct: Some(zombie),
            position: Some(zombie_at),
            cause_is_mob: true,
            ..DamageSource::of(env.types.mob_attack)
        };
        crate::mob::combat::hurt(level, ents, env, cx, id, hit, 3.0);
        let poison = crate::effect::EffectInstance::new(crate::effect::MobEffect::POISON, 100, 0);
        crate::effect::living::add_to_entity(level, ents, env, cx, id, poison);
        crate::lightning::thunder_hit(level, ents, env, cx, id, zombie);
        crate::mob::combat::hurt(level, ents, env, cx, id, hit, 1000.0);
    });
    // The hits' velocity event, where the tracker sends the motion.
    crate::survival::velocity_events(&mut level);
    std::mem::take(&mut *hooks.seen.lock().unwrap())
}

/// Every kind the damage path fires, then each of them with a plugin listening to it alone
/// (the world is lent per kind, [`super::lends`]): no event misses the hurt player.
#[test]
fn every_damage_path_event_reads_the_hurt_player() {
    use crate::gameplay_actions::{action, kind_of};
    let mut fired: Vec<crate::hooks::EventKind> =
        damage_path(None).iter().map(|(k, _)| *k).collect();
    fired.sort_unstable();
    fired.dedup();
    for kind in [
        EventKind::EntityDamage,
        EventKind::EntityExhaustion,
        EventKind::ItemDamage,
        EventKind::EntityPotionEffect,
        EventKind::EntityCombust,
        EventKind::PlayerDeath,
        EventKind::EntityDrops,
        kind_of(action::KNOCKBACK),
        kind_of(action::PLAYER_VELOCITY),
    ] {
        assert!(
            fired.contains(&kind),
            "no event of kind {kind:?}: {fired:?}"
        );
    }
    for &kind in &fired {
        let seen = damage_path(Some(kind));
        assert!(!seen.is_empty(), "kind {kind:?} alone fired nothing");
        let blind: Vec<_> = seen.iter().filter(|(_, readable)| !readable).collect();
        assert!(
            blind.is_empty(),
            "events of kind {kind:?} without the hurt player: {blind:?}"
        );
    }
}

/// A ticking player's own events with a plugin listening to `kind` (`None`: every kind): an
/// air change, a swim and a glide toggle, a jump with its statistic, a nether portal it stands
/// in (the inside and enter events), then a beacon's effect from outside its tick. The events
/// seen, with whether the player was readable.
fn tick_path(
    game_data: Option<&hybrid_gamedata::GameData>,
    kind: Option<crate::hooks::EventKind>,
) -> Vec<(crate::hooks::EventKind, bool)> {
    use hybrid_world::entity::EntityFlags;
    let mut level = crate::level::tests::flat_level();
    let id = crate::block::spawner_tests::add_player(&mut level, AT, GameMode::Survival);
    let portal = hybrid_base::BlockPos::new(0, -60, 0);
    let state = hybrid_data::block::ids::NETHER_PORTAL.default_state();
    assert!(level.set_block(portal, state, crate::level::update::KNOWN_SHAPE));
    let uuid = level.entities.store.get(id).map(|e| e.uuid()).unwrap();
    if let Some(p) = level.entities.player_mut(id) {
        p.profile.name = NAME.to_owned();
        p.connection.movement.mark_client_loaded();
    }
    let hooks = Arc::new(Witness {
        kind,
        player: uuid,
        armed: false,
        seen: Mutex::new(Vec::new()),
    });
    level.set_hooks(hooks.clone());
    crate::level::mob_env::with_mob_env(&mut level, |level, ents, env, _cx| {
        env.types = types();
        let mut spares = None;
        super::lend_player(
            Some(level),
            ents,
            env,
            &mut spares,
            id,
            |entity, data, env| {
                let air = data.survival.air - 1;
                super::super::set_air(entity, data, env, air);
                data.survival.fluids.water_height = 1.0;
                data.survival.fluids.eye_in_water = true;
                entity.set_flags(EntityFlags::SPRINTING, true);
                super::super::body::update_swimming(entity, data, env);
                entity.set_flags(EntityFlags::FALL_FLYING, true);
                crate::elytra::update_fall_flying(entity, data, env);
                let jump = crate::survival::player::MoveRecord {
                    from: AT,
                    to: AT + Vec3::new(0.0, 0.42, 0.0),
                    was_on_ground: true,
                    on_ground: false,
                    moved_upwards: true,
                    accepted: true,
                    sprinting: false,
                    y_rot: 0.0,
                    stuck: false,
                    collision: None,
                    known_movement: Vec3::ZERO,
                };
                super::super::moves::on_move(entity, data, env, jump);
                super::fire_stats(entity, data, env);
                super::super::surroundings::enter_portals(entity, data, env);
            },
        );
        let speed = crate::effect::EffectInstance::new(crate::effect::MobEffect::SPEED, 100, 0);
        crate::effect::living::add_to_player(game_data, ents, id, speed);
    });
    std::mem::take(&mut *hooks.seen.lock().unwrap())
}

/// Every kind a ticking player's own path fires, then each of them with a plugin listening to
/// it alone (the world is lent per kind, [`super::lends`]): no event misses the player.
#[test]
fn every_tick_path_event_reads_the_ticking_player() {
    use crate::gameplay_actions::{action, kind_of};
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut fired: Vec<crate::hooks::EventKind> =
        tick_path(data, None).iter().map(|(k, _)| *k).collect();
    fired.sort_unstable();
    fired.dedup();
    for kind in [
        EventKind::EntityAirChange,
        EventKind::EntityToggle,
        EventKind::PlayerStatistic,
        EventKind::EntityPortalEnter,
        EventKind::EntityPotionEffect,
        kind_of(action::PLAYER_JUMP),
        kind_of(action::INSIDE_BLOCK),
    ] {
        assert!(
            fired.contains(&kind),
            "no event of kind {kind:?}: {fired:?}"
        );
    }
    for &kind in &fired {
        let seen = tick_path(data, Some(kind));
        assert!(!seen.is_empty(), "kind {kind:?} alone fired nothing");
        let blind: Vec<_> = seen.iter().filter(|(_, readable)| !readable).collect();
        assert!(
            blind.is_empty(),
            "events of kind {kind:?} without the ticking player: {blind:?}"
        );
    }
}

/// A player's weapon losing its last durability in its own attack, while the entities are
/// lent to the actions (`HookWorld` without them): its `PlayerItemDamageEvent` and
/// `PlayerItemBreakEvent` read the attacker in the world, as on Paper.
#[test]
fn weapon_durability_events_read_the_attacker() {
    let mut level = crate::level::tests::flat_level();
    let id = crate::block::spawner_tests::add_player(&mut level, AT, GameMode::Survival);
    let uuid = level.entities.store.get(id).map(|e| e.uuid()).unwrap();
    if let Some(p) = level.entities.player_mut(id) {
        p.profile.name = NAME.to_owned();
        let sword = hybrid_data::registry::ITEM
            .id("minecraft:wooden_sword")
            .unwrap();
        let mut stack = ItemStack::new(sword, 1);
        let last = crate::item::max_damage(&stack) - 1;
        crate::item::set_damage(&mut stack, last);
        *p.inventory.selected_item_mut().unwrap() = stack;
    }
    let hooks = Arc::new(Witness {
        kind: None,
        player: uuid,
        armed: true,
        seen: Mutex::new(Vec::new()),
    });
    level.set_hooks(hooks.clone());
    crate::level::mob_env::with_mob_env(&mut level, |_, ents, env, _| {
        crate::mob::attack::hurt_equipment(ents, env, id, crate::item::EquipmentSlot::MainHand, 1);
    });
    let seen = std::mem::take(&mut *hooks.seen.lock().unwrap());
    for kind in [EventKind::ItemDamage, EventKind::ItemBreak] {
        assert!(
            seen.contains(&(kind, true)),
            "{kind:?} without the attacker: {seen:?}"
        );
    }
}

/// Paper's `setKiller` in `PlayerDeathEvent`: the rest of the death (`ENTITY_KILLED_BY`, the
/// killer's `awardKillScore` and advancements, the wither rose) credits the player a handler
/// sets, as the site lends its world to the death event.
#[test]
fn death_event_killer_gives_the_kill_credit() {
    use crate::hooks::DamageWorld;
    use crate::survival::Effect;

    struct SetKiller {
        killer: u128,
    }
    impl GameHooks for SetKiller {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::PlayerDeath
        }

        fn player_death(
            &self,
            world: DamageWorld<'_>,
            player: u128,
            _damage_type: &str,
            _killer: Option<u128>,
            _death: &mut Death,
        ) {
            let ents = match world {
                DamageWorld::Level(level) => &mut *level.entities,
                DamageWorld::Split(_, ents) => ents,
                DamageWorld::Read(_) => panic!("the death event lends no world"),
            };
            let killer = ents.player_by_uuid(self.killer).expect("killer");
            let victim = ents.player_by_uuid(player).expect("victim");
            let s = &mut ents.player_mut(victim).expect("victim data").survival;
            s.last_hurt_by_player = Some((Some(killer), 100));
            s.last_hurt_by_player_uuid = self.killer;
        }
    }

    let mut level = crate::level::tests::flat_level();
    let id = crate::block::spawner_tests::add_player(&mut level, AT, GameMode::Survival);
    let ids = Arc::clone(level.network_ids_arc());
    let other = level.entities.spawn_player(
        &ids,
        0x2222,
        AT + Vec3::new(3.0, 0.0, 0.0),
        hybrid_world::entity::Rotation::default(),
        crate::player::PlayerData::placeholder(),
    );
    let zombie_at = AT + Vec3::new(1.0, 0.0, 0.0);
    let zombie = crate::mob::spawn::add_mob(
        &mut level,
        MobData::new(Kind::Zombie, 1),
        zombie_at,
        0.0,
        SpawnReason::Natural,
    );
    if let Some(p) = level.entities.player_mut(id) {
        p.connection.movement.mark_client_loaded();
    }
    level.set_hooks(Arc::new(SetKiller { killer: 0x2222 }));
    let mut credit = None;
    crate::level::mob_env::with_mob_env(&mut level, |level, ents, env, cx| {
        env.types = types();
        let hit = DamageSource {
            cause: Some(zombie),
            direct: Some(zombie),
            position: Some(zombie_at),
            cause_is_mob: true,
            ..DamageSource::of(env.types.mob_attack)
        };
        crate::mob::combat::hurt(level, ents, env, cx, id, hit, 1000.0);
        credit = env.out.iter().find_map(|e| match e {
            Effect::Died { victim, killer, .. } if *victim == id => Some(*killer),
            _ => None,
        });
    });
    assert_eq!(credit, Some(Some(other)), "the zombie kept the credit");
}

/// A plugin decides a death before anything of it happens: cancelled, the player lives on with the
/// event's health and all it had; else it keeps its items and starts over with the event's level
/// while both the drops and the experience the plugin set fall.
#[test]
fn death_event_cancels_or_changes_the_whole_death() {
    use crate::hooks::{DamageWorld, LevelFate};
    use crate::survival::Effect;

    struct Decide {
        cancel: bool,
    }
    impl GameHooks for Decide {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::PlayerDeath
        }

        fn player_death(
            &self,
            _world: DamageWorld<'_>,
            _player: u128,
            _damage_type: &str,
            _killer: Option<u128>,
            death: &mut Death,
        ) {
            assert_eq!((death.drops.len(), death.experience), (1, 63));
            death.cancelled = self.cancel;
            death.revive_health = 5.0;
            death.keep_inventory = true;
            death.drops_out = Some(death.drops.clone());
            death.experience_out = Some(12);
            death.levels = LevelFate::Reset {
                level: 3,
                total: 40,
                points: 2,
            };
        }
    }

    for cancel in [true, false] {
        let mut level = crate::level::tests::flat_level();
        let id = crate::block::spawner_tests::add_player(&mut level, AT, GameMode::Survival);
        let item = hybrid_data::item::ids::DIAMOND.0;
        let p = level.entities.player_mut(id).expect("player");
        p.connection.movement.mark_client_loaded();
        *p.inventory.get_mut(4).expect("slot") = crate::item::ItemStack::new(item, 9);
        p.survival.xp.level = 9;
        level.set_hooks(Arc::new(Decide { cancel }));
        let (mut drops, mut orbs, mut died) = (Vec::new(), Vec::new(), false);
        crate::level::mob_env::with_mob_env(&mut level, |level, ents, env, cx| {
            env.types = types();
            let hit = DamageSource::of(env.types.generic);
            crate::mob::combat::hurt(level, ents, env, cx, id, hit, 1000.0);
            for e in &*env.out {
                match e {
                    Effect::DropItem { stack, .. } => drops.push(stack.count),
                    Effect::Experience { amount, .. } => orbs.push(*amount),
                    Effect::Died { .. } => died = true,
                    _ => {}
                }
            }
        });
        let p = level.entities.player(id).expect("player");
        assert_eq!(p.inventory.get(4).count, 9);
        assert_eq!(p.survival.xp.level, 9);
        assert_eq!(died, !cancel);
        if cancel {
            assert_eq!(p.survival.health, 5.0);
            assert!(drops.is_empty() && orbs.is_empty());
        } else {
            assert_eq!((drops, orbs), (vec![9], vec![12]));
            let xp = p.survival.respawned(true).xp;
            assert_eq!((xp.level, xp.total), (3, 42));
        }
    }
}
