//! The record-by-record comparison of two world folders (`cargo xtask roundtrip`, #476):
//! chunks, entities and POI of the region files, `.dat` files and JSON files (stats,
//! advancements), grouped by a normalised path (list items by UUID, position, slot or id).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the Anvil and NBT binary formats: sizes, offsets, signed bytes and packed words"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use crate::Result;

#[derive(Clone, Debug, PartialEq)]
enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(String),
    List(Vec<Tag>),
    Compound(BTreeMap<String, Tag>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
    /// A JSON scalar (stats, advancements).
    Json(serde_json::Value),
}

impl Tag {
    fn type_name(&self) -> &'static str {
        match self {
            Tag::Byte(_) => "b",
            Tag::Short(_) => "s",
            Tag::Int(_) => "i",
            Tag::Long(_) => "l",
            Tag::Float(_) => "f",
            Tag::Double(_) => "d",
            Tag::ByteArray(_) => "B[]",
            Tag::String(_) => "str",
            Tag::List(_) => "list",
            Tag::Compound(_) => "c",
            Tag::IntArray(_) => "I[]",
            Tag::LongArray(_) => "L[]",
            Tag::Json(_) => "json",
        }
    }

    fn show(&self) -> String {
        let arr = |n: usize, s: String| {
            if n > 6 {
                format!("[{n} {}]", self.type_name())
            } else {
                s
            }
        };
        let s = match self {
            Tag::Compound(m) => format!("{{{}}}", m.keys().cloned().collect::<Vec<_>>().join(",")),
            Tag::List(l) => format!("[{}]", l.len()),
            Tag::ByteArray(v) => arr(v.len(), format!("{v:?}B[]")),
            Tag::IntArray(v) => arr(v.len(), format!("{v:?}I[]")),
            Tag::LongArray(v) => arr(v.len(), format!("{v:?}L[]")),
            Tag::Byte(v) => format!("{v}b"),
            Tag::Short(v) => format!("{v}s"),
            Tag::Int(v) => format!("{v}i"),
            Tag::Long(v) => format!("{v}l"),
            Tag::Float(v) => format!("{v}f"),
            Tag::Double(v) => format!("{v}d"),
            Tag::String(v) => format!("{v:?}"),
            Tag::Json(v) => v.to_string(),
        };
        s.chars().take(160).collect()
    }

    /// The text of a string or JSON scalar.
    fn scalar_text(&self) -> Option<String> {
        match self {
            Tag::String(s) => Some(s.clone()),
            Tag::Json(v) => Some(v.to_string()),
            _ => None,
        }
    }
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        let s = self.b.get(self.i..self.i + n).ok_or("truncated NBT")?;
        self.i += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn arr<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut a = [0u8; N];
        a.copy_from_slice(self.take(N)?);
        Ok(a)
    }
    fn len(&mut self) -> Result<usize> {
        Ok(i32::from_be_bytes(self.arr()?).max(0) as usize)
    }
    fn string(&mut self) -> Result<String> {
        let n = u16::from_be_bytes(self.arr()?) as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    fn tag(&mut self, t: u8) -> Result<Tag> {
        Ok(match t {
            1 => Tag::Byte(i8::from_be_bytes(self.arr()?)),
            2 => Tag::Short(i16::from_be_bytes(self.arr()?)),
            3 => Tag::Int(i32::from_be_bytes(self.arr()?)),
            4 => Tag::Long(i64::from_be_bytes(self.arr()?)),
            5 => Tag::Float(f32::from_be_bytes(self.arr()?)),
            6 => Tag::Double(f64::from_be_bytes(self.arr()?)),
            7 => {
                let n = self.len()?;
                Tag::ByteArray(self.take(n)?.iter().map(|&b| b as i8).collect())
            }
            8 => Tag::String(self.string()?),
            9 => {
                let et = self.u8()?;
                let n = self.len()?;
                let mut v = Vec::with_capacity(n.min(1 << 16));
                for _ in 0..n {
                    v.push(self.tag(et)?);
                }
                Tag::List(v)
            }
            10 => {
                let mut m = BTreeMap::new();
                loop {
                    let et = self.u8()?;
                    if et == 0 {
                        break Tag::Compound(m);
                    }
                    let k = self.string()?;
                    let v = self.tag(et)?;
                    m.insert(k, v);
                }
            }
            11 => {
                let n = self.len()?;
                let mut v = Vec::with_capacity(n.min(1 << 16));
                for _ in 0..n {
                    v.push(i32::from_be_bytes(self.arr()?));
                }
                Tag::IntArray(v)
            }
            12 => {
                let n = self.len()?;
                let mut v = Vec::with_capacity(n.min(1 << 16));
                for _ in 0..n {
                    v.push(i64::from_be_bytes(self.arr()?));
                }
                Tag::LongArray(v)
            }
            t => return Err(format!("NBT tag type {t}")),
        })
    }
}

