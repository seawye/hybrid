use hybrid_nbt::{Compound, Tag};

use super::*;

/// The differences of two values, one line per differing path.
fn diff(path: &str, a: &Tag, b: &Tag, out: &mut Vec<String>) {
    match (a, b) {
        (Tag::Compound(a), Tag::Compound(b)) => {
            for (name, value) in a.iter() {
                match b.get(name) {
                    Some(other) => diff(&format!("{path}.{name}"), value, other, out),
                    None => out.push(format!("{path}.{name}: only ours {}", short(value))),
                }
            }
            for (name, value) in b.iter() {
                if a.get(name).is_none() {
                    out.push(format!("{path}.{name}: only Vanilla's {}", short(value)));
                }
            }
        }
        (Tag::List(a), Tag::List(b)) if a.0.len() == b.0.len() => {
            for (i, (a, b)) in a.0.iter().zip(&b.0).enumerate() {
                diff(&format!("{path}[{i}]"), a, b, out);
            }
        }
        _ if tag_eq(a, b) => {}
        _ => out.push(format!("{path}: ours {} Vanilla's {}", short(a), short(b))),
    }
}

fn short(tag: &Tag) -> String {
    let s = hybrid_nbt::snbt::to_string(tag);
    if s.len() > 300 {
        format!("{}…", &s[..s.floor_char_boundary(300)])
    } else {
        s
    }
}

fn snbt(s: &str) -> Compound {
    hybrid_nbt::snbt::parse_compound(s).unwrap()
}

#[track_caller]
fn assert_same(got: &Compound, expected: &str) {
    let expected = snbt(expected);
    let mut out = Vec::new();
    diff(
        "",
        &Tag::Compound(got.clone()),
        &Tag::Compound(expected),
        &mut out,
    );
    assert!(out.is_empty(), "{}", out.join("\n"));
}

/// An item stack of `version` upgraded.
fn item(version: i64, stack: &str) -> Compound {
    let mut c = snbt(stack);
    item::item_fields(&mut c, Ctx::new(version));
    c
}

fn entity(version: i64, data: &str) -> Compound {
    let mut tag = Tag::Compound(snbt(data));
    entity::entity_tree(&mut tag, Ctx::new(version));
    let Tag::Compound(c) = tag else {
        unreachable!()
    };
    c
}

fn block_entity(version: i64, data: &str) -> Compound {
    let mut c = snbt(data);
    block_entity::block_entity(&mut c, Ctx::new(version));
    c
}

#[test]
fn current_records_need_no_fixes() {
    assert!(!is_old(i64::from(DATA_VERSION)));
    assert!(is_old(3955));
    assert!(is_old(0));
}

#[test]
fn legacy_item_tags_become_components() {
    assert_same(
        &item(
            3700,
            r#"{id:"minecraft:diamond_sword",Count:1b,Slot:3b,tag:{Damage:5,RepairCost:0,
                Enchantments:[{id:"minecraft:sweeping",lvl:2s},{id:"minecraft:unbreaking",lvl:0s}],
                display:{Name:'{"text":"A"}',Lore:['"x"','no json']},HideFlags:5,Unbreakable:1b,
                custom:1b}}"#,
        ),
        r#"{id:"minecraft:diamond_sword",count:1,Slot:3b,components:{
            "minecraft:damage":5,
            "minecraft:enchantments":{"minecraft:sweeping_edge":2},
            "minecraft:custom_name":{text:"A"},
            "minecraft:lore":["x"],
            "minecraft:unbreakable":{},
            "minecraft:tooltip_display":{hide_tooltip:0b,
                hidden_components:["minecraft:enchantments","minecraft:unbreakable"]},
            "minecraft:custom_data":{custom:1b}}}"#,
    );
}

