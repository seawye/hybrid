//! The layer check, part of `cargo xtask lints`: crates depend only downwards, and inside
//! `hybrid-game` the base modules stay below the simulation and no new module cycle appears.
//!
//! - **Crates:** every crate in `crates/` has a layer in [`CRATE_LAYERS`]; a normal dependency
//!   may only point to a crate of the same layer or a lower one. A new crate names its layer here.
//! - **Game modules:** dependencies stay within a layer or point downwards. Neither the
//!   top-level modules nor the domains within `state` may form a dependency cycle.
//!
//! The layers are described in `docs/architecture/README.md` (Layers).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::Result;

/// The crate layers, lowest first. The network edge sits above the simulation so the game can
/// never reach a connection.
const CRATE_LAYERS: [(&str, &[&str]); 7] = [
    (
        "foundation",
        &[
            "hybrid-abi",
            "hybrid-base",
            "hybrid-datagen",
            "hybrid-handover",
            "hybrid-keys",
            "hybrid-macros",
            "hybrid-nbt",
            "hybrid-platform",
            "hybrid-plugin",
        ],
    ),
    (
        "data",
        &[
            "hybrid-chunk",
            "hybrid-command",
            "hybrid-config",
            "hybrid-data",
            "hybrid-datafix",
            "hybrid-datapack",
            "hybrid-light",
            "hybrid-plugin-host",
            "hybrid-protocol",
            "hybrid-storage",
            "hybrid-world",
        ],
    ),
    ("rules", &["hybrid-block", "hybrid-item", "hybrid-worldgen"]),
    ("game data", &["hybrid-gamedata"]),
    ("simulation", &["hybrid-game"]),
    (
        "edge",
        &[
            "hybrid-bedrock",
            "hybrid-multiversion",
            "hybrid-net",
            "hybrid-proxy",
        ],
    ),
    (
        "server",
        &[
            "hybrid",
            "hybrid-command-exec",
            "hybrid-embed",
            "hybrid-plugin-bridge",
            "hybrid-server",
            "hybrid-server-state",
            "hybrid-test",
            "hybrid-web",
        ],
    ),
];

/// The game crate's sources, relative to the repository root.
const GAME_SRC: &str = "crates/hybrid-game/src";

const GAME_LAYERS: &[(&str, &[&str])] = &[
    (
        "foundation",
        &[
            "block_types",
            "blocking",
            "boss_bar",
            "clipping",
            "cooldowns",
            "event",
            "game_events",
            "item",
            "item_obfuscation",
            "mob_kind",
            "output",
            "poi",
            "random_sequences",
            "recipe",
            "rules",
            "scoreboard",
            "seeds",
            "signal",
            "sink",
            "stats",
            "tags",
            "update",
        ],
    ),
    ("world state", &["state"]),
    ("hooks", &["hooks"]),
    (
        "events",
        &["gameplay_events", "hook_events", "inventory_events"],
    ),
    (
        "mechanics",
        &[
            "bed_rules",
            "book",
            "carried",
            "contact_blocks",
            "contact_inside",
            "durability",
            "edge",
            "entity_data",
            "equip",
            "gameplay_actions",
            "inventory",
            "locate",
            "map",
            "nearby",
            "npc",
            "particles",
            "physics",
            "place_area",
            "player_size",
            "slots",
            "spawn_data",
            "status",
            "totem",
        ],
    ),
    ("contracts", &["actions"]),
    ("world queries", &["entity_nbt", "level_view"]),
    (
        "simulation",
        &[
            "advancements",
            "block",
            "crossbow",
            "decoration",
            "effect",
            "elytra",
            "enchant",
            "entity_view",
            "experience_orb",
            "firework",
            "fishing",
            "item_entity",
            "level",
            "lightning",
            "loot",
            "menu",
            "minecart",
            "mob",
            "player",
            "portal",
            "raid",
            "riding",
            "spear",
            "survival",
            "trident",
            "vehicle",
        ],
    ),
    (
        "integration",
        &["entities", "integration", "plugin_state", "presence"],
    ),
];

pub fn check(root: &Path) -> Result<()> {
    let mut problems = crate_problems(&crate::crate_map::actual(root)?);
    let (graph, state) = module_graph(&root.join(GAME_SRC))?;
    problems.extend(module_problems(&graph));
    problems.extend(
        cycle_problems(&state)
            .into_iter()
            .map(|p| format!("state: {p}")),
    );
    if problems.is_empty() {
        println!("lints: crates and game modules follow the layer order");
        Ok(())
    } else {
        Err(format!(
            "lints: layer order broken (see xtask/src/layer_check.rs):\n  {}",
            problems.join("\n  ")
        ))
    }
}

