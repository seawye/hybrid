//! The C header of the ABI (`include/hybrid.h`), generated from [`crate::layout`]: every
//! record, constant, function type and interface table with its documentation. Names get the
//! prefix `Soul` (types) or `SOUL_` (constants: `SOUL_<GROUP>_<NAME>`); generic records are spelled
//! per element type (`SoulItems_Uuid`, `SoulListSink_Str`).

extern crate alloc;

use alloc::boxed::Box;
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write as _;

use crate::layout::{Abi, FieldLayout, StructLayout};

/// The generic records.
const GENERICS: [&str; 3] = ["Items", "ItemsMut", "ListSink"];

/// A parsed Rust type of the definition.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ty {
    /// A named type with an optional type argument.
    Named(String, Option<Box<Ty>>),
    /// `*const T` (true) or `*mut T`.
    Ptr(bool, Box<Ty>),
    /// A function pointer: parameters (name, type) and result.
    Fn(Vec<(String, Ty)>, Option<Box<Ty>>),
}

/// Splits a type as `stringify!` writes it into tokens.
fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {}
            '"' => {
                let mut lit = String::from('"');
                for c in chars.by_ref() {
                    lit.push(c);
                    if c == '"' {
                        break;
                    }
                }
                out.push(lit);
            }
            '-' if chars.peek() == Some(&'>') => {
                chars.next();
                out.push("->".into());
            }
            c if c.is_alphanumeric() || c == '_' => {
                let mut id = String::from(c);
                while let Some(&n) = chars.peek() {
                    if n.is_alphanumeric() || n == '_' {
                        id.push(n);
                        chars.next();
                    } else {
                        break;
                    }
                }
                out.push(id);
            }
            c => out.push(c.to_string()),
        }
    }
    out
}

/// A recursive-descent parser over [`tokens`].
struct Parser {
    tokens: Vec<String>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> &str {
        self.tokens.get(self.at).map_or("", String::as_str)
    }

    fn next(&mut self) -> String {
        let t = self.peek().to_string();
        self.at += 1;
        t
    }

    fn ty(&mut self) -> Ty {
        match self.peek() {
            "*" => {
                self.next();
                let constant = self.next() == "const";
                Ty::Ptr(constant, Box::new(self.ty()))
            }
            "unsafe" => {
                while self.next() != "fn" {}
                self.next(); // (
                let mut params = Vec::new();
                while self.peek() != ")" {
                    let name = if self.tokens.get(self.at + 1).is_some_and(|t| t == ":") {
                        let name = self.next();
                        self.next();
                        name
                    } else {
                        String::new()
                    };
                    params.push((name, self.ty()));
                    if self.peek() == "," {
                        self.next();
                    }
                }
                self.next(); // )
                let result = (self.peek() == "->").then(|| {
                    self.next();
                    Box::new(self.ty())
                });
                Ty::Fn(params, result)
            }
            _ => {
                let name = self.next();
                let arg = (self.peek() == "<").then(|| {
                    self.next();
                    let arg = self.ty();
                    self.next(); // >
                    Box::new(arg)
                });
                if name == "Option" {
                    return arg.map_or(Ty::Named(name, None), |a| *a);
                }
                Ty::Named(name, arg)
            }
        }
    }
}

/// Parses a type of the definition.
pub(crate) fn parse(s: &str) -> Ty {
    Parser {
        tokens: tokens(s),
        at: 0,
    }
    .ty()
}

