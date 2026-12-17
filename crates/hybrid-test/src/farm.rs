//! Farm-rate and dupe check for non-`vanilla` profiles (#799).
//!
//! The parity suite runs everything in the `vanilla` profile, so it does not see what a
//! deviation of `balanced` (or any other profile) does to farms. This check runs the farm and
//! contraption worlds of the parity corpus (`cargo xtask parity farms`) in Hybrid with a
//! profile and extra configuration and compares the items in the observed region after the last
//! tick, per item kind, with Vanilla's run of the same scenario:
//!
//! - items are the stacks of item entities and every stack in the block entities' saved data
//!   (containers, hoppers, furnaces, nested shulker contents, ...);
//! - Vanilla's totals are recorded once per scenario and recorder into the bulk store next to
//!   the soak checksums (`<bulk>/soak/<name>-<sha>-r<recorder>.items.json`);
//! - Hybrid runs the scenario in the `vanilla` profile too (the baseline): where that run
//!   already differs from Vanilla (a parity divergence of the world), the profile run is held
//!   against the baseline instead, so the check judges only what the profile adds;
//! - a kind fails when the profile run has more of it than allowed (a dupe) or less (a farm
//!   rate drop). Allowed is `tolerance` percent of the reference, at least `slack` items (small
//!   counts: one mob more or less in a 3-minute run).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;

use crate::runner;
use crate::scenario::Scenario;
use crate::soak::{self, Java};
use crate::trace::Frame;
use crate::world::Execution;

/// Item kind → count.
pub type Items = BTreeMap<String, u64>;

/// How far a profile run may be from its reference.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Percent of the reference count.
    pub tolerance: f64,
    /// Items always allowed.
    pub slack: u64,
}

impl Limits {
    /// The allowed difference from `reference`.
    pub fn allowed(&self, reference: u64) -> u64 {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            clippy::cast_sign_loss,
            reason = "item counts far below 2^52 and a non-negative share"
        )]
        let share = (reference as f64 * self.tolerance.max(0.0) / 100.0).ceil() as u64;
        share.max(self.slack)
    }

    fn within(&self, reference: u64, actual: u64) -> bool {
        actual.abs_diff(reference) <= self.allowed(reference)
    }
}

/// One Hybrid run of a world: a name, the profile and extra `hybrid.toml`.
#[derive(Clone, Debug)]
pub struct Variant {
    pub name: String,
    pub profile: String,
    pub config: String,
}

/// The items of a frame: item entities and the stacks in the block entities' data.
pub fn items(frame: &Frame) -> Items {
    let mut out = Items::new();
    for e in &frame.entities {
        let Some(d) = &e.detail else { continue };
        if let (Some(item), Some(count)) = (
            d.get("item").and_then(Value::as_str),
            d.get("count").and_then(Value::as_u64),
        ) {
            *out.entry(item.to_owned()).or_default() += count;
        }
    }
    for be in &frame.block_entities {
        if let Some((_, nbt)) = be.split_once(' ') {
            stacks(nbt, &mut out);
        }
    }
    out
}

/// Adds every item stack (a compound with a string `id` and a `count`) of canonical NBT text
/// ([`crate::trace::canonical_nbt`]) to `out`, nested ones included.
fn stacks(text: &str, out: &mut Items) {
    let mut p = Parser {
        s: text.as_bytes(),
        i: 0,
    };
    p.value(out);
}

/// What a value of canonical NBT text is, as far as the stack search needs it.
enum Nbt {
    String(String),
    Int(i64),
    Other,
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> u8 {
        self.s.get(self.i).copied().unwrap_or(0)
    }

    fn string(&mut self) -> String {
        let mut v = Vec::new();
        self.i += 1;
        while self.i < self.s.len() {
            let c = self.s[self.i];
            self.i += 1;
            match c {
                b'\\' => {
                    if let Some(&n) = self.s.get(self.i) {
                        v.push(n);
                        self.i += 1;
                    }
                }
                b'"' => break,
                c => v.push(c),
            }
        }
        String::from_utf8_lossy(&v).into_owned()
    }

