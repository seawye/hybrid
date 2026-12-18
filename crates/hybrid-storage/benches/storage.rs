//! Chunk storage: a full chunk written by Vanilla (the golden test chunk) decoded from and
//! encoded to its file NBT, compressed and decompressed (zlib, LZ4), and region file record
//! writes and reads of 32 chunks in a temporary directory.

use std::path::PathBuf;

use hybrid_base::ChunkPos;
use hybrid_chunk::slots::WorldInfo;
use hybrid_nbt::{Budget, Compound, Tag};
use hybrid_storage::region::RegionFile;
use hybrid_storage::{Codec, Compression};
use microbench::{Bench, bench_group, bench_main, black_box};

/// A full overworld chunk with block entities and ticks, as Vanilla saved it (zlib).
const CHUNK: &[u8] = include_bytes!("../tests/data/chunk.-32.-24.zlib");
const POS: ChunkPos = ChunkPos::new(-32, -24);

/// An overworld codec knowing every biome of `root`.
fn codec(root: &Compound) -> Codec {
    hybrid_chunk::facts::install_vanilla(&[], &[], 65);
    let mut biomes = vec!["minecraft:plains".to_owned()];
    if let Some(Tag::List(sections)) = root.get("sections") {
        let palettes = sections
            .0
            .iter()
            .filter_map(Tag::as_compound)
            .filter_map(|s| s.get("biomes")?.as_compound()?.get("palette"));
        for palette in palettes {
            if let Tag::List(palette) = palette {
                for name in palette.0.iter().filter_map(Tag::as_str) {
                    if !biomes.iter().any(|b| b == name) {
                        biomes.push(name.to_owned());
                    }
                }
            }
        }
    }
    Codec::new(&WorldInfo {
        dimension: "minecraft:overworld".to_owned(),
        dir: PathBuf::new(),
        min_y: -64,
        height: 384,
        seed: 0,
        has_sky_light: true,
        biomes: biomes.into(),
        default_biome: 0,
        air: hybrid_data::block::BlockState::AIR.0,
    })
}

fn chunk(c: &mut Bench) {
    let mut group = c.benchmark_group("storage/chunk");
    let bytes = Compression::Deflate.decompress(CHUNK).unwrap();
    let root = hybrid_nbt::read::read_named(&mut bytes.as_slice(), &mut Budget::file()).unwrap();
    let codec = codec(&root);
    let proto = codec.read_bytes(POS, &bytes).unwrap().value;
    let lz4 = Compression::Lz4.compress(&bytes).unwrap();
    group.bench_function("decode", |b| {
        b.iter(|| codec.read_bytes(POS, black_box(&bytes)).unwrap().value);
    });
    group.bench_function("encode", |b| {
        b.iter(|| codec.write(black_box(&proto)).unwrap());
    });
    group.bench_function("zlib_decompress", |b| {
        b.iter(|| Compression::Deflate.decompress(black_box(CHUNK)).unwrap());
    });
    group.bench_function("zlib_compress", |b| {
        b.iter(|| Compression::Deflate.compress(black_box(&bytes)).unwrap());
    });
    group.bench_function("lz4_decompress", |b| {
        b.iter(|| Compression::Lz4.decompress(black_box(&lz4)).unwrap());
    });
    group.bench_function("lz4_compress", |b| {
        b.iter(|| Compression::Lz4.compress(black_box(&bytes)).unwrap());
    });
    group.finish();
}

/// A temporary directory removed when dropped.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn region(c: &mut Bench) {
    let mut group = c.benchmark_group("storage/region");
    let dir = TempDir(std::env::temp_dir().join(format!("hybrid-bench-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let mut record = vec![Compression::Deflate.id()];
    record.extend_from_slice(CHUNK);
    let positions: Vec<ChunkPos> = (0..32).map(|i| ChunkPos::new(i % 8, i / 8)).collect();
    let mut file = RegionFile::open(&dir.0.join("r.0.0.mca"), true)
        .unwrap()
        .unwrap();
    group.bench_function("write_32_records", |b| {
        b.iter(|| {
            for &pos in &positions {
                file.write_record(pos, black_box(&record)).unwrap();
            }
            file.release_freed();
        });
    });
    group.bench_function("read_32_records", |b| {
        b.iter(|| {
            let mut bytes = 0;
            for &pos in &positions {
                bytes += file.read_record(pos).unwrap().map_or(0, |r| r.len());
            }
            bytes
        });
    });
    group.finish();
}

bench_group!(benches, chunk, region);
bench_main!(benches);