#[test]
fn legacy_block_entity_tags_become_components() {
    assert_same(
        &item(
            3600,
            r#"{id:"minecraft:shulker_box",Count:1b,tag:{BlockEntityTag:{Lock:"k",
                Items:[{Slot:5b,id:"minecraft:grass",Count:2b}]}}}"#,
        ),
        r#"{id:"minecraft:shulker_box",count:1,components:{
            "minecraft:lock":{components:{"minecraft:custom_name":'"k"'}},
            "minecraft:container":[{slot:5,item:{id:"minecraft:short_grass",count:2}}]}}"#,
    );
    // An entity tag without id gets the spawn egg's entity.
    assert_same(
        &item(
            3700,
            r#"{id:"minecraft:pig_spawn_egg",Count:1b,tag:{EntityTag:{CustomName:'"P"'}}}"#,
        ),
        r#"{id:"minecraft:pig_spawn_egg",count:1,components:{
            "minecraft:entity_data":{id:"minecraft:pig",CustomName:"P"}}}"#,
    );
}

#[test]
fn item_renames() {
    assert_same(
        &item(3600, r#"{id:"minecraft:grass",Count:2b}"#),
        r#"{id:"minecraft:short_grass",count:2}"#,
    );
    assert_same(
        &item(3700, r#"{id:"minecraft:scute",Count:1b}"#),
        r#"{id:"minecraft:turtle_scute",count:1}"#,
    );
    assert_same(
        &item(4500, r#"{id:"minecraft:chain",count:1}"#),
        r#"{id:"minecraft:iron_chain",count:1}"#,
    );
    assert_same(
        &item(
            5000,
            r#"{id:"minecraft:filled_map",count:1,components:{
                "minecraft:map_decorations":{"+":{type:"minecraft:mansion",x:0d,z:0d,rotation:0f}},
                "minecraft:item_name":{translate:"filled_map.mansion"}}}"#,
        ),
        r#"{id:"minecraft:woodland_mansion_map",count:1,components:{
            "minecraft:map_decorations":{"+":{type:"minecraft:mansion",x:0d,z:0d,rotation:0f}}}}"#,
    );
}

#[test]
fn component_fixes() {
    assert_same(
        &item(
            4000,
            r#"{id:"minecraft:stone",count:1,components:{
                "minecraft:food":{nutrition:4,eat_seconds:2f,using_converts_to:{id:"minecraft:bowl",count:1}},
                "minecraft:custom_model_data":7,
                "minecraft:fire_resistant":{},
                "minecraft:lock":"",
                "minecraft:pot_decorations":["minecraft:brick","minecraft:angler_pottery_sherd"],
                "minecraft:dyed_color":{rgb:5,show_in_tooltip:0b},
                "minecraft:hide_additional_tooltip":{},
                "minecraft:container":[]}}"#,
        ),
        r##"{id:"minecraft:stone",count:1,components:{
            "minecraft:food":{nutrition:4},
            "minecraft:consumable":{consume_seconds:2f,on_consume_effects:[],
                sound:"minecraft:entity.generic.eat"},
            "minecraft:use_remainder":{id:"minecraft:bowl",count:1},
            "minecraft:custom_model_data":{floats:[7f]},
            "minecraft:damage_resistant":{types:"#minecraft:is_fire"},
            "minecraft:pot_decorations":{back:{id:"minecraft:brick"},left:{id:"minecraft:angler_pottery_sherd"},
                right:{id:"minecraft:brick"},front:{id:"minecraft:brick"}},
            "minecraft:dyed_color":5,
            "minecraft:container":[],
            "minecraft:tooltip_display":{hide_tooltip:0b,
                hidden_components:["minecraft:container","minecraft:pot_decorations",
                    "minecraft:dyed_color"]}}}"##,
    );
}

#[test]
fn text_components_become_nbt() {
    assert_same(
        &entity(
            4200,
            r#"{id:"minecraft:pig",CustomName:'{"text":"a","bold":"true","extra":[{"text":"b",
                "clickEvent":{"action":"run_command","value":"/say"},
                "hoverEvent":{"action":"show_text","contents":"t"}}]}'}"#,
        ),
        r#"{id:"minecraft:pig",CustomName:{text:"a",bold:1b,extra:[{text:"b",
            click_event:{action:"run_command",command:"/say"},
            hover_event:{action:"show_text",value:"t"}}]}}"#,
    );
    assert_same(
        &entity(4200, r#"{id:"minecraft:pig",CustomName:"not json"}"#),
        r#"{id:"minecraft:pig",CustomName:"not json"}"#,
    );
}