/// The aliases that are spelled out in C.
pub(crate) fn resolve(ty: Ty) -> Ty {
    let Ty::Named(name, arg) = ty else {
        return match ty {
            Ty::Ptr(c, t) => Ty::Ptr(c, Box::new(resolve(*t))),
            Ty::Fn(p, r) => Ty::Fn(
                p.into_iter().map(|(n, t)| (n, resolve(t))).collect(),
                r.map(|r| Box::new(resolve(*r))),
            ),
            Ty::Named(..) => ty,
        };
    };
    let named = |n: &str| Ty::Named(n.into(), None);
    match (name.as_str(), arg) {
        ("In" | "Opt", Some(t)) => Ty::Ptr(true, Box::new(resolve(*t))),
        ("InOut", Some(t)) => Ty::Ptr(false, Box::new(resolve(*t))),
        ("Ptr", None) => Ty::Ptr(true, Box::new(named("c_void"))),
        ("Ctx", None) => Ty::Ptr(false, Box::new(named("Context"))),
        ("OutParam", Some(t)) => match *t {
            Ty::Named(n, None) if n == "Str" => Ty::Ptr(false, Box::new(named("StrBuf"))),
            Ty::Named(n, None) if n == "Bytes" => Ty::Ptr(true, Box::new(named("ByteSink"))),
            Ty::Named(n, Some(a)) if n == "Each" => Ty::Ptr(
                true,
                Box::new(Ty::Named("ListSink".into(), Some(Box::new(resolve(*a))))),
            ),
            other => Ty::Ptr(false, Box::new(resolve(other))),
        },
        (_, arg) => Ty::Named(name, arg.map(|a| Box::new(resolve(*a)))),
    }
}

/// The C name of a named type.
pub(crate) fn c_name(name: &str, arg: Option<&Ty>) -> String {
    let prim = match name {
        "u8" => "uint8_t",
        "u16" => "uint16_t",
        "u32" => "uint32_t",
        "u64" => "uint64_t",
        "i8" => "int8_t",
        "i16" => "int16_t",
        "i32" => "int32_t",
        "i64" => "int64_t",
        "f32" => "float",
        "f64" => "double",
        "usize" => "size_t",
        "c_void" => "void",
        _ => "",
    };
    if !prim.is_empty() {
        return prim.into();
    }
    match arg {
        Some(Ty::Named(a, None)) => format!("Soul{name}_{a}"),
        _ => format!("Soul{name}"),
    }
}

/// A C declaration of `decl` (a name, possibly empty) with type `ty`.
pub(crate) fn declare(ty: &Ty, decl: &str) -> String {
    match ty {
        Ty::Named(name, arg) => {
            let base = c_name(name, arg.as_deref());
            if decl.is_empty() {
                base
            } else {
                format!("{base} {decl}")
            }
        }
        Ty::Ptr(constant, inner) => match &**inner {
            Ty::Fn(..) => declare(inner, decl),
            Ty::Named(..) if *constant => format!("const {}", declare(inner, &format!("*{decl}"))),
            _ => declare(inner, &format!("*{decl}")),
        },
        Ty::Fn(params, result) => {
            let params: Vec<String> = params.iter().map(|(n, t)| declare(t, n)).collect();
            let params = if params.is_empty() {
                "void".into()
            } else {
                params.join(", ")
            };
            let result = result
                .as_deref()
                .map_or_else(|| "void".into(), |r| declare(r, ""));
            format!("{result} (*{decl})({params})")
        }
    }
}

/// The `/** ... */` comment of documentation lines, indented.
fn doc(out: &mut String, docs: &[&str], indent: &str) {
    if docs.is_empty() {
        return;
    }
    let _ = writeln!(out, "{indent}/**");
    for line in docs {
        let _ = writeln!(
            out,
            "{indent} *{}",
            plain(line.trim_end()).replace("*/", "* /")
        );
    }
    let _ = writeln!(out, "{indent} */");
}

/// A documentation line without Rust link syntax: ``[`x`](path)`` and ``[`x`]`` become `` `x` ``.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(start) = rest.find("[`") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find("`]") else {
            out.push_str(&rest[start..]);
            return out;
        };
        out.push_str(&after[..=end]);
        rest = &after[end + 2..];
        if rest.starts_with('(') {
            rest = rest.find(')').map_or(rest, |close| &rest[close + 1..]);
        }
    }
    out.push_str(rest);
    out
}

