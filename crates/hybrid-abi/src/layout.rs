//! The ABI as data: every type alias, constant group, record and interface with its
//! documentation, field offsets and function signatures, and the compatibility rules between two
//! versions of it.
//!
//! The ABI is checked in units, each with its own version and snapshot under `snapshots/`: the
//! core (`core.snapshot`) and each interface with its records and constants
//! (`<area>.snapshot`). [`check`] compares a unit with its snapshot:
//!
//! - removing or changing a declaration, a field, a function, its type, its offset or a record's
//!   size or alignment is a **breaking** change and is refused: plugins and hosts built against
//!   an earlier version must keep working, so the ABI only grows and the major version stays;
//! - appending fields at the end of a record or functions at the end of a table and adding
//!   declarations is an **extension** and needs a new minor version; the snapshot is then
//!   recorded again (`HYBRID_BLESS=1 cargo test -p hybrid-abi`);
//! - every snapshot belongs to a unit: a unit is never dropped.

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write as _;

/// A type alias.
#[derive(Debug, Clone, Copy)]
pub struct TypeLayout {
    /// Name.
    pub name: &'static str,
    /// The aliased type as written.
    pub definition: &'static str,
    /// Documentation lines.
    pub docs: &'static [&'static str],
}

/// A group of constants (a module of them).
#[derive(Debug, Clone, Copy)]
pub struct GroupLayout {
    /// Name.
    pub name: &'static str,
    /// The constants' type.
    pub ty: &'static str,
    /// Documentation lines.
    pub docs: &'static [&'static str],
}

/// A constant.
#[derive(Debug, Clone, Copy)]
pub struct ConstLayout {
    /// `group::NAME`.
    pub name: &'static str,
    /// Its type.
    pub ty: &'static str,
    /// Its value.
    pub value: i64,
    /// Documentation lines.
    pub docs: &'static [&'static str],
}

/// A field of a record.
#[derive(Debug, Clone, Copy)]
pub struct FieldLayout {
    /// Name.
    pub name: &'static str,
    /// Type as written.
    pub ty: &'static str,
    /// Offset in bytes.
    pub offset: usize,
    /// Documentation lines.
    pub docs: &'static [&'static str],
}

/// A `repr(C)` record.
#[derive(Debug, Clone, Copy)]
pub struct StructLayout {
    /// Name.
    pub name: &'static str,
    /// Size in bytes.
    pub size: usize,
    /// Alignment in bytes.
    pub align: usize,
    /// Documentation lines.
    pub docs: &'static [&'static str],
    /// Fields in declaration order.
    pub fields: &'static [FieldLayout],
}

/// A parameter of an interface function.
#[derive(Debug, Clone, Copy)]
pub struct ParamLayout {
    /// Name.
    pub name: &'static str,
    /// Type as written in the definition (`Uuid`, `In<Location>`).
    pub ty: &'static str,
}

/// A function of an interface table.
#[derive(Debug, Clone, Copy)]
pub struct FunctionLayout {
    /// Name.
    pub name: &'static str,
    /// Documentation lines.
    pub docs: &'static [&'static str],
    /// The owner annotation (`global`, `read(entity)`, `write(world, pos)`, `host`).
    pub owner: &'static str,
    /// Parameters.
    pub params: &'static [ParamLayout],
    /// The result type as written after `->`, passed as the last parameter `out`.
    pub result: Option<&'static str>,
    /// Offset of the function pointer in its table.
    pub offset: usize,
}

/// An interface: a function table with its own version.
#[derive(Debug, Clone, Copy)]
pub struct InterfaceLayout {
    /// Name, e.g. `hybrid.players`.
    pub name: &'static str,
    /// The Rust name of its table, e.g. `Players`.
    pub table: &'static str,
    /// Major version.
    pub major: u16,
    /// Minor version.
    pub minor: u16,
    /// Size of the table in bytes.
    pub size: usize,
    /// Documentation lines.
    pub docs: &'static [&'static str],
    /// Functions in table order.
    pub functions: &'static [FunctionLayout],
}

/// A unit of the ABI with one version and one snapshot.
#[derive(Debug, Clone, Copy)]
pub struct Abi {
    /// Major version.
    pub major: u16,
    /// Minor version.
    pub minor: u16,
    /// Type aliases.
    pub types: &'static [TypeLayout],
    /// Constant groups.
    pub groups: &'static [GroupLayout],
    /// Constants.
    pub consts: &'static [ConstLayout],
    /// Records.
    pub structs: &'static [StructLayout],
    /// Interfaces (one for an area, none for the core).
    pub interfaces: &'static [InterfaceLayout],
}

