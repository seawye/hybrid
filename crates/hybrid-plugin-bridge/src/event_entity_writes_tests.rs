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