/// Collects the generic records a type uses.
fn generics(ty: &Ty, found: &mut BTreeSet<(String, String)>) {
    match ty {
        Ty::Named(name, Some(arg)) if GENERICS.contains(&name.as_str()) => {
            if let Ty::Named(a, None) = &**arg {
                found.insert((name.clone(), a.clone()));
            }
        }
        Ty::Named(_, Some(arg)) | Ty::Ptr(_, arg) => generics(arg, found),
        Ty::Fn(params, result) => {
            for (_, p) in params {
                generics(p, found);
            }
            if let Some(r) = result {
                generics(r, found);
            }
        }
        Ty::Named(_, None) => {}
    }
}

fn record(out: &mut String, s: &StructLayout) {
    doc(out, s.docs, "");
    let _ = writeln!(out, "struct Soul{} {{", s.name);
    for f in s.fields {
        field(out, f);
    }
    let _ = writeln!(out, "}};\n");
}

fn field(out: &mut String, f: &FieldLayout) {
    doc(out, f.docs, "    ");
    let _ = writeln!(out, "    {};", declare(&resolve(parse(f.ty)), f.name));
}

/// The generic record `name` for the element type `elem` (a C type).
fn generic(out: &mut String, name: &str, elem: &str, c: &str) {
    match name {
        "Items" => {
            let _ = writeln!(
                out,
                "/** An array the caller passes. */\ntypedef struct {c} {{ const {elem} *ptr; size_t len; }} {c};\n"
            );
        }
        "ItemsMut" => {
            let _ = writeln!(
                out,
                "/** A caller-owned array the callee fills. */\ntypedef struct {c} {{ {elem} *ptr; size_t len; }} {c};\n"
            );
        }
        _ => {
            let _ = writeln!(
                out,
                "/** Receives a list one element after another. */\ntypedef struct {c} {{ uint32_t size; void *state; void (*push)(void *state, const {elem} *item); }} {c};\n"
            );
        }
    }
}

/// The header for the units of the ABI.
pub fn render(units: &[(&str, &Abi)]) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "/* The Hybrid plugin ABI {}.{}, generated from hybrid-abi. Do not edit. */\n\
         /* SPDX-License-Identifier: Apache-2.0 */\n\
         /* Building a plugin with an AI agent? Start with\n   \
         https://github.com/seawye/hybrid/blob/dev/docs/plugins-agents.md */\n\
         #ifndef HYBRID_H\n#define HYBRID_H\n\n#include <stddef.h>\n#include <stdint.h>\n\n\
         #ifdef __cplusplus\nextern \"C\" {{\n#endif\n",
        crate::ABI_MAJOR,
        crate::ABI_MINOR
    );
    declarations(&mut out, units);
    out.push_str("#ifdef __cplusplus\n}\n#endif\n\n#endif /* HYBRID_H */\n");
    out
}

