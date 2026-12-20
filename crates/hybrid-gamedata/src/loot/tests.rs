use super::*;
use hybrid_base::random::XoroshiroRandom;
use hybrid_data::item::ItemId;
use hybrid_data::item::ids as items;
use hybrid_protocol::codec::write_len;
use hybrid_protocol::codec::write_str;
use hybrid_protocol::components::ids;
use std::path::Path;
use std::path::PathBuf;

fn state(name: &str, props: &[(&str, &str)]) -> BlockState {
    let mut s = BlockId::by_name(name).expect("block").default_state();
    for (k, v) in props {
        s = s.with_by_name(k, v).expect("property");
    }
    s
}

/// Drops of `state` with `tool` and the given enchantment levels; counts summed per item.
fn drops(
    tables: &LootTables,
    state: BlockState,
    tool: &ItemStack,
    enchantments: &[(&str, i32)],
    explosion_radius: Option<f32>,
    seed: i64,
) -> Vec<ItemStack> {
    let level = |id: &str| {
        enchantments
            .iter()
            .find(|(e, _)| *e == id)
            .map_or(0, |(_, l)| *l)
    };
    let in_tag = |_: u16, _: &str| false;
    let ctx = BlockLootContext {
        state,
        tool,
        enchantment_level: &level,
        item_in_tag: &in_tag,
        explosion_radius,
        this_present: true,
        entity: None,
        block_entity: None,
        this_entity: None,
        origin: None,
        block_entity_nbt: None,
        world: None,
    };
    let mut rng = XoroshiroRandom::new(seed);
    let mut out = Vec::new();
    tables.block_drops(None, &ctx, &mut rng, &mut out);
    out
}

/// Drops of an entity table with the killer's Looting level and the given facts.
fn entity_drops(
    data: Option<&crate::GameData>,
    tables: &LootTables,
    table: &str,
    on_fire: bool,
    by_player: bool,
    looting: i32,
    seed: i64,
) -> Vec<ItemStack> {
    struct NoTags;
    impl crate::predicate::EntityTags for NoTags {
        fn entity_in_tag(&self, _: hybrid_data::entity::EntityTypeId, _: &str) -> bool {
            false
        }
    }
    let types = hybrid_item::damage::DamageTypes::built_in();
    let level = |id: &str| {
        if id == "minecraft:looting" {
            looting
        } else {
            0
        }
    };
    let player = crate::predicate::EntityFacts {
        kind: Some(hybrid_data::entity::ids::PLAYER),
        ..crate::predicate::EntityFacts::default()
    };
    let entity = EntityLootContext {
        this: crate::predicate::EntityFacts {
            kind: Some(hybrid_data::entity::ids::COW),
            on_fire,
            ..crate::predicate::EntityFacts::default()
        },
        attacker: by_player.then_some(player),
        direct_attacker: by_player.then_some(player),
        last_damage_player: by_player.then_some(player),
        source: None,
        types: &types,
        tags: &NoTags,
        attacker_enchantment_level: &level,
        ids: LootEntities::default(),
    };
    let none = |_: &str| 0;
    let in_tag = |_: u16, _: &str| false;
    let empty = ItemStack::default();
    let ctx = BlockLootContext {
        state: BlockState::AIR,
        tool: &empty,
        enchantment_level: &none,
        item_in_tag: &in_tag,
        explosion_radius: None,
        this_present: true,
        entity: Some(&entity),
        block_entity: None,
        this_entity: None,
        origin: None,
        block_entity_nbt: None,
        world: None,
    };
    let mut rng = XoroshiroRandom::new(seed);
    let mut out = Vec::new();
    tables.table_drops(data, table, &ctx, &mut rng, &mut out);
    out
}

#[test]
fn entity_loot_conditions_and_looting() {
    let data: Option<&crate::GameData> = None;
    let json: Value = serde_json::from_str(
        r#"{"type": "minecraft:entity", "pools": [
                {"rolls": 1, "entries": [{"type": "minecraft:item", "name": "minecraft:beef",
                    "modifier": [
                        {"type": "minecraft:set_count", "count": 1},
                        {"type": "minecraft:furnace_smelt", "condition":
                            {"type": "minecraft:entity_properties", "entity": "this",
                             "predicate": {"minecraft:flags": {"is_on_fire": true}}}},
                        {"type": "minecraft:enchanted_count_increase",
                         "enchantment": "minecraft:looting", "count": 1.0}]}]},
                {"rolls": 1, "condition": {"type": "minecraft:killed_by_player"},
                 "entries": [{"type": "minecraft:item", "name": "minecraft:leather"}]}]}"#,
    )
    .expect("json");
    let tables = LootTables::from_files(
        vec![("minecraft:entities/cow".to_owned(), Ok(json))],
        Vec::new(),
        Vec::new(),
    );
    let t = "minecraft:entities/cow";
    let raw = entity_drops(data, &tables, t, false, false, 0, 1);
    assert_eq!(summary(&raw), vec![("minecraft:beef", 1)]);
    let cooked = entity_drops(data, &tables, t, true, true, 0, 1);
    assert_eq!(
        summary(&cooked),
        vec![("minecraft:cooked_beef", 1), ("minecraft:leather", 1)]
    );
    let looted = entity_drops(data, &tables, t, false, true, 3, 1);
    assert_eq!(summary(&looted)[0], ("minecraft:beef", 4));
}

