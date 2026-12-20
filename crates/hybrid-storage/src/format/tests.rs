#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "test data: small values built for the test"
)]

use super::*;
use crate::chunk_nbt::tests::{codec, diff, golden, without};
use crate::region::RegionFile;
use hybrid_nbt::{Budget, Tag};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hybrid-format-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn region_path(dir: &Path, folder: &str, pos: ChunkPos, ext: &str) -> PathBuf {
    let (x, z) = pos.region();
    dir.join(folder).join(format!("r.{x}.{z}.{ext}"))
}

/// An Anvil world with Vanilla's golden chunks and an entity record per chunk.
fn anvil_world(level: &Path) -> (WorldInfo, Vec<(ChunkPos, Vec<u8>, hybrid_nbt::Compound)>) {
    let chunks = golden();
    let mut info = codec(&chunks).info().clone();
    info.dir = level.to_path_buf();
    for (pos, bytes, _) in &chunks {
        for folder in ["region", "entities"] {
            let path = region_path(level, folder, *pos, "mca");
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut file = RegionFile::open(&path, true).unwrap().unwrap();
            file.write(
                *pos,
                Compression::Deflate,
                &Compression::Deflate.compress(bytes).unwrap(),
            )
            .unwrap();
        }
    }
    fs::write(level.join("level.dat"), b"level").unwrap();
    (info, chunks)
}

fn settings(backup: Option<PathBuf>) -> ConvertSettings {
    ConvertSettings {
        threads: 2,
        anvil_compression: Compression::Deflate,
        level: 3,
        backup,
        light: None,
    }
}

/// Reads a chunk of an Anvil world and compares it with Vanilla's original.
fn assert_same_as_vanilla(
    dir: &Path,
    chunks: &[(ChunkPos, Vec<u8>, hybrid_nbt::Compound)],
    info: &WorldInfo,
) {
    let anvil = crate::Codec::new(info);
    for (pos, bytes, root) in chunks {
        let mut file = RegionFile::open(&region_path(dir, "region", *pos, "mca"), false)
            .unwrap()
            .unwrap();
        let (compression, data) = file.read(*pos).unwrap().unwrap();
        let nbt = compression.decompress(&data).unwrap();
        let read =
            hybrid_nbt::read::read_named(&mut nbt.as_slice(), &mut Budget::file()).unwrap();
        let full = anvil.read(*pos, &read).unwrap().status == ChunkStatus::Full;
        let ignored: &[&str] = if full {
            &["DataVersion"]
        } else {
            &["DataVersion", "Heightmaps"]
        };
        let mut diffs = Vec::new();
        diff(
            &Tag::Compound(without(&read, ignored)),
            &Tag::Compound(without(root, ignored)),
            "",
            &mut diffs,
        );
        assert!(diffs.is_empty(), "{pos:?}: {diffs:#?}");
        let (compression, data) =
            RegionFile::open(&region_path(dir, "entities", *pos, "mca"), false)
                .unwrap()
                .unwrap()
                .read(*pos)
                .unwrap()
                .unwrap();
        assert_eq!(
            &compression.decompress(&data).unwrap(),
            bytes,
            "entities {pos:?}"
        );
    }
}

