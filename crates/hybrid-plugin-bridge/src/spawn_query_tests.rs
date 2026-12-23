//! The entity a spawn event announces is not in the world yet on Paper: the plugins' entity
//! queries (`getNearbyEntities`, `getEntities`, a box) leave it out while the event runs.

use std::sync::Mutex;

use hybrid_data::names;
use hybrid_game::hooks::{Event, EventKind, GameHooks, HookWorld, codes::spawn_reason};
use hybrid_nbt::Tag;

use crate::entities::parse_snbt;
use crate::entity_ops::{all_entities, entities_in_box, entities_near};

/// What the queries in each spawn event found of the spawning entity.
#[derive(Default)]
struct Queries(Mutex<Vec<[bool; 3]>>);

impl GameHooks for Queries {
    fn wants(&self, kind: EventKind) -> bool {
        kind == EventKind::EntitySpawn
    }

    fn event(&self, world: HookWorld<'_>, event: &mut Event) {
        let entities = world
            .entities
            .or(world.level.map(|l| &*l.entities))
            .expect("the spawn event's entities");
        let me = event.entity;
        let near = entities_near(entities, [0.5, -59.0, 0.5], 8.0, None).contains(&me);
        let mut in_box = false;
        entities_in_box(
            entities,
            [-8.0, -64.0, -8.0],
            [8.0, -50.0, 8.0],
            None,
            &mut |e| {
                in_box |= e.uuid == me;
            },
        );
        let mut all = false;
        all_entities(entities, None, &mut |e| all |= e.uuid == me);
        self.0.lock().unwrap().push([near, in_box, all]);
    }
}

#[test]
fn the_queries_of_a_spawn_event_leave_the_spawning_entity_out() {
    let mut level = crate::test_level::flat_level();
    let pig = |uuid: u128| {
        parse_snbt(&format!(
            r#"{{id:"{}",Pos:[0.5d,-59.0d,0.5d]}}"#,
            names::entity_type::PIG
        ))
        .expect("pig")
        .with("UUID", Tag::uuid(uuid))
    };
    assert!(level.load_entity(pig(7)));
    assert!(level.load_entity(pig(8)));
    let hooks = std::sync::Arc::new(Queries::default());
    level.set_hooks(hooks.clone());
    for (uuid, reason) in [(7, spawn_reason::NATURAL), (8, spawn_reason::PLUGIN)] {
        let id = level.entities.store.by_uuid(uuid).expect("pig");
        assert!(level.spawned(id, reason, 0));
    }
    assert_eq!(*hooks.0.lock().unwrap(), vec![[false; 3]; 2]);
    assert_eq!(level.entities.unadded, []);
    let mut after = 0;
    all_entities(&level.entities, None, &mut |_| after += 1);
    assert_eq!(after, 2, "both are in the world after their events");
}
