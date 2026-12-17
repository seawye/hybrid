//! The facade check, part of `cargo xtask lints`: the other crates reach `hybrid-game` only
//! through its top-level modules.
//!
//! - **Game:** a top-level module of `hybrid-game` keeps its child modules to itself
//!   (`mod` or `pub(crate) mod`) and re-exports by name (`pub use child::Item;`) what the other
//!   crates use, so `hybrid_game::mob::Kind` names a mob kind wherever it is defined inside
//!   `mob`. A child stays a public module only as one of the [`NAMESPACES`]: families of items
//!   whose names only read well with the module in front (`level::update::ALL`).
//! - **Callers:** no other crate writes a path through a child module
//!   (`hybrid_game::mob::fam::…`), also not inside a `use` group. The compiler refuses such a
//!   path to a private module already; this check names the facade instead and also covers a child
//!   that was made public again.
//!
//! The facade is described in `docs/architecture/README.md` (Layers).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::Result;

/// The game crate's sources, relative to the repository root.
const GAME_SRC: &str = "crates/hybrid-game/src";

/// The game crate's own name in paths.
const GAME: &str = "hybrid_game::";

/// The child modules that stay public namespaces (`top::child`), with the reason.
const NAMESPACES: [(&str, &str); 4] = [
    (
        "event::codes",
        "re-exported as hooks::codes, the code groups of the hook events, one module per group like the plugin ABI's",
    ),
    ("level::update", "the `Block.UPDATE_*` flags"),
    (
        "effect::attribute_map",
        "the attribute operations (`base`, `value`, `set_base`, `add_modifier`)",
    ),
    (
        "player::using",
        "the steps of using an item (`start_hand`, `tick`, `release`, `complete`)",
    ),
];

/// The directories whose Rust files may use the game (besides the game itself).
const CALLER_DIRS: [&str; 2] = ["crates", "tools"];

/// The child modules of each top-level module: name, whether it is `pub`, and its place.
type Children = BTreeMap<String, BTreeMap<String, (bool, String)>>;

pub fn check(root: &Path) -> Result<()> {
    let children = children(&root.join(GAME_SRC))?;
    let mut problems = game_problems(&children);
    let mut files = Vec::new();
    for dir in CALLER_DIRS {
        collect(&root.join(dir), &mut files);
    }
    let game = root.join(GAME_SRC);
    for file in files
        .iter()
        .filter(|f| !f.starts_with(game.parent().unwrap_or(&game)))
    {
        let Ok(text) = std::fs::read_to_string(file) else {
            continue;
        };
        let place = file
            .strip_prefix(root)
            .unwrap_or(file)
            .display()
            .to_string();
        for (line, top, child) in deep_refs(&text) {
            let internal = children.get(&top).is_some_and(|c| c.contains_key(&child));
            if internal && !is_namespace(&top, &child) {
                problems.push(format!(
                    "{place}:{line}: `hybrid_game::{top}::{child}::…` reaches past the facade: \
                     use `hybrid_game::{top}::…` (re-export the item in `{top}`)"
                ));
            }
        }
    }
    if problems.is_empty() {
        println!("lints: other crates use hybrid-game through its facade");
        Ok(())
    } else {
        Err(format!(
            "lints: hybrid-game facade broken (see xtask/src/facade_check.rs):\n  {}",
            problems.join("\n  ")
        ))
    }
}

fn is_namespace(top: &str, child: &str) -> bool {
    NAMESPACES
        .iter()
        .any(|(name, _)| name.split_once("::") == Some((top, child)))
}

fn game_problems(children: &Children) -> Vec<String> {
    let mut problems = Vec::new();
    for (top, kids) in children {
        for (child, (public, place)) in kids {
            if *public && !is_namespace(top, child) {
                problems.push(format!(
                    "{place}: `pub mod {child}` in `{top}`: make it `pub(crate)` and re-export \
                     what the other crates use (`pub use {child}::Item;`), or list it in NAMESPACES"
                ));
            }
        }
    }
    for (name, _) in NAMESPACES {
        let public = name.split_once("::").is_some_and(|(top, child)| {
            children
                .get(top)
                .and_then(|kids| kids.get(child))
                .is_some_and(|(public, _)| *public)
        });
        if !public {
            problems.push(format!(
                "namespace `{name}` is listed in NAMESPACES but is no public child module"
            ));
        }
    }
    problems
}

/// The child modules declared in each top-level module's file (`top.rs` or `top/mod.rs`).
fn children(src: &Path) -> Result<Children> {
    let mut out = Children::new();
    let entries = std::fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let (top, file) = if path.is_dir() {
            (name.clone(), path.join("mod.rs"))
        } else if let Some(top) = name.strip_suffix(".rs") {
            (top.to_owned(), path.clone())
        } else {
            continue;
        };
        if top == "lib" {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let place = format!(
            "{GAME_SRC}/{}",
            file.strip_prefix(src).unwrap_or(&file).display()
        );
        let kids = out.entry(top).or_default();
        for (child, public, line) in declared_modules(&text) {
            kids.insert(child, (public, format!("{place}:{line}")));
        }
    }
    Ok(out)
}