fn crate_problems(deps: &BTreeMap<String, BTreeSet<String>>) -> Vec<String> {
    let layer_of = |name: &str| {
        CRATE_LAYERS
            .iter()
            .position(|(_, crates)| crates.contains(&name))
    };
    let mut problems = Vec::new();
    for (name, uses) in deps {
        let Some(layer) = layer_of(name) else {
            problems.push(format!("crate `{name}` has no layer in CRATE_LAYERS"));
            continue;
        };
        for dep in uses {
            if let Some(below) = layer_of(dep)
                && below > layer
            {
                problems.push(format!(
                    "crate `{name}` ({}) depends on `{dep}` ({}), a higher layer",
                    CRATE_LAYERS[layer].0, CRATE_LAYERS[below].0
                ));
            }
        }
    }
    problems
}

/// The game's top-level modules, each with the modules its non-test code names
/// (`crate::x`, with the place of the first use).
type Graph = BTreeMap<String, BTreeMap<String, String>>;

fn module_graph(src: &Path) -> Result<(Graph, Graph)> {
    let exports = root_exports(&src.join("lib.rs"), "crate::")?;
    let state_exports = root_exports(&src.join("state.rs"), "crate::state::")?;
    let mut game = Graph::new();
    let mut state = Graph::new();
    let mut files = Vec::new();
    collect(src, &mut files)?;
    for file in files {
        let path = file.strip_prefix(src).map_err(|e| e.to_string())?;
        let place = path.display().to_string();
        if place == "lib.rs" {
            continue;
        }
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{place}: {e}"))?;
        let depth = path.components().count() - usize::from(path.ends_with("mod.rs"));
        let module = module_name(path);
        record(
            &exports, &mut game, &module, &place, &text, "crate::", depth,
        );
        if let Ok(child) = path.strip_prefix("state") {
            record(
                &state_exports,
                &mut state,
                &module_name(child),
                &place,
                &text,
                "crate::state::",
                depth - 1,
            );
        }
    }
    Ok((game, state))
}

fn module_name(path: &Path) -> String {
    let first = path.iter().next().unwrap_or_default().to_string_lossy();
    first.trim_end_matches(".rs").to_owned()
}

type Exports = BTreeMap<String, String>;

/// Imports at a graph root can give another name to a child or one of its items.
/// A dependency on the alias is a dependency on that child, including through alias chains.
fn root_exports(path: &Path, prefix: &str) -> Result<Exports> {
    let source = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file = syn::parse_file(&source).map_err(|e| e.to_string())?;
    let mut exports = Exports::new();
    for item in file.items {
        match item {
            syn::Item::Use(item) => import_names(&item.tree, prefix, None, &mut exports)?,
            syn::Item::Mod(item) if item.content.is_some() => {
                return Err(format!(
                    "{}: put module `{}` in its own file for layer checks",
                    path.display(),
                    item.ident
                ));
            }
            _ => {}
        }
    }
    Ok(exports)
}

fn import_names(
    tree: &syn::UseTree,
    prefix: &str,
    owner: Option<&str>,
    names: &mut Exports,
) -> Result<()> {
    use syn::UseTree;
    match tree {
        UseTree::Group(group) => {
            for child in &group.items {
                import_names(child, prefix, owner, names)?;
            }
        }
        UseTree::Path(path) => {
            let name = path.ident.to_string();
            let rest = prefix
                .strip_prefix(&name)
                .and_then(|p| p.strip_prefix("::"));
            if owner.is_none() && (name == "self" || rest.is_some()) {
                return import_names(&path.tree, rest.unwrap_or(""), None, names);
            }
            import_names(&path.tree, "", Some(owner.unwrap_or(&name)), names)?;
        }
        UseTree::Glob(_) => {
            return Err(format!(
                "use named imports at {prefix} so layer checks can follow them"
            ));
        }
        UseTree::Name(name) => {
            if let Some(target) = owner
                && name.ident != "self"
            {
                names.insert(name.ident.to_string(), target.to_owned());
            }
        }
        UseTree::Rename(rename) => {
            let item = rename.ident.to_string();
            let target = owner.unwrap_or(&item);
            names.insert(rename.rename.to_string(), target.to_owned());
        }
    }
    Ok(())
}

