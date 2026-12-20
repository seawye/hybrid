//! What a scenario's build must do (`"expect"`), checked on a trace: a machine that does not
//! work in Vanilla compares equal in Hybrid just as well, so its scenario proves nothing.
//!
//! Each entry of the scenario's `"expect"` list is one check, at the end of world tick `tick`:
//!
//! - `{"tick": 7, "pos": [x, y, z], "block": "minecraft:piston[extended=true]"}`: the block has
//!   that name and the properties given (others any).
//! - `{"tick": 9, "pos": [x, y, z], "items": {"minecraft:stone": 3}}`: the container's block
//!   entity holds exactly these items, all slots summed, and nothing else.
//! - `{"tick": 9, "entities": "minecraft:item", "from": [x, y, z], "to": [x, y, z],
//!   "count": 1}`: that many entities of the type stand in the box (inclusive blocks; without
//!   `from` and `to` the whole region).
//! - `{"tick": 9, "blocks": "minecraft:tnt", "at_most": 0}`: blocks of the name in the region.
//! - `{"changes": ["minecraft:redstone_lamp"], "at_least": 1, "name": "lamps"}`: blocks of
//!   these names change state (to or from one of them) at least that often over the run. With
//!   `"flag_below"` instead, fewer changes are a fact starting with `flagged:`, not a failure.
//! - `{"one_of": [{"name": "east first", "all": [...]}, ...]}`: every check of one of the
//!   alternatives holds.
//!
//! [`check`] gives the failed checks and the facts the run showed (the change counts, the
//! alternative that held).

use serde_json::Value;
use hybrid_base::BlockPos;

use crate::trace::{Frame, Trace};

/// The result of a scenario's expectations on a trace.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// The checks that failed, as text.
    pub failures: Vec<String>,
    /// What the run showed: change counts and the alternatives that held.
    pub facts: Vec<String>,
}

impl Report {
    pub fn works(&self) -> bool {
        self.failures.is_empty()
    }
}

/// The scenario's expectations checked on `trace`; `None` for a scenario without any.
pub fn check(scenario: &Value, trace: &Trace) -> Option<Report> {
    let list = scenario.get("expect")?.as_array()?;
    let mut report = Report::default();
    for e in list {
        check_one(e, trace, &mut report);
    }
    Some(report)
}

fn check_one(e: &Value, trace: &Trace, report: &mut Report) {
    if let Some(alternatives) = e.get("one_of").and_then(Value::as_array) {
        one_of(alternatives, trace, report);
        return;
    }
    if let Some(names) = e.get("changes").and_then(Value::as_array) {
        let names: Vec<&str> = names.iter().filter_map(Value::as_str).collect();
        let n = changes(trace, &names);
        let label = e.get("name").and_then(Value::as_str).unwrap_or("changes");
        report.facts.push(format!("{label} {n}"));
        if e.get("flag_below")
            .and_then(Value::as_u64)
            .is_some_and(|below| n < below)
        {
            report.facts.push(format!("flagged: {label} never switch"));
        }
        let least = e.get("at_least").and_then(Value::as_u64).unwrap_or(0);
        if n < least {
            report
                .failures
                .push(format!("{label}: {n} changes, expected at least {least}"));
        }
        return;
    }
    let Some(tick) = e.get("tick").and_then(Value::as_u64) else {
        report.failures.push(format!("no tick in {e}"));
        return;
    };
    let Some(frame) = trace.frames.iter().find(|f| u64::from(f.tick) == tick) else {
        report.failures.push(format!("no frame of tick {tick}"));
        return;
    };
    if let Err(failure) = check_at(e, trace, frame) {
        report.failures.push(format!("tick {tick}: {failure}"));
    }
}

/// The first alternative whose checks all hold, as a fact; a failure if none does.
fn one_of(alternatives: &[Value], trace: &Trace, report: &mut Report) {
    let mut names = Vec::new();
    for a in alternatives {
        let name = a.get("name").and_then(Value::as_str).unwrap_or("?");
        let mut inner = Report::default();
        for e in a.get("all").and_then(Value::as_array).into_iter().flatten() {
            check_one(e, trace, &mut inner);
        }
        if inner.works() {
            report.facts.push(name.to_owned());
            return;
        }
        names.push(format!(
            "{name} ({})",
            inner.failures.first().map_or("", String::as_str)
        ));
    }
    report
        .failures
        .push(format!("none of: {}", names.join("; ")));
}