/// Anvil → own format → Anvil and an export give Vanilla's chunks and entities back; the
/// originals are moved into the backup folder only after the new files were verified.
#[test]
fn convert_and_export_keep_every_chunk() {
    let server = temp("round-trip");
    let level = server.join("world");
    let (info, chunks) = anvil_world(&level);
    let dims = [level.clone()];
    assert_eq!(detect(&level, &dims).unwrap(), Some(WorldFormat::Anvil));

    let backup = server.join("backup");
    let stats = convert_world(
        &server,
        &level,
        std::slice::from_ref(&info),
        WorldFormat::Hybrid,
        &settings(Some(backup.clone())),
    )
    .unwrap();
    assert_eq!((stats.chunks, stats.records), (3, 3));
    assert_eq!(detect(&level, &dims).unwrap(), Some(WorldFormat::Hybrid));
    assert_eq!(count_files(&level, WorldFormat::Anvil), 0);
    assert_eq!(count_files(&backup.join("world"), WorldFormat::Anvil), 4);
    // A deleted `hybrid/` folder does not turn the world into a new Anvil world (#713).
    fs::remove_dir_all(level.join("hybrid")).unwrap();
    assert_eq!(detect(&level, &dims).unwrap(), Some(WorldFormat::Hybrid));
    assert!(marker_path(&level).exists());
    assert!(
        level
            .join("hybrid")
            .join(format!("ids-{DATA_VERSION}.txt.zst"))
            .exists()
    );

    let export = server.join("export");
    export_world(
        &server,
        std::slice::from_ref(&level),
        std::slice::from_ref(&info),
        &export,
        WorldFormat::Anvil,
        &settings(None),
    )
    .unwrap();
    assert!(export.join("world/level.dat").exists());
    assert!(!marker_path(&export.join("world")).exists());
    assert_eq!(
        count_files(&export.join("world"), WorldFormat::Hybrid),
        0
    );
    assert_same_as_vanilla(&export.join("world"), &chunks, &info);

    convert_world(
        &server,
        &level,
        std::slice::from_ref(&info),
        WorldFormat::Anvil,
        &settings(None),
    )
    .unwrap();
    assert_eq!(detect(&level, &dims).unwrap(), Some(WorldFormat::Anvil));
    assert_eq!(count_files(&level, WorldFormat::Hybrid), 0);
    assert_same_as_vanilla(&level, &chunks, &info);
    assert!(!journal_path(&level).exists());

    // To a copy: Anvil → own format copy → Anvil copy, the world itself untouched.
    let own = server.join("own");
    export_world(
        &server,
        std::slice::from_ref(&level),
        std::slice::from_ref(&info),
        &own,
        WorldFormat::Hybrid,
        &settings(None),
    )
    .unwrap();
    let own_level = own.join("world");
    assert_eq!(
        detect(&own_level, std::slice::from_ref(&own_level)).unwrap(),
        Some(WorldFormat::Hybrid)
    );
    assert_eq!(count_files(&own_level, WorldFormat::Anvil), 0);
    assert!(own_level.join("level.dat").exists());
    let mut own_info = info.clone();
    own_info.dir = own_level.clone();
    let back = server.join("back");
    export_world(
        &own,
        std::slice::from_ref(&own_level),
        std::slice::from_ref(&own_info),
        &back,
        WorldFormat::Anvil,
        &settings(None),
    )
    .unwrap();
    assert_same_as_vanilla(&back.join("world"), &chunks, &info);
    assert_same_as_vanilla(&level, &chunks, &info);
    fs::remove_dir_all(server).unwrap();
}

/// Every record of the Anvil files in `folder` (decompressed), by chunk.
fn anvil_records(folder: &Path) -> std::collections::BTreeMap<(i32, i32), Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    for (path, region) in region_files(folder, WorldFormat::Anvil).unwrap() {
        let mut file = RegionFile::open(&path, false).unwrap().unwrap();
        for slot in 0..1024 {
            let pos = pos_of(region, slot);
            if let Some((compression, data)) = file.read(pos).unwrap() {
                out.insert((pos.x, pos.z), compression.decompress(&data).unwrap());
            }
        }
    }
    out
}

/// The files of a folder that are not region files, by path below it.
fn other_files(dir: &Path, below: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "hybrid" {
                other_files(&path, below, out);
            }
        } else if !(name.ends_with(".mca") || name.ends_with(".vwr") || name == "session.lock") {
            let relative = path.strip_prefix(below).unwrap().to_path_buf();
            out.push((relative, fs::read(&path).unwrap()));
        }
    }
    out.sort();
}

