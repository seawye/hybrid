use super::*;
use serde_json::json;

struct Flat;

impl World for Flat {
    fn dimension(&self) -> &'static str {
        "minecraft:overworld"
    }
    fn block(&self, pos: BlockPos) -> Option<BlockState> {
        (pos.y < 0).then(|| BlockId::by_name("minecraft:stone").unwrap().default_state())
    }
    fn biome(&self, _pos: BlockPos) -> Option<String> {
        Some("minecraft:plains".to_owned())
    }
    fn in_tag(&self, _registry: &str, tag: &str, id: &str) -> bool {
        tag == "minecraft:base_stone_overworld" && id == "minecraft:stone"
    }
    /// A `random_chance` with a constant chance draws 0.5.
    fn loot_condition(&self, condition: &Value, _origin: Option<Vec3>) -> bool {
        condition["type"] == "minecraft:random_chance"
            && condition["chance"].as_f64().is_some_and(|c| 0.5 < c)
    }
}

#[test]
fn movement_tick_and_type_specific_sub_predicates() {
    let data: Option<&crate::GameData> = None;
    let p = EntityPredicate::parse(&json!({
        "movement": {"horizontal_speed": {"min": 4.0}, "fall_distance": {"max": 1.0}},
        "periodic_tick": 10,
        "type_specific/sheep": {"sheared": false},
        "movement_affected_by": {"block": {"blocks": "minecraft:stone"}}
    }));
    let p = p.unwrap();
    assert!(p.is_supported());
    let mut v = EntityView::new("minecraft:sheep", Vec3::new(0.5, 0.0, 0.5));
    v.movement = Vec3::new(3.0, 0.0, 3.0);
    v.tick_count = 20;
    v.sheared = Some(false);
    assert!(p.matches(data, &v, &Flat, None));
    v.tick_count = 21;
    assert!(!p.matches(data, &v, &Flat, None));
    v.tick_count = 30;
    v.sheared = Some(true);
    assert!(!p.matches(data, &v, &Flat, None));
    v.sheared = Some(false);
    v.movement = Vec3::new(1.0, 0.0, 1.0);
    assert!(!p.matches(data, &v, &Flat, None));
    // On a block above the stone, the block below that affects movement is air.
    v.movement = Vec3::new(3.0, 0.0, 3.0);
    v.pos = Vec3::new(0.5, 5.0, 0.5);
    assert!(!p.matches(data, &v, &Flat, None));
}

#[test]
fn location_conditions() {
    let data: Option<&crate::GameData> = None;
    let c = Condition::parse(&json!({
            "type": "minecraft:location_check",
            "offsetY": -1,
            "predicate": {"block": {"blocks": "#minecraft:base_stone_overworld"}, "biomes": "minecraft:plains"}
        }))
        .unwrap();
    let ctx = |y: f64| Context {
        world: &Flat,
        this: None,
        origin: Some(Vec3::new(0.5, y, 0.5)),
        block_state: None,
        tool: None,
    };
    assert!(c.test(data, &ctx(0.5)));
    assert!(!c.test(data, &ctx(1.5)));
    let structures = Condition::parse(&json!({
        "type": "minecraft:location_check",
        "predicate": {"structures": "minecraft:fortress"}
    }))
    .unwrap();
    assert!(!structures.test(data, &ctx(-3.0)));
    // Other condition types are the world's loot conditions (#286, A-13): an inverted
    // certain chance never passes, an inverted impossible one always does.
    let inverted = Condition::parse(&json!({"type": "minecraft:inverted", "term": {"type": "minecraft:random_chance", "chance": 1.0}})).unwrap();
    assert!(!inverted.test(data, &ctx(0.0)));
    let inverted = Condition::parse(&json!({"type": "minecraft:inverted", "term": {"type": "minecraft:random_chance", "chance": 0.0}})).unwrap();
    assert!(inverted.test(data, &ctx(0.0)));
    // A named predicate that is not loaded never passes.
    assert!(
        !Condition::parse(&json!("test:unknown"))
            .unwrap()
            .test(data, &ctx(0.0))
    );
    let inverted = Condition::parse(&json!({"type": "minecraft:inverted", "term": {"type": "minecraft:location_check", "predicate": {"block": {"blocks": "minecraft:dirt"}}}})).unwrap();
    assert!(inverted.test(data, &ctx(0.5)));
}

