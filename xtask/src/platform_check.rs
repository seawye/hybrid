//! The platform check, part of `cargo xtask lints`: the core reaches the operating system only
//! through `hybrid-platform`.
//!
//! Every library crate of the server (the core) is scanned for paths of operating-system APIs
//! ([`FORBIDDEN`]): in `use` trees, fully qualified, through names a `use` brought in, and in
//! macro arguments. Test code (`#[cfg(test)]` and `#[test]` items, `tests.rs`, `*_tests.rs`,
//! `tests/`, benches, examples, build scripts) is not scanned. Its dependencies may not include
//! the operating-system crates ([`FORBIDDEN_CRATES`], tokio with an OS feature).
//!
//! The ban is hard: a core crate has none. The platform crate itself, the program shells
//! ([`EXEMPT`]), the developers' tools and tests are free.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::process::Command;

use proc_macro2::{TokenStream, TokenTree};
use serde_json::Value;
use syn::visit::Visit;

use crate::Result;

/// The crates that may reach the operating system: the platform layer, the program shells
/// (they are the process), the test harness, the code generator and the proc macros (both run
/// at build time).
const EXEMPT: [&str; 7] = [
    "hybrid-platform",
    "hybrid",
    "hybrid-proxy",
    "hybrid-web",
    "hybrid-test",
    "hybrid-datagen",
    "hybrid-macros",
];

/// Paths of operating-system APIs, matched as a prefix of whole segments. A path that starts
/// with one of [`ALLOWED`] is fine.
const FORBIDDEN: [&str; 32] = [
    "std::fs",
    "std::net",
    "std::process",
    "std::env",
    "std::os",
    "std::thread::spawn",
    "std::thread::Builder",
    "std::thread::sleep",
    "std::thread::available_parallelism",
    "std::time::Instant",
    "std::time::SystemTime",
    "std::time::UNIX_EPOCH",
    "libc",
    "nix",
    "windows_sys",
    "libloading",
    "getrandom",
    "socket2",
    "ureq",
    "ctrlc",
    "tokio::net",
    "tokio::fs",
    "tokio::signal",
    "tokio::process",
    // The clocks are read through `hybrid_platform::time::{now, wall}`, the source a target
    // or a test can replace.
    "hybrid_platform::time::Instant::now",
    "hybrid_platform::time::SystemTime::now",
    // Sockets are opened through `hybrid_platform::net::{listen, connect, bind_udp, lookup}`,
    // which a target without them serves its own way.
    "hybrid_platform::net::TcpListener::bind",
    "hybrid_platform::net::TcpStream::connect",
    "hybrid_platform::net::UdpSocket::bind",
    "hybrid_platform::net::blocking::TcpListener::bind",
    "hybrid_platform::net::blocking::TcpStream::connect",
    "hybrid_platform::net::blocking::UdpSocket::bind",
];

/// Prefixes of [`FORBIDDEN`] paths that are no operating-system access: the constants of the
/// build target and the network address types.
const ALLOWED: [&str; 9] = [
    "std::env::consts",
    // The address types of `core::net`, which std re-exports: plain data on every target.
    "std::net::IpAddr",
    "std::net::Ipv4Addr",
    "std::net::Ipv6Addr",
    "std::net::SocketAddr",
    "std::net::SocketAddrV4",
    "std::net::SocketAddrV6",
    "std::net::AddrParseError",
    "std::net::Shutdown",
];

/// Crates the core may not depend on.
const FORBIDDEN_CRATES: [&str; 9] = [
    "libc",
    "nix",
    "windows-sys",
    "libloading",
    "getrandom",
    "socket2",
    "ureq",
    "ctrlc",
    "tokio-net",
];

/// Features of tokio that reach the operating system.
const TOKIO_OS_FEATURES: [&str; 5] = ["net", "fs", "signal", "process", "full"];

/// What a crate reaches of the system: paths and dependencies.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
struct Found {
    paths: usize,
    crates: BTreeSet<String>,
}

