use hybrid_nbt::{Compound, Tag};

use super::{ChunkContext, Room, chunk};
use crate::Ctx;

const OVERWORLD: ChunkContext<'static> = ChunkContext {
    dimension: "minecraft:overworld",
    generator: "minecraft:noise",
    room: crate::pre120::WORLD_ROOM,
};

fn snbt(s: &str) -> Compound {
    hybrid_nbt::snbt::parse_compound(s).unwrap()
}

/// Reads value `i` of `bits` bits from storage packed across longs (before 2527).
fn unaligned(data: &[i64], bits: usize, i: usize) -> u64 {
    let bit = i * bits;
    let word = data[bit / 64].cast_unsigned();
    let next = data.get(bit / 64 + 1).map_or(0, |v| v.cast_unsigned());
    let value = if bit % 64 + bits > 64 {
        word >> (bit % 64) | next << (64 - bit % 64)
    } else {
        word >> (bit % 64)
    };
    value & ((1 << bits) - 1)
}

#[test]
fn bit_storage_align_keeps_values() {
    let bits = 5;
    let mut data = vec![0i64; 4096 * bits / 64];
    for i in 0..4096 {
        let v = (i * 7 + 3) % 31;
        let bit = i * bits;
        data[bit / 64] |= ((v as u64) << (bit % 64)).cast_signed();
        if bit % 64 + bits > 64 {
            data[bit / 64 + 1] |= ((v as u64) >> (64 - bit % 64)).cast_signed();
        }
    }
    let mut level = Compound::new();
    let mut section = Compound::new();
    let palette = (0..20)
        .map(|_| Tag::Compound(Compound::new()))
        .collect::<Vec<_>>();
    section.insert("Palette", hybrid_nbt::List(palette));
    section.insert("BlockStates", data.clone());
    level.insert("Sections", hybrid_nbt::List(vec![Tag::Compound(section)]));
    super::proto::bit_storage_align(&mut level, &mut Room(usize::MAX)).unwrap();
    let Some(Tag::List(sections)) = level.get("Sections") else {
        panic!()
    };
    let Some(Tag::LongArray(aligned)) = sections.0[0].as_compound().unwrap().get("BlockStates")
    else {
        panic!()
    };
    assert_eq!(aligned.len(), 4096usize.div_ceil(12));
    for i in 0..4096 {
        let word = aligned[i / 12].cast_unsigned();
        assert_eq!(word >> (i % 12 * 5) & 31, unaligned(&data, bits, i), "{i}");
    }
}

#[test]
fn full_chunk_of_1_17_gets_height_and_blending() {
    let mut biomes = String::new();
    for i in 0..1024 {
        biomes.push_str(if i % 2 == 0 { "1," } else { "4," });
    }
    let mut root = snbt(&format!(
        "{{DataVersion: 2730, Level: {{xPos: 2, zPos: -1, Status: \"full\", isLightOn: 1b, \
         Biomes: [I; {biomes}], LiquidTicks: [], TileTicks: [{{i: \"minecraft:stone\", x: 48, \
         y: 5, z: -16, t: 0, p: 0}}], PostProcessing: [[], [], [], [], [], [], [], [], [], [], \
         [], [], [], [], [], []], CarvingMasks: {{AIR: [B; 1b, 0b, 0b, 0b, 0b, 0b, 0b, 0b, \
         2b]}}, Heightmaps: {{MOTION_BLOCKING: [L; 65L]}}, Structures: {{References: \
         {{Mineshaft: [L; 5L], Village: [L;]}}, Starts: {{Mineshaft: {{id: \"Mineshaft\"}}, \
         Igloo: {{id: \"INVALID\"}}}}}}, Sections: [{{Y: 0b, Palette: [{{Name: \
         \"minecraft:bedrock\"}}], BlockStates: [L; 0L], SkyLight: [B; 1b]}}]}}}}"
    ));
    chunk(&mut root, OVERWORLD, Ctx::new(2730)).unwrap();
    let sections = match root.get("sections") {
        Some(Tag::List(s)) => &s.0,
        _ => panic!("{root:?}"),
    };
    assert_eq!(sections.len(), 24);
    let first = sections[0].as_compound().unwrap();
    assert_eq!(
        first.get("block_states"),
        Some(&Tag::Compound(snbt(
            "{palette: [{Name: \"minecraft:bedrock\"}]}"
        )))
    );
    assert_eq!(first.get("SkyLight"), None);
    let padded = sections[1].as_compound().unwrap();
    assert_eq!(padded.get("Y"), Some(&Tag::Int(-4)));
    assert_eq!(
        padded.get("biomes"),
        Some(&Tag::Compound(snbt(
            "{palette: [\"minecraft:plains\", \"minecraft:forest\"], data: [L; -6148914691236517206L]}"
        )))
    );
    assert_eq!(
        root.get("Status"),
        Some(&Tag::String("minecraft:empty".into()))
    );
    assert_eq!(
        root.get("below_zero_retrogen"),
        Some(&Tag::Compound(snbt(
            "{target_status: \"minecraft:spawn\", missing_bedrock: [L;]}"
        )))
    );
    assert_eq!(
        root.get("blending_data"),
        Some(&Tag::Compound(snbt("{old_noise: 1b}")))
    );
    assert_eq!(root.get("isLightOn"), None);
    assert_eq!(
        root.get("Heightmaps"),
        Some(&Tag::Compound(snbt("{MOTION_BLOCKING: [L; 129L]}")))
    );
    let Some(Tag::Compound(masks)) = root.get("CarvingMasks") else {
        panic!()
    };
    let Some(Tag::LongArray(air)) = masks.get("AIR") else {
        panic!()
    };
    assert_eq!((air.len(), air[256], air[257]), (1536, 1, 2));
    assert!(crate::tag_eq(
        root.get("structures").unwrap(),
        &Tag::Compound(snbt(
            "{References: {\"minecraft:mineshaft\": [L; 5L]}, starts: {\"minecraft:mineshaft\": {id: \"minecraft:mineshaft\"}}}"
        ))
    ));
    assert_eq!(
        root.get("UpgradeData"),
        Some(&Tag::Compound(snbt(
            "{neighbor_block_ticks: [{i: \"minecraft:stone\", x: 48, y: 5, z: -16, t: 0, p: 0}]}"
        )))
    );
    let Some(Tag::List(ticks)) = root.get("ToBeTicked") else {
        panic!()
    };
    assert_eq!(ticks.0.len(), 8);
}