#[test]
fn item_predicates() {
    let data: Option<&crate::GameData> = None;
    let stack = ItemStack::new(registry::ITEM.id("minecraft:crafting_table").unwrap(), 2);
    let p =
        ItemPredicate::parse(&json!({"items": "minecraft:crafting_table", "count": {"min": 2}}))
            .unwrap();
    assert!(p.test(data, &stack, &Flat));
    let p = ItemPredicate::parse(&json!({"items": ["minecraft:stone"]})).unwrap();
    assert!(!p.test(data, &stack, &Flat));
    let p = ItemPredicate::parse(&json!({"components": {"minecraft:damage": 0}})).unwrap();
    assert!(!p.test(data, &stack, &Flat));
    assert!(ItemPredicate::parse(&json!({"items": "minecraft:nope"})).is_err());
}

/// `EntityPredicate` `nbt`, `entity_tags`, `components`/`predicates` and lightning
/// `entity_struck`; item `potion_contents.effects` and `container` collection predicates
/// (codecs of `EntitySubPredicates`, `PotionsPredicate`, `CollectionPredicate`).
#[test]
fn entity_data_and_collection_sub_predicates() {
    use hybrid_nbt::{Compound, Tag};
    let game_data: Option<&crate::GameData> = None;
    let p = EntityPredicate::parse(&json!({
        "nbt": "{data:{quest:1b},Tags:[\"a\"]}",
        "entity_tags": {"all_of": ["a"], "none_of": ["b"]},
        "predicates": {"minecraft:custom_data": {"quest": 1}},
        "components": {"minecraft:custom_data": {"quest": 1}}
    }))
    .unwrap();
    assert!(p.is_supported());
    let mut v = EntityView::new("minecraft:pig", Vec3::ZERO);
    let mut data = Compound::new();
    // JSON `1` in an NBT pass-through is a byte (`JsonOps.convertTo`), and NBT matches by type.
    data.insert("quest", Tag::Byte(1));
    let mut nbt = Compound::new();
    nbt.insert("data", Tag::Compound(data));
    nbt.insert(
        "Tags",
        Tag::List(hybrid_nbt::List(vec![Tag::String("a".into())])),
    );
    v.nbt = Some(Box::new(nbt));
    v.tags = vec!["a".into()];
    assert!(p.matches(game_data, &v, &Flat, None));
    v.tags.push("b".into());
    assert!(!p.matches(game_data, &v, &Flat, None));
    v.tags.pop();
    v.nbt = Some(Box::new(Compound::new()));
    assert!(!p.matches(game_data, &v, &Flat, None));
    // `custom_data` of an entity without data is `CustomData.EMPTY`.
    let empty = EntityPredicate::parse(&json!({"components": {"custom_data": {}}})).unwrap();
    assert!(empty.matches(game_data, &v, &Flat, None));

    let bolt = EntityPredicate::parse(&json!({
        "type_specific/lightning": {"entity_struck": {"entity_type": "minecraft:pig"}}
    }))
    .unwrap();
    assert!(bolt.is_supported());
    let mut b = EntityView::new("minecraft:lightning_bolt", Vec3::ZERO);
    b.lightning_fires = Some(0);
    assert!(!bolt.matches(game_data, &b, &Flat, None));
    b.struck.push(EntityView::new("minecraft:pig", Vec3::ZERO));
    assert!(bolt.matches(game_data, &b, &Flat, None));
    assert!(!bolt.matches(game_data, &v, &Flat, None));

    let potion = registry::POTION.id("minecraft:strong_swiftness").unwrap();
    let mut stack = ItemStack::new(registry::ITEM.id("minecraft:potion").unwrap(), 1);
    stack.set_component(
        hybrid_protocol::components::ids::POTION_CONTENTS,
        hybrid_item::effect::potion::PotionContents::of(potion).encode(),
    );
    let fx = |amp: i32, size: i32| {
        ItemPredicate::parse(&json!({"predicates": {"potion_contents": {"effects": {
            "contains": [{"minecraft:speed": {"amplifier": amp}}], "size": size
        }}}}))
        .unwrap()
    };
    assert!(fx(1, 1).is_supported());
    assert!(fx(1, 1).test(game_data, &stack, &Flat));
    assert!(!fx(0, 1).test(game_data, &stack, &Flat));
    assert!(!fx(1, 2).test(game_data, &stack, &Flat));

    let mut chest = ItemStack::new(registry::ITEM.id("minecraft:chest").unwrap(), 1);
    let items = [
        ItemStack::new(registry::ITEM.id("minecraft:stone").unwrap(), 3),
        ItemStack::EMPTY,
        ItemStack::new(registry::ITEM.id("minecraft:stone").unwrap(), 1),
    ];
    chest.set_component(
        hybrid_protocol::components::ids::CONTAINER,
        hybrid_protocol::item::encode_container_contents(&items).unwrap(),
    );
    let c = |count: i32, size: i32| {
        ItemPredicate::parse(&json!({"predicates": {"container": {"items": {
            "count": [{"test": {"items": "minecraft:stone"}, "count": count}], "size": size
        }}}}))
        .unwrap()
    };
    assert!(c(2, 2).test(game_data, &chest, &Flat));
    assert!(!c(1, 2).test(game_data, &chest, &Flat));
    assert!(!c(2, 3).test(game_data, &chest, &Flat));
}