/// A real Paper world (`HYBRID_TEST_WORLD`, a copy; it is only read): Anvil → own
/// format copy → Anvil copy gives every entity and POI record back byte for byte, every
/// chunk with the same decoded content and every tag the codec does not decode unchanged,
/// and every other file (`level.dat`, players, saved data, data packs) unchanged. Skipped
/// without the variable.
#[test]
fn paper_world_round_trip() {
    let Some(world) = std::env::var_os("HYBRID_TEST_WORLD").map(PathBuf::from) else {
        return;
    };
    let source = world.parent().unwrap();
    let level = world.file_name().unwrap();
    let server = temp("paper-round-trip");
    let dims = ["overworld", "the_nether", "the_end"];
    let dim_dir = |root: &Path, dim: &str| root.join(level).join("dimensions/minecraft").join(dim);
    // Every biome of the world, so the codec knows them all.
    let mut all = Vec::new();
    for dim in dims {
        for (pos, bytes) in anvil_records(&dim_dir(source, dim).join("region")) {
            let root = hybrid_nbt::read::read_named(&mut bytes.as_slice(), &mut Budget::file())
                .unwrap();
            all.push((ChunkPos::new(pos.0, pos.1), bytes, root));
        }
    }
    assert!(!all.is_empty(), "no chunks in {}", world.display());
    let base = codec(&all).info().clone();
    let infos = |root: &Path| -> Vec<WorldInfo> {
        dims.iter()
            .map(|dim| WorldInfo {
                dimension: format!("minecraft:{dim}"),
                dir: dim_dir(root, dim),
                min_y: if *dim == "overworld" { -64 } else { 0 },
                height: if *dim == "overworld" { 384 } else { 256 },
                has_sky_light: *dim != "the_nether",
                ..base.clone()
            })
            .collect()
    };
    let own = server.join("own");
    export_world(
        source,
        std::slice::from_ref(&world),
        &infos(source),
        &own,
        WorldFormat::Hybrid,
        &settings(None),
    )
    .unwrap();
    assert_eq!(
        count_files(&dim_dir(&own, "overworld"), WorldFormat::Anvil),
        0
    );
    let back = server.join("back");
    export_world(
        &own,
        &[own.join(level)],
        &infos(&own),
        &back,
        WorldFormat::Anvil,
        &settings(None),
    )
    .unwrap();
    let mut chunks = 0;
    for (dim, info) in dims.iter().zip(infos(source)) {
        let anvil = crate::Codec::new(&info);
        for (folder, _) in [("region", 0), ("entities", 1), ("poi", 2)] {
            let before = anvil_records(&dim_dir(source, dim).join(folder));
            let after = anvil_records(&dim_dir(&back, dim).join(folder));
            assert_eq!(
                before.keys().collect::<Vec<_>>(),
                after.keys().collect::<Vec<_>>(),
                "{dim} {folder}"
            );
            for (key, bytes) in &before {
                let again = &after[key];
                if folder != "region" {
                    assert_eq!(bytes, again, "{dim} {folder} {key:?}");
                    continue;
                }
                chunks += 1;
                let pos = ChunkPos::new(key.0, key.1);
                let read = |bytes: &[u8]| {
                    hybrid_nbt::read::read_named(&mut &bytes[..], &mut Budget::file()).unwrap()
                };
                let (root, root_again) = (read(bytes), read(again));
                for (name, tag) in root.iter() {
                    if !crate::chunk_nbt::DECODED.contains(&name) {
                        assert_eq!(root_again.get(name), Some(tag), "{dim} {key:?} {name}");
                    }
                }
                assert_eq!(
                    anvil.write(&anvil.read(pos, &root).unwrap()).unwrap(),
                    anvil.write(&anvil.read(pos, &root_again).unwrap()).unwrap(),
                    "{dim} {key:?}"
                );
            }
        }
    }
    assert!(chunks > 0);
    let (mut before, mut after) = (Vec::new(), Vec::new());
    other_files(&world, &world, &mut before);
    other_files(&back.join(level), &back.join(level), &mut after);
    assert_eq!(
        before.iter().map(|f| &f.0).collect::<Vec<_>>(),
        after.iter().map(|f| &f.0).collect::<Vec<_>>()
    );
    assert!(before == after, "a file differs");
    fs::remove_dir_all(server).unwrap();
}

/// Region files of a dimension the server does not load (a data pack's) stop a conversion
/// instead of being left behind in the old format.
#[test]
fn unknown_dimensions_stop_a_conversion() {
    let server = temp("unknown-dimension");
    let level = server.join("world");
    let (info, _) = anvil_world(&level);
    let moon = level.join("dimensions/custom/moon/region");
    fs::create_dir_all(&moon).unwrap();
    RegionFile::open(&moon.join("r.0.0.mca"), true).unwrap();
    let error = convert_world(
        &server,
        &level,
        std::slice::from_ref(&info),
        WorldFormat::Hybrid,
        &settings(None),
    )
    .unwrap_err();
    assert!(error.to_string().contains("moon"), "{error}");
    assert_eq!(
        detect(&level, std::slice::from_ref(&level)).unwrap(),
        Some(WorldFormat::Anvil)
    );
    assert_eq!(count_files(&level, WorldFormat::Hybrid), 0);
    fs::remove_dir_all(server).unwrap();
}

/// A chunk as the server generates it: block palettes that grew past what the sections
/// still hold, block light layers at level 0, light arrays of one level everywhere (#401)
/// and post-processing marks across sections.
fn generated_chunk(info: &WorldInfo, pos: ChunkPos, status: ChunkStatus) -> ProtoChunk {
    let mut chunk = ProtoChunk::empty(pos, info);
    chunk.status = status;
    chunk.light_on = status >= ChunkStatus::InitializeLight;
    chunk.inhabited_time = 40;
    let c = &mut chunk.chunk;
    for index in [1, 3] {
        let section = c.section_mut(index);
        for i in 0..20 {
            section.set_block(i, i % 16, (i + index as u32) % 16, 1 + i as u16);
        }
        // Unused palette entries: Anvil keeps only the used ones, sorted.
        for i in 0..6 {
            section.set_block(i, i % 16, (i + index as u32) % 16, 1);
        }
        section.biomes_mut().set(7, 1);
    }
    let light = c.light_mut();
    for layer in light.block_mut().iter_mut() {
        *layer = LightNibbles::Uniform(0);
    }
    let mut lit = LightNibbles::Uniform(0);
    lit.set(3, 4, 5, 14);
    light.block_mut()[4] = lit;
    // The light engine leaves arrays that hold one level everywhere; Anvil reads them back
    // as uniform layers.
    let full = |level: u8| LightNibbles::Data(std::sync::Arc::new([level * 17; 2048]));
    light.block_mut()[6] = full(7);
    light.block_mut()[7] = full(0);
    if info.has_sky_light {
        for layer in light.sky_mut().iter_mut() {
            *layer = LightNibbles::Uniform(15);
        }
        light.sky_mut()[5] = full(15);
    }
    let min_y = info.min_y;
    chunk.post_processing = [(1, 40), (2, 3), (5, 41), (9, 4), (2, 70)]
        .into_iter()
        .map(|(x, y)| hybrid_base::BlockPos::new(pos.x * 16 + x, min_y + y, pos.z * 16 + 7))
        .collect();
    chunk
}

