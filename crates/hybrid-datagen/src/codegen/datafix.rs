//! `datafix.rs` of `hybrid-data`: the tables of Vanilla's fixer classes that upgrading worlds
//! of 1.12 to 1.19 needs, from `datafix/` of the normalised data.

use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;

use super::{HEADER, arr, num, table};
use crate::{Result, read_json};

/// The tables of Vanilla's fixer classes (`hybrid_data::datafix`), from `datafix/`.
pub(super) fn generate(dir: &Path) -> Result<String> {
    let load = |name: &str| arr(&read_json(&dir.join(format!("{name}.json")))?);
    let mut o = String::from(HEADER);
    o.push_str("\nuse crate::datafix::StateTag;\n\n");

    let states = load("block_states")?;
    let _ = writeln!(
        o,
        "/// `BlockStateData`'s state objects, each once (the flattening tells them apart by identity).\n\
         pub static BLOCK_STATES: [StateTag; {}] = [",
        states.len()
    );
    for state in &states {
        let _ = writeln!(o, "    {},", state_tag(state)?);
    }
    o.push_str("];\n\n");
    let index = |v: &Value| -> Result<u16> {
        match v.as_i64() {
            Some(-1) => Ok(u16::MAX),
            Some(i) => u16::try_from(i)
                .ok()
                .filter(|&i| usize::from(i) < states.len())
                .ok_or_else(|| format!("datafix: state index {i} out of range")),
            None => Err(format!("datafix: state index {v}")),
        }
    };
    let by_id = load("block_state_by_id")?
        .iter()
        .map(index)
        .collect::<Result<Vec<_>>>()?;
    let defaults = load("block_defaults")?
        .iter()
        .map(index)
        .collect::<Result<Vec<_>>>()?;
    if by_id.len() != 4096 || defaults.len() != 256 {
        return Err("datafix: BlockStateData tables of unexpected size".into());
    }
    table(
        &mut o,
        "`BlockStateData.MAP` after `finalizeMaps`: the state of `id << 4 | metadata` ([`BLOCK_STATES`] index, `u16::MAX` for none).",
        "BLOCK_STATE_BY_ID",
        "u16",
        &by_id,
    );
    table(
        &mut o,
        "`BlockStateData.BLOCK_DEFAULTS`: the state of each numeric block id without its metadata ([`BLOCK_STATES`] index, `u16::MAX` for none).",
        "BLOCK_DEFAULTS",
        "u16",
        &defaults,
    );

    let mut old = Vec::new();
    for entry in load("id_by_old")? {
        let id = u16::try_from(num(&entry["id"])?).map_err(|e| e.to_string())?;
        old.push((state_key(&entry)?, id, state_tag(&entry)?));
    }
    old.sort();
    let _ = writeln!(
        o,
        "/// `BlockStateData.ID_BY_OLD`: the numeric id of a block state of 1.12, sorted by name and properties.\n\
         pub static ID_BY_OLD: [(StateTag, u16); {}] = [",
        old.len()
    );
    for (_, id, tag) in &old {
        let _ = writeln!(o, "    ({tag}, {id}),");
    }
    o.push_str("];\n\n");

    let pairs = |name: &str| -> Result<Vec<(String, Value)>> {
        let mut v = load(name)?
            .iter()
            .map(|p| {
                Ok((
                    p[0].as_str()
                        .ok_or_else(|| format!("datafix/{name}: key"))?
                        .to_owned(),
                    p[1].clone(),
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        v.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(v)
    };
    for (name, ident, doc) in [
        (
            "id_by_old_name",
            "ID_BY_OLD_NAME",
            "`BlockStateData.ID_BY_OLD_NAME`: the numeric id of the first state registered for a block name of 1.12, sorted.",
        ),
        (
            "entity_block_ids",
            "ENTITY_BLOCK_IDS",
            "`EntityBlockStateFix.MAP`: the numeric block id of a block name of 1.12, sorted.",
        ),
    ] {
        let entries = pairs(name)?;
        let _ = writeln!(
            o,
            "/// {doc}\npub static {ident}: [(&str, u16); {}] = [",
            entries.len()
        );
        for (key, id) in &entries {
            let id = u16::try_from(num(id)?).map_err(|e| e.to_string())?;
            let _ = writeln!(o, "    ({key:?}, {id}),");
        }
        o.push_str("];\n\n");
    }
    let items = pairs("item_flattening")?;
    let _ = writeln!(
        o,
        "/// `ItemStackTheFlatteningFix.MAP`: `<id>.<damage>` of 1.12 to the item id of 1.13, sorted.\n\
         pub static ITEM_FLATTENING: [(&str, &str); {}] = [",
        items.len()
    );
    for (key, id) in &items {
        let id = id.as_str().ok_or("datafix/item_flattening: value")?;
        let _ = writeln!(o, "    ({key:?}, {id:?}),");
    }
    o.push_str("];\n\n");
    for (name, ident, doc) in [
        (
            "item_flattening_ids",
            "ITEM_FLATTENING_IDS",
            "`ItemStackTheFlatteningFix.IDS`: the item ids of 1.12 with an entry in [`ITEM_FLATTENING`], sorted.",
        ),
        (
            "damage_ids",
            "DAMAGE_IDS",
            "`ItemStackTheFlatteningFix.DAMAGE_IDS`: items whose damage value is a durability, sorted.",
        ),
    ] {
        let mut names = load(name)?
            .iter()
            .map(|n| {
                n.as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| format!("datafix/{name}"))
            })
            .collect::<Result<Vec<_>>>()?;
        names.sort();
        let _ = writeln!(
            o,
            "/// {doc}\npub static {ident}: [&str; {}] = [",
            names.len()
        );
        for n in &names {
            let _ = writeln!(o, "    {n:?},");
        }
        o.push_str("];\n\n");
    }
    Ok(o)
}

/// The name and sorted properties of a state of the fixer tables, for sorting.
fn state_key(v: &Value) -> Result<(String, Vec<(String, String)>)> {
    let name = v["name"].as_str().ok_or("datafix: state name")?.to_owned();
    let mut properties = Vec::new();
    if let Some(p) = v.get("properties") {
        for (key, value) in p.as_object().ok_or("datafix: properties")? {
            let value = value.as_str().ok_or("datafix: property value")?;
            properties.push((key.clone(), value.to_owned()));
        }
    }
    properties.sort();
    Ok((name, properties))
}

/// A `StateTag` literal.
fn state_tag(v: &Value) -> Result<String> {
    let (name, properties) = state_key(v)?;
    let properties: Vec<String> = properties
        .iter()
        .map(|(k, v)| format!("({k:?}, {v:?})"))
        .collect();
    Ok(format!(
        "StateTag {{ name: {name:?}, properties: &[{}] }}",
        properties.join(", ")
    ))
}