/// `N` items: the parts one after another (`N` is the sum of their lengths).
///
/// # Panics
///
/// At compile time when `N` does not match.
pub const fn concat<T: Copy, const N: usize>(parts: &[&[T]]) -> [T; N] {
    let mut first = 0;
    while parts[first].is_empty() {
        first += 1;
    }
    let mut out = [parts[first][0]; N];
    let (mut i, mut n) = (0, 0);
    while i < parts.len() {
        let mut j = 0;
        while j < parts[i].len() {
            out[n] = parts[i][j];
            n += 1;
            j += 1;
        }
        i += 1;
    }
    assert!(n == N, "concat: wrong length");
    out
}

/// Types as written by `stringify!`, without whitespace (its spacing differs between
/// compiler versions).
pub fn normalize(ty: &str) -> String {
    ty.chars().filter(|c| !c.is_whitespace()).collect()
}

/// A unit in the snapshot's text form. Sizes and offsets are those of the target the check
/// runs on (64-bit).
pub fn render(abi: &Abi) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "abi {}.{}", abi.major, abi.minor);
    for t in abi.types {
        let _ = writeln!(out, "type {} = {}", t.name, normalize(t.definition));
    }
    for c in abi.consts {
        let _ = writeln!(out, "const {}: {} = {}", c.name, normalize(c.ty), c.value);
    }
    for s in abi.structs {
        let _ = writeln!(out, "struct {} size={} align={}", s.name, s.size, s.align);
        for f in s.fields {
            let _ = writeln!(out, "  {}: {} @{}", f.name, normalize(f.ty), f.offset);
        }
    }
    for i in abi.interfaces {
        let _ = writeln!(out, "struct {} size={} align=8", i.table, i.size);
        for f in i.functions {
            let params: Vec<String> = f
                .params
                .iter()
                .map(|p| format!("{}:{}", p.name, normalize(p.ty)))
                .collect();
            let result = f
                .result
                .map(|r| format!("->{}", normalize(r)))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "  {}({}){} [{}] @{}",
                f.name,
                params.join(","),
                result,
                normalize(f.owner),
                f.offset
            );
        }
    }
    out
}

/// One parsed snapshot: the version and the declarations by kind and name.
#[derive(Debug, Default, PartialEq)]
struct Parsed {
    major: u16,
    minor: u16,
    /// `type X` and `const X` lines (key: the part before `=`/`:`, value: the whole line).
    items: Vec<(String, String)>,
    /// Records: name, `size=… align=…` and field lines.
    structs: Vec<(String, Layout, Vec<String>)>,
}

/// Size and alignment of a record, from its `struct` line.
#[derive(Debug, Default, PartialEq, Clone, Copy)]
struct Layout {
    size: usize,
    align: usize,
}

fn parse_layout(line: &str, rest: &str) -> Result<Layout, String> {
    let mut layout = Layout::default();
    for part in rest.split(' ').skip(1) {
        let bad = || format!("bad record line {line:?}");
        match part.split_once('=') {
            Some(("size", v)) => layout.size = v.parse().map_err(|_| bad())?,
            Some(("align", v)) => layout.align = v.parse().map_err(|_| bad())?,
            _ => return Err(bad()),
        }
    }
    Ok(layout)
}

fn parse(text: &str) -> Result<Parsed, String> {
    let mut parsed = Parsed::default();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        if let Some(version) = line.strip_prefix("abi ") {
            let (major, minor) = version
                .split_once('.')
                .ok_or_else(|| format!("bad version line {line:?}"))?;
            parsed.major = major
                .parse()
                .map_err(|_| format!("bad major in {line:?}"))?;
            parsed.minor = minor
                .parse()
                .map_err(|_| format!("bad minor in {line:?}"))?;
        } else if let Some(rest) = line.strip_prefix("struct ") {
            let name = rest.split(' ').next().unwrap_or_default();
            let layout = parse_layout(line, rest)?;
            parsed.structs.push((name.into(), layout, Vec::new()));
        } else if let Some(field) = line.strip_prefix("  ") {
            let (_, _, fields) = parsed
                .structs
                .last_mut()
                .ok_or_else(|| format!("field outside a struct: {line:?}"))?;
            fields.push(field.into());
        } else {
            // The name ends at `: ` (constants) or ` =` (types); `::` inside it is kept.
            let end = [line.find(": "), line.find(" =")]
                .into_iter()
                .flatten()
                .min()
                .unwrap_or(line.len());
            let key = line[..end].trim().into();
            parsed.items.push((key, line.into()));
        }
    }
    Ok(parsed)
}