pub(crate) fn declarations(out: &mut String, units: &[(&str, &Abi)]) {
    let _ = writeln!(out, "typedef struct SoulContext SoulContext;");
    for s in units.iter().flat_map(|(_, u)| u.structs) {
        let _ = writeln!(out, "typedef struct Soul{0} Soul{0};", s.name);
    }
    for i in units.iter().flat_map(|(_, u)| u.interfaces) {
        let _ = writeln!(out, "typedef struct Soul{0} Soul{0};", i.table);
    }
    out.push('\n');
    let mut found = BTreeSet::new();
    for (_, u) in units {
        for t in u.types {
            generics(&resolve(parse(t.definition)), &mut found);
        }
        for f in u.structs.iter().flat_map(|s| s.fields) {
            generics(&resolve(parse(f.ty)), &mut found);
        }
        for f in u.interfaces.iter().flat_map(|i| i.functions) {
            for p in f.params {
                generics(&resolve(parse(p.ty)), &mut found);
            }
            if let Some(r) = f.result {
                generics(&resolve(parse(&format!("OutParam<{r}>"))), &mut found);
            }
        }
    }
    let scalar = |t: &&crate::layout::TypeLayout| !matches!(parse(t.definition), Ty::Fn(..));
    for t in units.iter().flat_map(|(_, u)| u.types).filter(scalar) {
        doc(out, t.docs, "");
        let _ = writeln!(
            out,
            "typedef {};\n",
            declare(&resolve(parse(t.definition)), &format!("Soul{}", t.name))
        );
    }
    for (name, elem) in &found {
        generic(
            out,
            name,
            &c_name(elem, None),
            &format!("Soul{name}_{elem}"),
        );
    }
    for (_, u) in units {
        for t in u.types.iter().filter(|t| !scalar(t)) {
            doc(out, t.docs, "");
            let _ = writeln!(
                out,
                "typedef {};\n",
                declare(&resolve(parse(t.definition)), &format!("Soul{}", t.name))
            );
        }
    }
    for (_, u) in units {
        for s in u.structs {
            record(out, s);
        }
    }
    for (_, u) in units {
        for i in u.interfaces {
            doc(out, i.docs, "");
            let tier = crate::tiers::interface(i.name);
            if !i.name.starts_with("hybrid.embed.") {
                let _ = writeln!(out, "/* Tier: {}. */", tier.name());
            }
            let _ = writeln!(out, "#define SOUL_{}_NAME \"{}\"", upper(i.table), i.name);
            let _ = writeln!(out, "#define SOUL_{}_MAJOR {}", upper(i.table), i.major);
            let _ = writeln!(out, "#define SOUL_{}_MINOR {}", upper(i.table), i.minor);
            let _ = writeln!(
                out,
                "struct Soul{} {{\n    uint32_t size;\n    uint16_t major;\n    uint16_t minor;",
                i.table
            );
            for f in i.functions {
                doc(out, f.docs, "    ");
                let own = crate::tiers::function(i.name, f.name);
                if own != tier {
                    let _ = writeln!(out, "    /* Tier: {}. */", own.name());
                }
                let mut params: Vec<(String, Ty)> = f
                    .params
                    .iter()
                    .map(|p| (p.name.into(), resolve(parse(p.ty))))
                    .collect();
                if let Some(r) = f.result {
                    params.push(("out".into(), resolve(parse(&format!("OutParam<{r}>")))));
                }
                let ty = Ty::Fn(params, Some(Box::new(Ty::Named("Status".into(), None))));
                let _ = writeln!(out, "    {};", declare(&ty, f.name));
            }
            let _ = writeln!(out, "}};\n");
        }
    }
    for (_, u) in units {
        for g in u.groups {
            doc(out, g.docs, "");
            let prefix = format!("{}::", g.name);
            for c in u.consts.iter().filter(|c| c.name.starts_with(&prefix)) {
                let name = format!("SOUL_{}_{}", g.name.to_uppercase(), &c.name[prefix.len()..]);
                let value = match normalize_ty(c.ty).as_str() {
                    "u32" | "Key" | "BlockState" | "Bool" => {
                        format!("{}u", c.value.cast_unsigned() & u64::from(u32::MAX))
                    }
                    "u64" | "ItemStack" => format!("{}ull", c.value.cast_unsigned()),
                    _ => c.value.to_string(),
                };
                let _ = writeln!(out, "#define {name} {value}");
            }
            out.push('\n');
        }
    }
}

fn normalize_ty(ty: &str) -> String {
    ty.chars().filter(|c| !c.is_whitespace()).collect()
}

/// `PlayerJoin` as `PLAYER_JOIN`.
pub(crate) fn upper(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
    }
    out
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;

    /// `include/hybrid.h` is the header of the current definition (`HYBRID_BLESS=1`
    /// writes it) and a C compiler, when there is one, accepts it.
    #[test]
    fn header_is_current() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("include/hybrid.h");
        let header = render(crate::UNITS);
        if std::env::var_os("HYBRID_BLESS").is_some() {
            std::fs::create_dir_all(path.parent().expect("the include folder"))
                .expect("create include/");
            std::fs::write(&path, &header).expect("write the header");
        }
        let recorded = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            recorded == header,
            "include/hybrid.h is out of date; HYBRID_BLESS=1 cargo test -p hybrid-abi"
        );
        let compiled = std::process::Command::new("cc")
            .args(["-std=c11", "-Wall", "-Werror", "-fsyntax-only", "-x", "c"])
            .arg(&path)
            .status();
        if let Ok(status) = compiled {
            assert!(status.success(), "the C compiler refuses include/hybrid.h");
        }
    }
}