fn pos(v: &Value) -> Option<BlockPos> {
    let a = v.as_array()?;
    let c = |i: usize| a.get(i)?.as_i64().and_then(|n| i32::try_from(n).ok());
    Some(BlockPos::new(c(0)?, c(1)?, c(2)?))
}

fn check_at(e: &Value, trace: &Trace, frame: &Frame) -> Result<(), String> {
    if let Some(want) = e.get("block").and_then(Value::as_str) {
        let p = e.get("pos").and_then(pos).ok_or("no pos")?;
        let state = state_at(trace, frame, p).ok_or_else(|| format!("{p:?} not in the region"))?;
        return if matches_state(state, want) {
            Ok(())
        } else {
            Err(format!(
                "{},{},{} is {state}, expected {want}",
                p.x, p.y, p.z
            ))
        };
    }
    if let Some(want) = e.get("items").and_then(Value::as_object) {
        let p = e.get("pos").and_then(pos).ok_or("no pos")?;
        let have = container_items(frame, p);
        let mut want: Vec<(String, u64)> = want
            .iter()
            .map(|(k, v)| (k.clone(), v.as_u64().unwrap_or(0)))
            .collect();
        want.sort();
        return if have == want {
            Ok(())
        } else {
            Err(format!(
                "container at {},{},{} holds {have:?}, expected {want:?}",
                p.x, p.y, p.z
            ))
        };
    }
    if let Some(kind) = e.get("entities").and_then(Value::as_str) {
        let (from, to) = match (e.get("from").and_then(pos), e.get("to").and_then(pos)) {
            (Some(a), Some(b)) => (a, b),
            _ => (trace.min, trace.max),
        };
        let n = frame
            .entities
            .iter()
            .filter(|en| en.kind == kind && inside(en.pos, from, to))
            .count() as u64;
        let want = e.get("count").and_then(Value::as_u64).unwrap_or(0);
        return if n == want {
            Ok(())
        } else {
            Err(format!(
                "{n} {kind} in {:?}..{:?}, expected {want}",
                [from.x, from.y, from.z],
                [to.x, to.y, to.z]
            ))
        };
    }
    if let Some(name) = e.get("blocks").and_then(Value::as_str) {
        let n = frame
            .blocks
            .iter()
            .filter(|&i| {
                trace
                    .palette
                    .get(i as usize)
                    .is_some_and(|s| block_name(s) == name)
            })
            .count() as u64;
        let most = e.get("at_most").and_then(Value::as_u64).unwrap_or(u64::MAX);
        return if n <= most {
            Ok(())
        } else {
            Err(format!("{n} {name} in the region, expected at most {most}"))
        };
    }
    Err(format!("unknown check {e}"))
}

fn inside(p: [f64; 3], from: BlockPos, to: BlockPos) -> bool {
    let within = |v: f64, a: i32, b: i32| {
        let (lo, hi) = (a.min(b), a.max(b));
        v >= f64::from(lo) && v < f64::from(hi) + 1.0
    };
    within(p[0], from.x, to.x) && within(p[1], from.y, to.y) && within(p[2], from.z, to.z)
}

fn state_at<'a>(trace: &'a Trace, frame: &Frame, p: BlockPos) -> Option<&'a str> {
    let i = frame.blocks.get(trace.index_of(p)?)?;
    trace.palette.get(i as usize).map(String::as_str)
}

fn block_name(state: &str) -> &str {
    state.split_once('[').map_or(state, |(n, _)| n)
}

fn properties(state: &str) -> impl Iterator<Item = &str> {
    state
        .split_once('[')
        .and_then(|(_, p)| p.strip_suffix(']'))
        .unwrap_or("")
        .split(',')
        .filter(|p| !p.is_empty())
}

/// Whether `state` has the name of `want` and every property `want` gives.
pub fn matches_state(state: &str, want: &str) -> bool {
    block_name(state) == block_name(want)
        && properties(want).all(|p| properties(state).any(|q| q == p))
}

