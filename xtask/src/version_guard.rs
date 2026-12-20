//! `cargo xtask version guard [--since <rev> | --all] [--list]`: the tests that depend on the
//! pinned Minecraft version, its data version, the data fixes and the data recorded from Vanilla
//! (goldens, chunks, packet vectors), run for a change that touches any of them.
//!
//! The quick check runs no tests, so a version switch whose dependent test data still assumed
//! the old version (golden chunks a new data fix rewrites, re-recorded goldens) passed it and
//! turned dev red. The quick check runs this guard: a change since `<rev>` (committed,
//! uncommitted or untracked) that touches a path of [`RULES`] runs exactly the suites the rule
//! names; any other change runs nothing and builds nothing. Changed scenario goldens and
//! divergence lists run only their scenarios. `--all` runs every suite (a version switch:
//! `cargo xtask version update --final` runs it); `--list` only prints what would run.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use crate::Result;

/// A group of tests that reads version-dependent data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Suite {
    /// Chunk, level and player data round trips over chunks written by Vanilla.
    Storage,
    /// The data fixes from older data versions to the pinned one.
    Datafix,
    /// The multi-version layer's steps against the kept versions' data.
    Multiversion,
    /// Packet test vectors recorded from Vanilla, the login.
    Protocol,
    /// Tables, registries and the data pack against the data goldens.
    DataGoldens,
    /// World generation and the light engine against the world generation goldens.
    WorldgenGoldens,
    /// The fast parity scenarios against their goldens (all, or [`Plan::scenarios`]).
    Scenarios,
}

const ALL: &[Suite] = &[
    Suite::Storage,
    Suite::Datafix,
    Suite::Multiversion,
    Suite::Protocol,
    Suite::DataGoldens,
    Suite::WorldgenGoldens,
    Suite::Scenarios,
];

impl Suite {
    fn name(self) -> &'static str {
        match self {
            Suite::Storage => "storage",
            Suite::Datafix => "data fixes",
            Suite::Multiversion => "multi-version layer",
            Suite::Protocol => "protocol and login",
            Suite::DataGoldens => "data goldens",
            Suite::WorldgenGoldens => "world generation goldens",
            Suite::Scenarios => "parity scenarios",
        }
    }

    /// The `cargo test` arguments.
    fn args(self) -> &'static [&'static str] {
        match self {
            Suite::Storage => &["-p", "hybrid-storage"],
            Suite::Datafix => &["-p", "hybrid-datafix"],
            Suite::Multiversion => &["-p", "hybrid-multiversion"],
            Suite::Protocol => &["-p", "hybrid-protocol", "-p", "hybrid-net"],
            Suite::DataGoldens => &["-p", "hybrid-test", "--test", "data_goldens"],
            Suite::WorldgenGoldens => &[
                "-p",
                "hybrid-worldgen",
                "-p",
                "hybrid-light",
                "--test",
                "*_goldens",
            ],
            Suite::Scenarios => &[
                "-p",
                "hybrid-test",
                "--test",
                "parity",
                "--",
                "--exact",
                "fast_scenarios",
            ],
        }
    }
}

/// A changed path (a file, or a directory ending in `/`), what it is, and the suites that
/// depend on it.
struct Rule {
    path: &'static str,
    what: &'static str,
    suites: &'static [Suite],
}

/// The version-dependent inputs. Keep in step with what `cargo xtask version update`
/// regenerates: every file it writes has a rule here.
const RULES: &[Rule] = &[
    Rule {
        path: "data/vanilla/version.toml",
        what: "the pinned Minecraft version (protocol, data version, Vanilla data)",
        suites: ALL,
    },
    Rule {
        path: "data/multiversion/",
        what: "a kept version of the multi-version layer",
        suites: &[Suite::Multiversion],
    },
    Rule {
        path: "crates/hybrid-data/",
        what: "the Vanilla data and its version constants",
        suites: &[
            Suite::Storage,
            Suite::Datafix,
            Suite::Protocol,
            Suite::DataGoldens,
        ],
    },
    Rule {
        path: "crates/hybrid-datagen/",
        what: "the generation of the Vanilla data",
        suites: &[Suite::Storage, Suite::Datafix, Suite::DataGoldens],
    },
    Rule {
        path: "crates/hybrid-keys/",
        what: "the plugin SDK's Vanilla names",
        suites: &[Suite::DataGoldens],
    },
    Rule {
        path: "crates/hybrid-datafix/",
        what: "the data fixes",
        suites: &[Suite::Datafix, Suite::Storage],
    },
    Rule {
        path: "crates/hybrid-storage/tests/data/",
        what: "chunks written by Vanilla",
        suites: &[Suite::Storage],
    },
    Rule {
        path: "crates/hybrid-protocol/tests/vectors/",
        what: "packet test vectors recorded from Vanilla",
        suites: &[Suite::Protocol],
    },
    Rule {
        path: "crates/hybrid-test/goldens/data/",
        what: "the data goldens",
        suites: &[Suite::DataGoldens],
    },
    Rule {
        path: "crates/hybrid-worldgen/tests/goldens/",
        what: "the world generation goldens",
        suites: &[Suite::WorldgenGoldens],
    },
];