#[test]
fn boats_split_by_wood() {
    // Vanilla's fix keeps `Type`.
    assert_same(
        &entity(
            3955,
            r#"{id:"minecraft:chest_boat",Type:"birch",Items:[{Slot:0b,id:"minecraft:wheat",count:1}]}"#,
        ),
        r#"{id:"minecraft:birch_chest_boat",Type:"birch",Items:[{Slot:0b,id:"minecraft:wheat",count:1}]}"#,
    );
    assert_same(
        &entity(3955, r#"{id:"minecraft:boat",Type:"bamboo"}"#),
        r#"{id:"minecraft:bamboo_raft",Type:"bamboo"}"#,
    );
    assert_same(
        &entity(3955, r#"{id:"minecraft:boat"}"#),
        r#"{id:"minecraft:oak_boat"}"#,
    );
}

#[test]
fn mob_equipment_and_effects() {
    assert_same(
        &entity(
            3500,
            r#"{id:"minecraft:zombie",ArmorItems:[{},{},{},{id:"minecraft:carved_pumpkin",Count:1b}],
                HandItems:[{id:"minecraft:iron_sword",Count:1b},{}],
                ArmorDropChances:[0.085f,0.085f,0.085f,1f],HandDropChances:[0.5f,0.085f],
                ActiveEffects:[{Id:1,Amplifier:0b,Duration:5}],FallDistance:2f,
                Attributes:[{Name:"minecraft:generic.max_health",Base:20d,Modifiers:[
                    {Name:"Random spawn bonus",Amount:0.1d,Operation:1,UUID:[I;1,2,3,4]}]}]}"#,
        ),
        r#"{id:"minecraft:zombie",
            ArmorItems:[{},{},{},{id:"minecraft:carved_pumpkin",Count:1b}],
            HandItems:[{id:"minecraft:iron_sword",Count:1b},{}],
            equipment:{head:{id:"minecraft:carved_pumpkin",count:1},mainhand:{id:"minecraft:iron_sword",count:1}},
            drop_chances:{head:1f,mainhand:0.5f},
            active_effects:[{id:"minecraft:speed",amplifier:0b,duration:5}],
            fall_distance:2d,
            attributes:[{id:"minecraft:max_health",base:20d,modifiers:[
                {id:"minecraft:random_spawn_bonus",amount:0.1d,operation:"add_multiplied_base"}]}]}"#,
    );
    assert_same(
        &entity(4200, r#"{id:"minecraft:pig",Saddle:1b}"#),
        r#"{id:"minecraft:pig",saddle:{id:"minecraft:saddle",count:1},
            equipment:{saddle:{id:"minecraft:saddle",count:1}},drop_chances:{saddle:2f}}"#,
    );
    assert_same(
        &entity(
            4300,
            r#"{id:"minecraft:potion",Item:{id:"minecraft:lingering_potion",count:1}}"#,
        ),
        r#"{id:"minecraft:lingering_potion",Item:{id:"minecraft:lingering_potion",count:1}}"#,
    );
    assert_same(
        &entity(
            3800,
            r#"{id:"minecraft:villager",Offers:{Recipes:[{buy:{id:"minecraft:emerald",Count:1b},
                buyB:{id:"minecraft:air",Count:0b},sell:{id:"minecraft:grass",Count:1b}}]}}"#,
        ),
        r#"{id:"minecraft:villager",VillagerDataFinalized:1b,Offers:{Recipes:[{
            buy:{id:"minecraft:emerald",count:1},sell:{id:"minecraft:grass",count:1}}]}}"#,
    );
}

