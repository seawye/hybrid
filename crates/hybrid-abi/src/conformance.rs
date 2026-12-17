//! The host conformance kit: a plugin library in C that calls every function of every interface
//! and checks the rules of the ABI that no type expresses (statuses, `last_error`, buffers,
//! contexts, owners, threads, who frees what). Its runtime is hand-written
//! (`conformance/conformance.c`, [`RUNTIME`]); its cases are generated from [`crate::layout`]
//! ([`render`], `conformance/cases.h`): for every function a call whose arguments come from the
//! runtime's argument helpers, so a new function or parameter type cannot go without a case: a
//! type without an argument rule fails the generation.

extern crate alloc;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write as _;

use crate::cheader::{Ty, c_name, declare, parse, resolve, upper};
use crate::layout::{Abi, FunctionLayout, InterfaceLayout, StructLayout};

/// The hand-written runtime of the conformance plugin; it includes `cases.h`.
pub const RUNTIME: &str = include_str!("../conformance/conformance.c");

/// The `plugin.toml` of the conformance plugin for hosts that read one.
pub const MANIFEST: &str = include_str!("../conformance/plugin.toml");

/// Records with their own argument helper in the runtime (`conf_<lower name>`).
const VALUES: &[(&str, &str)] = &[
    ("Uuid", "conf_uuid"),
    ("WorldHandle", "conf_world"),
    ("Key", "conf_key"),
    ("BlockState", "conf_state"),
    ("ItemStack", "conf_stack"),
    ("Bool", "conf_bool"),
    ("Str", "conf_str"),
    ("Text", "conf_text"),
    ("Bytes", "conf_bytes"),
    ("BlockPos", "conf_pos"),
    ("Vec3", "conf_vec3"),
    ("PluginId", "conf_plugin"),
];

/// The generator's state: the records by name and what the generated code needs.
struct Gen<'a> {
    structs: BTreeMap<&'static str, &'a StructLayout>,
    fn_types: BTreeMap<&'static str, Ty>,
    /// Records that need a fill function.
    fills: BTreeSet<String>,
    /// Callback types that need a stub.
    callbacks: BTreeSet<String>,
    /// Element types of list sinks that need a push function.
    sinks: BTreeSet<String>,
}

/// The flags of a function (`CONF_F_*` in the runtime).
#[derive(Default)]
struct Flags {
    ctx: bool,
    str_in: bool,
    world_in: bool,
    stack_in: bool,
    str_out: bool,
    list_out: bool,
    bytes_out: bool,
    subject_world: bool,
}

