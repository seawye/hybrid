use super::*;

/// Chunks written by Vanilla 26.4: a full chunk with block entities and ticks, a full chunk
/// with an all-zero block light array (a 26.3 chunk upgraded by Vanilla) and a proto chunk
/// (`terrain`) with noise biomes. They are read as data of the current version: the only
/// later fix (26.4.1) drops their already primed heightmaps.
const GOLDEN: [((i32, i32), &[u8]); 3] = [
    (
        (-32, -24),
        include_bytes!("../../tests/data/chunk.-32.-24.zlib"),
    ),
    (
        (-30, -26),
        include_bytes!("../../tests/data/chunk.-30.-26.zlib"),
    ),
    (
        (-34, -29),
        include_bytes!("../../tests/data/chunk.-34.-29.zlib"),
    ),
];

/// Chunks written by Vanilla 26.3 (4³ biomes): a full chunk with block entities and ticks, a
/// full chunk with an all-zero block light array, and a proto chunk (`terrain`).
const GOLDEN_26_3: [((i32, i32), &[u8]); 3] = [
    (
        (-22, -32),
        include_bytes!("../../tests/data/26.3/chunk.-22.-32.zlib"),
    ),
    (
        (-30, -26),
        include_bytes!("../../tests/data/26.3/chunk.-30.-26.zlib"),
    ),
    (
        (-31, -84),
        include_bytes!("../../tests/data/26.3/chunk.-31.-84.zlib"),
    ),
];

pub(crate) fn golden() -> Vec<(ChunkPos, Vec<u8>, Compound)> {
    decode_golden(&GOLDEN)
        .into_iter()
        .map(|(pos, _, mut root)| {
            root.insert("DataVersion", hybrid_data::version::DATA_VERSION);
            let mut bytes = Vec::new();
            hybrid_nbt::write::write_named("", &root, &mut bytes).unwrap();
            (pos, bytes, root)
        })
        .collect()
}

pub(crate) fn golden_26_3() -> Vec<(ChunkPos, Vec<u8>, Compound)> {
    decode_golden(&GOLDEN_26_3)
}

fn decode_golden(chunks: &[((i32, i32), &[u8])]) -> Vec<(ChunkPos, Vec<u8>, Compound)> {
    chunks
        .iter()
        .map(|&((x, z), data)| {
            let bytes = crate::Compression::Deflate.decompress(data).unwrap();
            let root =
                hybrid_nbt::read::read_named(&mut bytes.as_slice(), &mut Budget::file()).unwrap();
            (ChunkPos::new(x, z), bytes, root)
        })
        .collect()
}

/// An overworld codec knowing every biome of the golden chunks.
pub(crate) fn codec(chunks: &[(ChunkPos, Vec<u8>, Compound)]) -> Codec {
    hybrid_chunk::facts::install_vanilla(&[], &[], 65);
    let mut biomes = vec!["minecraft:plains".to_owned()];
    for (_, _, root) in chunks {
        let Some(Tag::List(sections)) = root.get("sections") else {
            continue;
        };
        let palettes = sections
            .0
            .iter()
            .filter_map(Tag::as_compound)
            .flat_map(|s| [s.get("biomes"), s.get("noise_biomes")])
            .filter_map(|b| b.and_then(Tag::as_compound)?.get("palette"));
        for palette in palettes {
            let Tag::List(palette) = palette else {
                continue;
            };
            for name in palette.0.iter().filter_map(Tag::as_str) {
                if !biomes.iter().any(|b| b == name) {
                    biomes.push(name.to_owned());
                }
            }
        }
    }
    Codec::new(&WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: std::path::PathBuf::new(),
        min_y: -64,
        height: 384,
        seed: 0,
        has_sky_light: true,
        biomes: biomes.into(),
        default_biome: 0,
        air: hybrid_data::block::BlockState::AIR.0,
    })
}

/// The tag with every compound's entries sorted by name (Vanilla writes them in hash order).
fn sorted(tag: &Tag) -> Tag {
    match tag {
        Tag::Compound(c) => Tag::Compound(sorted_compound(c)),
        Tag::List(list) => Tag::List(List(list.0.iter().map(sorted).collect())),
        other => other.clone(),
    }
}

fn sorted_compound(c: &Compound) -> Compound {
    let mut entries: Vec<(&str, &Tag)> = c.iter().collect();
    entries.sort_by_key(|(name, _)| *name);
    let mut out = Compound::new();
    for (name, tag) in entries {
        out.insert(name, sorted(tag));
    }
    out
}

