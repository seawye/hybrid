//! `chunks.read` and `chunks.write` on a loaded level.

use hybrid_abi::status;
use hybrid_data::block::BlockId;
use hybrid_game::hooks::HookWorld;
use hybrid_plugin_host::api::chunks::{ChunkRead, ChunkWrite, SectionRead, SectionWrite};

use super::{read_loaded, read_sections, write_sections};
use crate::LevelView;
use crate::items::Stacks;
use crate::test_level::flat_level;

/// Reads the bottom section of chunk `x`, `z` through `view`; the states it holds.
fn read_bottom(view: &LevelView<'_>, x: i32, z: i32, load: bool) -> Result<Vec<u32>, i32> {
    let (mut palette, mut indices) = (vec![0u32; 4096], vec![0u16; 4096]);
    let mut read = ChunkRead {
        x,
        z,
        load,
        sections: vec![SectionRead {
            y: -4,
            palette: &mut palette,
            palette_len: 0,
            indices: &mut indices,
            biomes: None,
        }],
        block_entities: Some(Vec::new()),
    };
    read_loaded(view, &mut read)?;
    let len = read.sections[0].palette_len as usize;
    Ok(palette[..len].to_vec())
}

#[test]
fn a_read_only_view_reads_loaded_chunks() {
    let level = flat_level();
    let stacks = Stacks::default();
    let view = LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
    let states = read_bottom(&view, 0, 0, true).expect("the loaded chunk reads with LOAD too");
    let bedrock = u32::from(
        BlockId::by_name("minecraft:bedrock")
            .expect("bedrock")
            .default_state()
            .0,
    );
    assert!(states.contains(&bedrock), "{states:?}");
    assert_eq!(
        read_bottom(&view, 0, 0, false).map(|s| s.len()),
        Ok(states.len())
    );
    // A chunk that is not loaded: loading it is the owner's, without LOAD it is not found.
    assert_eq!(
        read_bottom(&view, 1000, 1000, true),
        Err(status::WRONG_OWNER)
    );
    assert_eq!(
        read_bottom(&view, 1000, 1000, false),
        Err(status::NOT_FOUND)
    );
    // A view without the level reads nothing.
    let none = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
    assert_eq!(read_bottom(&none, 0, 0, false), Err(status::WRONG_OWNER));
}

/// The biomes of a section as `chunks.read` gives them, 64 or 4096.
fn biomes(level: &hybrid_game::level::Level, count: usize) -> Vec<u32> {
    let (mut palette, mut indices) = (vec![0u32; 4096], vec![0u16; 4096]);
    let mut out = vec![0u32; count];
    let mut read = ChunkRead {
        x: 0,
        z: 0,
        load: false,
        sections: vec![SectionRead {
            y: -4,
            palette: &mut palette,
            palette_len: 0,
            indices: &mut indices,
            biomes: Some(&mut out),
        }],
        block_entities: None,
    };
    read_sections(level, hybrid_base::ChunkPos::new(0, 0), &mut read).expect("a loaded chunk");
    out
}

/// A write of one section of chunk 0, 0.
fn write<'a>(section: SectionWrite<'a>, entities: &[&str], replace: bool) -> ChunkWrite<'a> {
    ChunkWrite {
        x: 0,
        z: 0,
        load: false,
        update: false,
        sections: vec![section],
        replace_block_entities: replace,
        block_entities: entities
            .iter()
            .map(|s| hybrid_nbt::snbt::parse_compound(s).expect("snbt"))
            .collect(),
    }
}

#[test]
fn biomes_are_written_and_read_per_block() {
    let mut level = flat_level();
    let old = biomes(&level, 4096);
    let Some(other) = (0..2).find(|b| *b != old[0]) else {
        unreachable!("one of two biomes is another one");
    };
    let at = (5 * 16 + 6) * 16 + 7;
    let mut new = vec![u32::MAX; 4096];
    new[at] = other;
    let section = |biomes| SectionWrite {
        y: -4,
        palette: &[],
        indices: None,
        biomes: Some(biomes),
    };
    assert_eq!(
        write_sections(&mut level, &write(section(&new), &[], false), 2),
        Ok(0)
    );
    let now = biomes(&level, 4096);
    assert!((0..4096).all(|i| now[i] == if i == at { other } else { old[i] }));
    // The cell keeps its first block's biome in the 4³ form; written in it, all 64 blocks change.
    let cells = biomes(&level, 64);
    let cell = (4 + 6 / 4) * 4 + 7 / 4;
    assert_eq!(cells[cell], old[0]);
    let mut new = vec![u32::MAX; 64];
    new[cell] = other;
    assert_eq!(
        write_sections(&mut level, &write(section(&new), &[], false), 2),
        Ok(0)
    );
    let changed = biomes(&level, 4096).iter().filter(|&&b| b == other).count();
    assert_eq!(changed, 64);
}

#[test]
fn block_entity_data_is_merged_or_replaced() {
    let mut level = flat_level();
    let chest = BlockId::by_name("minecraft:chest")
        .expect("chest")
        .default_state();
    let mut indices = vec![0u16; 4096];
    indices[(8 * 16 + 2) * 16 + 1] = 1;
    let palette = [u32::MAX, u32::from(chest.0)];
    let section = SectionWrite {
        y: -4,
        palette: &palette,
        indices: Some(&indices),
        biomes: None,
    };
    let at = hybrid_base::BlockPos::new(1, -56, 2);
    let filled =
        "{x:1,y:-56,z:2,CustomName:\"A\",Items:[{Slot:0b,id:\"minecraft:stone\",count:64}]}";
    assert_eq!(
        write_sections(&mut level, &write(section, &[filled], true), 2),
        Ok(1)
    );
    let names = |level: &hybrid_game::level::Level| {
        let nbt = level.block_entity_nbt(at).expect("a chest");
        let items = match nbt.get("Items") {
            Some(hybrid_nbt::Tag::List(l)) => l.0.len(),
            _ => 0,
        };
        (nbt.get("CustomName").is_some(), items)
    };
    assert_eq!(names(&level), (true, 1));
    let empty = "{x:1,y:-56,z:2}";
    assert_eq!(
        write_sections(&mut level, &write(section, &[empty], false), 2),
        Ok(0)
    );
    assert_eq!(names(&level), (true, 1));
    // Data of another chunk or without a position: nothing is written.
    for bad in ["{x:17,y:-56,z:2}", "{x:1,z:2}", "{x:1,y:4000,z:2}"] {
        assert_eq!(
            write_sections(&mut level, &write(section, &[empty, bad], true), 2),
            Err(status::INVALID_ARGUMENT)
        );
        assert_eq!(names(&level), (true, 1));
    }
    // The id and position in the data never move or change the block entity.
    let other = "{x:1,y:-56,z:2,id:\"minecraft:furnace\"}";
    assert_eq!(
        write_sections(&mut level, &write(section, &[other], true), 2),
        Ok(0)
    );
    assert_eq!(names(&level), (false, 0));
    let around = hybrid_base::Aabb::new(-2.0, -60.0, -2.0, 6.0, -50.0, 6.0);
    assert_eq!(
        hybrid_game::block::count_entities(&level, &around, false),
        0,
        "replaced contents never drop"
    );
}