#[test]
fn block_entity_fixes() {
    assert_same(
        &block_entity(
            3800,
            r#"{id:"minecraft:banner",Patterns:[{Pattern:"bs",Color:3}]}"#,
        ),
        r#"{id:"minecraft:banner",patterns:[{pattern:"minecraft:stripe_bottom",color:"light_blue"}]}"#,
    );
    assert_same(
        &block_entity(
            4100,
            r#"{id:"minecraft:furnace",BurnTime:100s,CookTime:5s,CookTimeTotal:200s}"#,
        ),
        r#"{id:"minecraft:furnace",lit_time_remaining:100s,lit_total_time:100s,cooking_time_spent:5s,
            cooking_total_time:200s}"#,
    );
    assert_same(
        &block_entity(
            3900,
            r#"{id:"minecraft:jukebox",IsPlaying:1b,TickCount:500L,RecordStartTick:100L}"#,
        ),
        r#"{id:"minecraft:jukebox",ticks_since_song_started:400L}"#,
    );
    assert_same(
        &block_entity(
            4000,
            r#"{id:"minecraft:chest",Lock:"k",Items:[{Slot:0b,id:"minecraft:chain",count:1}]}"#,
        ),
        r#"{id:"minecraft:chest",lock:{components:{"minecraft:custom_name":'"k"'}},
            Items:[{Slot:0b,id:"minecraft:iron_chain",count:1}]}"#,
    );
    assert_same(
        &block_entity(
            4200,
            r#"{id:"minecraft:sign",front_text:{messages:['"a"','""','""','""']}}"#,
        ),
        r#"{id:"minecraft:sign",front_text:{messages:["a","","",""]},allow_op_features:1b}"#,
    );
}

#[test]
fn chunk_fixes() {
    let mut root = snbt(
        r#"{DataVersion:3600,Status:"minecraft:carvers",isLightOn:1b,
            sections:[{Y:0b,BlockLight:[B;1],block_states:{palette:[{Name:"minecraft:grass"},
                {Name:"minecraft:chain",Properties:{axis:"x"}}]}}],
            block_ticks:[{i:"minecraft:grass",x:0,y:0,z:0,t:1,p:0}],
            block_entities:[{id:"minecraft:bed",x:0,y:0,z:0},{id:"minecraft:hopper",x:1,y:0,z:0}]}"#,
    );
    upgrade_chunk(&mut root, "minecraft:overworld");
    let expected = format!(
        r#"{{DataVersion:{DATA_VERSION},status:"minecraft:noise_biomes",
            retrogen:{{statuses_to_rerun:["minecraft:biomes"],target_status:"minecraft:terrain"}},blending_data:{{min_section:-4,max_section:20}},
            sections:[{{Y:0b,block_states:{{palette:[{{id:"minecraft:short_grass"}},
                {{id:"minecraft:iron_chain",properties:{{axis:"x"}}}}]}}}}],
            block_ticks:[{{i:"minecraft:short_grass",x:0,y:0,z:0,t:1,p:0}}],
            block_entities:[{{id:"minecraft:hopper",x:1,y:0,z:0}}]}}"#
    );
    assert_same(&root, &expected);
}

/// 26.4 (5122, 5123): old overworld chunks get fresh blending data, flowing fluid ticks become
/// ticks of their fluid.
#[test]
fn chunk_fixes_26_4() {
    let mut root = snbt(
        r#"{DataVersion:5023,Status:"minecraft:full",
            blending_data:{min_section:-4,max_section:20,heights:[1f]},
            fluid_ticks:[{i:"minecraft:flowing_water",x:0,y:0,z:0,t:1,p:0},
                {i:"lava",x:1,y:0,z:0,t:2,p:0},{i:"flowing_lava",x:2,y:0,z:0,t:3,p:0}],
            UpgradeData:{neighbor_fluid_ticks:[{i:"flowing_water",x:3,y:0,z:0,t:1,p:0}],
                neighbor_block_ticks:[{i:"stone",x:4,y:0,z:0,t:1,p:0}]}}"#,
    );
    let mut nether = root.clone();
    upgrade_chunk(&mut root, "minecraft:overworld");
    let fluids = r#"fluid_ticks:[{i:"minecraft:water",x:0,y:0,z:0,t:1,p:0},
            {i:"minecraft:lava",x:1,y:0,z:0,t:2,p:0},{i:"minecraft:lava",x:2,y:0,z:0,t:3,p:0}],
        UpgradeData:{neighbor_fluid_ticks:[{i:"minecraft:water",x:3,y:0,z:0,t:1,p:0}],
            neighbor_block_ticks:[{i:"minecraft:stone",x:4,y:0,z:0,t:1,p:0}]}"#;
    let retrogen = r#"status:"minecraft:noise_biomes",
        retrogen:{statuses_to_rerun:["minecraft:biomes"],target_status:"minecraft:full"}"#;
    assert_same(
        &root,
        &format!(
            "{{DataVersion:{DATA_VERSION},{retrogen},{fluids},\
             blending_data:{{min_section:-4,max_section:20}}}}"
        ),
    );
    upgrade_chunk(&mut nether, "minecraft:the_nether");
    assert_same(
        &nether,
        &format!("{{DataVersion:{DATA_VERSION},{retrogen},{fluids}}}"),
    );

    // A 1.17 chunk still waiting for its below zero retrogen blends from section 0 up.
    let mut root = snbt(
        r#"{DataVersion:5023,Status:"minecraft:empty",
            below_zero_retrogen:{target_status:"minecraft:full"}}"#,
    );
    upgrade_chunk(&mut root, "minecraft:overworld");
    assert_eq!(
        root.get("blending_data"),
        Some(&Tag::Compound(snbt("{min_section:0,max_section:16}")))
    );
}