/// Directories whose `<scenario>.json` or `<scenario>.toml` belongs to one parity scenario: a
/// change runs that scenario.
const SCENARIO_DIRS: [&str; 3] = [
    "crates/hybrid-test/goldens/scenarios/",
    "crates/hybrid-test/scenarios/packet-divergences/",
    "crates/hybrid-test/scenarios/divergences/",
];

/// More changed scenarios than this run the whole fast tier.
const MAX_NAMED_SCENARIOS: usize = 60;

/// What a change runs.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    pub(crate) suites: BTreeSet<Suite>,
    /// The scenarios to run when [`Suite::Scenarios`] runs only some; empty for all.
    pub(crate) scenarios: BTreeSet<String>,
    /// Why: one line per changed input.
    pub(crate) reasons: Vec<String>,
}

impl Plan {
    /// Every suite: a version switch.
    pub(crate) fn all() -> Self {
        Plan {
            suites: ALL.iter().copied().collect(),
            scenarios: BTreeSet::new(),
            reasons: vec!["every version-dependent suite (--all)".to_owned()],
        }
    }

    /// The plan for the changed files.
    pub(crate) fn of(files: &[String]) -> Self {
        let mut plan = Plan::default();
        let mut whole_tier = false;
        let mut whats = BTreeSet::new();
        for f in files {
            for rule in RULES {
                let hit = if rule.path.ends_with('/') {
                    f.starts_with(rule.path)
                } else {
                    f == rule.path
                };
                if hit {
                    plan.suites.extend(rule.suites);
                    whole_tier |= rule.suites.contains(&Suite::Scenarios);
                    whats.insert((rule.what, f.clone()));
                }
            }
            if let Some(name) = scenario(f) {
                plan.suites.insert(Suite::Scenarios);
                plan.scenarios.insert(name.to_owned());
                whats.insert(("a parity scenario's golden or divergence list", f.clone()));
            }
        }
        if whole_tier || plan.scenarios.len() > MAX_NAMED_SCENARIOS {
            plan.scenarios.clear();
        }
        plan.reasons = whats
            .into_iter()
            .map(|(what, f)| format!("{f}: {what}"))
            .collect();
        plan
    }
}

/// The scenario a changed file belongs to.
fn scenario(file: &str) -> Option<&str> {
    SCENARIO_DIRS.iter().find_map(|dir| {
        let name = file.strip_prefix(dir)?;
        let name = name
            .strip_suffix(".json")
            .or_else(|| name.strip_suffix(".toml"))?;
        (!name.contains('/') && name != "KEYS").then_some(name)
    })
}

pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    let (mut since, mut all, mut list) = (None, false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--since" => since = Some(*it.next().ok_or("--since needs a revision")?),
            "--all" => all = true,
            "--list" => list = true,
            _ => return Err(crate::USAGE.to_owned()),
        }
    }
    let plan = match (since, all) {
        (_, true) => Plan::all(),
        (Some(rev), false) => Plan::of(&crate::affected::changed_files(root, rev)?),
        (None, false) => return Err("name the base: --since <rev>, or --all".to_owned()),
    };
    if plan.suites.is_empty() {
        println!("version guard: no version-dependent input changed, no tests to run");
        return Ok(());
    }
    println!("version guard: version-dependent inputs changed:");
    for r in &plan.reasons {
        println!("  {r}");
    }
    if list {
        for s in &plan.suites {
            println!("would run: {}", command(*s, &plan.scenarios));
        }
        return Ok(());
    }
    run_plan(root, &plan)
}