/// Paths where two tags differ, with both values shortened.
pub(crate) fn diff(a: &Tag, b: &Tag, path: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Tag::Compound(a), Tag::Compound(b)) => {
            for (name, tag) in a.iter() {
                match b.get(name) {
                    Some(other) => diff(tag, other, &format!("{path}.{name}"), out),
                    None => out.push(format!("{path}.{name}: only written")),
                }
            }
            for (name, _) in b.iter().filter(|(name, _)| a.get(name).is_none()) {
                out.push(format!("{path}.{name}: only in Vanilla's file"));
            }
        }
        (Tag::List(a), Tag::List(b)) if a.0.len() == b.0.len() => {
            for (i, (a, b)) in a.0.iter().zip(&b.0).enumerate() {
                diff(a, b, &format!("{path}[{i}]"), out);
            }
        }
        (a, b) if a != b => {
            let short = |t: &Tag| format!("{t:?}").chars().take(120).collect::<String>();
            out.push(format!(
                "{path}: written {} / Vanilla {}",
                short(a),
                short(b)
            ));
        }
        _ => {}
    }
}

pub(crate) fn without(c: &Compound, names: &[&str]) -> Compound {
    let mut c = sorted_compound(c);
    for name in names {
        c.remove(name);
    }
    c
}

/// Vanilla's chunks decode and encode back to the same NBT: blocks, biomes, light (also an
/// all-zero block light array), stored heightmaps, block entities, ticks and every tag that
/// is not decoded. Proto chunks keep only the heightmaps of a live chunk.
#[test]
fn vanilla_chunks_encode_back_the_same() {
    let chunks = golden();
    let codec = codec(&chunks);
    for (pos, bytes, root) in &chunks {
        let chunk = codec.read_bytes(*pos, bytes).unwrap().value;
        let full = chunk.status == ChunkStatus::Full;
        if full {
            // Heightmaps are taken from the file: priming with the test's empty block facts
            // would give other heights.
            let mut primed = chunk.chunk.clone();
            primed.prime_heightmaps();
            assert_ne!(primed.heightmaps(), chunk.chunk.heightmaps());
        }
        let ignored: &[&str] = if full {
            &["DataVersion"]
        } else {
            &["DataVersion", "Heightmaps"]
        };
        let written = codec.write(&chunk).unwrap();
        let mut diffs = Vec::new();
        diff(
            &Tag::Compound(without(&written, ignored)),
            &Tag::Compound(without(root, ignored)),
            "",
            &mut diffs,
        );
        assert!(diffs.is_empty(), "{pos:?}: {diffs:#?}");
    }
    let zero_light = codec.read_bytes(chunks[1].0, &chunks[1].1).unwrap().value;
    assert!(
        zero_light
            .chunk
            .light()
            .block()
            .iter()
            .any(|layer| matches!(layer, LightNibbles::Data(data) if data.iter().all(|&b| b == 0)))
    );
}

/// 26.3 chunks keep their 4³ biomes as noise biomes and stay marked for the biome retrogen
/// (`status: noise_biomes`, the `biomes` step to rerun) until the world has zoomed them, also
/// after a save and load in between.
#[test]
fn chunks_of_26_3_keep_noise_biomes_until_zoomed() {
    let chunks = golden_26_3();
    let codec = codec(&chunks);
    for (pos, bytes, root) in &chunks {
        let chunk = codec.read_bytes(*pos, bytes).unwrap().value;
        assert!(chunk.biome_retrogen, "{pos:?}");
        let written = codec.write(&chunk).unwrap();
        assert_eq!(
            written.get("status").and_then(Tag::as_str),
            Some("minecraft:noise_biomes")
        );
        let old = root.get("Status").and_then(Tag::as_str);
        let retrogen = written.get("retrogen").and_then(Tag::as_compound).unwrap();
        assert_eq!(retrogen.get("target_status").and_then(Tag::as_str), old);
        let sections = |root: &Compound, name: &str| -> Vec<Tag> {
            let Some(Tag::List(sections)) = root.get("sections") else {
                return Vec::new();
            };
            let found = sections.0.iter().filter_map(Tag::as_compound);
            found.filter_map(|s| s.get(name).map(sorted)).collect()
        };
        assert_eq!(sections(&written, "noise_biomes"), sections(root, "biomes"));
        let again = codec.read(*pos, &written).unwrap();
        assert!(again.biome_retrogen && again.status == chunk.status);
        assert_eq!(codec.write(&again).unwrap(), written);
    }
}