/// A named root compound.
fn nbt_root(b: &[u8]) -> Result<Tag> {
    let mut r = Reader { b, i: 0 };
    if r.u8()? != 10 {
        return Err("NBT root is no compound".into());
    }
    r.string()?;
    r.tag(10)
}

fn inflate(data: &[u8], gzip: bool) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let r: std::io::Result<usize> = if gzip {
        flate2::read::GzDecoder::new(data).read_to_end(&mut out)
    } else {
        flate2::read::ZlibDecoder::new(data).read_to_end(&mut out)
    };
    r.map_err(|e| format!("inflate: {e}"))?;
    Ok(out)
}

fn load_dat(p: &Path) -> Result<Tag> {
    let b = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let b = if b.starts_with(&[0x1f, 0x8b]) {
        inflate(&b, true)?
    } else {
        b
    };
    let mut root = nbt_root(&b).map_err(|e| format!("{}: {e}", p.display()))?;
    if p.ends_with("data/minecraft/scoreboard.dat") {
        normalize_scoreboard(&mut root);
    }
    Ok(root)
}

// Vanilla leaves an unchanged scoreboard at its original data version. Compare its
// legacy JSON text and string attributes with the NBT components an upgrade writes.
fn normalize_scoreboard(root: &mut Tag) {
    let Tag::Compound(root) = root else { return };
    if !matches!(root.get("DataVersion"), Some(Tag::Int(v)) if *v < 4290) {
        return;
    }
    let Some(Tag::Compound(data)) = root.get_mut("data") else {
        return;
    };
    for (list, fields) in [
        ("Objectives", &["DisplayName"][..]),
        (
            "Teams",
            &["DisplayName", "MemberNamePrefix", "MemberNameSuffix"][..],
        ),
        ("PlayerScores", &["display"][..]),
    ] {
        let Some(Tag::List(entries)) = data.get_mut(list) else {
            continue;
        };
        for entry in entries {
            let Tag::Compound(entry) = entry else {
                continue;
            };
            for field in fields {
                let Some(tag) = entry.get_mut(*field) else {
                    continue;
                };
                let Tag::String(json) = tag else { continue };
                if let Ok(value) = serde_json::from_str::<String>(json) {
                    *tag = Tag::String(value);
                } else if let Ok(attrs) = serde_json::from_str::<BTreeMap<String, String>>(json) {
                    *tag = Tag::Compound(
                        attrs
                            .into_iter()
                            .map(|(k, v)| (k, Tag::String(v)))
                            .collect(),
                    );
                }
            }
        }
    }
}