/// An own-format world as the server generates it (#343), over four regions and two
/// dimensions, converted to Anvil and back keeps every block, biome, light level and mark.
#[test]
fn generated_world_converts_both_ways() {
    let server = temp("generated");
    let level = server.join("world");
    let base = codec(&golden()).info().clone();
    let dim = |name: &str| level.join("dimensions/minecraft").join(name);
    let infos = [
        WorldInfo {
            dir: dim("overworld"),
            ..base.clone()
        },
        WorldInfo {
            dimension: "minecraft:the_nether".to_owned(),
            dir: dim("the_nether"),
            min_y: 0,
            height: 256,
            has_sky_light: false,
            ..base.clone()
        },
    ];
    let statuses = [
        ChunkStatus::Full,
        ChunkStatus::InitializeLight,
        ChunkStatus::Features,
        ChunkStatus::Terrain,
    ];
    let positions = [(-1, -1), (-2, -1), (0, -1), (-1, 0), (0, 0), (1, 0)];
    let mut originals = Vec::new();
    for info in &infos {
        let own = OwnCodec::new(info, 3);
        for (i, &(x, z)) in positions.iter().enumerate() {
            let pos = ChunkPos::new(x, z);
            let chunk = generated_chunk(info, pos, statuses[i % statuses.len()]);
            let path = region_path(&info.dir, "region", pos, "vwr");
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut file = OpenFile::open(WorldFormat::Hybrid, &path, true)
                .unwrap()
                .unwrap();
            let (meta, raw) = own.encode_raw(&chunk);
            file.write(pos, meta, &zstd_compress(&raw, 3).unwrap())
                .unwrap();
            file.commit(true).unwrap();
            originals.push((info.clone(), chunk));
        }
    }
    mark_own_format(&level).unwrap();
    fs::write(level.join("level.dat"), b"level").unwrap();

    // A session recording's snapshot: a copy of a dimension's files converted in place.
    let snapshot = server.join("snapshot");
    for folder in ["region", "entities", "poi"] {
        let Ok(entries) = fs::read_dir(infos[0].dir.join(folder)) else {
            continue;
        };
        fs::create_dir_all(snapshot.join(folder)).unwrap();
        for entry in entries {
            let entry = entry.unwrap();
            fs::copy(entry.path(), snapshot.join(folder).join(entry.file_name())).unwrap();
        }
    }
    let upgrades = Upgrades::load(&level).unwrap();
    let stats = copy_to_anvil(&infos[0], &snapshot, &upgrades, &settings(None)).unwrap();
    assert_eq!(stats.chunks, 6);
    assert_eq!(count_files(&snapshot, WorldFormat::Anvil), 4);
    assert_eq!(count_files(&snapshot, WorldFormat::Hybrid), 0);

    for to in [WorldFormat::Anvil, WorldFormat::Hybrid] {
        let stats = convert_world(&server, &level, &infos, to, &settings(None)).unwrap();
        assert_eq!(stats.chunks, 12, "to {}", to.name());
        for info in &infos {
            assert_eq!(count_files(&info.dir, to), 4, "{}", info.dimension);
            assert_eq!(count_files(&info.dir, to.other()), 0, "{}", info.dimension);
        }
    }
    for (info, chunk) in &originals {
        let own = OwnCodec::new(info, 3);
        let pos = chunk.pos;
        let file = OpenFile::open(
            WorldFormat::Hybrid,
            &region_path(&info.dir, "region", pos, "vwr"),
            false,
        )
        .unwrap()
        .unwrap();
        let mut back = None;
        read_all(&file, pos.region(), |read| {
            if pos_of(pos.region(), read.slot) == pos {
                let record = read.record?.unwrap();
                back = Some(own.decode(pos, &read.meta, &record)?.value);
            }
            Ok(())
        })
        .unwrap();
        let back = back.unwrap();
        let at = format!("{} {pos:?}", info.dimension);
        assert_eq!(chunk_digest(&own, &back), chunk_digest(&own, chunk), "{at}");
        assert_eq!(
            (back.status, back.light_on, back.inhabited_time),
            (chunk.status, chunk.light_on, chunk.inhabited_time),
            "{at}"
        );
        let (mut a, mut b) = ([0; 4096], [0; 4096]);
        for (x, y) in chunk.chunk.sections().iter().zip(back.chunk.sections()) {
            x.blocks().copy_to(&mut a);
            y.blocks().copy_to(&mut b);
            assert_eq!(a, b, "{at}");
            assert_eq!(x.biomes().get(7), y.biomes().get(7), "{at}");
        }
        let light = |c: &ProtoChunk| {
            let l = c.chunk.light();
            let levels =
                |layers: &[LightNibbles]| layers.iter().map(|n| n.get(1, 2, 3)).collect::<Vec<_>>();
            (
                levels(l.sky()),
                levels(l.block()),
                l.block()[4].get(3, 4, 5),
            )
        };
        assert_eq!(light(&back), light(chunk), "{at}");
        let mut marks = chunk.post_processing.clone();
        let mut marks_back = back.post_processing.clone();
        marks.sort();
        marks_back.sort();
        assert_eq!(marks_back, marks, "{at}");
    }
    fs::remove_dir_all(server).unwrap();
}

