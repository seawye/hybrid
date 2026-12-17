//! The `mod` leg of `cargo xtask roundtrip`: data of mods and other servers that Hybrid does
//! not know must survive a load and save unchanged.
//!
//! The Vanilla test world gets unknown data the way mods and modded servers store it ([`inject`]):
//! fields in `level.dat` (also beside `Data`, like Forge's `FML`), unknown saved data, files and
//! dimension folders, unknown fields on chunks, sections, block entities, entities, items and
//! players, block entities, entities and items of unknown types, an unknown game rule, an
//! unknown point of interest, and an unknown block and biome in a section's palettes. Hybrid
//! loads both that world and an untouched copy; whatever the first run changes beyond what the
//! second one changes is a finding.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the Anvil region format: sector offsets and counts"
)]

use std::io::{Read as _, Write as _};
use std::path::Path;

use hybrid_nbt::{Compound, List, Tag};

use crate::Result;

/// A mod's namespace.
const NS: &str = "modtest";

/// Adds the mod data to the world folder `world`.
pub(super) fn inject(world: &Path) -> Result<()> {
    edit_dat(&world.join("level.dat"), |root| {
        root.insert(
            "FML",
            Compound::new().with("ModList", List(vec![Tag::from(NS)])),
        );
        if let Some(Tag::Compound(data)) = root.get_mut("Data") {
            data.insert(format!("{NS}:level"), Compound::new().with("a", 1));
        }
    })?;
    edit_dat(&world.join("data/minecraft/game_rules.dat"), |root| {
        if let Some(Tag::Compound(data)) = root.get_mut("data") {
            data.insert(format!("{NS}:rule"), 5);
        }
    })?;
    write_dat(
        &world.join(format!("data/{NS}/thing.dat")),
        &Compound::new()
            .with("DataVersion", 1)
            .with("data", Compound::new().with("v", 1)),
    )?;
    crate::write(&world.join(format!("{NS}/config.toml")), "energy = 5\n")?;
    let overworld = world.join("dimensions/minecraft/overworld");
    let unknown_dim = world.join(format!("dimensions/{NS}/mine/region"));
    std::fs::create_dir_all(&unknown_dim).map_err(|e| format!("{}: {e}", unknown_dim.display()))?;
    std::fs::copy(
        overworld.join("region/r.0.0.mca"),
        unknown_dim.join("r.0.0.mca"),
    )
    .map_err(|e| format!("{}: {e}", unknown_dim.display()))?;

    edit_region(&overworld.join("region/r.0.0.mca"), (0, 0), chunk)?;
    edit_region(&overworld.join("entities/r.0.0.mca"), (0, 0), |root| {
        if let Some(Tag::List(List(entities))) = root.get_mut("Entities") {
            for entity in entities.iter_mut() {
                if let Tag::Compound(e) = entity
                    && e.get("id").and_then(Tag::as_str) == Some("minecraft:villager")
                {
                    e.insert("neoforge:attachments", Compound::new().with("mana", 3));
                }
            }
            entities.push(Tag::Compound(
                Compound::new()
                    .with("id", format!("{NS}:robot"))
                    .with(
                        "Pos",
                        List(vec![1.5f64.into(), 200.0f64.into(), 1.5f64.into()]),
                    )
                    .with("Motion", List(vec![0.0f64.into(); 3]))
                    .with("Rotation", List(vec![0.0f32.into(); 2]))
                    .with("UUID", Tag::IntArray(vec![9, 9, 9, 9]))
                    .with("battery", 7),
            ));
        }
    })?;
    edit_region(&overworld.join("poi/r.0.0.mca"), (0, 0), |root| {
        let record = Compound::new()
            .with("type", format!("{NS}:station"))
            .with("pos", Tag::IntArray(vec![0, 199, 0]))
            .with("free_tickets", 0);
        if !matches!(root.get("Sections"), Some(Tag::Compound(_))) {
            root.insert("Sections", Compound::new());
        }
        let Some(Tag::Compound(sections)) = root.get_mut("Sections") else {
            return;
        };
        sections.insert(
            "12",
            Compound::new()
                .with("Valid", true)
                .with("Records", List(vec![Tag::Compound(record)])),
        );
    })?;
    for entry in std::fs::read_dir(world.join("players/data"))
        .map_err(|e| format!("players/data: {e}"))?
        .flatten()
    {
        if entry.path().extension().is_some_and(|e| e == "dat") {
            edit_dat(&entry.path(), |root| {
                root.insert("neoforge:attachments", Compound::new().with("mana", 9));
                if let Some(Tag::List(List(items))) = root.get_mut("Inventory") {
                    items.push(Tag::Compound(
                        Compound::new()
                            .with("Slot", 30i8)
                            .with("id", format!("{NS}:wrench"))
                            .with("count", 1),
                    ));
                }
            })?;
        }
    }
    Ok(())
}