fn summary(stacks: &[ItemStack]) -> Vec<(&'static str, i32)> {
    stacks
        .iter()
        .map(|s| (ItemId(s.item).name(), s.count))
        .collect()
}

/// A scratch pack directory, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "hybrid-loot-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = hybrid_platform::fs::remove_dir_all(&dir);
        hybrid_platform::fs::create_dir_all(&dir).expect("scratch dir");
        Scratch(dir)
    }

    fn write(&self, rel: &str, content: &str) {
        let path = self.0.join(rel);
        hybrid_platform::fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
        hybrid_platform::fs::write(path, content).expect("write");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = hybrid_platform::fs::remove_dir_all(&self.0);
    }
}

/// Extracts the loot data of the Vanilla server jar (found as
/// `target/vanilla/<version>/versions/<version>/server-<version>.jar` in this checkout or a
/// parent of it) into `dir`; false if the jar is absent.
fn extract_vanilla(dir: &Path) -> bool {
    let v = hybrid_data::version::VERSION_ID;
    let rel = format!("target/vanilla/{v}/versions/{v}/server-{v}.jar");
    let Some(jar) = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .map(|a| a.join(&rel))
        .find(|p| p.is_file())
    else {
        return false;
    };
    let file = hybrid_platform::fs::File::open(&jar).expect("open jar");
    let mut zip = zip::ZipArchive::new(file).expect("read jar");
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).expect("jar entry");
        let Ok(name) = entry.name().map(|n| n.to_string()) else {
            continue;
        };
        let wanted = [
            "data/minecraft/loot_table/blocks/",
            "data/minecraft/loot_table/chests/",
            "data/minecraft/loot_table/archaeology/",
            "data/minecraft/loot_table/pots/",
            "data/minecraft/predicate/",
            "data/minecraft/item_modifier/",
        ];
        if entry.is_dir() || !wanted.iter().any(|w| name.starts_with(w)) {
            continue;
        }
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        let to = dir.join(rel);
        hybrid_platform::fs::create_dir_all(to.parent().expect("parent")).expect("dirs");
        let mut out = hybrid_platform::fs::File::create(&to).expect("create");
        std::io::copy(&mut entry, &mut out).expect("extract");
    }
    true
}