/// Fails for every core crate that reaches the operating system.
pub fn check(root: &Path) -> Result<()> {
    let found = scan(root)?;
    if found.is_empty() {
        println!("lints: the core reaches the operating system only through hybrid-platform");
        return Ok(());
    }
    let mut problems = Vec::new();
    for (name, have) in &found {
        if have.paths > 0 {
            problems.push(format!(
                "{name}: {} operating-system paths (`cargo xtask platform-check --where {name}` \
                 lists them): use hybrid_platform",
                have.paths
            ));
        }
        for extra in &have.crates {
            problems.push(format!(
                "{name}: depends on {extra}: reach the system through hybrid_platform"
            ));
        }
    }
    Err(format!(
        "lints: the core reaches the operating system (the rule is in CONTRIBUTING.md, Platform \
         layer):\n  {}",
        problems.join("\n  ")
    ))
}

/// Paths and dependencies of every core crate that has any.
fn scan(root: &Path) -> Result<BTreeMap<String, Found>> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .current_dir(root)
        .args(["metadata", "--format-version", "1", "--no-deps", "--locked"])
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let metadata: Value =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    let root_prefix = format!("{}/", root.display());
    let mut found = BTreeMap::new();
    for package in metadata["packages"].as_array().into_iter().flatten() {
        let name = package["name"].as_str().unwrap_or_default();
        let manifest = package["manifest_path"].as_str().unwrap_or_default();
        let Some(dir) = manifest
            .strip_prefix(&root_prefix)
            .and_then(|m| m.strip_suffix("/Cargo.toml"))
        else {
            continue;
        };
        if !dir.starts_with("crates/") || dir.contains("/tests/") || EXEMPT.contains(&name) {
            continue;
        }
        let crates = forbidden_crates(package);
        let paths = count_paths(root, dir)?;
        if paths > 0 || !crates.is_empty() {
            found.insert(dir.to_owned(), Found { paths, crates });
        }
    }
    Ok(found)
}

/// The forbidden crates among a package's normal dependencies.
fn forbidden_crates(package: &Value) -> BTreeSet<String> {
    let mut crates = BTreeSet::new();
    for dep in package["dependencies"].as_array().into_iter().flatten() {
        if !dep["kind"].is_null() {
            continue;
        }
        let name = dep["name"].as_str().unwrap_or_default();
        if FORBIDDEN_CRATES.contains(&name) {
            crates.insert(name.to_owned());
        }
        let features = dep["features"].as_array().into_iter().flatten();
        if name == "tokio"
            && features
                .filter_map(Value::as_str)
                .any(|f| TOKIO_OS_FEATURES.contains(&f))
        {
            crates.insert("tokio-net".to_owned());
        }
    }
    crates
}

/// Lists the files of the core crate in `dir` with their operating-system paths
/// (`cargo xtask platform-check --where <crate dir>`).
pub fn show(root: &Path, dir: &str) -> Result<()> {
    for (file, n) in file_paths(root, dir.trim_end_matches('/'))? {
        println!("{n:5}  {file}");
    }
    Ok(())
}

/// The forbidden paths in the tracked non-test sources under `<dir>/src`.
fn count_paths(root: &Path, dir: &str) -> Result<usize> {
    Ok(file_paths(root, dir)?.iter().map(|(_, n)| n).sum())
}

/// The tracked non-test sources under `<dir>/src` that have forbidden paths, and how many.
fn file_paths(root: &Path, dir: &str) -> Result<Vec<(String, usize)>> {
    let out = Command::new("git")
        .current_dir(root)
        .args(["ls-files", "-z", "--", &format!("{dir}/src/*.rs")])
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !out.status.success() {
        return Err(format!("git ls-files: {}", out.status));
    }
    let mut found = Vec::new();
    for file in out.stdout.split(|b| *b == 0).filter(|f| !f.is_empty()) {
        let file = String::from_utf8_lossy(file).into_owned();
        if is_test_file(&file) {
            continue;
        }
        // A file deleted in the work tree but still in the index is simply skipped.
        let Ok(text) = std::fs::read_to_string(root.join(&file)) else {
            continue;
        };
        let n = paths_in(&text).map_err(|e| format!("{file}: {e}"))?;
        if n > 0 {
            found.push((file, n));
        }
    }
    Ok(found)
}

/// Test modules in files of their own, and the programs of a crate (`src/bin/`).
fn is_test_file(file: &str) -> bool {
    let name = file.rsplit('/').next().unwrap_or_default();
    name == "tests.rs"
        || name.ends_with("_tests.rs")
        || file.contains("/tests/")
        || file.contains("/src/bin/")
}