/// The items of the block entity at `p`, summed per item, sorted.
fn container_items(frame: &Frame, p: BlockPos) -> Vec<(String, u64)> {
    let prefix = format!("{},{},{} ", p.x, p.y, p.z);
    let Some(nbt) = frame
        .block_entities
        .iter()
        .find_map(|b| b.strip_prefix(&prefix))
    else {
        return Vec::new();
    };
    let mut items = std::collections::BTreeMap::<String, u64>::new();
    let mut rest = nbt;
    while let Some(at) = rest.find("\"count\":") {
        rest = &rest[at + 8..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let Some(id) = rest[digits.len()..]
            .strip_prefix(",\"id\":\"")
            .and_then(|s| s.split('"').next())
        else {
            continue;
        };
        *items.entry(id.to_owned()).or_default() += digits.parse::<u64>().unwrap_or(0);
    }
    items.into_iter().collect()
}

/// How often a block of one of `names` changes state from one frame to the next.
fn changes(trace: &Trace, names: &[&str]) -> u64 {
    let watched = |i: u32| {
        trace
            .palette
            .get(i as usize)
            .is_some_and(|s| names.contains(&block_name(s)))
    };
    let mut n = 0;
    for pair in trace.frames.windows(2) {
        for (a, b) in pair[0].blocks.iter().zip(pair[1].blocks.iter()) {
            if a != b && (watched(a) || watched(b)) {
                n += 1;
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_block_states_items_entities_counts_and_alternatives() {
        let text = r#"{"format":1,"region":[[0,0,0],[1,0,0]],
            "palette":["minecraft:air","minecraft:piston[extended=false,facing=up]",
                       "minecraft:piston[extended=true,facing=up]","minecraft:hopper"],
            "frames":[
              {"tick":0,"blocks":[1,1,1,0],"block_ticks":[],"fluid_ticks":[],"entities":[],
               "block_entities":[]},
              {"tick":1,"changes":[[0,0,0,2]],"block_ticks":[],"fluid_ticks":[],
               "entities":[["minecraft:item",4607182418800017408,0,0,0,0,0,{"item":"minecraft:stone","count":1}]],
               "block_entities":["1,0,0 {\"Items\":[{\"Slot\":0b,\"count\":3,\"id\":\"minecraft:stone\"},{\"Slot\":1b,\"components\":{\"minecraft:custom_name\":\"x\"},\"count\":1,\"id\":\"minecraft:stick\"},{\"Slot\":2b,\"count\":2,\"id\":\"minecraft:stone\"}]}"]}
            ]}"#;
        let trace = Trace::parse(text).unwrap();
        let scenario = serde_json::json!({"expect": [
            {"tick": 1, "pos": [0, 0, 0], "block": "minecraft:piston[extended=true]"},
            {"tick": 1, "pos": [1, 0, 0], "items": {"minecraft:stick": 1, "minecraft:stone": 5}},
            {"tick": 1, "entities": "minecraft:item", "from": [1, 0, 0], "to": [1, 0, 0], "count": 1},
            {"tick": 1, "blocks": "minecraft:piston", "at_most": 1},
            {"changes": ["minecraft:piston"], "at_least": 1, "name": "pistons"},
            {"changes": ["minecraft:hopper"], "flag_below": 1, "name": "hoppers"},
            {"one_of": [{"name": "a", "all": [{"tick": 0, "pos": [0, 0, 0], "block": "minecraft:air"}]},
                        {"name": "b", "all": [{"tick": 0, "pos": [0, 0, 0], "block": "minecraft:piston"}]}]},
            {"tick": 0, "pos": [0, 0, 0], "block": "minecraft:piston[extended=true]"}
        ]});
        let report = check(&scenario, &trace).unwrap();
        assert_eq!(
            report.facts,
            [
                "pistons 1",
                "hoppers 0",
                "flagged: hoppers never switch",
                "b"
            ]
        );
        assert_eq!(report.failures.len(), 1, "{:?}", report.failures);
        assert!(report.failures[0].starts_with("tick 0: "));
    }
}