/// Every file below `dir` with its bytes.
fn snapshot(dir: &Path, out: &mut std::collections::BTreeMap<PathBuf, Vec<u8>>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            snapshot(&path, out);
        } else {
            out.insert(path.clone(), fs::read(&path).unwrap());
        }
    }
}

/// A record that cannot be read stops the conversion after the other files were verified:
/// they are removed again, so the world stays Anvil alone, untouched, and converts once the
/// cause is gone.
#[test]
fn a_failed_conversion_keeps_the_original() {
    let server = temp("failed");
    let level = server.join("world");
    let (info, chunks) = anvil_world(&level);
    let bad = ChunkPos::new(chunks[0].0.x + 32 * 8, chunks[0].0.z);
    let path = region_path(&level, "entities", bad, "mca");
    let mut file = RegionFile::open(&path, true).unwrap().unwrap();
    file.write(bad, Compression::Deflate, b"garbage").unwrap();
    drop(file);
    // One thread converts the larger files first: they are verified before it fails.
    let size = |path: &Path| fs::metadata(path).unwrap().len();
    assert!(size(&region_path(&level, "region", chunks[0].0, "mca")) > size(&path));
    let mut before = std::collections::BTreeMap::new();
    snapshot(&level, &mut before);
    let error = convert_world(
        &server,
        &level,
        std::slice::from_ref(&info),
        WorldFormat::Hybrid,
        &ConvertSettings {
            threads: 1,
            ..settings(Some(server.join("backup")))
        },
    )
    .unwrap_err();
    assert!(error.to_string().contains("were removed"), "{error}");
    assert_eq!(
        detect(&level, std::slice::from_ref(&level)).unwrap(),
        Some(WorldFormat::Anvil)
    );
    let mut after = std::collections::BTreeMap::new();
    snapshot(&level, &mut after);
    assert_eq!(after, before);
    assert!(read_journal(&level).unwrap().is_none());
    assert!(!server.join("backup").exists());
    assert_eq!(
        finish_interrupted(&server, &level, std::slice::from_ref(&level), None).unwrap(),
        Interrupted::None
    );
    // Without the record the file is only a header: an empty region, as in Vanilla.
    let mut file = RegionFile::open(&path, false).unwrap().unwrap();
    file.delete(bad).unwrap();
    drop(file);
    let stats = convert_world(
        &server,
        &level,
        std::slice::from_ref(&info),
        WorldFormat::Hybrid,
        &settings(None),
    )
    .unwrap();
    assert_eq!(stats.files, 5);
    assert_eq!(
        detect(&level, std::slice::from_ref(&level)).unwrap(),
        Some(WorldFormat::Hybrid)
    );
    assert_eq!(count_files(&level, WorldFormat::Anvil), 0);
    assert_eq!(count_files(&level, WorldFormat::Hybrid), 5);
    assert!(!journal_path(&level).exists());
    fs::remove_dir_all(server).unwrap();
}

