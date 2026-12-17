//! `chunks.read` in the read-only view of events fired while a world ticks (#553).

use hybrid_abi::status;
use hybrid_data::block::BlockId;
use hybrid_game::hooks::HookWorld;
use hybrid_plugin_host::api::chunks::{ChunkRead, SectionRead};

use super::read_loaded;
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