#[test]
fn loot_vanilla_block_tables() {
    let scratch = Scratch::new("vanilla");
    if !extract_vanilla(&scratch.0) {
        eprintln!("Vanilla server jar not found; skipped");
        return;
    }
    let tables = LootTables::load(std::slice::from_ref(&scratch.0));
    assert!(tables.broken.is_empty(), "broken: {:#?}", tables.broken);
    assert!(tables.len() > 1000, "only {} tables", tables.len());
    // The only partly supported features of the Vanilla block tables.
    assert!(
        tables.unsupported.is_empty(),
        "unsupported: {:#?}",
        tables.unsupported
    );

    let empty = ItemStack::EMPTY;
    let wooden_pickaxe = ItemStack::new(items::WOODEN_PICKAXE.0, 1);
    let diamond_pickaxe = ItemStack::new(items::DIAMOND_PICKAXE.0, 1);
    let stone = state("minecraft:stone", &[]);

    assert_eq!(
        summary(&drops(&tables, stone, &wooden_pickaxe, &[], None, 1)),
        [("minecraft:cobblestone", 1)]
    );
    assert_eq!(
        summary(&drops(&tables, stone, &empty, &[], None, 1)),
        [("minecraft:cobblestone", 1)]
    );
    assert_eq!(
        summary(&drops(
            &tables,
            stone,
            &diamond_pickaxe,
            &[("minecraft:silk_touch", 1)],
            None,
            1
        )),
        [("minecraft:stone", 1)]
    );
    let diamond_ore = state("minecraft:diamond_ore", &[]);
    assert_eq!(
        summary(&drops(&tables, diamond_ore, &wooden_pickaxe, &[], None, 1)),
        [("minecraft:diamond", 1)]
    );
    // Fortune III: 1 to 4 diamonds.
    for seed in 0..50 {
        let d = drops(
            &tables,
            diamond_ore,
            &diamond_pickaxe,
            &[("minecraft:fortune", 3)],
            None,
            seed,
        );
        assert_eq!(d.len(), 1);
        assert!((1..=4).contains(&d[0].count), "{d:?}");
    }
    assert_eq!(
        summary(&drops(
            &tables,
            state("minecraft:grass_block", &[]),
            &empty,
            &[],
            None,
            1
        )),
        [("minecraft:dirt", 1)]
    );
    assert_eq!(
        summary(&drops(
            &tables,
            state("minecraft:oak_slab", &[("type", "double")]),
            &empty,
            &[],
            None,
            1
        )),
        [("minecraft:oak_slab", 2)]
    );
    assert_eq!(
        summary(&drops(
            &tables,
            state("minecraft:oak_slab", &[("type", "bottom")]),
            &empty,
            &[],
            None,
            1
        )),
        [("minecraft:oak_slab", 1)]
    );
    // Snow layers by layer count (match_block plus entity_properties).
    assert_eq!(
        summary(&drops(
            &tables,
            state("minecraft:snow", &[("layers", "5")]),
            &ItemStack::new(items::WOODEN_SHOVEL.0, 1),
            &[],
            None,
            1
        )),
        [("minecraft:snowball", 5)]
    );

    // copy_state: a silk-touched beehive keeps its honey level.
    let beehive = state("minecraft:beehive", &[("honey_level", "3")]);
    let d = drops(
        &tables,
        beehive,
        &diamond_pickaxe,
        &[("minecraft:silk_touch", 1)],
        None,
        1,
    );
    assert_eq!(summary(&d), [("minecraft:beehive", 1)]);
    let mut expected = Vec::new();
    write_len(&mut expected, 1);
    write_str(&mut expected, "honey_level");
    write_str(&mut expected, "3");
    assert_eq!(d[0].component(ids::BLOCK_STATE), Some(expected.as_slice()));
    let d = drops(&tables, beehive, &empty, &[], None, 1);
    assert_eq!(summary(&d), [("minecraft:beehive", 1)]);
    assert_eq!(d[0].component(ids::BLOCK_STATE), None);

    // Double plants drop from one half only (match_block plus location_check).
    let shears = ItemStack::new(items::SHEARS.0, 1);
    for half in ["lower", "upper"] {
        assert_eq!(
            summary(&drops(
                &tables,
                state("minecraft:tall_grass", &[("half", half)]),
                &shears,
                &[],
                None,
                1
            )),
            [("minecraft:short_grass", 2)]
        );
    }

    // Every state evaluates, by hand and in explosions.
    let mut with_drops = 0;
    for id in 0..hybrid_data::block::STATE_COUNT {
        let s = BlockState(u16::try_from(id).expect("state id"));
        if !drops(&tables, s, &wooden_pickaxe, &[], None, 7).is_empty() {
            with_drops += 1;
        }
        drops(&tables, s, &empty, &[], Some(4.0), 7);
    }
    assert!(with_drops > 10_000, "{with_drops}");

    // Explosions: survives_explosion with radius 1 always keeps the drop.
    assert_eq!(
        summary(&drops(&tables, stone, &empty, &[], Some(1.0), 1)),
        [("minecraft:cobblestone", 1)]
    );
    // With a huge radius almost nothing survives.
    let survived: usize = (0..100)
        .map(|seed| drops(&tables, stone, &empty, &[], Some(1.0e6), seed).len())
        .sum();
    assert!(survived < 5, "{survived}");

    // Blocks without a table drop nothing.
    let got = &drops(&tables, BlockState::AIR, &empty, &[], None, 1);
    assert!(got.is_empty(), "{got:?}");
}

/// Fills a container of `size` slots from `table` with the Vanilla registries.
fn fill_container(
    game_data: Option<&crate::GameData>,
    tables: &LootTables,
    table: &str,
    size: usize,
    seed: i64,
) -> Vec<ItemStack> {
    let data = crate::test_support::vanilla_data();
    let in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
    let holders = |registry: &str, entry: &str| data.holder_set(registry, entry);
    let ctx = LootContext {
        origin: Some(Vec3::new(0.5, 64.5, 0.5)),
        item_in_tag: &in_tag,
        enchanting: Some(&data.enchanting),
        holder_set: &holders,
        ..LootContext::empty()
    };
    let mut items = vec![ItemStack::EMPTY; size];
    let mut rng = hybrid_base::random::LegacyRandom::new(seed);
    tables.fill(game_data, table, &ctx, &mut rng, &mut items);
    items
}