/// The chunks (or entity/POI records) of a region file by position.
fn load_region(path: &Path) -> Result<BTreeMap<(i32, i32), Tag>> {
    let mut out = BTreeMap::new();
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() < 8192 {
        return Ok(out);
    }
    let name = path
        .file_name()
        .map(|len| len.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut parts = name.split('.').skip(1);
    let (Some(rx), Some(rz)) = (
        parts.next().and_then(|v| v.parse::<i32>().ok()),
        parts.next().and_then(|v| v.parse::<i32>().ok()),
    ) else {
        return Ok(out);
    };
    for i in 0..1024usize {
        let off = u32::from_be_bytes([
            bytes[i * 4],
            bytes[i * 4 + 1],
            bytes[i * 4 + 2],
            bytes[i * 4 + 3],
        ]);
        if off == 0 {
            continue;
        }
        let (cx, cz) = (rx * 32 + (i % 32) as i32, rz * 32 + (i / 32) as i32);
        let start = (off >> 8) as usize * 4096;
        let Some(head) = bytes.get(start..start + 5) else {
            out.insert((cx, cz), Tag::String("truncated".into()));
            continue;
        };
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let mut compression = head[4];
        let external;
        let data: &[u8] = if compression & 128 != 0 {
            compression &= 127;
            let ext = path.with_file_name(format!("compression.{cx}.{cz}.mcc"));
            external = std::fs::read(&ext).map_err(|e| format!("{}: {e}", ext.display()))?;
            &external
        } else {
            bytes
                .get(start + 5..start + 4 + len)
                .ok_or(format!("{}: truncated chunk", path.display()))?
        };
        let raw = match compression {
            1 => inflate(data, true)?,
            2 => inflate(data, false)?,
            3 => data.to_vec(),
            compression => {
                out.insert((cx, cz), Tag::String(format!("compression {compression}")));
                continue;
            }
        };
        out.insert(
            (cx, cz),
            nbt_root(&raw).map_err(|e| format!("{} {cx},{cz}: {e}", path.display()))?,
        );
    }
    Ok(out)
}

fn load_json(p: &Path) -> Result<Tag> {
    fn conv(v: serde_json::Value) -> Tag {
        match v {
            serde_json::Value::Object(m) => {
                Tag::Compound(m.into_iter().map(|(k, v)| (k, conv(v))).collect())
            }
            serde_json::Value::Array(a) => Tag::List(a.into_iter().map(conv).collect()),
            v => Tag::Json(v),
        }
    }
    Ok(conv(crate::read_json(p)?))
}

/// The kind of a value only `side` has: an empty list is `only <side> empty`, so the allow-list
/// can accept a format's empty list without accepting lost contents.
fn only(side: &str, value: &Tag) -> &'static str {
    let empty = matches!(value, Tag::List(l) if l.is_empty());
    match (side, empty) {
        ("A", true) => "only A empty",
        ("A", false) => "only A",
        (_, true) => "only B empty",
        (_, false) => "only B",
    }
}

/// One group of differences: same normalised path and kind.
#[derive(Clone)]
pub(super) struct Group {
    pub(super) count: usize,
    pub(super) path: String,
    pub(super) example: String,
}

/// Groups by (normalised path, kind).
pub(super) type Groups = BTreeMap<(String, String), Group>;

struct Diff {
    groups: Groups,
}

impl Diff {
    fn add(&mut self, path: &str, norm: &str, kind: &str, example: String) {
        let g = self
            .groups
            .entry((norm.to_owned(), kind.to_owned()))
            .or_insert_with(|| Group {
                count: 0,
                path: path.to_owned(),
                example,
            });
        g.count += 1;
    }