/// `BlockPredicate` `components` and `predicates` against `collectComponents`.
#[test]
fn block_component_matchers() {
    struct Named;
    impl World for Named {
        fn dimension(&self) -> &'static str {
            "minecraft:overworld"
        }
        fn block(&self, pos: BlockPos) -> Option<BlockState> {
            Flat.block(pos)
        }
        fn biome(&self, _pos: BlockPos) -> Option<String> {
            None
        }
        fn in_tag(&self, _registry: &str, _tag: &str, _id: &str) -> bool {
            false
        }
        fn block_components(&self, pos: BlockPos) -> Option<Vec<(u16, Box<[u8]>)>> {
            use hybrid_protocol::components::ids::CUSTOM_DATA;
            let mut c = hybrid_nbt::Compound::new();
            c.insert("k", hybrid_nbt::Tag::Byte(2));
            let v = hybrid_item::item_nbt::component_from_nbt(
                CUSTOM_DATA,
                &hybrid_nbt::Tag::Compound(c),
            )?;
            (pos.y == -1).then(|| vec![(CUSTOM_DATA, v)])
        }
    }
    let data: Option<&crate::GameData> = None;
    let parse = |v: Value| BlockPredicate::parse(object(&v).unwrap()).unwrap();
    let exact = parse(json!({"components": {"minecraft:custom_data": {"k": 2}}}));
    let partial = parse(json!({"predicates": {"minecraft:custom_data": {"k": 2}}}));
    let absent = parse(json!({"predicates": {"minecraft:damage": {}}}));
    let at = BlockPos::new(0, -1, 0);
    assert!(exact.supported && exact.matches(data, &Named, at));
    assert!(partial.matches(data, &Named, at));
    assert!(!absent.matches(data, &Named, at));
    // No block entity.
    assert!(!partial.matches(data, &Named, BlockPos::new(0, -2, 0)));
    assert!(!partial.matches_state(Flat.block(at).unwrap(), &Named));
}

/// `EntityFlagsPredicate`, `EntityEquipmentPredicate` and `SteppingOnPredicate` on living and
/// other entities (A-18 of #272).
#[test]
fn flags_equipment_and_stepping_on_by_entity_kind() {
    let data: Option<&crate::GameData> = None;
    let flags =
        EntityPredicate::parse(&json!({"flags": {"is_baby": true, "is_flying": false}})).unwrap();
    let mut boat = EntityView::new("minecraft:oak_boat", Vec3::new(0.5, 0.0, 0.5));
    // Not living: `is_baby` is not tested, and it never flies.
    assert!(flags.matches(data, &boat, &Flat, None));
    boat.flying = true;
    assert!(flags.matches(data, &boat, &Flat, None));
    let mut player = EntityView::new("minecraft:player", Vec3::ZERO);
    player.living = true;
    player.baby = true;
    player.flying = true;
    assert!(!flags.matches(data, &player, &Flat, None));
    let equipment =
        EntityPredicate::parse(&json!({"equipment": {"mainhand": {"count": 0}}})).unwrap();
    assert!(equipment.matches(data, &player, &Flat, None));
    assert!(!equipment.matches(data, &boat, &Flat, None));
    let stepping =
        EntityPredicate::parse(&json!({"stepping_on": {"block": {"blocks": "minecraft:stone"}}}))
            .unwrap();
    assert!(!stepping.matches(data, &player, &Flat, None));
    player.on_ground = true;
    assert!(stepping.matches(data, &player, &Flat, None));
}