/// How the current ABI relates to the snapshot.
#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    /// Identical.
    None,
    /// Only additions: declarations or fields appended at the end of records.
    Extension(Vec<String>),
    /// Something was removed or changed.
    Breaking(Vec<String>),
}

/// Compares the snapshot `old` with the current ABI text `new`.
pub fn compare(old: &str, new: &str) -> Result<Change, String> {
    let old = parse(old)?;
    let new = parse(new)?;
    let mut breaking = Vec::new();
    let mut added = Vec::new();
    for (key, line) in &old.items {
        match new.items.iter().find(|(k, _)| k == key) {
            Some((_, current)) if current == line => {}
            Some((_, current)) => breaking.push(format!("changed: {line} -> {current}")),
            None => breaking.push(format!("removed: {line}")),
        }
    }
    for (key, line) in &new.items {
        if !old.items.iter().any(|(k, _)| k == key) {
            added.push(format!("added: {line}"));
        }
    }
    for (name, layout, fields) in &old.structs {
        let Some((_, now, current)) = new.structs.iter().find(|(n, _, _)| n == name) else {
            breaking.push(format!("removed: struct {name}"));
            continue;
        };
        // Appended fields may grow a record; nothing else may move its size or alignment.
        let grows = current.len() > fields.len();
        if now.align != layout.align
            || now.size < layout.size
            || (!grows && now.size != layout.size)
        {
            breaking.push(format!(
                "changed: struct {name} size={} align={} -> size={} align={}",
                layout.size, layout.align, now.size, now.align
            ));
        }
        let common = fields.len().min(current.len());
        for (a, b) in fields.iter().zip(current).take(common) {
            if a != b {
                breaking.push(format!("changed: {name}.{a} -> {b}"));
            }
        }
        if current.len() < fields.len() {
            breaking.push(format!(
                "removed fields of {name}: {:?}",
                &fields[current.len()..]
            ));
        }
        for f in current.iter().skip(fields.len()) {
            added.push(format!("appended: {name}.{f}"));
        }
    }
    for (name, _, _) in &new.structs {
        if !old.structs.iter().any(|(n, _, _)| n == name) {
            added.push(format!("added: struct {name}"));
        }
    }
    Ok(if !breaking.is_empty() {
        Change::Breaking(breaking)
    } else if !added.is_empty() {
        Change::Extension(added)
    } else {
        Change::None
    })
}