/// The biome retrogen of a chunk reads a neighbour's noise biomes also once that neighbour
/// was zoomed itself or became full: Vanilla zooms every such chunk before a neighbour can be
/// full, so it never reads their biomes per block instead.
#[test]
fn biome_retrogen_reads_noise_biomes_of_zoomed_neighbours() {
    use hybrid_chunk::biome_zoom::{obfuscate_seed, retrogen};
    let chunks = golden_26_3();
    let codec = codec(&chunks);
    let (pos, bytes, _) = &chunks[0];
    let center = codec.read_bytes(*pos, bytes).unwrap().value;
    let mut waiting = codec.read_bytes(chunks[1].0, &chunks[1].1).unwrap().value;
    waiting.pos = ChunkPos::new(pos.x, pos.z + 1);
    let seed = obfuscate_seed(372);
    let zoom = |neighbour: &ProtoChunk| {
        let mut chunk = center.clone();
        retrogen(&mut chunk, seed, |at| {
            (at == neighbour.pos).then_some(neighbour)
        });
        let sections = chunk.chunk.biome_sections().to_vec();
        let biomes = sections
            .iter()
            .flat_map(|s| (0..4096).map(move |i| s.biomes().get(i)));
        biomes.collect::<Vec<_>>()
    };
    let expected = zoom(&waiting);
    let mut zoomed = waiting.clone();
    retrogen(&mut zoomed, seed, |_| None);
    assert!(zoom(&zoomed) == expected, "a zoomed neighbour");
    let mut full = zoomed;
    full.retrogen_noise_biomes = full.noise_biomes.take();
    assert!(zoom(&full) == expected, "a full neighbour");
}

/// Tags inside a section that are not decoded are kept, and a decoded chunk encodes the
/// same after another round trip.
#[test]
fn unknown_section_tags_survive_round_trips() {
    let chunks = golden();
    let codec = codec(&chunks);
    let (pos, _, root) = &chunks[0];
    let mut root = root.clone();
    let Some(Tag::List(sections)) = root.remove("sections") else {
        panic!("no sections");
    };
    let mut sections = sections.0;
    let Some(Tag::Compound(section)) = sections.get_mut(3) else {
        panic!("no section 3");
    };
    let y = section.get("Y").cloned();
    section.insert("plugin:data", Compound::new().with("level", 7));
    root.insert("sections", List(sections));
    let once = codec.write(&codec.read(*pos, &root).unwrap()).unwrap();
    let twice = codec.write(&codec.read(*pos, &once).unwrap()).unwrap();
    assert_eq!(once, twice);
    assert!(once.get(SECTION_TAGS).is_none());
    let Some(Tag::List(sections)) = once.get("sections") else {
        panic!("no sections written");
    };
    let section = sections
        .0
        .iter()
        .filter_map(Tag::as_compound)
        .find(|s| s.get("Y") == y.as_ref())
        .unwrap();
    assert_eq!(
        section.get("plugin:data"),
        Some(&Tag::Compound(Compound::new().with("level", 7)))
    );
    assert!(section.get("block_states").is_some());
}

/// Paper's Starlight marks of a chunk and its sections are not written back (#461): Paper
/// rejects a chunk's light when they no longer match it.
#[test]
fn starlight_marks_are_dropped() {
    let chunks = golden();
    let codec = codec(&chunks);
    let (pos, _, root) = &chunks[0];
    let mut root = root.clone();
    root.insert("starlight.light_version", 10);
    let Some(Tag::List(sections)) = root.remove("sections") else {
        panic!("no sections");
    };
    let mut sections = sections.0;
    for section in &mut sections {
        if let Tag::Compound(section) = section {
            section.insert("starlight.skylight_state", 2);
            section.insert("starlight.blocklight_state", 2);
        }
    }
    root.insert("sections", List(sections));
    let written = codec.write(&codec.read(*pos, &root).unwrap()).unwrap();
    assert!(written.get("starlight.light_version").is_none());
    let Some(Tag::List(sections)) = written.get("sections") else {
        panic!("no sections written");
    };
    for section in sections.0.iter().filter_map(Tag::as_compound) {
        assert!(
            section
                .iter()
                .all(|(key, _)| !key.starts_with("starlight."))
        );
    }
}

/// A stored heightmap of the wrong size or with heights above the chunk is primed instead.
#[test]
fn invalid_heightmaps_are_primed() {
    let chunks = golden();
    let codec = codec(&chunks);
    let (pos, _, root) = &chunks[0];
    let mut root = root.clone();
    let mut heightmaps = root
        .remove("Heightmaps")
        .and_then(|t| t.as_compound().cloned())
        .unwrap();
    heightmaps.insert("MOTION_BLOCKING", vec![0i64; 3]);
    heightmaps.insert("WORLD_SURFACE", vec![-1i64; 37]);
    root.insert("Heightmaps", heightmaps);
    let chunk = codec.read(*pos, &root).unwrap().chunk;
    let mut primed = chunk.clone();
    primed.prime_heightmaps();
    for kind in [HeightmapKind::MotionBlocking, HeightmapKind::WorldSurface] {
        assert_eq!(chunk.heightmaps().get(kind), primed.heightmaps().get(kind));
    }
    assert_ne!(
        chunk.heightmaps().get(HeightmapKind::OceanFloor),
        primed.heightmaps().get(HeightmapKind::OceanFloor)
    );
}