    fn tag(&mut self, a: Option<&Tag>, b: Option<&Tag>, path: &str, norm: &str) {
        let (a, b) = match (a, b) {
            (Some(a), Some(b)) => (a, b),
            (Some(a), None) => return self.add(path, norm, only("A", a), a.show()),
            (None, Some(b)) => return self.add(path, norm, only("B", b), b.show()),
            (None, None) => return,
        };
        if std::mem::discriminant(a) != std::mem::discriminant(b) {
            return self.add(path, norm, "type", format!("{} -> {}", a.show(), b.show()));
        }
        match (a, b) {
            (Tag::Compound(x), Tag::Compound(y))
                if a != b
                    && let Some(cells) = paletted_cells(path)
                    && let (Some(ca), Some(cb)) = (unpack(x, cells), unpack(y, cells)) =>
            {
                self.cells(&ca, &cb, path, norm);
            }
            (Tag::Compound(x), Tag::Compound(y)) => {
                let keys: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
                for k in keys {
                    self.tag(
                        x.get(k),
                        y.get(k),
                        &format!("{path}/{k}"),
                        &format!("{norm}/{k}"),
                    );
                }
            }
            (Tag::List(x), Tag::List(y)) => self.list(x, y, path, norm),
            (Tag::Float(x), Tag::Float(y)) => {
                self.float(f64::from(*x), f64::from(*y), a, b, path, norm);
            }
            (Tag::Double(x), Tag::Double(y)) => self.float(*x, *y, a, b, path, norm),
            _ if a != b => self.add(path, norm, "value", format!("{} -> {}", a.show(), b.show())),
            _ => {}
        }
    }

    /// Block states or biomes compared cell by cell: palette order and packing are format.
    fn cells(&mut self, a: &[&Tag], b: &[&Tag], path: &str, norm: &str) {
        let differ: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
        if let Some(&first) = differ.first() {
            let example = format!(
                "{} cells, e.g. #{first}: {} -> {}",
                differ.len(),
                cell_text(a[first]),
                cell_text(b[first])
            );
            self.add(path, norm, "value", example);
        }
    }

    fn float(&mut self, x: f64, y: f64, a: &Tag, b: &Tag, path: &str, norm: &str) {
        if (x - y).abs() > 1e-4 * x.abs().max(1.0) {
            self.add(path, norm, "value", format!("{} -> {}", a.show(), b.show()));
        }
    }

    fn list(&mut self, x: &[Tag], y: &[Tag], path: &str, norm: &str) {
        let texts = |l: &[Tag]| l.iter().map(Tag::scalar_text).collect::<Option<Vec<_>>>();
        if !x.is_empty()
            && !y.is_empty()
            && let (Some(mut sa), Some(mut sb)) = (texts(x), texts(y))
        {
            sa.sort();
            sb.sort();
            if sa != sb {
                let (ua, ub): (BTreeSet<_>, BTreeSet<_>) =
                    (sa.iter().collect(), sb.iter().collect());
                for v in ua.difference(&ub) {
                    self.add(
                        &format!("{path}[]"),
                        &format!("{norm}[]"),
                        "only A",
                        (*v).clone(),
                    );
                }
                for v in ub.difference(&ua) {
                    self.add(
                        &format!("{path}[]"),
                        &format!("{norm}[]"),
                        "only B",
                        (*v).clone(),
                    );
                }
                if ua == ub {
                    self.add(path, norm, "len", format!("{} -> {}", x.len(), y.len()));
                }
            }
            return;
        }
        let keys = |l: &[Tag]| -> Option<Vec<(String, String)>> {
            let k: Vec<(String, String)> = l.iter().map(key_of).collect::<Option<_>>()?;
            let unique: BTreeSet<&String> = k.iter().map(|(full, _)| full).collect();
            (unique.len() == k.len()).then_some(k)
        };
        if !x.is_empty()
            && let (Some(ka), Some(kb)) = (keys(x), keys(y))
        {
            let ma: BTreeMap<&String, (&String, &Tag)> =
                ka.iter().zip(x).map(|((f, n), t)| (f, (n, t))).collect();
            let mb: BTreeMap<&String, (&String, &Tag)> =
                kb.iter().zip(y).map(|((f, n), t)| (f, (n, t))).collect();
            let all: BTreeSet<&&String> = ma.keys().chain(mb.keys()).collect();
            for k in all {
                let (na, ta) = ma
                    .get(*k)
                    .map_or((None, None), |(n, t)| (Some(*n), Some(*t)));
                let (nb, tb) = mb
                    .get(*k)
                    .map_or((None, None), |(n, t)| (Some(*n), Some(*t)));
                let n = na.or(nb).map_or("[]", String::as_str);
                self.tag(ta, tb, &format!("{path}[{k}]"), &format!("{norm}{n}"));
            }
            return;
        }
        if x.len() != y.len() {
            self.add(path, norm, "len", format!("{} -> {}", x.len(), y.len()));
        }
        for i in 0..x.len().max(y.len()) {
            self.tag(
                x.get(i),
                y.get(i),
                &format!("{path}[{i}]"),
                &format!("{norm}[]"),
            );
        }
    }
}

