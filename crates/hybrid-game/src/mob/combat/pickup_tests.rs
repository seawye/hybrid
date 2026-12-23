//! Items a mob picks up around its death, counted: on the ground, in the mobs and in what they
//! drop there are never more or fewer than before.

use hybrid_world::entity::EntityId;

use crate::hooks::{Event, EventKind, GameHooks};
use crate::item::ItemStack;
use crate::level::Level;
use crate::level::mob_env::with_mob_env;
use crate::level::tests::flat_level;
use crate::mob::equipment::{self, PickupRules};
use crate::mob::{Family, Kind, Tick, fam};
use crate::state::Entities;
use crate::state::damage::DamageSource;

/// A mob, the stack on the ground and how many of its items there are with what the mob has.
struct Case {
    mob: &'static str,
    item: &'static str,
    count: i32,
    total: i32,
    /// How many the mob leaves on the ground.
    left: i32,
    /// Whether what it took drops when it dies (a villager's inventory does not).
    drops: bool,
}

const CASES: [Case; 11] = [
    Case::new("zombie", "iron_sword", 1, 0),
    Case::new("zombie", "carved_pumpkin", 3, 2),
    Case::new("skeleton", "iron_sword", 1, 0),
    Case::new("piglin", "gold_nugget", 5, 0),
    Case::new("piglin", "gold_ingot", 5, 4),
    // Room for two more: it takes all and throws the rest back out.
    Case {
        total: 67,
        ..Case::new(
            "piglin\",equipment:{mainhand:{id:golden_sword}},Inventory:[{id:gold_nugget,count:62},\
             {id:dirt,count:64},{id:stone,count:64},{id:sand,count:64},{id:clay,count:64},\
             {id:gravel,count:64},{id:ice,count:64},{id:obsidian,count:64}],x:\"",
            "gold_nugget",
            5,
            3,
        )
    },
    Case::new("fox", "bread", 5, 4),
    Case::new("dolphin", "bread", 5, 0),
    Case::new("pillager", "white_banner", 2, 0),
    Case {
        drops: false,
        total: 70,
        ..Case::new(
            "villager\",Inventory:[{id:bread,count:60},{id:dirt,count:64},{id:stone,count:64},\
             {id:sand,count:64},{id:clay,count:64},{id:gravel,count:64},{id:ice,count:64},\
             {id:obsidian,count:64}],x:\"",
            "bread",
            10,
            6,
        )
    },
    // Room for five more of what it collects.
    Case {
        total: 70,
        ..Case::new(ALLAY, "stone", 10, 5)
    },
];

const ALLAY: &str = "allay\",equipment:{mainhand:{id:stone}},Inventory:[{id:stone,count:59}],x:\"";

impl Case {
    const fn new(mob: &'static str, item: &'static str, count: i32, left: i32) -> Case {
        Case {
            mob,
            item,
            count,
            total: count,
            left,
            drops: true,
        }
    }

    /// The mob (and `more` of its kind without anything) on the item.
    fn level(&self) -> (Level, EntityId, EntityId) {
        let mut level = flat_level();
        level.set_game_data(Some(hybrid_gamedata::test_support::vanilla_data()));
        let mob = load(
            &mut level,
            &format!(
                "{{id:\"{}\",Pos:[4.5d,-60d,4.5d],CanPickUpLoot:1b,IsImmuneToZombification:1b}}",
                self.mob
            ),
        );
        let item = load(
            &mut level,
            &format!(
                "{{id:item,Pos:[4.5d,-60d,4.5d],PickupDelay:0s,Item:{{id:{},count:{}}}}}",
                self.item, self.count
            ),
        );
        assert_eq!(self.counted(&level), self.total, "{}", self.mob);
        (level, mob, item)
    }

    fn is(&self, stack: &ItemStack) -> bool {
        crate::item::item_id(stack).name().ends_with(self.item)
    }