/// The item sub-predicates `fireworks`, `firework_explosion`, `writable_book_content` and
/// `attribute_modifiers` (the rest of A-05 of #272).
#[test]
fn firework_book_and_modifier_sub_predicates() {
    use hybrid_protocol::components::ids;
    let data: Option<&crate::GameData> = None;
    let with = |item: &str, t: u16, snbt: &str| {
        let mut stack = ItemStack::new(registry::ITEM.id(item).unwrap(), 1);
        let tag = hybrid_nbt::snbt::parse(snbt).unwrap();
        stack.set_component(
            t,
            hybrid_item::item_nbt::component_from_nbt(t, &tag).unwrap(),
        );
        stack
    };
    let rocket = with(
        "minecraft:firework_rocket",
        ids::FIREWORKS,
        "{flight_duration:2b,explosions:[{shape:\"star\",has_trail:1b}]}",
    );
    let p = |v: Value| ItemPredicate::parse(&json!({"predicates": v})).unwrap();
    let fw = p(
        json!({"fireworks": {"flight_duration": 2, "explosions": {"contains": [{"shape": "star", "has_trail": true}]}}}),
    );
    assert!(fw.is_supported() && fw.test(data, &rocket, &Flat));
    assert!(!p(json!({"fireworks": {"flight_duration": 1}})).test(data, &rocket, &Flat));
    assert!(
        !p(json!({"fireworks": {"explosions": {"contains": [{"has_twinkle": true}]}}}))
            .test(data, &rocket, &Flat)
    );
    let book = with(
        "minecraft:writable_book",
        ids::WRITABLE_BOOK_CONTENT,
        "{pages:[\"hello\",{raw:\"world\"}]}",
    );
    assert!(p(json!({"writable_book_content": {"pages": {"contains": [{"contents": "world"}], "size": 2}}})).test(data, &book, &Flat));
    assert!(
        !p(json!({"writable_book_content": {"pages": {"contains": [{"contents": "nope"}]}}}))
            .test(data, &book, &Flat)
    );
    let sword = with(
        "minecraft:stick",
        ids::ATTRIBUTE_MODIFIERS,
        "[{type:\"minecraft:attack_damage\",id:\"minecraft:test\",amount:3.0d,operation:\"add_value\",slot:\"mainhand\"}]",
    );
    let m = |v: Value| p(json!({"attribute_modifiers": {"modifiers": {"contains": [v]}}}));
    assert!(m(json!({"attribute": "minecraft:attack_damage", "amount": {"min": 2.0}, "slot": "mainhand"})).test(data, &sword, &Flat));
    assert!(!m(json!({"operation": "add_multiplied_base"})).test(data, &sword, &Flat));
    assert!(!m(json!({"id": "other"})).test(data, &sword, &Flat));
}

#[test]
fn uuid_only_nbt_matches_like_the_full_compare() {
    // A predicate that `nbt_uuid_only` takes holds for exactly the saved data whose `UUID` is
    // that array; the others are left to the full compare.
    use hybrid_nbt::{Compound, Tag};
    let data: Option<&crate::GameData> = None;
    let parse = |nbt: &str| EntityPredicate::parse(&json!({ "nbt": nbt })).unwrap();
    for other in [
        "{UUID:[I;0,0,0,10],Tags:[\"a\"]}",
        "{UUID:[I;0,0,10]}",
        "{UUID:[0,0,0,10]}",
        "{UUIDs:[I;0,0,0,10]}",
    ] {
        assert_eq!(parse(other).nbt_uuid_only(), None, "{other}");
    }
    assert_eq!(
        EntityPredicate::parse(&json!({"nbt": "{UUID:[I;0,0,0,10]}", "type": "minecraft:marker"}))
            .unwrap()
            .nbt_uuid_only(),
        None
    );
    let p = parse("{UUID:[I;-1320175556,-1270790790,-1995486549,-810104026]}");
    let wanted = p.nbt_uuid_only().expect("a UUID check");
    for uuid in [wanted, 10, wanted ^ 1, wanted ^ (1 << 127)] {
        let mut nbt = Compound::new();
        nbt.insert("Pos", Tag::List(hybrid_nbt::List(Vec::new())));
        nbt.insert("UUID", Tag::uuid(uuid));
        nbt.insert(
            "Tags",
            Tag::List(hybrid_nbt::List(vec![Tag::String("a".into())])),
        );
        let mut v = EntityView::new("minecraft:marker", Vec3::new(0.5, 0.0, 0.5));
        v.nbt = Some(Box::new(nbt));
        assert_eq!(p.matches(data, &v, &Flat, None), uuid == wanted, "{uuid:x}");
    }
}