/// The cells of a paletted container at `path` (a section's `block_states`, `biomes` (per
/// block since 26.4) or `noise_biomes`) with the fewest bits per entry.
fn paletted_cells(path: &str) -> Option<(usize, u32)> {
    if path.ends_with("/block_states") {
        Some((4096, 4))
    } else if path.ends_with("/biomes") {
        Some((4096, 1))
    } else if path.ends_with("/noise_biomes") {
        Some((64, 1))
    } else {
        None
    }
}

/// The palette entry of every cell of a paletted container (Anvil layout: entries do not span
/// longs); `None` if it is not one.
fn unpack(m: &BTreeMap<String, Tag>, (cells, min_bits): (usize, u32)) -> Option<Vec<&Tag>> {
    let Some(Tag::List(palette)) = m.get("palette") else {
        return None;
    };
    let palette: Vec<&Tag> = palette.iter().map(unwrapped).collect();
    let first = *palette.first()?;
    let Some(Tag::LongArray(data)) = m.get("data") else {
        return Some(vec![first; cells]);
    };
    let len = u32::try_from(palette.len()).ok()?;
    let bits = (len - 1).bit_width().max(min_bits);
    let per_long = (64 / bits) as usize;
    let mask = (1u64 << bits) - 1;
    (0..cells)
        .map(|i| {
            let word = *data.get(i / per_long)? as u64;
            let index = (word >> ((i % per_long) as u32 * bits)) & mask;
            palette.get(usize::try_from(index).ok()?).copied()
        })
        .collect()
}

/// An element of a list of mixed types, which NBT stores wrapped as `{"": value}`.
fn unwrapped(t: &Tag) -> &Tag {
    match t {
        Tag::Compound(m) if m.len() == 1 => m.get("").unwrap_or(t),
        _ => t,
    }
}

/// A block state (`Name`/`id` with properties) or biome as text.
fn cell_text(t: &Tag) -> String {
    let Tag::Compound(m) = t else {
        return t.show();
    };
    let name = ["Name", "id"]
        .iter()
        .find_map(|k| m.get(*k).and_then(Tag::scalar_text))
        .unwrap_or_default();
    match m.get("Properties").or_else(|| m.get("properties")) {
        Some(Tag::Compound(props)) => {
            let p: Vec<String> = props
                .iter()
                .map(|(k, v)| format!("{k}={}", v.scalar_text().unwrap_or_default()))
                .collect();
            format!("{name}[{}]", p.join(","))
        }
        _ => name,
    }
}