    fn on_ground(&self, level: &Level) -> i32 {
        let ents = &level.entities;
        ents.store
            .ids()
            .filter_map(|id| ents.item(id))
            .filter(|d| self.is(&d.stack))
            .map(|d| d.stack.count)
            .sum()
    }

    /// Its items on the ground and in every mob in the world.
    fn counted(&self, level: &Level) -> i32 {
        let ents = &level.entities;
        let mobs = ents.store.ids().filter_map(|id| ents.mob(id));
        let held: i32 = mobs
            .filter(|m| !m.removed)
            .flat_map(|m| {
                let inventory = crate::mob::inventory(m).unwrap_or_default();
                m.equipment.items.iter().chain(inventory)
            })
            .filter(|s| self.is(s))
            .map(|s| s.count)
            .sum();
        held + self.on_ground(level)
    }
}

fn load(level: &mut Level, snbt: &str) -> EntityId {
    let before: Vec<EntityId> = level.entities.store.ids().collect();
    let nbt = hybrid_nbt::snbt::parse_compound(snbt).expect("snbt");
    assert!(level.load_entity(nbt), "{snbt}");
    let mut ids = level.entities.store.ids();
    ids.find(|id| !before.contains(id)).expect("loaded")
}

/// The looting of `Mob.aiStep`, as the mob's tick runs it.
fn pick_up(t: &mut Tick<'_, '_>) {
    let kind = t.mob_ref().kind;
    if kind == Kind::Skeleton {
        fam::undead::skeletons::pick_up_items(t);
    } else if kind.family() == Family::Classic {
        equipment::pick_up_items(t, &PickupRules::default(), None, (1.0, 0.0, 1.0));
    } else {
        fam::pick_up_items(t);
    }
}

/// Runs `steps` in one tick: each mob picks up what it reaches, or dies.
fn run(level: &mut Level, steps: &[(EntityId, bool)]) {
    with_mob_env(level, |level, ents, env, cx| {
        for &(id, dies) in steps {
            if dies {
                let source = DamageSource::of(env.types.generic);
                super::blame_and_die(level, ents, env, cx, id, source);
            } else {
                ents.with_ticking_mob(id, |ents| {
                    pick_up(&mut Tick {
                        level,
                        ents,
                        env,
                        cx,
                        id,
                    });
                });
            }
        }
    });
}

#[test]
fn a_partial_pickup_and_a_second_mob_keep_the_count() {
    for case in &CASES {
        let (mut level, mob, _) = case.level();
        run(&mut level, &[(mob, false)]);
        assert_eq!(case.on_ground(&level), case.left, "{}", case.mob);
        assert_eq!(case.counted(&level), case.total, "{}", case.mob);
        // Two for the same item in one tick: the emptied item is still in the world.
        let (mut level, mob, _) = case.level();
        let other = load(
            &mut level,
            "{id:zombie,Pos:[4.5d,-60d,4.5d],CanPickUpLoot:1b}",
        );
        run(&mut level, &[(mob, false), (other, false), (mob, false)]);
        assert_eq!(case.counted(&level), case.total, "{}", case.mob);
    }
}

#[test]
fn a_death_in_the_tick_of_a_pickup_keeps_the_count() {
    for case in &CASES {
        let after = if case.drops { case.total } else { case.left };
        let (mut level, mob, _) = case.level();
        run(
            &mut level,
            &[(mob, false), (mob, true), (mob, false), (mob, true)],
        );
        assert_eq!(case.on_ground(&level), after, "{} dies after", case.mob);
        // Dying, it takes nothing any more, in this tick and the next ones.
        run(&mut level, &[(mob, false)]);
        assert_eq!(case.on_ground(&level), after, "{} is dead", case.mob);
        // Nothing stays in the mob that also dropped.
        assert_eq!(case.counted(&level), case.total, "{} is dead", case.mob);

        let (mut level, mob, _) = case.level();
        run(&mut level, &[(mob, true), (mob, false)]);
        let before = if case.drops { case.total } else { case.count };
        assert_eq!(case.on_ground(&level), before, "{} dies before", case.mob);
        assert_eq!(case.counted(&level), case.total, "{} dies before", case.mob);
    }
}