impl Gen<'_> {
    /// Statements that assign an argument value of `ty` to the lvalue `target`.
    fn assign(
        &mut self,
        target: &str,
        ty: &Ty,
        opt: bool,
        out: &mut Vec<String>,
    ) -> Result<(), String> {
        match ty {
            Ty::Named(name, None) => {
                if let Some((_, helper)) = VALUES.iter().find(|(n, _)| n == name) {
                    out.push(format!("{target} = {helper}(c);"));
                    return Ok(());
                }
                let int = match name.as_str() {
                    "u8" | "u16" | "u32" | "u64" | "usize" => {
                        Some(("conf_uint", c_name(name, None)))
                    }
                    "i8" | "i16" | "i32" | "i64" => Some(("conf_int", c_name(name, None))),
                    "f32" | "f64" => Some(("conf_float", c_name(name, None))),
                    _ => None,
                };
                if let Some((helper, c)) = int {
                    let arg = if helper == "conf_float" {
                        String::new()
                    } else {
                        format!(", sizeof({c})")
                    };
                    out.push(format!("{target} = ({c}){helper}(c{arg});"));
                    return Ok(());
                }
                if name == "DropFn" {
                    out.push(format!("{target} = conf_drop;"));
                    return Ok(());
                }
                if self.fn_types.contains_key(name.as_str()) {
                    self.callbacks.insert(name.clone());
                    out.push(format!("{target} = conf_cb_{name};"));
                    return Ok(());
                }
                if self.structs.contains_key(name.as_str()) {
                    self.fills.insert(name.clone());
                    out.push(format!("conf_fill_{name}(c, &{target});"));
                    return Ok(());
                }
                Err(format!("no argument rule for the type {name}"))
            }
            Ty::Named(name, Some(elem)) if name == "Items" || name == "ItemsMut" => {
                let Ty::Named(e, None) = &**elem else {
                    return Err(format!("no argument rule for {name} of {elem:?}"));
                };
                let ce = c_name(e, None);
                let count = if name == "Items" { 1 } else { 4 };
                let var = format!("e{}", out.len());
                out.push(format!(
                    "{{ {ce} *{var} = ({ce} *)conf_alloc(c, {count} * sizeof *{var});"
                ));
                if name == "Items" {
                    self.assign(&format!("{var}[0]"), elem, false, out)?;
                }
                out.push(format!(
                    "{target}.ptr = {var}; {target}.len = conf_count(c, {count}); }}"
                ));
                Ok(())
            }
            Ty::Ptr(_, inner) => match &**inner {
                Ty::Named(n, None) if n == "Context" => {
                    out.push(format!("{target} = conf_ctx(c);"));
                    Ok(())
                }
                Ty::Named(n, None) if n == "c_void" => {
                    out.push(format!("{target} = conf_pointer(c);"));
                    Ok(())
                }
                Ty::Named(n, None) if self.structs.contains_key(n.as_str()) => {
                    let var = format!("p{}", out.len());
                    let c = c_name(n, None);
                    out.push(format!(
                        "{{ {c} *{var} = ({c} *)conf_alloc(c, sizeof *{var});"
                    ));
                    self.assign(&format!("(*{var})"), inner, false, out)?;
                    let value = if opt {
                        format!("conf_opt(c, {var})")
                    } else {
                        var
                    };
                    out.push(format!("{target} = {value}; }}"));
                    Ok(())
                }
                _ => Err(format!("no argument rule for a pointer to {inner:?}")),
            },
            _ => Err(format!("no argument rule for {ty:?}")),
        }
    }

    /// The fill function of a record: every field gets an argument value, `size` its size;
    /// pointers inside records stay null.
    fn fill(&mut self, name: &str) -> Result<String, String> {
        let s = self
            .structs
            .get(name)
            .copied()
            .ok_or_else(|| format!("no record {name}"))?;
        let mut body = Vec::new();
        for f in s.fields {
            let ty = resolve(parse(f.ty));
            let target = format!("r->{}", f.name);
            match (&ty, f.name) {
                (_, "size") if f.offset == 0 => body.push("r->size = (uint32_t)sizeof *r;".into()),
                (Ty::Ptr(false, inner), "user") if matches!(&**inner, Ty::Named(n, None) if n == "c_void") =>
                {
                    body.push(format!("{target} = conf_user(c);"));
                }
                (Ty::Ptr(..), _) if !matches!(&ty, Ty::Ptr(_, i) if matches!(&**i, Ty::Fn(..))) => {
                    body.push(format!("{target} = NULL;"));
                }
                (Ty::Fn(..), _) => {
                    return Err(format!("{name}.{}: an unnamed function type", f.name));
                }
                _ => self.assign(&target, &ty, false, &mut body)?,
            }
        }
        let mut out = format!(
            "static void conf_fill_{name}(ConfCall *c, Hybrid{name} *r) {{\n    memset(r, 0, sizeof *r);\n"
        );
        for line in body {
            let _ = writeln!(out, "    {line}");
        }
        out.push_str("}\n");
        Ok(out)
    }

    /// A callback stub of a function type the plugin hands to the host.
    fn callback(&self, name: &str) -> Result<String, String> {
        let Some(Ty::Fn(params, result)) = self.fn_types.get(name) else {
            return Err(format!("{name} is not a function type"));
        };
        let decl = declare(
            &Ty::Fn(params.clone(), result.clone()),
            &format!("conf_cb_{name}"),
        );
        // `R (*conf_cb_X)(params)` as a definition `static R conf_cb_X(params)`.
        let decl = decl.replacen(&format!("(*conf_cb_{name})"), &format!("conf_cb_{name}"), 1);
        let mut out = format!("static {decl} {{\n");
        let user = params.iter().any(|(n, _)| n == "user");
        for (n, _) in params {
            if n != "user" {
                let _ = writeln!(out, "    (void){n};");
            }
        }
        let _ = writeln!(
            out,
            "    conf_callback({}, \"{name}\");",
            if user { "user" } else { "NULL" }
        );
        match result.as_deref() {
            None => {}
            Some(Ty::Named(r, None)) if r == "Status" => {
                out.push_str("    return HYBRID_STATUS_OK;\n");
            }
            Some(Ty::Named(r, None)) if r == "Bool" => out.push_str("    return 0;\n"),
            Some(r) => return Err(format!("{name}: no stub result for {r:?}")),
        }
        out.push_str("}\n");
        Ok(out)
    }

    /// The case of one function: builds its arguments, calls it and hands the status and
    /// output to the runtime.
    fn case(
        &mut self,
        i: &InterfaceLayout,
        f: &FunctionLayout,
        flags: &mut Flags,
    ) -> Result<String, String> {
        let mut body = Vec::new();
        let mut args = Vec::new();
        let subjects = subjects(f.owner);
        for (n, p) in f.params.iter().enumerate() {
            let ty = resolve(parse(p.ty));
            let var = format!("a{n}");
            let opt = p.ty.trim_start().starts_with("Opt");
            match &ty {
                Ty::Named(t, None) if n == 0 && t == "PluginId" => {
                    args.push("c->plugin".to_string());
                    continue;
                }
                Ty::Ptr(false, inner)
                    if n == 0 && matches!(&**inner, Ty::Named(t, None) if t == "Context") =>
                {
                    flags.ctx = true;
                    args.push("conf_ctx(c)".to_string());
                    continue;
                }
                Ty::Named(t, None) => match t.as_str() {
                    "Str" | "Text" => flags.str_in = true,
                    "WorldHandle" => {
                        flags.world_in = true;
                        if subjects.iter().any(|s| s == p.name) {
                            flags.subject_world = true;
                        }
                    }
                    "ItemStack" => flags.stack_in = true,
                    _ => {}
                },
                _ => {}
            }
            body.push(format!("{};", declare(&ty, &var)));
            if p.name == "user"
                && matches!(&ty, Ty::Ptr(_, i) if matches!(&**i, Ty::Named(n, None) if n == "c_void"))
            {
                // Handed back to the plugin's callbacks.
                body.push(format!("{var} = conf_user(c);"));
                args.push(var);
                continue;
            }
            self.assign(&var, &ty, opt, &mut body)?;
            args.push(var);
        }
        if let Some(r) = f.result {
            let out = resolve(parse(&format!("OutParam<{r}>")));
            match parse(r) {
                Ty::Named(n, None) if n == "Str" => {
                    flags.str_out = true;
                    body.push("HybridStrBuf *out = conf_strbuf(c);".into());
                }
                Ty::Named(n, None) if n == "Bytes" => {
                    flags.bytes_out = true;
                    body.push("const HybridByteSink *out = conf_bytesink(c);".into());
                }
                Ty::Named(n, Some(elem)) if n == "Each" => {
                    flags.list_out = true;
                    let Ty::Named(e, None) = *elem else {
                        return Err(format!("{}.{}: a list of {elem:?}", i.name, f.name));
                    };
                    let sink = c_name("ListSink", Some(&Ty::Named(e.clone(), None)));
                    body.push(format!(
                        "{sink} sink = {{(uint32_t)sizeof sink, c, conf_push_{e}}};\n    const {sink} *out = &sink;"
                    ));
                    self.sinks.insert(e);
                }
                Ty::Named(n, None) => {
                    let Ty::Ptr(_, inner) = out else {
                        return Err(format!("{}.{}: result {n}", i.name, f.name));
                    };
                    let c = declare(&inner, "v");
                    let kind = if n == "ItemStack" {
                        "CONF_OUT_STACK"
                    } else if self
                        .structs
                        .get(n.as_str())
                        .is_some_and(|s| s.fields.first().is_some_and(|f| f.name == "size"))
                    {
                        "CONF_OUT_SIZED"
                    } else {
                        "CONF_OUT_VALUE"
                    };
                    body.push(format!(
                        "struct {{ {c}; uint8_t canary[CONF_CANARY]; }} o;\n    {} *out = &o.v;\n    conf_out(c, out, sizeof o.v, o.canary, {kind});",
                        declare(&inner, "")
                    ));
                }
                other => return Err(format!("{}.{}: result {other:?}", i.name, f.name)),
            }
            args.push("out".into());
        }
        let mut out = format!(
            "static HybridStatus conf_call_{}_{}(ConfCall *c, const void *table) {{\n    const Hybrid{} *t = (const Hybrid{} *)table;\n",
            i.table, f.name, i.table, i.table
        );
        for line in body {
            let _ = writeln!(out, "    {line}");
        }
        let _ = writeln!(
            out,
            "    return conf_done(c, t->{}({}));\n}}\n",
            f.name,
            args.join(", ")
        );
        Ok(out)
    }
}