/// The modules a file declares at its top level (unindented `mod x;` or `mod x {`): name,
/// whether plainly `pub`, 1-based line.
fn declared_modules(text: &str) -> Vec<(String, bool, usize)> {
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let (public, rest) = if let Some(rest) = line.strip_prefix("pub mod ") {
            (true, rest)
        } else if let Some(rest) = line
            .strip_prefix("pub(")
            .and_then(|r| r.split_once(") mod "))
            .map(|(_, r)| r)
        {
            (false, rest)
        } else if let Some(rest) = line.strip_prefix("mod ") {
            (false, rest)
        } else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            out.push((name, public, index + 1));
        }
    }
    out
}

/// The Rust files under `path`.
fn collect(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        if path.file_name().is_some_and(|n| n == "target") {
            return;
        }
        for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
            collect(&entry.path(), out);
        }
    } else if path.extension().is_some_and(|e| e == "rs") {
        out.push(path.to_path_buf());
    }
}

/// The code of `text` without line comments (doc comments included), lines kept.
fn code(text: &str) -> String {
    text.lines()
        .map(|line| line.find("//").map_or(line, |at| &line[..at]))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The paths into the game that continue past a module below the top level:
/// `hybrid_game::top::child::…`, also as `hybrid_game::top::{child::…}` in a group. Each
/// with its 1-based line, the top-level module and the child.
fn deep_refs(text: &str) -> Vec<(usize, String, String)> {
    let code = code(text);
    let bytes = code.as_bytes();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(found) = code[from..].find(GAME) {
        let at = from + found;
        from = at + GAME.len();
        if at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_') {
            continue;
        }
        let (top, after) = ident(&code, from);
        let Some(rest) = code[after..].strip_prefix("::") else {
            continue;
        };
        let line = code[..at].matches('\n').count() + 1;
        let start = after + 2;
        let mut seen = BTreeSet::new();
        if rest.starts_with('{') {
            for (child, offset) in group_heads(&code, start + 1) {
                if seen.insert(child.clone()) {
                    out.push((
                        line + code[at..offset].matches('\n').count(),
                        top.clone(),
                        child,
                    ));
                }
            }
        } else {
            let (child, end) = ident(&code, start);
            if !child.is_empty() && code[end..].starts_with("::") {
                out.push((line, top, child));
            }
        }
    }
    out
}

/// The identifier at `at` and the offset after it.
fn ident(text: &str, at: usize) -> (String, usize) {
    let name: String = text[at..]
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    let end = at + name.len();
    (name, end)
}

/// The entries of a `use` group starting at `at` (after its `{`) that continue with `::`:
/// their first identifier and offset.
fn group_heads(text: &str, at: usize) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut depth = 1usize;
    let mut i = at;
    let mut entry_start = true;
    while i < text.len() && depth > 0 {
        let c = text[i..].chars().next().unwrap_or(' ');
        if entry_start && (c.is_alphabetic() || c == '_') {
            let (name, end) = ident(text, i);
            if depth == 1 && text[end..].trim_start().starts_with("::") {
                out.push((name, i));
            }
            entry_start = false;
            i = end;
            continue;
        }
        match c {
            '{' => {
                depth += 1;
                entry_start = true;
            }
            '}' => depth -= 1,
            ',' => entry_start = true,
            _ => {}
        }
        i += c.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_paths_through_child_modules() {
        let text = "use hybrid_game::mob::fam::Kind;\nuse hybrid_game::mob::{Kind, \
                    spawn::{a, b},\n    goals::Goal};\nfn f() { hybrid_game::level::Level::new(); \
                    hybrid_game::mob::brain(x); }\n// hybrid_game::mob::nav::x\n";
        let refs: Vec<(usize, String)> = deep_refs(text)
            .into_iter()
            .map(|(line, top, child)| (line, format!("{top}::{child}")))
            .collect();
        assert_eq!(
            refs,
            [
                (1, "mob::fam".to_owned()),
                (2, "mob::spawn".to_owned()),
                (3, "mob::goals".to_owned()),
                (4, "level::Level".to_owned()),
            ]
        );
    }

    #[test]
    fn reads_module_declarations() {
        let text = "pub mod a;\npub(crate) mod b;\nmod c {\n    pub mod inner;\n}\n#[cfg(test)]\nmod tests;\n";
        let mods: Vec<(String, bool)> = declared_modules(text)
            .into_iter()
            .map(|(name, public, _)| (name, public))
            .collect();
        assert_eq!(
            mods,
            [
                ("a".to_owned(), true),
                ("b".to_owned(), false),
                ("c".to_owned(), false),
                ("tests".to_owned(), false),
            ]
        );
    }

    #[test]
    fn a_public_child_must_be_a_namespace() {
        let mut children = Children::new();
        for (top, child, public) in [
            ("mob", "fam", true),
            ("mob", "spawn", false),
            ("event", "codes", true),
            ("level", "update", true),
            ("effect", "attribute_map", true),
            ("player", "using", true),
        ] {
            children
                .entry(top.to_owned())
                .or_default()
                .insert(child.to_owned(), (public, String::new()));
        }
        assert_eq!(game_problems(&children).len(), 1);
    }
}