fn record(
    exports: &Exports,
    graph: &mut Graph,
    module: &str,
    place: &str,
    text: &str,
    prefix: &str,
    depth: usize,
) {
    let uses = graph.entry(module.to_owned()).or_default();
    for (mut used, line) in crate_refs(text, prefix, depth) {
        for _ in 0..exports.len() {
            let Some(target) = exports.get(&used) else {
                break;
            };
            used.clone_from(target);
        }
        if used != module {
            uses.entry(used)
                .or_insert_with(|| format!("{GAME_SRC}/{place}:{line}"));
        }
    }
}

/// The non-test Rust files under `path` (a file or a directory).
fn collect(path: &Path, out: &mut Vec<std::path::PathBuf>) -> Result<()> {
    if path.is_dir() {
        for entry in std::fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            collect(&entry.path(), out)?;
        }
        return Ok(());
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    let test = name == "tests.rs" || name.ends_with("_tests.rs");
    if name.ends_with(".rs") && !test {
        out.push(path.to_path_buf());
    }
    Ok(())
}

/// Top-level names in `crate::` paths and grouped imports, with 1-based lines.
/// Skip only the test module itself. Several modules declare their tests before production code.
fn crate_refs(text: &str, prefix: &str, depth: usize) -> Vec<(String, usize)> {
    let mut refs = Vec::new();
    let parents = "super::".repeat(depth.max(1));
    let mut group = 0usize;
    let mut test = false;
    let mut skip_until = None;
    for (index, raw) in text.lines().enumerate() {
        let line = raw.split("//").next().unwrap_or_default();
        let trimmed = line.trim();
        if let Some(indent) = skip_until {
            if trimmed == "}" && line.len() == indent + 1 {
                skip_until = None;
            }
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "#[cfg(test)]" || trimmed == "#[test]" {
            test = true;
            continue;
        }
        if test && !trimmed.starts_with('#') {
            test = false;
            if trimmed.ends_with('{') {
                skip_until = Some(line.len() - line.trim_start().len());
                continue;
            }
            if trimmed.ends_with(';') || trimmed.ends_with('}') {
                continue;
            }
        }
        let normalized;
        let mut rest = if line.contains(&parents) {
            normalized = line.replace(&parents, prefix);
            normalized.as_str()
        } else {
            line
        };
        if group > 0 {
            group = scan_group(rest, group, &mut refs, index + 1);
            continue;
        }
        while let Some(at) = rest.find(prefix) {
            let after = &rest[at + prefix.len()..];
            if let Some(inner) = after.strip_prefix('{') {
                group = scan_group(inner, 1, &mut refs, index + 1);
                break;
            }
            let name: String = after
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                refs.push((name, index + 1));
            }
            rest = after;
        }
    }
    refs
}

/// Reads the entries of a `crate::{...}` group at brace depth `depth` and returns the depth
/// after `text` (0 once the group is closed).
fn scan_group(text: &str, mut depth: usize, refs: &mut Vec<(String, usize)>, line: usize) -> usize {
    let mut start = depth == 1;
    let mut word = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() || c == '_' {
            if start {
                word.push(c);
            }
            continue;
        }
        if start && !word.is_empty() {
            refs.push((std::mem::take(&mut word), line));
            start = false;
        }
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 1 => start = true,
            _ => {}
        }
        if depth == 0 {
            return 0;
        }
    }
    if start && !word.is_empty() {
        refs.push((word, line));
    }
    depth
}

fn module_problems(graph: &Graph) -> Vec<String> {
    let mut problems = Vec::new();
    let mut layers = BTreeMap::new();
    for (index, &(_, modules)) in GAME_LAYERS.iter().enumerate() {
        for &name in modules {
            if layers.insert(name, index).is_some() || !graph.contains_key(name) {
                problems.push(format!("game module `{name}` duplicated or missing"));
            }
        }
    }
    for (module, deps) in graph {
        let Some(&layer) = layers.get(module.as_str()) else {
            problems.push(format!(
                "game module `{module}` has no layer in GAME_LAYERS"
            ));
            continue;
        };
        for (used, place) in deps {
            if let Some(&other) = layers.get(used.as_str())
                && other > layer
            {
                problems.push(format!(
                    "{place}: `{module}` ({}) uses `{used}` ({}) above it",
                    GAME_LAYERS[layer].0, GAME_LAYERS[other].0
                ));
            }
        }
    }
    problems.extend(cycle_problems(graph));
    problems
}

fn cycle_problems(graph: &Graph) -> Vec<String> {
    let mut problems = Vec::new();
    for component in components(graph).into_iter().filter(|c| c.len() > 1) {
        for from in &component {
            for (to, place) in &graph[from] {
                if component.contains(to) {
                    problems.push(format!(
                        "{place}: new cyclic game dependency `{from}` -> `{to}`"
                    ));
                }
            }
        }
    }
    problems
}