/// The forbidden paths in one source file.
fn paths_in(text: &str) -> std::result::Result<usize, String> {
    let file = syn::parse_file(text).map_err(|e| e.to_string())?;
    let mut scan = Scan::default();
    // The names `use` brings in, first, so a use site anywhere in the file expands them.
    let mut uses = Uses::default();
    uses.visit_file(&file);
    scan.aliases = uses.aliases;
    scan.count = uses.count;
    scan.visit_file(&file);
    Ok(scan.count)
}

/// Whether `attrs` mark test-only code: `#[test]`, or a `cfg` that needs `test`.
fn is_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        if a.path().is_ident("test") {
            return true;
        }
        if !a.path().is_ident("cfg") {
            return false;
        }
        let Ok(list) = a.meta.require_list() else {
            return false;
        };
        cfg_needs_test(&list.tokens)
    })
}

/// Whether a `cfg` predicate holds only under `test`: `test`, or `all(..)` with `test` in it.
fn cfg_needs_test(tokens: &TokenStream) -> bool {
    let mut it = tokens.clone().into_iter().peekable();
    match it.next() {
        Some(TokenTree::Ident(i)) if i == "test" => it.peek().is_none(),
        Some(TokenTree::Ident(i)) if i == "all" => match it.next() {
            Some(TokenTree::Group(g)) => g
                .stream()
                .into_iter()
                .any(|t| matches!(t, TokenTree::Ident(ref i) if i == "test")),
            _ => false,
        },
        _ => false,
    }
}

/// Whether `path` (segments joined by `::`) is an operating-system API.
fn forbidden(path: &str) -> bool {
    let matches = |prefix: &str| {
        path == prefix
            || path
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with("::"))
    };
    FORBIDDEN.iter().any(|p| matches(p)) && !ALLOWED.iter().any(|p| matches(p))
}

/// Collects the `use` declarations of a file (outside test code): the names they bring in and
/// the forbidden paths among them.
#[derive(Default)]
struct Uses {
    aliases: HashMap<String, String>,
    count: usize,
}

impl Uses {
    fn tree(&mut self, prefix: &str, tree: &syn::UseTree) {
        let join = |name: &str| {
            if prefix.is_empty() {
                name.to_owned()
            } else {
                format!("{prefix}::{name}")
            }
        };
        match tree {
            syn::UseTree::Path(p) => self.tree(&join(&p.ident.to_string()), &p.tree),
            syn::UseTree::Name(n) => {
                let full = join(&n.ident.to_string());
                self.leaf(&full);
                if n.ident != "self" {
                    self.aliases.insert(n.ident.to_string(), full);
                } else if let Some(last) = prefix.rsplit("::").next() {
                    self.aliases.insert(last.to_owned(), prefix.to_owned());
                }
            }
            syn::UseTree::Rename(r) => {
                let full = join(&r.ident.to_string());
                self.leaf(&full);
                self.aliases.insert(r.rename.to_string(), full);
            }
            syn::UseTree::Glob(_) => self.leaf(prefix),
            syn::UseTree::Group(g) => g.items.iter().for_each(|t| self.tree(prefix, t)),
        }
    }

    fn leaf(&mut self, full: &str) {
        let full = full.strip_suffix("::self").unwrap_or(full);
        if forbidden(full.trim_start_matches("::")) {
            self.count += 1;
        }
    }
}

impl<'ast> Visit<'ast> for Uses {
    fn visit_item(&mut self, item: &'ast syn::Item) {
        if !is_test(item_attrs(item)) {
            syn::visit::visit_item(self, item);
        }
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        if !is_test(&item.attrs) {
            self.tree("", &item.tree);
        }
    }
}

/// Counts the forbidden paths of a file outside `use` declarations and test code.
#[derive(Default)]
struct Scan {
    aliases: HashMap<String, String>,
    count: usize,
}

impl Scan {
    /// A path given as its segments: its first segment expanded through the file's `use`s.
    fn segments(&mut self, segments: &[String]) {
        let Some(first) = segments.first() else {
            return;
        };
        let head = self
            .aliases
            .get(first)
            .cloned()
            .unwrap_or_else(|| first.clone());
        let mut full = head;
        for s in &segments[1..] {
            full.push_str("::");
            full.push_str(s);
        }
        if forbidden(&full) {
            self.count += 1;
        }
    }