/// Every POI record of a real 26.x world (`HYBRID_TEST_WORLD`, a copy that is only
/// read) comes back the same through [`read_poi`] and [`write_poi`].
#[test]
fn real_world_poi_round_trip() {
    let Some(world) = std::env::var_os("HYBRID_TEST_WORLD").map(std::path::PathBuf::from) else {
        return;
    };
    let mut count = 0;
    for dimension in ["overworld", "the_nether", "the_end"] {
        let dir = world
            .join("dimensions/minecraft")
            .join(dimension)
            .join("poi");
        let Ok(files) = hybrid_platform::fs::read_dir(&dir) else {
            continue;
        };
        for file in files {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let parts: Vec<&str> = name.split('.').collect();
            let (rx, rz): (i32, i32) = (parts[1].parse().unwrap(), parts[2].parse().unwrap());
            let region = crate::region::RegionFile::open(&path, false)
                .unwrap()
                .unwrap();
            for i in 0..1024 {
                let pos = ChunkPos::new(rx * 32 + i % 32, rz * 32 + i / 32);
                let Some(record) = region.read_record(pos).unwrap() else {
                    continue;
                };
                let compression = crate::Compression::from_id(record[0]).unwrap();
                let nbt = compression.decompress(&record[1..]).unwrap();
                let mut original = crate::read_root(pos, &nbt).unwrap();
                let bytes = read_poi(pos, original.clone()).unwrap().value;
                let mut again = write_poi(pos, &bytes).unwrap();
                original.remove("DataVersion");
                again.remove("DataVersion");
                assert_eq!(again, original, "{} {pos:?}", path.display());
                count += 1;
            }
        }
    }
    assert!(count > 0, "no POI records in the test world");
}

/// The status read without decoding a chunk is the one decoding gives, for finished and started
/// chunks of this version and an older one. A chunk upgraded but not finished yet, as this
/// server saves it, is only at `noise_biomes`.
#[test]
fn stored_status_is_the_decoded_status() {
    use hybrid_chunk::store::{ChunkCodec as _, RecordMeta};
    let (current, old) = (golden(), golden_26_3());
    let all: Vec<_> = current.iter().chain(&old).cloned().collect();
    let nbt_codec = codec(&all);
    let anvil = crate::AnvilCodec::new(nbt_codec.info(), crate::Compression::None);
    let status = |pos: ChunkPos, root: &Compound| {
        let mut record = vec![crate::Compression::None.id()];
        hybrid_nbt::write::write_named("", root, &mut record).unwrap();
        let meta = RecordMeta::default();
        let decoded = anvil.decode(pos, &meta, &record).unwrap();
        let status = anvil.stored_status(pos, &meta, &record).unwrap();
        assert_eq!(status, decoded.stored_status(), "{pos:?}");
        let direct = stored_status(&record[1..]);
        assert!(direct.is_none_or(|direct| direct == status), "{pos:?}");
        (status, decoded, direct.is_some())
    };
    for (pos, _, root) in &current {
        for stored in ChunkStatus::ALL {
            let mut root = root.clone();
            root.insert("status", stored.name());
            let (status, _, direct) = status(*pos, &root);
            assert_eq!((status, direct), (stored, true), "{pos:?}");
        }
        for name in ["minecraft:surface", "minecraft:carvers"] {
            let mut root = root.clone();
            root.insert("status", name);
            assert_eq!(status(*pos, &root).0, ChunkStatus::Biomes);
        }
    }
    for (pos, _, root) in &old {
        let (stored, decoded, direct) = status(*pos, root);
        assert_eq!(stored, decoded.value.status);
        assert_eq!(direct, stored == ChunkStatus::Full, "{pos:?}");
        let upgraded = nbt_codec.write(&decoded.value).unwrap();
        assert_eq!(status(*pos, &upgraded).0, ChunkStatus::Biomes);
    }
    // Records of a version that cannot be loaded fail like they do on load.
    for version in [OLDEST_DATA_VERSION - 1, DATA_VERSION + 1] {
        let mut root = current[0].2.clone();
        root.insert("DataVersion", version);
        let mut record = vec![crate::Compression::None.id()];
        hybrid_nbt::write::write_named("", &root, &mut record).unwrap();
        let meta = RecordMeta::default();
        let error = anvil
            .stored_status(current[0].0, &meta, &record)
            .unwrap_err();
        let load = anvil.decode(current[0].0, &meta, &record).unwrap_err();
        assert_eq!(error.to_string(), load.to_string());
    }
}
