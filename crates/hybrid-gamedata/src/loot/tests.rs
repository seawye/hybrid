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