/// Checks a unit against its recorded snapshot. `Ok(true)` when the snapshot must be recorded
/// again (an extension with a new minor version, or the next minor for a change of behaviour
/// only), `Ok(false)` when nothing changed; `Err` with the reason for a breaking change, a new
/// major version or a version that does not match the change.
pub fn check(abi: &Abi, snapshot: &str) -> Result<bool, String> {
    let current = render(abi);
    let old = parse(snapshot)?;
    let (major, minor) = (abi.major, abi.minor);
    if major != old.major {
        return Err(format!(
            "the major version changed to {major} (snapshot: {}): the ABI stays backward \
             compatible, so its major version never changes",
            old.major
        ));
    }
    match compare(snapshot, &current)? {
        Change::Breaking(changes) => Err(format!(
            "breaking ABI change: plugins and hosts built against the released ABI would break; \
             append instead of removing or changing:\n  {}",
            changes.join("\n  ")
        )),
        Change::None if (old.major, old.minor) == (major, minor) => Ok(false),
        // A minor that only allows more (a call accepted in more phases) needs no new layout.
        Change::None if major == old.major && minor == old.minor + 1 => Ok(true),
        Change::None => Err(format!(
            "the version changed to {major}.{minor} without an ABI change (snapshot: {}.{})",
            old.major, old.minor
        )),
        Change::Extension(changes) if minor <= old.minor => Err(format!(
            "ABI extension without a new minor version (still {major}.{minor}):\n  {}",
            changes.join("\n  ")
        )),
        Change::Extension(_) => Ok(true),
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;

    /// Compares `abi` with `snapshots/<name>.snapshot`: fails on a breaking change and on any
    /// change that is not recorded (`HYBRID_BLESS=1` records extensions).
    pub(crate) fn check_snapshot(name: &str, abi: &Abi) {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("snapshots")
            .join(std::format!("{name}.snapshot"));
        let bless = std::env::var_os("HYBRID_BLESS").is_some();
        let snapshot = std::fs::read_to_string(&path).unwrap_or_default();
        if snapshot.is_empty() && bless {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).expect("create the snapshot folder");
            }
            std::fs::write(&path, render(abi)).expect("write the ABI snapshot");
            return;
        }
        match check(abi, &snapshot) {
            Ok(false) => {}
            Ok(true) if bless => {
                std::fs::write(&path, render(abi)).expect("write the ABI snapshot");
            }
            Ok(true) => panic!(
                "{name}: the ABI changed with a correct version bump; record it with \
                 HYBRID_BLESS=1 cargo test -p hybrid-abi"
            ),
            Err(e) => panic!("{name}: {e}"),
        }
    }

    /// Every unit of the ABI against its snapshot.
    #[test]
    #[cfg_attr(
        not(target_pointer_width = "64"),
        ignore = "snapshots record 64-bit layouts"
    )]
    fn snapshots() {
        crate::embed::tests::check(check_snapshot);
        for (name, abi) in crate::UNITS {
            check_snapshot(name, abi);
        }
        // A snapshot without its unit is a unit that was dropped.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("snapshots");
        for entry in std::fs::read_dir(dir).expect("read the snapshot folder") {
            let path = entry.expect("read the snapshot folder").path();
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            assert!(
                crate::UNITS.iter().any(|(name, _)| *name == stem)
                    || crate::embed::SNAPSHOTS.contains(&stem),
                "{}: no unit of the ABI has this snapshot (a removed unit breaks plugins and \
                 hosts built against it)",
                path.display()
            );
        }
    }

    #[test]
    fn appending_is_an_extension_and_changing_is_breaking() {
        let old = "abi 1.0\nconst a::X: u32 = 1\nstruct S size=8 align=4\n  a: u32 @0\n";
        let appended = "abi 1.1\nconst a::X: u32 = 1\nconst a::Y: u32 = 2\n\
                        struct S size=8 align=4\n  a: u32 @0\n  b: u32 @4\n";
        assert!(matches!(compare(old, appended), Ok(Change::Extension(_))));
        let changed = "abi 1.1\nconst a::X: u32 = 2\nstruct S size=8 align=4\n  a: u32 @0\n";
        assert!(matches!(compare(old, changed), Ok(Change::Breaking(_))));
        let reordered =
            "abi 1.1\nconst a::X: u32 = 1\nstruct S size=8 align=4\n  b: u32 @0\n  a: u32 @4\n";
        assert!(matches!(compare(old, reordered), Ok(Change::Breaking(_))));
        let grouped = "abi 1.0\nconst a::X: u32 = 1\nconst a::Y: u32 = 2\n";
        assert!(matches!(compare(grouped, grouped), Ok(Change::None)));
        let realigned = "abi 1.1\nconst a::X: u32 = 1\nstruct S size=8 align=8\n  a: u32 @0\n";
        assert!(matches!(compare(old, realigned), Ok(Change::Breaking(_))));
        let resized = "abi 1.1\nconst a::X: u32 = 1\nstruct S size=16 align=4\n  a: u32 @0\n";
        assert!(matches!(compare(old, resized), Ok(Change::Breaking(_))));
    }

    /// Breaking changes and new majors are refused even with a version bump; extensions pass.
    #[test]
    fn only_extensions_pass_the_check() {
        const X: ConstLayout = ConstLayout {
            name: "a::X",
            ty: "u32",
            value: 1,
            docs: &[],
        };
        const Y: ConstLayout = ConstLayout {
            name: "a::Y",
            value: 2,
            ..X
        };
        let abi = |major, minor, consts| Abi {
            major,
            minor,
            types: &[],
            groups: &[],
            consts,
            structs: &[],
            interfaces: &[],
        };
        let snapshot = "abi 1.0\nconst a::X: u32 = 1\n";
        assert_eq!(check(&abi(1, 0, &[X]), snapshot), Ok(false));
        assert_eq!(check(&abi(1, 1, &[X, Y]), snapshot), Ok(true));
        assert!(check(&abi(1, 0, &[X, Y]), snapshot).is_err());
        assert!(check(&abi(2, 0, &[Y]), snapshot).is_err());
        assert!(check(&abi(1, 1, &[Y]), snapshot).is_err());
        assert!(check(&abi(2, 0, &[X]), snapshot).is_err());
    }
}