/// The command line of a suite, as shown.
fn command(suite: Suite, scenarios: &BTreeSet<String>) -> String {
    let env = if suite == Suite::Scenarios && !scenarios.is_empty() {
        let names: Vec<&str> = scenarios.iter().map(String::as_str).collect();
        format!("HYBRID_SCENARIO={} ", names.join(","))
    } else {
        String::new()
    };
    format!(
        "{env}cargo test --locked --all-features --no-fail-fast {}",
        suite.args().join(" ")
    )
}

/// Runs every suite of the plan (all, also after a failure) and fails when any failed.
pub(crate) fn run_plan(root: &Path, plan: &Plan) -> Result<()> {
    let mut failed = Vec::new();
    for &suite in &plan.suites {
        println!("version guard: {}", command(suite, &plan.scenarios));
        let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()));
        cmd.current_dir(root)
            .args(["test", "--locked", "--all-features", "--no-fail-fast"])
            .args(suite.args());
        if suite == Suite::Scenarios && !plan.scenarios.is_empty() {
            let names: Vec<&str> = plan.scenarios.iter().map(String::as_str).collect();
            cmd.env("HYBRID_SCENARIO", names.join(","));
        }
        let ok = cmd
            .status()
            .map_err(|e| format!("cargo test: {e}"))?
            .success();
        if !ok {
            failed.push(suite.name());
        }
    }
    if failed.is_empty() {
        println!("version guard: the version-dependent tests pass");
        return Ok(());
    }
    Err(format!(
        "version guard: the {} tests fail against the changed version-dependent inputs.\n\
         A change of the Minecraft version, the data version, the data fixes or recorded Vanilla \
         data needs the test data of everything that depends on it (golden chunks, goldens, \
         packet vectors, divergence lists) to follow: `cargo xtask golden regen`, \
         `cargo xtask vectors`, or the tests' data by hand.",
        failed.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(files: &[&str]) -> Plan {
        Plan::of(&files.iter().map(|f| (*f).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn a_version_switch_runs_every_dependent_suite() {
        // The switch to 26.4.1 changed only the pin and the goldens; the storage tests over
        // the 26.4 golden chunks were not run before landing and failed on dev.
        let p = plan(&[
            "data/vanilla/version.toml",
            "crates/hybrid-test/goldens/scenarios/block_break_player.json",
        ]);
        assert_eq!(p.suites, ALL.iter().copied().collect());
        assert!(p.scenarios.is_empty(), "the whole fast tier runs");
        assert!(p.reasons.iter().any(|r| r.contains("pinned Minecraft")));
    }

    #[test]
    fn data_fixes_and_vanilla_chunks_run_the_storage_tests() {
        let p = plan(&["crates/hybrid-datafix/src/level.rs"]);
        assert_eq!(p.suites, [Suite::Storage, Suite::Datafix].into());
        let p = plan(&["crates/hybrid-storage/tests/data/chunk.-32.-24.zlib"]);
        assert_eq!(p.suites, [Suite::Storage].into());
    }

    #[test]
    fn changed_scenario_goldens_run_only_their_scenarios() {
        let p = plan(&[
            "crates/hybrid-test/goldens/scenarios/block_break_player.json",
            "crates/hybrid-test/goldens/scenarios/KEYS.toml",
            "crates/hybrid-test/scenarios/packet-divergences/ancient_city_warden_dig.toml",
        ]);
        assert_eq!(p.suites, [Suite::Scenarios].into());
        assert_eq!(
            p.scenarios,
            ["ancient_city_warden_dig", "block_break_player"]
                .map(str::to_owned)
                .into()
        );
        assert!(
            command(Suite::Scenarios, &p.scenarios).starts_with(
                "HYBRID_SCENARIO=ancient_city_warden_dig,block_break_player cargo test"
            )
        );
    }

    #[test]
    fn other_changes_run_nothing() {
        let p = plan(&[
            "crates/hybrid-game/src/block/fluid.rs",
            "crates/hybrid-test/scenarios/block_break_player.json",
            "data/vanilla/port.toml",
            "scripts/quick-check.sh",
        ]);
        assert_eq!(p, Plan::default());
    }
}