/// Paper leaves empty `.mca` files in `entities` and `poi`; Vanilla reads them as empty
/// regions. They convert both ways, and the originals are never written: opening one for
/// writing would pad it to a header and break its verified hash.
#[test]
fn empty_region_files_convert_like_vanilla() {
    let server = temp("empty");
    let level = server.join("world");
    let (info, _) = anvil_world(&level);
    let empty = [
        level.join("entities").join("r.0.5.mca"),
        level.join("poi").join("r.-1.2.mca"),
        level.join("region").join("r.3.3.mca"),
    ];
    for path in &empty {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"").unwrap();
    }
    let header = level.join("poi").join("r.4.4.mca");
    fs::write(&header, [0; 8192]).unwrap();
    assert_eq!(
        journal::stamp(&empty[0], (0, 5)).unwrap(),
        journal::stamp(&header, (4, 4)).unwrap()
    );
    let backup = server.join("backup");
    let dims = std::slice::from_ref(&info);
    let stats = convert_world(
        &server,
        &level,
        dims,
        WorldFormat::Hybrid,
        &settings(Some(backup.clone())),
    )
    .unwrap();
    assert_eq!(stats.files, 8);
    assert_eq!(
        detect(&level, std::slice::from_ref(&level)).unwrap(),
        Some(WorldFormat::Hybrid)
    );
    assert_eq!(count_files(&level, WorldFormat::Anvil), 0);
    for path in &empty {
        let moved = backup.join(path.strip_prefix(&server).unwrap());
        assert_eq!(fs::metadata(moved).unwrap().len(), 0);
    }
    convert_world(&server, &level, dims, WorldFormat::Anvil, &settings(None)).unwrap();
    assert_eq!(
        detect(&level, std::slice::from_ref(&level)).unwrap(),
        Some(WorldFormat::Anvil)
    );
    assert_eq!(count_files(&level, WorldFormat::Hybrid), 0);
    assert_eq!(count_files(&level, WorldFormat::Anvil), 8);
    assert!(!journal_path(&level).exists());
    fs::remove_dir_all(server).unwrap();
}

/// A killed conversion resumes: verified files are kept, a target an interrupted roll back
/// already removed and a staged copy left behind are converted again.
#[test]
fn a_killed_conversion_resumes() {
    let server = temp("killed");
    let level = server.join("world");
    let (info, _) = anvil_world(&level);
    let dims = std::slice::from_ref(&info);
    let backup = server.join("backup");
    convert_world(
        &server,
        &level,
        dims,
        WorldFormat::Hybrid,
        &settings(Some(backup.clone())),
    )
    .unwrap();
    // Back to the state of a kill: the originals, one verified target, the journal.
    fs::remove_file(marker_path(&level)).unwrap();
    let mut text = String::from("to=hybrid\n");
    for (index, (target, region)) in ["region", "entities"]
        .iter()
        .flat_map(|folder| region_files(&level.join(folder), WorldFormat::Hybrid).unwrap())
        .enumerate()
    {
        let source = target.with_extension("mca");
        fs::rename(backup.join(source.strip_prefix(&server).unwrap()), &source).unwrap();
        if index < 2 {
            text.push_str(
                &serde_json::to_string(&(
                    target.strip_prefix(&server).unwrap(),
                    journal::stamp(&source, region).unwrap(),
                    journal::stamp(&target, region).unwrap(),
                ))
                .unwrap(),
            );
            text.push('\n');
        }
        if index > 0 {
            fs::remove_file(&target).unwrap();
        }
        if index == 2 {
            fs::create_dir(crate::files::with_suffix(&target, ".convert.tmp")).unwrap();
        }
    }
    fs::write(journal_path(&level), text).unwrap();
    assert_eq!(
        finish_interrupted(&server, &level, std::slice::from_ref(&level), None).unwrap(),
        Interrupted::Pending(WorldFormat::Hybrid)
    );
    let stats = convert_world(
        &server,
        &level,
        dims,
        WorldFormat::Hybrid,
        &settings(None),
    )
    .unwrap();
    assert_eq!(stats.files, 3);
    assert_eq!(
        detect(&level, std::slice::from_ref(&level)).unwrap(),
        Some(WorldFormat::Hybrid)
    );
    assert_eq!(count_files(&level, WorldFormat::Anvil), 0);
    assert_eq!(count_files(&level, WorldFormat::Hybrid), 4);
    assert!(!journal_path(&level).exists());
    fs::remove_dir_all(server).unwrap();
}

/// A conversion killed after its commit point is finished before the world opens: the
/// marker is set and the originals are removed.
#[test]
fn a_committed_conversion_is_finished() {
    let server = temp("committed");
    let level = server.join("world");
    let (info, _) = anvil_world(&level);
    convert_world(
        &server,
        &level,
        std::slice::from_ref(&info),
        WorldFormat::Hybrid,
        &settings(Some(server.join("backup"))),
    )
    .unwrap();
    // Back to the state of a kill right after `committed` was written.
    fs::remove_file(marker_path(&level)).unwrap();
    let backup = server.join("backup").join("world");
    for folder in ["region", "entities"] {
        for entry in fs::read_dir(backup.join(folder)).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), level.join(folder).join(entry.file_name())).unwrap();
        }
    }
    let mut text = String::from("to=hybrid\n");
    for folder in ["region", "entities"] {
        for (source, region) in region_files(&level.join(folder), WorldFormat::Anvil).unwrap() {
            let target = source.with_extension("vwr");
            text.push_str(
                &serde_json::to_string(&(
                    target.strip_prefix(&server).unwrap(),
                    journal::stamp(&source, region).unwrap(),
                    journal::stamp(&target, region).unwrap(),
                ))
                .unwrap(),
            );
            text.push('\n');
        }
    }
    text.push_str("committed\n");
    fs::write(journal_path(&level), "to=hybrid\ncommitted\n").unwrap();
    assert!(finish_interrupted(&server, &level, std::slice::from_ref(&level), None).is_err());
    assert_eq!(count_files(&level, WorldFormat::Anvil), 4);
    fs::write(journal_path(&level), text).unwrap();
    assert_eq!(
        finish_interrupted(&server, &level, std::slice::from_ref(&level), None).unwrap(),
        Interrupted::Finished(WorldFormat::Hybrid)
    );
    assert_eq!(
        detect(&level, std::slice::from_ref(&level)).unwrap(),
        Some(WorldFormat::Hybrid)
    );
    assert_eq!(count_files(&level, WorldFormat::Anvil), 0);
    assert_eq!(count_files(&level, WorldFormat::Hybrid), 4);
    assert!(!journal_path(&level).exists());
    fs::remove_dir_all(server).unwrap();
}