/// The strongly connected components of the module graph (Tarjan).
fn components(graph: &Graph) -> Vec<BTreeSet<String>> {
    struct State<'a> {
        graph: &'a Graph,
        index: BTreeMap<&'a str, (usize, usize)>,
        stack: Vec<&'a str>,
        on_stack: BTreeSet<&'a str>,
        out: Vec<BTreeSet<String>>,
    }
    fn visit<'a>(s: &mut State<'a>, v: &'a str) {
        let n = s.index.len();
        s.index.insert(v, (n, n));
        s.stack.push(v);
        s.on_stack.insert(v);
        let graph = s.graph;
        for w in graph[v].keys().filter(|w| graph.contains_key(*w)) {
            let w = w.as_str();
            if !s.index.contains_key(w) {
                visit(s, w);
                let low = s.index[w].1;
                let entry = s.index.entry(v).or_default();
                entry.1 = entry.1.min(low);
            } else if s.on_stack.contains(w) {
                let low = s.index[w].0;
                let entry = s.index.entry(v).or_default();
                entry.1 = entry.1.min(low);
            }
        }
        if s.index[v].0 == s.index[v].1 {
            let mut component = BTreeSet::new();
            while let Some(w) = s.stack.pop() {
                s.on_stack.remove(w);
                component.insert(w.to_owned());
                if w == v {
                    break;
                }
            }
            s.out.push(component);
        }
    }
    let mut state = State {
        graph,
        index: BTreeMap::new(),
        stack: Vec::new(),
        on_stack: BTreeSet::new(),
        out: Vec::new(),
    };
    for v in graph.keys() {
        if !state.index.contains_key(v.as_str()) {
            visit(&mut state, v);
        }
    }
    state.out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_paths_and_groups_but_not_tests() {
        let text = "use crate::a::X;\nuse crate::{b::{Y, Z}, c,\n    d::W};\nfn f() { \
                    crate::e::g(); } // crate::h\n#[cfg(test)]\nmod tests { use crate::t; }\ncrate::f::run();\nuse super::super::g::G;\n#[cfg(test)]\nmod more;\ncrate::i::run();\n";
        let names: Vec<String> = crate_refs(text, "crate::", 2)
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert_eq!(names, ["a", "b", "c", "d", "e", "f", "g", "i"]);
    }

    #[test]
    fn follows_grouped_reexports_into_a_cycle() {
        let import: syn::ItemUse = syn::parse_quote!(
            pub use crate::state::{
                world::{Level as View, Data},
                mob::Mob,
            };
        );
        let mut exports = Exports::new();
        assert!(import_names(&import.tree, "crate::state::", None, &mut exports).is_ok());
        let mut g = Graph::new();
        record(
            &exports,
            &mut g,
            "mob",
            "mob.rs",
            "use super::View;",
            "crate::state::",
            1,
        );
        record(
            &exports,
            &mut g,
            "world",
            "world.rs",
            "use crate::state::Mob;",
            "crate::state::",
            1,
        );
        assert_eq!(cycle_problems(&g).len(), 2);
    }

    #[test]
    fn finds_cycles() {
        let edge = |to: &[&str]| -> BTreeMap<String, String> {
            to.iter()
                .map(|t| ((*t).to_owned(), String::new()))
                .collect()
        };
        let graph = Graph::from([
            ("a".into(), edge(&["b"])),
            ("b".into(), edge(&["a", "c"])),
            ("c".into(), edge(&[])),
        ]);
        let mut sizes: Vec<usize> = components(&graph).iter().map(BTreeSet::len).collect();
        sizes.sort_unstable();
        assert_eq!(sizes, [1, 2]);
        assert_eq!(cycle_problems(&graph).len(), 2);
        let mut expanded = graph;
        expanded.insert("c".into(), edge(&["a"]));
        assert_eq!(cycle_problems(&expanded).len(), 4);
        expanded.insert("a".into(), edge(&[]));
        assert_eq!(cycle_problems(&expanded), Vec::<String>::new());
    }

    #[test]
    fn a_crate_may_not_depend_upwards() {
        let deps = BTreeMap::from([
            (
                "hybrid-item".to_owned(),
                BTreeSet::from(["hybrid-game".to_owned()]),
            ),
            ("hybrid-game".to_owned(), BTreeSet::new()),
            ("hybrid-new".to_owned(), BTreeSet::new()),
        ]);
        assert_eq!(crate_problems(&deps).len(), 2);
    }
}