#[test]
fn loot_vanilla_container_tables() {
    let data: Option<&crate::GameData> = None;
    let scratch = Scratch::new("containers");
    if !extract_vanilla(&scratch.0) {
        eprintln!("Vanilla server jar not found; skipped");
        return;
    }
    let tables = LootTables::load(std::slice::from_ref(&scratch.0));
    assert!(tables.broken.is_empty(), "broken: {:#?}", tables.broken);
    assert!(tables.unsupported.is_empty(), "{:#?}", tables.unsupported);
    let containers: Vec<String> = tables
        .by_name
        .keys()
        .filter(|k| !k.starts_with("minecraft:blocks/"))
        .map(ToString::to_string)
        .collect();
    assert!(containers.len() > 60, "only {} tables", containers.len());
    let mut stored = 0;
    let mut named = 0;
    for table in &containers {
        for seed in 1..20 {
            for stack in fill_container(data, &tables, table, 27, seed) {
                if stack.component(ids::STORED_ENCHANTMENTS).is_some() {
                    stored += 1;
                }
                if stack.component(ids::ITEM_NAME).is_some() {
                    named += 1;
                }
            }
        }
    }
    // Enchanted books from `enchant_randomly` / `enchant_with_levels`.
    assert!(stored > 0);
    // Explorer maps without a structure search are discarded by their `filtered` check.
    assert_eq!(named, 0);

    // The same seed fills the same slots.
    let a = fill_container(data, &tables, "minecraft:chests/simple_dungeon", 27, 42);
    let b = fill_container(data, &tables, "minecraft:chests/simple_dungeon", 27, 42);
    assert_eq!(a, b);
    let filled = a.iter().filter(|s| !s.is_empty()).count();
    assert!((2..=27).contains(&filled), "{filled}");
    // A pot holds the one stack of its table.
    let pot = fill_container(
        data,
        &tables,
        "minecraft:pots/trial_chambers/corridor",
        1,
        7,
    );
    assert!(!pot.iter().all(ItemStack::is_empty));
}

#[test]
fn loot_fill_splits_stacks_over_free_slots() {
    let game_data: Option<&crate::GameData> = None;
    let pack = Scratch::new("fill");
    pack.write(
        "data/minecraft/loot_table/chests/test.json",
        r#"{"pools": [{"rolls": 1, "entries": [
                {"type": "minecraft:item", "name": "minecraft:cobblestone",
                 "modifier": {"type": "minecraft:set_count", "count": 64}}]}]}"#,
    );
    let tables = LootTables::load(std::slice::from_ref(&pack.0));
    let ctx = LootContext::empty();
    let mut items = vec![ItemStack::EMPTY; 9];
    items[4] = ItemStack::new(items::STONE.0, 1);
    let mut rng = XoroshiroRandom::new(3);
    tables.fill(
        game_data,
        "minecraft:chests/test",
        &ctx,
        &mut rng,
        &mut items,
    );
    // The occupied slot stays; the 64 items spread over several free slots.
    assert_eq!(items[4], ItemStack::new(items::STONE.0, 1));
    let cobble: Vec<i32> = items
        .iter()
        .filter(|s| s.item == items::COBBLESTONE.0)
        .map(|s| s.count)
        .collect();
    assert_eq!(cobble.iter().sum::<i32>(), 64);
    assert!(cobble.len() > 1, "{cobble:?}");
}

#[test]
fn loot_empty_set_drops_nothing() {
    let tables = LootTables::empty();
    assert!(tables.is_empty());
    let d = drops(
        &tables,
        state("minecraft:stone", &[]),
        &ItemStack::EMPTY,
        &[],
        None,
        1,
    );
    assert!(d.is_empty(), "{d:?}");
}

