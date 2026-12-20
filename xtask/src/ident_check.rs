//! The identifier check, part of `cargo xtask lints`: no crate adds the `minecraft:` namespace by
//! hand.
//!
//! Identifiers are qualified the way Vanilla reads them (`Identifier.parse`: no namespace or an
//! empty one is `minecraft`) by `hybrid_data::ident` (`qualify`, `qualify_entry`,
//! `HolderSetRef`). Hand-written copies (`format!("minecraft:{id}")`, mostly behind
//! `contains(':')`) drifted apart: some left `":stone"` alone, some forgot the namespace of a
//! `#tag`. Every string literal that is exactly `minecraft:` and one placeholder is reported.
//!
//! Scanned are the crates of the server (`crates/`); plugins build on the plugin SDK only.
//! Not scanned: `hybrid-data` (the owner), `hybrid-datagen` (builds `hybrid-data` and
//! cannot depend on it), the density function parser (also compiled by the worldgen build
//! script), the test harness, the developers' tools and test code (`tests/`,
//! `tests.rs`, `*_tests.rs`, a trailing `#[cfg(test)] mod`, build scripts, benches, examples).

use std::path::Path;
use std::process::Command;

use crate::Result;

const EXEMPT: [&str; 6] = [
    // Compiled by the worldgen build script too, which has no `hybrid-data`.
    "crates/hybrid-worldgen/src/density/parse.rs",
    "crates/hybrid-data/",
    "crates/hybrid-datagen/",
    "crates/hybrid-test/",
    "xtask/",
    "tools/",
];

pub fn check(root: &Path) -> Result<()> {
    let out = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "-z", "--", "*.rs"])
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !out.status.success() {
        return Err(format!("git ls-files: {}", out.status));
    }
    let mut found = Vec::new();
    for file in out.stdout.split(|b| *b == 0).filter(|f| !f.is_empty()) {
        let file = String::from_utf8_lossy(file).into_owned();
        if !scanned(&file) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(root.join(&file)) else {
            continue;
        };
        found.extend(hand_qualified(&text).map(|line| format!("{file}:{line}")));
    }
    if found.is_empty() {
        println!("lints: no hand-written `minecraft:` qualification");
        return Ok(());
    }
    for place in &found {
        eprintln!(
            "{place}: `minecraft:` added by hand: use hybrid_data::ident::qualify \
             (or qualify_entry / HolderSetRef for `#tag` entries)"
        );
    }
    Err(format!(
        "lints: {} hand-written `minecraft:` qualifications",
        found.len()
    ))
}

pub(crate) fn scanned(file: &str) -> bool {
    file.starts_with("crates/")
        && !EXEMPT.iter().any(|e| file.starts_with(e))
        && !file.contains("/tests/")
        && !file.contains("/benches/")
        && !file.contains("/examples/")
        && !file.ends_with("/build.rs")
        && !file.ends_with("/tests.rs")
        && !file.ends_with("_tests.rs")
}

/// The 1-based lines of `text` (before a trailing test module) with a string literal that is
/// exactly `minecraft:` and one format placeholder.
fn hand_qualified(text: &str) -> impl Iterator<Item = usize> + '_ {
    let mut lines = text.lines().enumerate();
    let mut cfg_test = false;
    std::iter::from_fn(move || {
        for (i, line) in lines.by_ref() {
            if line.starts_with("#[cfg(test)]") {
                cfg_test = true;
            } else if cfg_test && line.starts_with("mod ") {
                return None;
            } else if !line.starts_with("#[") {
                cfg_test = false;
            }
            if !line.trim_start().starts_with("//") && has_qualifying_literal(line) {
                return Some(i + 1);
            }
        }
        None
    })
}

fn has_qualifying_literal(line: &str) -> bool {
    line.match_indices("\"minecraft:{").any(|(at, m)| {
        let rest = &line[at + m.len()..];
        rest.find('}').is_some_and(|end| {
            !rest[..end].contains(['"', '{']) && rest[end + 1..].starts_with('"')
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bare_placeholder_after_the_namespace_is_reported() {
        assert!(has_qualifying_literal(r#"format!("minecraft:{id}")"#));
        assert!(has_qualifying_literal(
            r#"    format!("minecraft:{}", name)"#
        ));
        assert!(!has_qualifying_literal(
            r#"format!("minecraft:{color}_wool")"#
        ));
        assert!(!has_qualifying_literal(r#""minecraft:stone""#));
        let text = "fn a() {\n    format!(\"minecraft:{x}\")\n}\n\n#[cfg(test)]\n#[allow(clippy::x)]\nmod tests {\n    format!(\"minecraft:{y}\")\n}\n";
        assert_eq!(hand_qualified(text).collect::<Vec<_>>(), [2]);
        assert!(!scanned("crates/hybrid-data/src/ident.rs"));
        assert!(!scanned("crates/hybrid-game/src/menu/tests.rs"));
        assert!(scanned("crates/hybrid-game/src/menu/mod.rs"));
    }
}