    /// Paths in the tokens of a macro call (`a::b::c` sequences of identifiers).
    fn tokens(&mut self, tokens: TokenStream) {
        let mut path: Vec<String> = Vec::new();
        let mut colons = 0;
        for token in tokens {
            match token {
                TokenTree::Ident(i) if path.is_empty() || colons == 2 => {
                    path.push(i.to_string());
                    colons = 0;
                }
                TokenTree::Punct(p) if p.as_char() == ':' && !path.is_empty() && colons < 2 => {
                    colons += 1;
                }
                other => {
                    self.end_token_path(&mut path);
                    colons = 0;
                    match other {
                        TokenTree::Group(g) => self.tokens(g.stream()),
                        TokenTree::Ident(i) => path.push(i.to_string()),
                        _ => {}
                    }
                }
            }
        }
        self.end_token_path(&mut path);
    }

    fn end_token_path(&mut self, path: &mut Vec<String>) {
        // A lone identifier is a path only where it names a `use`d item, as in code.
        if path.len() > 1 || path.first().is_some_and(|p| self.aliases.contains_key(p)) {
            self.segments(path);
        }
        path.clear();
    }
}

impl<'ast> Visit<'ast> for Scan {
    fn visit_item(&mut self, item: &'ast syn::Item) {
        if !is_test(item_attrs(item)) {
            syn::visit::visit_item(self, item);
        }
    }

    fn visit_item_use(&mut self, _: &'ast syn::ItemUse) {
        // Counted by `Uses`.
    }

    fn visit_impl_item(&mut self, item: &'ast syn::ImplItem) {
        let attrs = match item {
            syn::ImplItem::Fn(f) => &f.attrs,
            syn::ImplItem::Const(c) => &c.attrs,
            syn::ImplItem::Type(t) => &t.attrs,
            _ => return syn::visit::visit_impl_item(self, item),
        };
        if !is_test(attrs) {
            syn::visit::visit_impl_item(self, item);
        }
    }

    fn visit_stmt(&mut self, stmt: &'ast syn::Stmt) {
        let attrs = match stmt {
            syn::Stmt::Local(l) => &l.attrs,
            syn::Stmt::Macro(m) => &m.attrs,
            _ => return syn::visit::visit_stmt(self, stmt),
        };
        if !is_test(attrs) {
            syn::visit::visit_stmt(self, stmt);
        }
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        let segments: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
        self.segments(&segments);
        syn::visit::visit_path(self, path);
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        syn::visit::visit_macro(self, mac);
        self.tokens(mac.tokens.clone());
    }
}

/// The attributes of an item.
fn item_attrs(item: &syn::Item) -> &[syn::Attribute] {
    match item {
        syn::Item::Const(i) => &i.attrs,
        syn::Item::Enum(i) => &i.attrs,
        syn::Item::ExternCrate(i) => &i.attrs,
        syn::Item::Fn(i) => &i.attrs,
        syn::Item::ForeignMod(i) => &i.attrs,
        syn::Item::Impl(i) => &i.attrs,
        syn::Item::Macro(i) => &i.attrs,
        syn::Item::Mod(i) => &i.attrs,
        syn::Item::Static(i) => &i.attrs,
        syn::Item::Struct(i) => &i.attrs,
        syn::Item::Trait(i) => &i.attrs,
        syn::Item::TraitAlias(i) => &i.attrs,
        syn::Item::Type(i) => &i.attrs,
        syn::Item::Union(i) => &i.attrs,
        syn::Item::Use(i) => &i.attrs,
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::paths_in;

    #[test]
    fn finds_uses_paths_aliases_and_macro_arguments() {
        let src = r#"
            use std::{fs, time::{Duration, Instant}};
            use std::env::consts::ARCH;
            fn a() -> Instant { Instant::now() }
            fn b() { let _ = fs::read("x"); let _ = std::process::id(); }
            fn c() { log::info!("{}", std::env::var("X").is_ok()); let _ = Duration::ZERO; }
            #[cfg(test)]
            mod tests { fn t() { std::fs::read("x").unwrap(); } }
            #[test]
            fn t() { let _ = std::fs::read("y"); }
        "#;
        // `fs` and `Instant` in the use, `Instant` twice in `a`, `fs::read`,
        // `std::process::id` and `std::env::var`.
        assert_eq!(paths_in(src), Ok(7));
    }
}