/// A stable key of a compound in a list (UUID, position, Y, slot, id) with its normalised
/// form.
fn key_of(t: &Tag) -> Option<(String, String)> {
    let Tag::Compound(m) = t else { return None };
    let text = |k: &str| match m.get(k)? {
        Tag::Byte(v) => Some(v.to_string()),
        Tag::Short(v) => Some(v.to_string()),
        Tag::Int(v) => Some(v.to_string()),
        Tag::Long(v) => Some(v.to_string()),
        Tag::String(v) => Some(v.clone()),
        Tag::IntArray(v) => Some(format!("{v:?}")),
        other => Some(other.show()),
    };
    if let Some(u) = text("UUID") {
        return Some((format!("U{u}"), "[U]".into()));
    }
    if m.contains_key("id")
        && let (Some(x), Some(y), Some(z)) = (text("x"), text("y"), text("z"))
    {
        return Some((format!("P{x},{y},{z}"), "[P]".into()));
    }
    if !m.contains_key("id")
        && !m.contains_key("X")
        && let Some(y) = text("Y")
    {
        return Some((format!("Y{y}"), "[]".into()));
    }
    if let Some(s) = text("Slot") {
        return Some((format!("S{s}"), "[]".into()));
    }
    if let Some(Tag::String(id)) = m.get("id") {
        return Some((format!("I{id}"), format!("[I{id}]")));
    }
    if m.contains_key("item")
        && let Some(s) = text("slot")
    {
        return Some((format!("s{s}"), "[]".into()));
    }
    None
}

fn is_full(chunk: &Tag) -> bool {
    let Tag::Compound(m) = chunk else {
        return false;
    };
    // `Status` before 26.4.
    let status = m.get("status").or_else(|| m.get("Status"));
    matches!(status, Some(Tag::String(s)) if s == "minecraft:full")
}

/// The files of a world folder by relative path (without data packs).
fn world_files(w: &Path) -> BTreeMap<String, PathBuf> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<String, PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if e.file_name() != "datapacks" {
                    walk(&p, base, out);
                }
            } else if let Ok(rel) = p.strip_prefix(base) {
                out.insert(rel.to_string_lossy().replace('\\', "/"), p);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(w, w, &mut out);
    out
}

/// Files that are no game data: locks, backups, server-specific config and markers.
fn skipped(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    rel.contains("hybrid")
        || rel.contains("vanillite")
        || rel.contains("world-format")
        || name == "session.lock"
        || name == "uid.dat"
        || name == "paper-world.yml"
        || name.ends_with("_old")
        || name.ends_with(".json.tmp")
        || has_extension(name, "mcc")
        || (name == "level.dat" && rel != "level.dat")
}

/// Replaces UUIDs in a file path (player files).
fn norm_file(rel: &str) -> String {
    let mut out = String::new();
    let b = rel.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let is_uuid = b.len() >= i + 36
            && b[i..i + 36].iter().enumerate().all(|(j, c)| {
                if [8, 13, 18, 23].contains(&j) {
                    *c == b'-'
                } else {
                    c.is_ascii_hexdigit()
                }
            });
        if is_uuid {
            out.push_str("<uuid>");
            i += 36;
        } else {
            out.push(b[i] as char);
            i += 1;
        }
    }
    out
}

/// Compares two world folders record by record.
pub(super) fn diff_worlds(a: &Path, b: &Path) -> Result<Groups> {
    let (fa, fb) = (world_files(a), world_files(b));
    let mut d = Diff {
        groups: Groups::new(),
    };
    let all: BTreeSet<&String> = fa.keys().chain(fb.keys()).collect();
    for rel in all {
        if skipped(rel) {
            continue;
        }
        let norm = norm_file(rel);
        let (Some(pa), Some(pb)) = (fa.get(rel), fb.get(rel)) else {
            let kind = if fa.contains_key(rel) {
                "file only A"
            } else {
                "file only B"
            };
            d.add(rel, &norm, kind, String::new());
            continue;
        };
        if has_extension(rel, "mca") {
            let (ra, rb) = (load_region(pa)?, load_region(pb)?);
            let chunks: BTreeSet<&(i32, i32)> = ra.keys().chain(rb.keys()).collect();
            let rnorm = match norm.rsplit_once('/') {
                Some((dir, _)) => format!("{dir}/r.mca@"),
                None => "r.mca@".to_owned(),
            };
            let terrain = rel.starts_with("region/") || rel.contains("/region/");
            for c in chunks {
                // Only full chunks are compared: the other server may generate a chunk further
                // or new chunks around the player.
                if terrain && !ra.get(c).is_some_and(is_full) {
                    continue;
                }
                d.tag(
                    ra.get(c),
                    rb.get(c),
                    &format!("{rel}@{},{}", c.0, c.1),
                    &rnorm,
                );
            }
        } else if has_extension(rel, "dat") {
            d.tag(Some(&load_dat(pa)?), Some(&load_dat(pb)?), rel, &norm);
        } else if has_extension(rel, "json") {
            d.tag(Some(&load_json(pa)?), Some(&load_json(pb)?), rel, &norm);
        } else if std::fs::read(pa).ok() != std::fs::read(pb).ok() {
            // Files of other kinds (of mods, other servers) must stay as they are.
            d.add(rel, &norm, "bytes", String::new());
        }
    }
    Ok(d.groups)
}