    fn value(&mut self, out: &mut Items) -> Nbt {
        match self.peek() {
            b'{' => {
                self.i += 1;
                let (mut id, mut count) = (None, None);
                while self.i < self.s.len() && self.peek() != b'}' {
                    if self.peek() == b',' {
                        self.i += 1;
                        continue;
                    }
                    let key = self.string();
                    self.i += 1; // ':'
                    match (key.as_str(), self.value(out)) {
                        ("id", Nbt::String(s)) => id = Some(s),
                        ("count", Nbt::Int(n)) => count = Some(n),
                        _ => {}
                    }
                }
                self.i += 1;
                if let (Some(id), Some(count)) = (id, count) {
                    *out.entry(id).or_default() += u64::try_from(count).unwrap_or(0);
                }
                Nbt::Other
            }
            b'[' => {
                self.i += 1;
                while self.i < self.s.len() && self.peek() != b']' {
                    if self.peek() == b',' {
                        self.i += 1;
                        continue;
                    }
                    self.value(out);
                }
                self.i += 1;
                Nbt::Other
            }
            b'"' => Nbt::String(self.string()),
            _ => {
                // A number (`5`, `1b`, `2L`, `f:3f80`, ...) or the `B;` of an array.
                let start = self.i;
                while self.i < self.s.len() && !matches!(self.s[self.i], b',' | b'}' | b']') {
                    self.i += 1;
                }
                std::str::from_utf8(&self.s[start..self.i])
                    .ok()
                    .and_then(|t| t.parse::<i64>().ok())
                    .map_or(Nbt::Other, Nbt::Int)
            }
        }
    }
}

/// Vanilla's items after the last tick of `scenario` (file `file`), from the bulk store or
/// recorded now (the recorder's log goes to `dir`).
pub fn vanilla_items(
    scenario: &Scenario,
    file: &Path,
    java: &Java,
    dir: &Path,
) -> Result<Items, String> {
    let (sums, _) = soak::golden_paths(scenario);
    let path = sums.with_extension("items.json");
    if let Ok(text) = std::fs::read_to_string(&path)
        && let Ok(items) = serde_json::from_str::<Items>(&text)
    {
        return Ok(items);
    }
    let mut last = None;
    soak::vanilla(
        java,
        file,
        None,
        &dir.join("vanilla.log"),
        &mut |_, frame| {
            if frame.tick == scenario.ticks {
                last = Some(items(&frame));
            }
            Ok(true)
        },
    )?;
    let items = last.ok_or_else(|| format!("Vanilla ended before tick {}", scenario.ticks))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(&items).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(items)
}

/// Hybrid's items after the last tick of `scenario` run as `variant`.
pub fn hybrid_items(scenario: &Scenario, variant: &Variant) -> Result<Items, String> {
    let mut s = scenario.clone();
    s.world.profile.clone_from(&variant.profile);
    s.world.config.clone_from(&variant.config);
    let mut last = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        runner::stream(
            &s,
            crate::server_world::factory,
            Execution::Parallel,
            &mut |_, frame| {
                if frame.tick == s.ticks {
                    last = Some(items(&frame));
                }
                Ok(true)
            },
        )
    }));
    match result {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => return Err(format!("{}: {e}", variant.name)),
        Err(p) => {
            let msg = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default();
            return Err(format!("{} panicked: {msg}", variant.name));
        }
    }
    last.ok_or_else(|| format!("{} ended before tick {}", variant.name, s.ticks))
}

/// The judgement of one item kind in one profile run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Judgement {
    /// Within the limits of Vanilla.
    Same,
    /// Out of Vanilla's limits, but so is the `vanilla` profile run, and the profile run is
    /// within the limits of that one: a parity divergence of the world, not of the profile.
    Baseline,
    /// More than allowed: a possible dupe.
    More,
    /// Less than allowed: the farm rate dropped.
    Less,
}

impl Judgement {
    pub fn failed(self) -> bool {
        matches!(self, Judgement::More | Judgement::Less)
    }

    fn text(self) -> &'static str {
        match self {
            Judgement::Same => "ok",
            Judgement::Baseline => "ok (vanilla profile differs too)",
            Judgement::More => "**MORE (dupe?)**",
            Judgement::Less => "**LESS (rate drop)**",
        }
    }
}

/// Judges `actual` against Vanilla's count and the `vanilla` profile run's.
pub fn judge(limits: Limits, vanilla: u64, baseline: u64, actual: u64) -> Judgement {
    if limits.within(vanilla, actual) {
        Judgement::Same
    } else if !limits.within(vanilla, baseline) && limits.within(baseline, actual) {
        Judgement::Baseline
    } else if actual > vanilla {
        Judgement::More
    } else {
        Judgement::Less
    }
}

/// The result of one world.
#[derive(Debug)]
pub struct WorldResult {
    pub name: String,
    /// Kinds that failed, per variant; empty when all are within the limits.
    pub failures: Vec<String>,
    /// The report of the world (Markdown).
    pub text: String,
    pub error: Option<String>,
}