/// A world marked by a later data version is refused instead of being regenerated; one of
/// an older version is read.
#[test]
fn later_data_versions_are_refused() {
    let server = temp("version");
    let level = server.join("world");
    fs::create_dir_all(level.join("hybrid")).unwrap();
    let later = DATA_VERSION + 1;
    fs::write(
        marker_path(&level),
        format!("format = \"vwr\"\ndata-version = {later}\n"),
    )
    .unwrap();
    let error = detect(&level, std::slice::from_ref(&level)).unwrap_err();
    assert!(
        error.to_string().contains(&format!("data version {later}")),
        "{error}"
    );
    fs::write(marker_path(&level), "format = \"vwr\"\ndata-version = 1\n").unwrap();
    assert_eq!(
        detect(&level, std::slice::from_ref(&level)).unwrap(),
        Some(WorldFormat::Hybrid)
    );
    assert_eq!(detect(&server.join("new"), &[]).unwrap(), None);
    fs::remove_dir_all(server).unwrap();
}

/// An own-format world of an older data version (made-up id table; block entity types stay,
/// as their stored data names them) is stamped with this
/// one, exported with its chunks upgraded, and `upgrade_world` rewrites every chunk record
/// in this data version, after which the marker lists no older version.
#[test]
fn older_worlds_are_exported_and_upgraded() {
    use crate::upgrade::tests::older_table;
    let server = temp("upgrade");
    let level = server.join("world");
    let (info, _) = anvil_world(&level);
    let dims = [level.clone()];
    convert_world(
        &server,
        &level,
        std::slice::from_ref(&info),
        WorldFormat::Hybrid,
        &settings(None),
    )
    .unwrap();

    // Make the chunk records and the marker those of an older data version.
    let old = DATA_VERSION - 1;
    files::write_atomic(
        &id_table_path(&level, old),
        &zstd_compress(older_table(10, false).as_bytes(), 3).unwrap(),
        false,
    )
    .unwrap();
    fs::write(
        marker_path(&level),
        format!("format = \"vwr\"\ndata-version = {old}\n"),
    )
    .unwrap();
    for (path, region) in region_files(&level.join("region"), WorldFormat::Hybrid).unwrap() {
        let mut records = Vec::new();
        let file = OpenFile::open(WorldFormat::Hybrid, &path, false)
            .unwrap()
            .unwrap();
        read_all(&file, region, |read| {
            if let Some(record) = read.record? {
                let mut raw = zstd_decompress(&record)?;
                raw[3..7].copy_from_slice(&old.cast_unsigned().to_le_bytes());
                records.push((read.slot, read.meta, raw));
            }
            Ok(())
        })
        .unwrap();
        drop(file);
        let mut file = OpenFile::open(WorldFormat::Hybrid, &path, true)
            .unwrap()
            .unwrap();
        for (slot, meta, raw) in records {
            let meta = RecordMeta {
                data_version: old.cast_unsigned(),
                ..meta
            };
            file.write(pos_of(region, slot), meta, &zstd_compress(&raw, 3).unwrap())
                .unwrap();
        }
        file.commit(true).unwrap();
    }
    assert_eq!(detect(&level, &dims).unwrap(), Some(WorldFormat::Hybrid));
    assert_eq!(stamp_current(&level).unwrap(), Some(old));
    assert_eq!(stamp_current(&level).unwrap(), None);
    assert_eq!(older_data_versions(&level).unwrap(), [old]);

    // What the chunks are with the current ids.
    let upgraded = OwnCodec::new(&info, 3).with_upgrades(Upgrades::load(&level).unwrap());
    let chunks = |codec: &OwnCodec, version: u32| {
        let mut out = Vec::new();
        for (path, region) in region_files(&level.join("region"), WorldFormat::Hybrid).unwrap() {
            let file = OpenFile::open(WorldFormat::Hybrid, &path, false)
                .unwrap()
                .unwrap();
            read_all(&file, region, |read| {
                if let Some(record) = read.record? {
                    assert_eq!(read.meta.data_version, version);
                    let pos = pos_of(region, read.slot);
                    let chunk = codec.decode(pos, &read.meta, &record)?.value;
                    out.push((pos, codec.encode_raw(&chunk).1));
                }
                Ok(())
            })
            .unwrap();
        }
        out
    };
    let expected = chunks(&upgraded, old.cast_unsigned());
    assert_eq!(expected.len(), 3);

    let stats = export_world(
        &server,
        std::slice::from_ref(&level),
        std::slice::from_ref(&info),
        &server.join("export"),
        WorldFormat::Anvil,
        &settings(None),
    )
    .unwrap();
    assert_eq!(stats.chunks, 3);

    let stats = upgrade_world(
        &server,
        &level,
        std::slice::from_ref(&info),
        &settings(Some(server.join("backup"))),
    )
    .unwrap();
    assert_eq!(stats.chunks, 3);
    assert_eq!(older_data_versions(&level).unwrap(), [] as [i32; 0]);
    assert_eq!(
        chunks(&OwnCodec::new(&info, 3), DATA_VERSION as u32),
        expected
    );
    assert_eq!(
        count_files(&server.join("backup/world"), WorldFormat::Hybrid),
        region_files(&level.join("region"), WorldFormat::Hybrid)
            .unwrap()
            .len()
    );
    assert!(
        fs::read_dir(level.join("region")).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".tmp"))
    );
    fs::remove_dir_all(server).unwrap();
}