#[test]
fn loot_custom_tables() {
    let pack = Scratch::new("custom");
    // Larger than a stack: split like Vanilla.
    pack.write(
        "data/minecraft/loot_table/blocks/stone.json",
        r#"{"type": "minecraft:block", "pools": [{"rolls": 1, "entries": [
                {"type": "minecraft:item", "name": "minecraft:cobblestone",
                 "modifier": {"type": "minecraft:set_count", "count": 100}}]}]}"#,
    );
    // Weighted choice with a named predicate and an item modifier reference.
    pack.write(
        "data/minecraft/loot_table/blocks/dirt.json",
        r#"{"pools": [{"rolls": {"type": "minecraft:uniform", "min": 2, "max": 2},
                "condition": "test:always",
                "entries": [
                  {"type": "minecraft:item", "name": "minecraft:diamond", "weight": 3,
                   "modifier": "test:three"},
                  {"type": "minecraft:item", "name": "minecraft:emerald", "weight": 0},
                  {"type": "minecraft:empty", "weight": 1}]}]}"#,
    );
    pack.write(
        "data/test/predicate/always.json",
        r#"{"type": "minecraft:inverted", "term": {"type": "minecraft:any_of", "terms": []}}"#,
    );
    pack.write(
        "data/test/item_modifier/three.json",
        r#"[{"type": "minecraft:set_count", "count": 2},
                {"type": "minecraft:set_count", "count": 1, "add": true},
                {"type": "minecraft:limit_count", "limit": {"max": 3}}]"#,
    );
    // A nested table reference and a broken table.
    pack.write(
        "data/minecraft/loot_table/blocks/sand.json",
        r#"{"pools": [{"rolls": 1, "entries": [
                {"type": "minecraft:loot_table", "value": "minecraft:blocks/stone"}]}]}"#,
    );
    pack.write(
        "data/minecraft/loot_table/blocks/gravel.json",
        r#"{"pools": [{"rolls": 1, "entries": [{"type": "minecraft:item"}]}]}"#,
    );
    let tables = LootTables::load(std::slice::from_ref(&pack.0));
    assert_eq!(tables.len(), 3);
    assert_eq!(tables.broken.len(), 1, "{:?}", tables.broken);

    let empty = ItemStack::EMPTY;
    let stone = state("minecraft:stone", &[]);
    assert_eq!(
        summary(&drops(&tables, stone, &empty, &[], None, 1)),
        [("minecraft:cobblestone", 64), ("minecraft:cobblestone", 36)]
    );
    assert_eq!(
        summary(&drops(
            &tables,
            state("minecraft:sand", &[]),
            &empty,
            &[],
            None,
            1
        )),
        [("minecraft:cobblestone", 64), ("minecraft:cobblestone", 36)]
    );
    let got = drops(
        &tables,
        state("minecraft:gravel", &[]),
        &empty,
        &[],
        None,
        1,
    );
    assert!(got.is_empty(), "{got:?}");

    let mut diamonds = 0;
    for seed in 0..200 {
        for s in drops(
            &tables,
            state("minecraft:dirt", &[]),
            &empty,
            &[],
            None,
            seed,
        ) {
            assert_eq!(ItemId(s.item).name(), "minecraft:diamond");
            assert_eq!(s.count, 3);
            diamonds += 1;
        }
    }
    // Two rolls of 3:1 odds: about 300 of 400.
    assert!((250..350).contains(&diamonds), "{diamonds}");

    // A later root overrides an earlier one.
    let other = Scratch::new("override");
    other.write(
        "data/minecraft/loot_table/blocks/stone.json",
        r#"{"pools": [{"rolls": 1, "entries": [
                {"type": "minecraft:item", "name": "minecraft:stone"}]}]}"#,
    );
    let tables = LootTables::load(&[pack.0.clone(), other.0.clone()]);
    assert_eq!(
        summary(&drops(&tables, stone, &empty, &[], None, 1)),
        [("minecraft:stone", 1)]
    );
}

#[test]
fn named_and_inline_predicates_modifiers_and_tables() {
    let game_data: Option<&crate::GameData> = None;
    let data: Option<&crate::GameData> = None;
    let parse = |t: &str| serde_json::from_str::<Value>(t).expect("json");
    let tables = LootTables::from_files(
        Vec::new(),
        vec![(
            "test:never".to_owned(),
            Ok(parse(
                r#"{"type": "minecraft:random_chance", "chance": 0.0}"#,
            )),
        )],
        vec![(
            "test:five".to_owned(),
            Ok(parse(r#"{"type": "minecraft:set_count", "count": 5}"#)),
        )],
    );
    let ctx = LootContext::empty();
    let mut rng = XoroshiroRandom::new(1);
    assert!(tables.has_predicate("test:never"));
    assert_eq!(
        tables.test_predicate(data, Some("test:never"), None, &ctx, &mut rng),
        Ok(false)
    );
    // An inline list is `all_of`; a named reference resolves inside it.
    let inline = parse(
        r#"[{"type": "minecraft:random_chance", "chance": 1.0},
                {"type": "minecraft:inverted", "term": "test:never"}]"#,
    );
    assert_eq!(
        tables.test_predicate(data, None, Some(&inline), &ctx, &mut rng),
        Ok(true)
    );
    assert!(
        tables
            .test_predicate(data, Some("test:unknown"), None, &ctx, &mut rng)
            .is_err()
    );
    let mut stack = ItemStack::new(items::STONE.0, 1);
    tables
        .modify(
            game_data,
            Some("test:five"),
            None,
            &mut stack,
            &ctx,
            &mut rng,
        )
        .expect("modifier");
    assert_eq!(stack.count, 5);
    let inline = parse(r#"[{"type": "minecraft:set_count", "count": 2}]"#);
    tables
        .modify(game_data, None, Some(&inline), &mut stack, &ctx, &mut rng)
        .expect("modifier");
    assert_eq!(stack.count, 2);
    let table = parse(
        r#"{"pools": [{"rolls": 1, "entries": [
                {"type": "minecraft:item", "name": "minecraft:stone",
                 "modifier": "test:five"}]}]}"#,
    );
    let mut out = Vec::new();
    tables
        .roll_inline(game_data, &table, &ctx, &mut rng, &mut out)
        .expect("table");
    assert_eq!(summary(&out), vec![("minecraft:stone", 5)]);
}

