//! NBT reading and writing: an entity record as the storage writes it (named, binary), the same
//! as network NBT, and SNBT parsing of an item stack as commands give it.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    reason = "benchmark code builds its inputs by hand; the SEC-07 lints apply to the decoders, not to this"
)]

use microbench::{Bench, bench_group, bench_main, black_box};
use hybrid_nbt::read::{read_named, read_network};
use hybrid_nbt::write::{write_named, write_network};
use hybrid_nbt::{Budget, Compound, Tag, snbt};

const ITEM: &str = r#"{id:"minecraft:diamond_sword",count:1,components:{"minecraft:enchantments":{"minecraft:sharpness":5,"minecraft:unbreaking":3},"minecraft:custom_name":{text:"Blade",color:"aqua",italic:0b},"minecraft:damage":12}}"#;

/// A zombie as an entities chunk stores it, with a full inventory of equipment.
fn entity() -> Compound {
    let snbt = format!(
        r#"{{id:"minecraft:zombie",Pos:[12.5d,64.0d,-3.25d],Motion:[0.0d,-0.0784d,0.0d],Rotation:[90.0f,0.0f],
        FallDistance:0.0d,Fire:-1s,Air:300s,OnGround:1b,Invulnerable:0b,PortalCooldown:0,
        UUID:[I;1,2,3,4],Health:20.0f,HurtTime:0s,DeathTime:0s,AbsorptionAmount:0.0f,
        attributes:[{{id:"minecraft:max_health",base:20.0d}},{{id:"minecraft:movement_speed",base:0.23d}},
        {{id:"minecraft:follow_range",base:35.0d,modifiers:[{{id:"minecraft:random_spawn_bonus",amount:0.04d,operation:"add_multiplied_base"}}]}}],
        equipment:{{mainhand:{ITEM},head:{ITEM},chest:{ITEM},legs:{ITEM},feet:{ITEM}}},
        drop_chances:{{mainhand:0.085f,head:0.085f}},CanPickUpLoot:0b,PersistenceRequired:0b,
        LeftHanded:0b,IsBaby:0b,CanBreakDoors:0b,DrownedConversionTime:-1,InWaterTime:-1,
        Brain:{{memories:{{}}}},Tags:["a","b"]}}"#
    );
    match snbt::parse(&snbt) {
        Ok(Tag::Compound(c)) => c,
        other => panic!("bench data: {other:?}"),
    }
}

fn nbt(c: &mut Bench) {
    let mut group = c.benchmark_group("nbt");
    let entity = entity();
    let mut named = Vec::new();
    write_named("", &entity, &mut named).unwrap();
    let tag = Tag::Compound(entity.clone());
    let mut network = Vec::new();
    write_network(&tag, &mut network).unwrap();
    let mut out = Vec::with_capacity(named.len());
    group.bench_function("write_named_entity", |b| {
        b.iter(|| {
            out.clear();
            write_named("", black_box(&entity), &mut out).unwrap();
            out.len()
        });
    });
    group.bench_function("read_named_entity", |b| {
        b.iter(|| {
            let mut input = black_box(&named[..]);
            read_named(&mut input, &mut Budget::record(named.len())).unwrap()
        });
    });
    group.bench_function("read_network_entity", |b| {
        b.iter(|| {
            let mut input = black_box(&network[..]);
            read_network(&mut input, &mut Budget::network()).unwrap()
        });
    });
    group.bench_function("snbt_parse_item", |b| {
        b.iter(|| snbt::parse(black_box(ITEM)).unwrap());
    });
    group.bench_function("snbt_to_string_entity", |b| {
        b.iter(|| snbt::to_string(black_box(&tag)));
    });
    group.finish();
}

bench_group!(benches, nbt);
bench_main!(benches);