#[test]
fn mixed_groups_keep_one_owner_across_deletes_and_conflicts() {
    use crate::{IoPool, RegionStoreProvider, StoreSettings, blocking};
    use hybrid_chunk::store::{DimensionId, RecordKey, StoreOp, StoreResult};
    let root = temp("mixed");
    let level = root.join("world");
    let (info, chunks) = anvil_world(&level);
    let pos = ChunkPos::new(-65, 98);
    let path = region_path(&level, "region", pos, "vwr");
    let chunk = generated_chunk(&info, pos, ChunkStatus::Full);
    let own = OwnCodec::new(&info, 3);
    let (meta, bytes) = own.encode(&chunk).unwrap();
    let mut file = crate::vwr::VwrFile::open(&path, true).unwrap().unwrap();
    file.write_record(pos, meta, &bytes).unwrap();
    file.flush(true).unwrap();
    drop(file);
    let dirs = std::slice::from_ref(&level);
    assert_eq!(detect(&level, dirs).unwrap(), Some(WorldFormat::Hybrid));
    let provider = RegionStoreProvider {
        pool: IoPool::new(1).unwrap(),
        format: WorldFormat::Hybrid,
        settings: StoreSettings::default(),
    };
    let open = || {
        provider
            .paired(&info, Compression::Deflate, 3, Upgrades::none())
            .unwrap()
    };
    let dim = DimensionId(0);
    let old = chunks[0].0;
    let key = RecordKey::poi(dim, old);
    {
        let (store, codec) = open();
        for loaded in blocking::load(&*store, &*codec, dim, &[old, pos]) {
            assert!(loaded.unwrap().is_some());
        }
        let (meta, bytes) = codec.encode_poi(&ProtoChunk::empty(old, &info)).unwrap();
        assert!(matches!(
            blocking::run(&*store, vec![StoreOp::Put { key, meta, bytes }])[0],
            StoreResult::Done
        ));
        blocking::commit(&*store).unwrap();
        assert!(region_path(&level, "poi", old, "mca").exists());
        assert!(matches!(
            blocking::run(&*store, vec![StoreOp::Delete(key)])[0],
            StoreResult::Done
        ));
        blocking::commit(&*store).unwrap();
    }
    let conflict = region_path(&level, "entities", pos, "mca");
    RegionFile::open(&conflict, true).unwrap();
    let original = fs::read(&path).unwrap();
    for _ in 0..2 {
        let (store, codec) = open();
        assert!(
            blocking::get(&*store, &[key])[0]
                .as_ref()
                .unwrap()
                .is_none()
        );
        assert!(blocking::load(&*store, &*codec, dim, &[pos])[0].is_err());
        assert!(matches!(
            blocking::run(&*store, vec![StoreOp::Delete(RecordKey::chunk(dim, pos))])[0],
            StoreResult::Failed(_)
        ));
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(conflict.exists());
    }
    fs::remove_file(&path).unwrap();
    let (store, _) = open();
    assert!(blocking::get(&*store, &[RecordKey::chunk(dim, pos)])[0].is_err());
    drop(store);
    provider.pool.shutdown();
    fs::remove_dir_all(root).unwrap();
}