/// `set_contents` and `modify_contents` of a bundle fail as Vanilla's `ArithmeticException`
/// once the weight's fraction overflows: the bundle keeps its contents, a table drops nothing.
#[test]
fn bundle_contents_overflow_fails_without_changes() {
    let parse = |t: &str| serde_json::from_str::<Value>(t).expect("json");
    let stones = |sizes: &[(&str, i32)]| {
        sizes
            .iter()
            .map(|(item, n)| {
                format!(
                    r#"{{"type": "minecraft:item", "name": "minecraft:{item}", "modifier": [
                        {{"type": "minecraft:set_components",
                          "components": {{"minecraft:max_stack_size": {n}}}}}]}}"#
                )
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    let set = |sizes: &[(&str, i32)]| {
        parse(&format!(
            r#"{{"type": "minecraft:set_contents", "component": "minecraft:bundle_contents",
                "entries": [{}]}}"#,
            stones(sizes)
        ))
    };
    let tables = LootTables::empty();
    let ctx = LootContext::empty();
    let mut rng = XoroshiroRandom::new(1);
    let mut bundle = ItemStack::new(
        hybrid_data::registry::ITEM
            .id("minecraft:bundle")
            .expect("bundle"),
        1,
    );
    tables
        .modify(
            None,
            None,
            Some(&set(&[
                ("dirt", 61),
                ("stone", 59),
                ("stone", 53),
                ("stone", 47),
                ("stone", 43),
            ])),
            &mut bundle,
            &ctx,
            &mut rng,
        )
        .expect("five fit");
    let before = bundle.clone();
    assert_eq!(
        hybrid_item::bundle::items(&before).map(|i| i.len()),
        Some(5)
    );
    let six = set(&[
        ("stone", 61),
        ("stone", 59),
        ("stone", 53),
        ("stone", 47),
        ("stone", 43),
        ("stone", 41),
    ]);
    assert_eq!(
        tables.modify(None, None, Some(&six), &mut bundle, &ctx, &mut rng),
        Err(CONTENTS_OVERFLOW.to_owned())
    );
    assert_eq!(bundle, before);
    // `modify_contents` rebuilds through the same insert: with a stone of 61 added, a dirt
    // of 41 for the one of 61 overflows.
    let mut stone = ItemStack::new(items::STONE.0, 1);
    tables
        .modify(
            None,
            None,
            Some(&set(&[("stone", 61)])),
            &mut stone,
            &ctx,
            &mut rng,
        )
        .expect("stone");
    let mut items = hybrid_item::bundle::items(&before).expect("bundle");
    items.extend(hybrid_item::bundle::items(&stone).into_iter().flatten());
    hybrid_item::bundle::set_items(&mut bundle, &items);
    let before = bundle.clone();
    let modify = parse(
        r#"{"type": "minecraft:modify_contents", "component": "minecraft:bundle_contents",
            "modifier": {"type": "minecraft:filtered", "item_filter": {"items": "minecraft:dirt"},
                         "on_pass": {"type": "minecraft:set_components",
                                     "components": {"minecraft:max_stack_size": 41}}}}"#,
    );
    assert_eq!(
        tables.modify(None, None, Some(&modify), &mut bundle, &ctx, &mut rng),
        Err(CONTENTS_OVERFLOW.to_owned())
    );
    assert_eq!(bundle, before);
    let table = parse(&format!(
        r#"{{"pools": [{{"rolls": 1, "entries": [{{"type": "minecraft:item",
            "name": "minecraft:bundle", "modifier": [{six}]}}]}}]}}"#
    ));
    let mut out = vec![ItemStack::new(items::STONE.0, 1)];
    assert!(
        tables
            .roll_inline(None, &table, &ctx, &mut rng, &mut out)
            .is_err()
    );
    assert_eq!(summary(&out), vec![("minecraft:stone", 1)]);
}