/// 26.4.1 (5138): the final heightmaps of 26.4 are dropped (primed again on load), the world
/// generation ones stay.
#[test]
fn chunk_heightmaps_cleared_26_4_1() {
    let mut root = snbt(
        r#"{DataVersion:5136,Status:"minecraft:full",
            Heightmaps:{WORLD_SURFACE:[L;1L],OCEAN_FLOOR:[L;2L],MOTION_BLOCKING:[L;3L],
                MOTION_BLOCKING_NO_LEAVES:[L;4L],WORLD_SURFACE_WG:[L;5L]}}"#,
    );
    upgrade_chunk(&mut root, "minecraft:overworld");
    assert_same(
        &root,
        &format!(
            "{{DataVersion:{DATA_VERSION},Status:\"minecraft:full\",\
             Heightmaps:{{WORLD_SURFACE_WG:[L;5L]}}}}"
        ),
    );
}

/// 26.4 (5125): the default sounds of `equippable` and `consumable` are written out, set
/// sounds stay.
#[test]
fn default_sounds_26_4() {
    assert_same(
        &item(
            5023,
            r#"{id:"minecraft:stone",count:1,components:{
                "minecraft:equippable":{slot:"head",equip_sound:"minecraft:item.armor.equip_gold"},
                "minecraft:consumable":{consume_seconds:1f}}}"#,
        ),
        r#"{id:"minecraft:stone",count:1,components:{
            "minecraft:equippable":{slot:"head",equip_sound:"minecraft:item.armor.equip_gold",
                shearing_sound:"minecraft:item.shears.snip"},
            "minecraft:consumable":{consume_seconds:1f,sound:"minecraft:entity.generic.eat"}}}"#,
    );
    assert_same(
        &block_entity(
            5023,
            r#"{id:"minecraft:chest",x:0,y:0,z:0,components:{"minecraft:equippable":{slot:"head"}},
                Items:[{Slot:0b,id:"minecraft:apple",count:2,components:{
                    "minecraft:consumable":{sound:"minecraft:entity.generic.drink"}}}]}"#,
        ),
        r#"{id:"minecraft:chest",x:0,y:0,z:0,components:{"minecraft:equippable":{slot:"head",
                equip_sound:"minecraft:item.armor.equip_generic",
                shearing_sound:"minecraft:item.shears.snip"}},
            Items:[{Slot:0b,id:"minecraft:apple",count:2,components:{
                "minecraft:consumable":{sound:"minecraft:entity.generic.drink"}}}]}"#,
    );
}