/// The mod data of chunk 0, 0: chunk and section fields, an unknown block and biome, a block
/// entity of an unknown type, an unknown field and unknown items in known block entities.
fn chunk(root: &mut Compound) {
    root.insert(format!("{NS}:chunk"), Compound::new().with("energy", 5));
    if let Some(Tag::List(List(sections))) = root.get_mut("sections") {
        for section in sections.iter_mut() {
            let Tag::Compound(s) = section else { continue };
            if s.get("Y").and_then(Tag::as_i64) != Some(12) {
                continue;
            }
            s.insert(format!("{NS}:section"), 1i8);
            rename_palette(s, "block_states", "minecraft:stone", &format!("{NS}:ore"));
            if let Some(Tag::Compound(biomes)) = s.get_mut("biomes")
                && let Some(Tag::List(List(palette))) = biomes.get_mut("palette")
                && let Some(first) = palette.first_mut()
            {
                *first = Tag::from(format!("{NS}:biome"));
            }
        }
    }
    if let Some(Tag::List(List(block_entities))) = root.get_mut("block_entities") {
        for be in block_entities.iter_mut() {
            let Tag::Compound(be) = be else { continue };
            match be.get("id").and_then(Tag::as_str) {
                Some("minecraft:chest") => {
                    be.insert("neoforge:attachments", Compound::new().with("owner", "x"));
                }
                Some("minecraft:barrel") => {
                    if let Some(Tag::List(List(items))) = be.get_mut("Items") {
                        items.push(Tag::Compound(
                            Compound::new()
                                .with("Slot", 4i8)
                                .with("id", format!("{NS}:wrench"))
                                .with("count", 1),
                        ));
                        items.push(Tag::Compound(
                            Compound::new()
                                .with("Slot", 5i8)
                                .with("id", "minecraft:stick")
                                .with("count", 1)
                                .with(
                                    "components",
                                    Compound::new().with(format!("{NS}:energy"), 5),
                                ),
                        ));
                    }
                }
                _ => {}
            }
        }
        block_entities.push(Tag::Compound(
            Compound::new()
                .with("id", format!("{NS}:machine"))
                .with("x", 0)
                .with("y", 199)
                .with("z", 0)
                .with("keepPacked", false)
                .with("energy", 100),
        ));
    }
}

/// Renames a palette entry of a paletted container (`block_states`).
fn rename_palette(section: &mut Compound, container: &str, from: &str, to: &str) {
    if let Some(Tag::Compound(c)) = section.get_mut(container)
        && let Some(Tag::List(List(palette))) = c.get_mut("palette")
    {
        for entry in palette.iter_mut() {
            if let Tag::Compound(e) = entry
                && e.get("Name").and_then(Tag::as_str) == Some(from)
            {
                e.insert("Name", to);
            }
        }
    }
}

pub(super) fn read_dat(path: &Path) -> Result<Compound> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(bytes.as_slice())
        .read_to_end(&mut raw)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&raw).map_err(|e| format!("{}: {e}", path.display()))
}

fn write_dat(path: &Path, root: &Compound) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&serialize(root)?)
        .and_then(|()| gz.finish())
        .and_then(|bytes| std::fs::write(path, bytes))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn edit_dat(path: &Path, edit: impl FnOnce(&mut Compound)) -> Result<()> {
    let mut root = read_dat(path)?;
    edit(&mut root);
    write_dat(path, &root)
}

fn parse(raw: &[u8]) -> Result<Compound> {
    hybrid_nbt::read::read_named(&mut &raw[..], &mut hybrid_nbt::read::Budget::file())
        .map_err(|e| format!("NBT: {e:?}"))
}

fn serialize(root: &Compound) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    hybrid_nbt::write::write_named("", root, &mut out).map_err(|e| format!("NBT: {e:?}"))?;
    Ok(out)
}

/// Rewrites the record of chunk `pos` (region-local) of a region file with `edit` applied; the
/// other records are copied as they are.
fn edit_region(
    path: &Path,
    (x, z): (usize, usize),
    edit: impl FnOnce(&mut Compound),
) -> Result<()> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let header = bytes
        .get(..8192)
        .ok_or(format!("{}: no region header", path.display()))?;
    let mut records: Vec<Option<Vec<u8>>> = vec![None; 1024];
    for (i, record) in records.iter_mut().enumerate() {
        let entry = header.get(i * 4..i * 4 + 4).unwrap_or(&[0; 4]);
        let offset = u32::from_be_bytes([entry[0], entry[1], entry[2], entry[3]]);
        if offset == 0 {
            continue;
        }
        let start = (offset >> 8) as usize * 4096;
        let len = bytes
            .get(start..start + 4)
            .map(|l| u32::from_be_bytes([l[0], l[1], l[2], l[3]]) as usize)
            .ok_or(format!("{}: record {i} out of range", path.display()))?;
        *record = Some(
            bytes
                .get(start + 4..start + 4 + len)
                .ok_or(format!("{}: record {i} truncated", path.display()))?
                .to_vec(),
        );
    }
    let index = z * 32 + x;
    let record = records
        .get_mut(index)
        .and_then(Option::as_mut)
        .ok_or(format!("{}: no chunk {x}, {z}", path.display()))?;
    if record.first() != Some(&2) {
        return Err(format!("{}: chunk {x}, {z} is not zlib", path.display()));
    }
    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(&record[1..])
        .read_to_end(&mut raw)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut root = parse(&raw)?;
    edit(&mut root);
    let mut z_out = flate2::write::ZlibEncoder::new(vec![2u8], flate2::Compression::default());
    z_out
        .write_all(&serialize(&root)?)
        .map_err(|e| e.to_string())?;
    *record = z_out.finish().map_err(|e| e.to_string())?;

    let mut out = vec![0u8; 8192];
    out[4096..8192].copy_from_slice(&header[4096..8192]);
    for (i, record) in records.iter().enumerate() {
        let Some(record) = record else { continue };
        let sector = out.len() / 4096;
        let len = u32::try_from(record.len()).map_err(|e| e.to_string())?;
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(record);
        out.resize(out.len().div_ceil(4096) * 4096, 0);
        let count = out.len() / 4096 - sector;
        let entry = ((sector as u32) << 8) | count as u32;
        out[i * 4..i * 4 + 4].copy_from_slice(&entry.to_be_bytes());
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}