/// The filter of the enchanted villager trades: `[{}]` is "any enchantment".
#[test]
fn filtered_any_enchantment() {
    let data: Option<&crate::GameData> = None;
    let parse = |t: &str| serde_json::from_str::<Value>(t).expect("json");
    let tables = LootTables::from_files(Vec::new(), Vec::new(), Vec::new());
    let ctx = LootContext::empty();
    let mut rng = XoroshiroRandom::new(1);
    for (key, component) in [
        ("minecraft:enchantments", ids::ENCHANTMENTS),
        ("minecraft:stored_enchantments", ids::STORED_ENCHANTMENTS),
    ] {
        let filter = parse(&format!(
            r#"{{"type": "minecraft:filtered",
                    "item_filter": {{"predicates": {{"{key}": [{{}}]}}}},
                    "on_fail": {{"type": "minecraft:discard"}}}}"#
        ));
        let mut plain = ItemStack::new(items::BOOK.0, 1);
        tables
            .modify(data, None, Some(&filter), &mut plain, &ctx, &mut rng)
            .expect("modifier");
        assert!(plain.is_empty(), "{key}");
        let mut enchanted = ItemStack::new(items::BOOK.0, 1);
        // One entry: enchantment 0, level 1.
        enchanted.set_component(component, Box::new([1, 0, 1]));
        tables
            .modify(data, None, Some(&filter), &mut enchanted, &ctx, &mut rng)
            .expect("modifier");
        assert!(!enchanted.is_empty(), "{key}");
    }
}

/// `set_custom_data` and `set_components` read JSON numbers like the item defaults: an integer
/// beyond `int` stays a `long` (it was a lossy `double` before).
#[test]
fn json_numbers_keep_long_precision() {
    let game_data: Option<&crate::GameData> = None;
    let tables = LootTables::empty();
    let ctx = LootContext::empty();
    let mut rng = XoroshiroRandom::new(1);
    let mut stack = ItemStack::new(items::STONE.0, 1);
    let modifier: Value = serde_json::from_str(
        r#"[{"type": "minecraft:set_custom_data", "tag": {"big": 9007199254740993, "small": 7}},
            {"type": "minecraft:set_components",
             "components": {"minecraft:repair_cost": 3}}]"#,
    )
    .expect("json");
    tables
        .modify(game_data, None, Some(&modifier), &mut stack, &ctx, &mut rng)
        .expect("modifier");
    let id = hybrid_protocol::components_nbt::type_by_name("minecraft:custom_data")
        .expect("custom_data");
    let names = &hybrid_protocol::item::InstalledRegistries;
    let nbt = stack
        .component(id)
        .and_then(|w| hybrid_protocol::components_nbt::to_nbt(id, w, names).ok())
        .expect("custom data");
    let hybrid_nbt::Tag::Compound(c) = nbt else {
        panic!("not a compound: {nbt:?}");
    };
    assert_eq!(
        c.get("big"),
        Some(&hybrid_nbt::Tag::Long(9_007_199_254_740_993))
    );
    // `CompoundTag.CODEC` converts JSON like `JsonOps.convertTo`: the smallest type.
    assert_eq!(c.get("small"), Some(&hybrid_nbt::Tag::Byte(7)));
    assert!(stack.component(ids::REPAIR_COST).is_some());
}

#[test]
fn predicates_that_read_only_scores() {
    let parse = |t: &str| serde_json::from_str::<Value>(t).expect("json");
    let named = |id: &str, json: &str| (id.to_owned(), Ok(parse(json)));
    let tables = LootTables::from_files(
        Vec::new(),
        vec![
            named(
                "test:lowest",
                r#"{"type": "minecraft:entity_scores", "entity": "this", "scores": {"f":
                    {"max": {"type": "minecraft:score", "target": {"type": "minecraft:fixed",
                    "name": "min"}, "score": "f"}}}}"#,
            ),
            named(
                "test:both",
                r#"{"type": "minecraft:all_of", "terms": ["test:lowest",
                    {"type": "minecraft:inverted", "term": "test:lowest"}]}"#,
            ),
            named(
                "test:chance",
                r#"{"type": "minecraft:random_chance", "chance": 0.5}"#,
            ),
            named(
                "test:mixed",
                r#"{"type": "minecraft:any_of", "terms": ["test:lowest", "test:chance"]}"#,
            ),
            named(
                "test:killer",
                r#"{"type": "minecraft:entity_scores", "entity": "attacker", "scores": {"f": 1}}"#,
            ),
            named(
                "test:place",
                r#"{"type": "minecraft:entity_properties", "entity": "this",
                    "predicate": {"distance": {"absolute": {"min": 1.4}}}}"#,
            ),
        ],
        Vec::new(),
    );
    for (id, only) in [
        ("test:lowest", true),
        ("test:both", true),
        ("test:chance", false),
        ("test:mixed", false),
        ("test:killer", false),
        ("test:place", false),
        ("test:unknown", false),
    ] {
        assert_eq!(tables.reads_only_scores(id), only, "{id}");
    }
}