/// The parameter names an owner annotation names as its subject (`write(world, pos)`).
fn subjects(owner: &str) -> Vec<String> {
    owner
        .split_once('(')
        .map(|(_, rest)| {
            rest.trim_end_matches(')')
                .split(',')
                .map(|s| s.trim().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// The owner kind of an annotation (`CONF_OWNER_*`).
fn owner_kind(owner: &str) -> Result<&'static str, String> {
    match owner.split('(').next().unwrap_or("").trim() {
        "global" => Ok("CONF_OWNER_GLOBAL"),
        "host" => Ok("CONF_OWNER_HOST"),
        "read" => Ok("CONF_OWNER_READ"),
        "write" => Ok("CONF_OWNER_WRITE"),
        other => Err(format!("unknown owner annotation {other}")),
    }
}

/// The cases of every function of `units` (`conformance/cases.h`); an error names a type or
/// annotation the generator has no rule for.
///
/// # Errors
///
/// When a parameter, field or result type has no argument rule.
pub fn render(units: &[(&str, &Abi)]) -> Result<String, String> {
    let mut g = Gen {
        structs: BTreeMap::new(),
        fn_types: BTreeMap::new(),
        fills: BTreeSet::new(),
        callbacks: BTreeSet::new(),
        sinks: BTreeSet::new(),
    };
    for (_, u) in units {
        for s in u.structs {
            g.structs.insert(s.name, s);
        }
        for t in u.types {
            let ty = resolve(parse(t.definition));
            if matches!(ty, Ty::Fn(..)) {
                g.fn_types.insert(t.name, ty);
            }
        }
    }
    let mut cases = String::new();
    let mut table = String::new();
    let mut interfaces = String::new();
    let mut count = 0usize;
    for (index, i) in units.iter().flat_map(|(_, u)| u.interfaces).enumerate() {
        let tier = crate::tiers::interface(i.name);
        let _ = writeln!(
            interfaces,
            "    {{\"{}\", HYBRID_{t}_MAJOR, HYBRID_{t}_MINOR, sizeof(Hybrid{}), CONF_TIER_{}}},",
            i.name,
            i.table,
            tier.name().to_uppercase(),
            t = upper(i.table)
        );
        for f in i.functions {
            let mut flags = Flags::default();
            let case = g
                .case(i, f, &mut flags)
                .map_err(|e| format!("{}.{}: {e}", i.name, f.name))?;
            cases.push_str(&case);
            let mut bits = Vec::new();
            for (on, name) in [
                (flags.ctx, "CONF_F_CTX"),
                (flags.str_in, "CONF_F_STR_IN"),
                (flags.world_in, "CONF_F_WORLD_IN"),
                (flags.stack_in, "CONF_F_STACK_IN"),
                (flags.str_out, "CONF_F_STR_OUT"),
                (flags.list_out, "CONF_F_LIST_OUT"),
                (flags.bytes_out, "CONF_F_BYTES_OUT"),
                (flags.subject_world, "CONF_F_SUBJECT_WORLD"),
            ] {
                if on {
                    bits.push(name);
                }
            }
            let bits = if bits.is_empty() {
                "0".to_string()
            } else {
                bits.join(" | ")
            };
            let _ = writeln!(
                table,
                "    {{{index}, \"{}\", offsetof(Hybrid{}, {}), CONF_TIER_{}, {}, {bits}, conf_call_{}_{}}},",
                f.name,
                i.table,
                f.name,
                crate::tiers::function(i.name, f.name).name().to_uppercase(),
                owner_kind(f.owner).map_err(|e| format!("{}.{}: {e}", i.name, f.name))?,
                i.table,
                f.name
            );
            count += 1;
        }
    }
    // Fill functions may need further records and callbacks: close over them.
    let mut fills = BTreeMap::new();
    while let Some(name) = g.fills.iter().find(|n| !fills.contains_key(*n)).cloned() {
        let text = g.fill(&name).map_err(|e| format!("record {name}: {e}"))?;
        fills.insert(name, text);
    }
    let mut out = String::new();
    let _ = writeln!(
        out,
        "/* The host conformance cases of the Hybrid plugin ABI {}.{}, generated from\n * hybrid-abi. Do not edit. Included by conformance.c, which defines the conf_* helpers. */\n/* SPDX-License-Identifier: Apache-2.0 */\n",
        crate::ABI_MAJOR,
        crate::ABI_MINOR
    );
    out.push_str("/* Callbacks the plugin hands to the host. */\n");
    for name in &g.callbacks {
        out.push_str(&g.callback(name)?);
    }
    out.push_str("\n/* List sinks. */\n");
    for e in &g.sinks {
        let ty = Ty::Named(e.clone(), None);
        let _ = writeln!(
            out,
            "static void conf_push_{e}(void *state, const {} *item) {{ conf_pushed(state, item); }}",
            declare(&ty, "")
        );
    }
    out.push_str("\n/* Records. */\n");
    for name in fills.keys() {
        let _ = writeln!(
            out,
            "static void conf_fill_{name}(ConfCall *c, Hybrid{name} *r);"
        );
    }
    for text in fills.values() {
        out.push_str(text);
    }
    out.push_str("\n/* One case per function. */\n");
    out.push_str(&cases);
    let _ = writeln!(
        out,
        "#define CONF_INTERFACES {}\nstatic const ConfInterface conf_interfaces[CONF_INTERFACES] = {{\n{interfaces}}};\n",
        units.iter().map(|(_, u)| u.interfaces.len()).sum::<usize>()
    );
    let _ = writeln!(
        out,
        "#define CONF_FUNCTIONS {count}\nstatic const ConfFunction conf_functions[CONF_FUNCTIONS] = {{\n{table}}};"
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;

    /// `conformance/cases.h` holds the cases of the current definition (`HYBRID_BLESS=1`
    /// writes it), every function has one, and a C compiler, when there is one, builds the
    /// plugin without warnings.
    #[test]
    fn cases_are_current() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let path = dir.join("conformance/cases.h");
        let cases = render(crate::UNITS).unwrap_or_else(|e| std::panic!("no case: {e}"));
        if std::env::var_os("HYBRID_BLESS").is_some() {
            std::fs::write(&path, &cases).expect("write the cases");
        }
        let recorded = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            recorded == cases,
            "conformance/cases.h is out of date; HYBRID_BLESS=1 cargo test -p hybrid-abi"
        );
        let compiled = std::process::Command::new("cc")
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-fsyntax-only",
                "-I",
            ])
            .arg(dir.join("include"))
            .arg(dir.join("conformance/conformance.c"))
            .status();
        if let Ok(status) = compiled {
            assert!(
                status.success(),
                "the C compiler refuses the conformance plugin"
            );
        }
    }
}