/// A mob saved and loaded again (its chunk unloaded) between the pickup and the death.
#[test]
fn a_reload_between_pickup_and_death_keeps_the_count() {
    for case in &CASES {
        let (mut level, mob, _) = case.level();
        run(&mut level, &[(mob, false)]);
        let saved = level.save_entity(mob).expect("saved");
        level.despawn(mob);
        assert!(level.load_entity(saved));
        assert_eq!(case.counted(&level), case.total, "{}", case.mob);
        let ents = &level.entities;
        let again = ents.store.ids().find(|&id| ents.mob(id).is_some());
        let again = again.expect("loaded");
        run(&mut level, &[(again, true)]);
        let after = if case.drops { case.total } else { case.left };
        assert_eq!(case.on_ground(&level), after, "{}", case.mob);
        // Its drops are in the world: a dying mob is not saved with them.
        let m = level.entities.mob_mut(again).expect("dying");
        m.health = 0.0;
        assert!(level.save_entity(again).is_none(), "{}", case.mob);
    }
}

#[derive(Clone, Copy, Debug)]
enum Answer {
    Cancel,
    Shrink,
    RemoveItem,
    RemoveMob,
    Kill,
    Fill,
}

/// Plugins that change the item, the mob or its inventory in the pickup event.
#[test]
fn a_pickup_listener_keeps_the_count() {
    struct Listener(Answer);
    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::EntityPickupItem
        }

        fn event_entities(&self, _: Option<&Level>, entities: &mut Entities, event: &mut Event) {
            // What fits, one of the stack, or all of it.
            let takes = match event.entity_type.trim_start_matches("minecraft:") {
                "allay" => 5,
                "villager" => 4,
                "fox" => 1,
                "piglin" if event.item.contains("gold_ingot") => 1,
                "piglin" | "dolphin" => 5,
                _ => event.value,
            };
            assert_eq!(event.value, takes, "{}", event.entity_type);
            let mob = entities.store.by_uuid(event.entity).expect("mob");
            let item = entities.store.by_uuid(event.other).expect("item");
            match self.0 {
                Answer::Cancel => event.cancelled = true,
                Answer::Shrink => entities.item_mut(item).expect("item").stack.count = 1,
                Answer::RemoveItem => assert!(entities.remove_by_plugin(item)),
                Answer::RemoveMob => assert!(entities.remove_by_plugin(mob)),
                Answer::Kill => entities.mob_mut(mob).expect("mob").health = 0.0,
                Answer::Fill => {
                    let m = entities.mob_mut(mob).expect("mob");
                    for slot in crate::mob::inventory_mut(m).unwrap_or_default() {
                        if slot.is_empty() {
                            *slot = ItemStack::new(hybrid_data::item::ids::DIAMOND.0, 64);
                        }
                    }
                }
            }
        }
    }

    for case in &CASES {
        for answer in [
            Answer::Cancel,
            Answer::Shrink,
            Answer::RemoveItem,
            Answer::RemoveMob,
            Answer::Kill,
            Answer::Fill,
        ] {
            let (mut level, mob, _) = case.level();
            level.set_hooks(std::sync::Arc::new(Listener(answer)));
            run(&mut level, &[(mob, false)]);
            let carried = case.total - case.count;
            let expected = match answer {
                Answer::Shrink => carried + 1,
                Answer::RemoveItem => carried,
                // What the mob had goes with it.
                Answer::RemoveMob => case.count,
                Answer::Cancel | Answer::Kill | Answer::Fill => case.total,
            };
            let name = case.mob;
            assert_eq!(case.counted(&level), expected, "{name} {answer:?}");
            if matches!(answer, Answer::Cancel) {
                assert_eq!(case.on_ground(&level), case.count, "{name}");
            }
        }
    }
}