/// Runs one world: Vanilla's items, the `vanilla` profile baseline and every variant.
pub fn run(
    scenario: &Scenario,
    file: &Path,
    java: &Java,
    dir: &Path,
    variants: &[Variant],
    limits: Limits,
) -> WorldResult {
    let mut result = WorldResult {
        name: scenario.name.clone(),
        failures: Vec::new(),
        text: format!(
            "# {}\n\n{}\n\nItems in the region after {} ticks.\n\n",
            scenario.name, scenario.description, scenario.ticks
        ),
        error: None,
    };
    if let Err(e) = std::fs::create_dir_all(dir) {
        result.error = Some(format!("{}: {e}", dir.display()));
        return result;
    }
    let baseline = Variant {
        name: "vanilla".to_owned(),
        profile: "vanilla".to_owned(),
        config: String::new(),
    };
    let runs: Result<(Items, Vec<Items>), String> = (|| {
        let vanilla = vanilla_items(scenario, file, java, dir)?;
        let mut runs = vec![hybrid_items(scenario, &baseline)?];
        for v in variants {
            runs.push(hybrid_items(scenario, v)?);
        }
        Ok((vanilla, runs))
    })();
    // A region without items in Vanilla's run (misplaced, or the farm does not run) leaves
    // nothing to compare: every count would be 0 and pass (#1036).
    let runs = runs.and_then(|(vanilla, runs)| {
        if vanilla.is_empty() {
            Err(format!(
                "no items in the region after Vanilla's run of {} ticks: the region is misplaced \
                 or the farm does not run, nothing to compare",
                scenario.ticks
            ))
        } else {
            Ok((vanilla, runs))
        }
    });
    let (vanilla, runs) = match runs {
        Ok(r) => r,
        Err(e) => {
            let _ = writeln!(result.text, "ERROR: {e}");
            result.error = Some(e);
            return result;
        }
    };
    let kinds: BTreeSet<&String> = vanilla
        .keys()
        .chain(runs.iter().flat_map(BTreeMap::keys))
        .collect();
    let _ = write!(result.text, "| item | Vanilla | Hybrid vanilla |");
    for v in variants {
        let _ = write!(result.text, " {} | |", v.name);
    }
    let _ = write!(result.text, "\n|---|---|---|");
    for _ in variants {
        result.text.push_str("---|---|");
    }
    result.text.push('\n');
    let count = |items: &Items, k: &str| items.get(k).copied().unwrap_or(0);
    for k in kinds {
        let (v, b) = (count(&vanilla, k), count(&runs[0], k));
        let _ = write!(result.text, "| {k} | {v} | {b} |");
        for (variant, items) in variants.iter().zip(&runs[1..]) {
            let a = count(items, k);
            let j = judge(limits, v, b, a);
            if j.failed() {
                result
                    .failures
                    .push(format!("{}: {k} {a} (Vanilla {v})", variant.name));
            }
            let _ = write!(result.text, " {a} | {} |", j.text());
        }
        result.text.push('\n');
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stacks_in_block_entity_data() {
        let mut out = Items::new();
        stacks(
            r#"{"Items":[{"Slot":0b,"count":64,"id":"minecraft:iron_ingot"},{"Slot":1b,"components":{"minecraft:container":[{"item":{"count":3,"id":"minecraft:poppy"},"slot":0}]},"count":1,"id":"minecraft:shulker_box"}],"TransferCooldown":f:3f80,"id":"minecraft:hopper","x":1,"y":2,"z":-3}"#,
            &mut out,
        );
        assert_eq!(
            out,
            Items::from([
                ("minecraft:iron_ingot".to_owned(), 64),
                ("minecraft:poppy".to_owned(), 3),
                ("minecraft:shulker_box".to_owned(), 1),
            ])
        );
    }

    #[test]
    fn judgements() {
        let l = Limits {
            tolerance: 3.0,
            slack: 2,
        };
        assert_eq!(judge(l, 1000, 1000, 1030), Judgement::Same);
        assert_eq!(judge(l, 1000, 1000, 1031), Judgement::More);
        assert_eq!(judge(l, 1000, 1000, 969), Judgement::Less);
        assert_eq!(judge(l, 1, 1, 3), Judgement::Same);
        assert_eq!(judge(l, 1000, 900, 905), Judgement::Baseline);
        assert_eq!(judge(l, 1000, 900, 1200), Judgement::More);
    }
}