pub(super) fn render(groups: &Groups) -> String {
    let mut s = String::new();
    let mut total = 0;
    for ((norm, kind), g) in groups {
        total += g.count;
        let _ = writeln!(
            s,
            "{:5}  {kind:<8} {norm}\n         e.g. {}: {}",
            g.count, g.path, g.example
        );
    }
    let _ = writeln!(s, "{total} differences in {} groups", groups.len());
    s
}

/// Whether a file name has this extension (world files are named in lower case).
fn has_extension(name: &str, extension: &str) -> bool {
    Path::new(name).extension().is_some_and(|e| e == extension)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_keyed_by_uuid() {
        let ent = |u: i32, f: f32| {
            Tag::Compound(BTreeMap::from([
                ("UUID".to_owned(), Tag::IntArray(vec![u, 0, 0, 0])),
                ("Fire".to_owned(), Tag::Float(f)),
            ]))
        };
        let mut d = Diff {
            groups: Groups::new(),
        };
        d.list(
            &[ent(1, 0.0), ent(2, 0.0)],
            &[ent(2, 0.0), ent(1, 3.0)],
            "e",
            "e",
        );
        let keys: Vec<_> = d.groups.keys().cloned().collect();
        assert_eq!(keys, [("e[U]/Fire".to_owned(), "value".to_owned())]);
    }

    #[test]
    fn lost_contents_are_not_an_empty_list() {
        let items = |n: usize| {
            Tag::Compound(BTreeMap::from([(
                "Items".to_owned(),
                Tag::List(vec![Tag::String("x".to_owned()); n]),
            )]))
        };
        let mut d = Diff {
            groups: Groups::new(),
        };
        let none = Tag::Compound(BTreeMap::new());
        d.tag(Some(&items(0)), Some(&none), "a", "a");
        d.tag(Some(&none), Some(&items(1)), "b", "b");
        let keys: Vec<_> = d.groups.keys().cloned().collect();
        assert_eq!(
            keys,
            [
                ("a/Items".to_owned(), "only A empty".to_owned()),
                ("b/Items".to_owned(), "only B".to_owned())
            ]
        );
    }

    #[test]
    fn block_states_compare_by_cell() {
        let text = |v: &str| Tag::String(v.to_owned());
        let container = |palette: Vec<Tag>, word: i64| {
            Tag::Compound(BTreeMap::from([
                ("palette".to_owned(), Tag::List(palette)),
                ("data".to_owned(), Tag::LongArray(vec![word; 256])),
            ]))
        };
        // Cells alternate a, b (4 bits each): 0x10 repeated, and with the palette swapped 0x01.
        let a = container(vec![text("a"), text("b")], 0x1010_1010_1010_1010);
        let b = container(vec![text("b"), text("a")], 0x0101_0101_0101_0101);
        let mut d = Diff {
            groups: Groups::new(),
        };
        d.tag(Some(&a), Some(&b), "x/block_states", "x/block_states");
        assert!(d.groups.is_empty());
        let c = container(vec![text("a"), text("c")], 0x1010_1010_1010_1010);
        d.tag(Some(&a), Some(&c), "x/block_states", "x/block_states");
        assert_eq!(d.groups.len(), 1);
    }
}