#[test]
fn score_checks_test_like_the_predicate() {
    // Every predicate that [`LootTables::score_checks`] takes gives the same answer through
    // the checks as through the full test, for scores of `this` and of the fixed holders
    // missing, below, at and above the bounds.
    let parse = |t: &str| serde_json::from_str::<Value>(t).expect("json");
    let named = |id: &str, json: &str| (id.to_owned(), Ok(parse(json)));
    let fixed = |name: &str, objective: &str| {
        format!(
            r#"{{"type": "minecraft:score", "target": {{"type": "minecraft:fixed", "name": "{name}"}}, "score": "{objective}"}}"#
        )
    };
    let tables = LootTables::from_files(
        Vec::new(),
        vec![
            named(
                "test:lowest",
                &format!(
                    r#"{{"type": "minecraft:entity_scores", "entity": "this", "scores": {{"f": {{"max": {}}}}}}}"#,
                    fixed("min", "f")
                ),
            ),
            named(
                "test:parent",
                &format!(
                    r#"{{"type": "minecraft:entity_scores", "entity": "this", "scores": {{"i": {}}}}}"#,
                    fixed("cur", "p")
                ),
            ),
            named(
                "test:both",
                &format!(
                    r#"{{"type": "minecraft:entity_scores", "entity": "this", "scores": {{"f": {{"min": -2, "max": {}}}, "i": 3}}}}"#,
                    fixed("min", "f")
                ),
            ),
            named(
                "test:range",
                r#"{"type": "minecraft:entity_scores", "entity": "this", "scores": {"f": {"min": 0, "max": 5}}}"#,
            ),
            named(
                "test:any",
                r#"{"type": "minecraft:entity_scores", "entity": "this", "scores": {"f": {}}}"#,
            ),
            named(
                "test:own",
                r#"{"type": "minecraft:entity_scores", "entity": "this", "scores": {"f": {"max":
                    {"type": "minecraft:score", "target": "this", "score": "i"}}}}"#,
            ),
            named(
                "test:killer",
                r#"{"type": "minecraft:entity_scores", "entity": "attacker", "scores": {"f": 1}}"#,
            ),
        ],
        Vec::new(),
    );
    for id in ["test:own", "test:killer", "test:unknown"] {
        let ctx = LootContext::empty();
        let mut rng = XoroshiroRandom::new(1);
        assert!(
            tables.score_checks(None, id, &ctx, &mut rng).is_none(),
            "{id}"
        );
    }
    let mut ids =
        hybrid_base::slot_map::SlotMap::<hybrid_world::entity::EntityId, ()>::default();
    let this = ids.insert(());
    let values = [None, Some(-3), Some(0), Some(3), Some(7)];
    let mut tested = 0;
    for id in [
        "test:lowest",
        "test:parent",
        "test:both",
        "test:range",
        "test:any",
    ] {
        let mut cases = Vec::new();
        for f in values {
            for i in values {
                for min in values {
                    for cur in values {
                        cases.push((f, i, min, cur));
                    }
                }
            }
        }
        for (f, i, min, cur) in cases {
            let score = |_: hybrid_world::entity::EntityId, objective: &str| match objective {
                "f" => f,
                "i" => i,
                _ => None,
            };
            let named_score = |holder: &str, _: &str| match holder {
                "min" => min,
                "cur" => cur,
                _ => None,
            };
            let ctx = LootContext {
                this_entity: Some(this),
                score: Some(&score),
                named_score: Some(&named_score),
                ..LootContext::empty()
            };
            let mut rng = XoroshiroRandom::new(1);
            let full = tables
                .test_predicate(None, Some(id), None, &ctx, &mut rng)
                .expect("known predicate");
            let checks = tables
                .score_checks(None, id, &ctx, &mut rng)
                .unwrap_or_else(|| panic!("{id}: a score check"));
            assert_eq!(
                checks.test(|o| score(this, o)),
                full,
                "{id} {f:?} {i:?} {min:?} {cur:?}"
            );
            tested += 1;
        }
    }
    assert_eq!(tested, 5 * 625);
}