#[test]
fn player_fixes() {
    let mut root = snbt(
        r#"{DataVersion:4000,Inventory:[{Slot:100b,id:"minecraft:iron_boots",count:1},
            {Slot:0b,id:"minecraft:chain",count:1}],SpawnX:1,SpawnY:2,SpawnZ:3,SpawnAngle:90f,
            SpawnDimension:"minecraft:the_nether",FallDistance:1f}"#,
    );
    upgrade_player(&mut root);
    let expected = format!(
        r#"{{DataVersion:{DATA_VERSION},Inventory:[{{Slot:0b,id:"minecraft:iron_chain",count:1}}],
            equipment:{{feet:{{id:"minecraft:iron_boots",count:1}}}},
            respawn:{{pos:[I;1,2,3],yaw:90f,pitch:0f,dimension:"minecraft:the_nether"}},fall_distance:1d}}"#
    );
    assert_same(&root, &expected);
}

/// A 1.16.5 structure template (data packs ship such files): block renames, the cauldron split,
/// the sign text format, a spawner's spawn data and a painting's fields reach the current format.
#[test]
fn old_structure_template_upgrades() {
    let state = |name: &str, properties: Option<Compound>| {
        let mut c = Compound::new().with("Name", name);
        if let Some(p) = properties {
            c.insert("Properties", p);
        }
        Tag::Compound(c)
    };
    let mut template = Compound::new()
        .with("DataVersion", 2586)
        .with(
            "palette",
            list_of(vec![
                state("minecraft:grass_path", None),
                state(
                    "minecraft:cauldron",
                    Some(Compound::new().with("level", "2")),
                ),
                state(
                    "minecraft:cauldron",
                    Some(Compound::new().with("level", "0")),
                ),
                state("minecraft:grass", None),
            ]),
        )
        .with(
            "blocks",
            list_of(vec![
                Tag::Compound(
                    Compound::new().with(
                        "nbt",
                        Compound::new()
                            .with("id", "minecraft:sign")
                            .with("Text1", "{\"text\":\"hi\"}")
                            .with("Color", "red"),
                    ),
                ),
                Tag::Compound(
                    Compound::new().with(
                        "nbt",
                        Compound::new()
                            .with("id", "minecraft:mob_spawner")
                            .with("SpawnData", Compound::new().with("id", "minecraft:zombie")),
                    ),
                ),
            ]),
        )
        .with(
            "entities",
            list_of(vec![Tag::Compound(
                Compound::new().with(
                    "nbt",
                    Compound::new()
                        .with("id", "minecraft:painting")
                        .with("Motive", "minecraft:kebab"),
                ),
            )]),
        );
    upgrade_structure_template(&mut template);
    let palette: Vec<String> = list(&template, "palette")
        .iter()
        .map(|s| {
            let s = s.as_compound().unwrap();
            format!(
                "{} {:?}",
                get_str(s, "id").unwrap(),
                s.get("properties").map(|p| p.as_compound().unwrap().len())
            )
        })
        .collect();
    assert_eq!(
        palette,
        [
            "minecraft:dirt_path None",
            "minecraft:water_cauldron Some(1)",
            "minecraft:cauldron None",
            "minecraft:short_grass None"
        ]
    );
    let blocks = list(&template, "blocks");
    let sign = blocks[0]
        .as_compound()
        .unwrap()
        .get("nbt")
        .unwrap()
        .as_compound()
        .unwrap();
    let front = sign.get("front_text").unwrap().as_compound().unwrap();
    assert_eq!(get_str(front, "color"), Some("red"));
    assert_eq!(list(front, "messages").len(), 4);
    assert!(sign.get("Text1").is_none() && sign.get("_filtered_correct").is_none());
    let spawner = blocks[1]
        .as_compound()
        .unwrap()
        .get("nbt")
        .unwrap()
        .as_compound()
        .unwrap();
    let entity = spawner
        .get("SpawnData")
        .unwrap()
        .as_compound()
        .unwrap()
        .get("entity");
    assert_eq!(
        entity
            .and_then(Tag::as_compound)
            .and_then(|e| get_str(e, "id")),
        Some("minecraft:zombie")
    );
    let painting = list(&template, "entities")[0]
        .as_compound()
        .unwrap()
        .get("nbt")
        .unwrap();
    assert!(painting.as_compound().unwrap().get("variant").is_some());
    assert_eq!(
        template.get("DataVersion").and_then(Tag::as_i64),
        Some(i64::from(DATA_VERSION))
    );
}
