//! Building distant terrain: one block-detail section (16 chunks of a hilly overworld with
//! caves and ores) from chunk records to the compressed record a client gets, and the steps
//! alone (decoding the chunks, encoding the section).

#![allow(
    clippy::unwrap_used,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::as_conversions,
    reason = "benchmark code builds its inputs by hand"
)]

use hybrid_distant::chunk::{Chunk, Names};
use hybrid_distant::lod::{Height, Lod};
use hybrid_distant::wire::Section;
use hybrid_nbt::write::write_named;
use hybrid_nbt::{Compound, List, Tag};
use microbench::{Bench, bench_group, bench_main, black_box};

const BLOCKS: [&str; 8] = [
    "minecraft:air",
    "minecraft:stone",
    "minecraft:dirt",
    "minecraft:grass_block",
    "minecraft:deepslate",
    "minecraft:iron_ore",
    "minecraft:water",
    "minecraft:oak_leaves",
];

/// A palette with 4096 packed indices, `bits` per entry.
fn packed(names: &[&str], cells: &[usize], bits: u32, block: bool) -> Compound {
    let palette: Vec<Tag> = names
        .iter()
        .map(|n| {
            if block {
                let mut c = Compound::new().with("Name", *n);
                if n.ends_with("leaves") {
                    c.insert(
                        "Properties",
                        Compound::new()
                            .with("distance", "1")
                            .with("persistent", "false")
                            .with("waterlogged", "false"),
                    );
                }
                Tag::Compound(c)
            } else {
                Tag::String((*n).to_owned())
            }
        })
        .collect();
    let per_long = 64 / bits as usize;
    let mut data = vec![0i64; cells.len().div_ceil(per_long)];
    for (i, &v) in cells.iter().enumerate() {
        data[i / per_long] |= (v as i64) << ((i % per_long) as u32 * bits);
    }
    Compound::new()
        .with("palette", List(palette))
        .with("data", data)
}

/// A full chunk: surface around Y 64 to 80, deepslate below 0, ores and caves, sea in the
/// low parts, light as a real chunk has it.
fn chunk(cx: i32, cz: i32) -> Vec<u8> {
    let mut sections = Vec::new();
    for sy in -4..20 {
        let mut cells = vec![0usize; 4096];
        for (i, cell) in cells.iter_mut().enumerate() {
            let (x, z, y) = (i & 15, (i >> 4) & 15, i >> 8);
            let wy = sy * 16 + y as i32;
            let surface = 64 + ((x as i32 * 7 + z as i32 * 3 + cx * 5 + cz * 11) % 17);
            let cave = (x * 13 + y * 7 + z * 5) % 23 == 0 && wy < 50;
            *cell = if wy > surface {
                if wy <= 62 {
                    6
                } else if wy <= surface + 4 && (x + z) % 5 == 0 {
                    7
                } else {
                    0
                }
            } else if wy == surface {
                3
            } else if wy > surface - 4 {
                2
            } else if cave {
                0
            } else if wy < 0 {
                4
            } else if (x * 3 + y * 5 + z) % 41 == 0 {
                5
            } else {
                1
            };
        }
        let mut section = Compound::new()
            .with("Y", sy as i8)
            .with("block_states", packed(&BLOCKS, &cells, 4, true))
            .with(
                "biomes",
                packed(
                    &["minecraft:plains", "minecraft:forest"],
                    &[0; 64].map(|_: usize| (cx & 1) as usize),
                    1,
                    false,
                ),
            );
        let light: Vec<i8> = (0..2048).map(|i| ((i % 16) as i8) | 0x0F).collect();
        section.insert("SkyLight", light.clone());
        section.insert("BlockLight", vec![0i8; 2048]);
        sections.push(Tag::Compound(section));
    }
    let root = Compound::new()
        .with("DataVersion", 4671)
        .with("xPos", cx)
        .with("zPos", cz)
        .with("yPos", -4)
        .with("Status", "minecraft:full")
        .with("sections", List(sections));
    let mut out = Vec::new();
    write_named("", &root, &mut out).unwrap();
    out
}

fn lod(c: &mut Bench) {
    let mut group = c.benchmark_group("distant");
    let section = Section::of_chunk(0, 0);
    let height = Height {
        min_y: -64,
        max_y: 320,
    };
    let records: Vec<Vec<u8>> = Lod::chunk_positions(section)
        .into_iter()
        .map(|(x, z)| chunk(x, z))
        .collect();
    let build = || {
        let mut lod = Lod::new(section, height);
        for record in &records {
            let chunk = Chunk::decode(black_box(record), lod.names()).unwrap();
            lod.add(&chunk);
        }
        lod
    };
    group.bench_function("decode_16_chunks", |b| {
        b.iter(|| {
            let mut names = Names::default();
            for record in &records {
                black_box(Chunk::decode(black_box(record), &mut names).unwrap());
            }
        });
    });
    let built = build();
    group.bench_function("encode_section", |b| {
        b.iter(|| black_box(built.encode(0).unwrap()));
    });
    group.bench_function("section_from_records", |b| {
        b.iter(|| black_box(build().encode(0).unwrap()));
    });
    group.finish();
    eprintln!(
        "one section: {} bytes of chunk records, {} bytes to the client",
        records.iter().map(Vec::len).sum::<usize>(),
        built.encode(0).unwrap().len()
    );
}

bench_group!(benches, lod);
bench_main!(benches);
