//! The servers of the benchmark scenarios: ids, display names and test server targets.

use crate::Result;
use crate::loadtest::Target;

/// The four compared servers, in pairs of the same game behaviour: Hybrid's `vanilla` rule
/// profile next to Vanilla, its `balanced` profile next to Paper.
pub(super) const WORLD_SERVERS: &[&str] = &["hybrid", "vanilla", "hybrid-paper", "paper"];

/// Column order, display names and chart colours of the servers.
pub(super) const SERVERS: &[(&str, &str, &str)] = &[
    ("hybrid", "Hybrid (vanilla profile)", "#2f81f7"),
    ("vanilla", "Vanilla", "#3fb950"),
    ("hybrid-paper", "Hybrid (balanced profile)", "#a371f7"),
    ("paper", "PaperMC", "#f0883e"),
    (
        "hybrid-performance",
        "Hybrid (performance profile)",
        "#8b5a2b",
    ),
    ("hybrid-proxy", "hybrid-proxy", "#d29922"),
    ("velocity", "Velocity", "#6e7681"),
];

/// A colour square per server for the legends (the nearest emoji to its chart colour).
pub(super) fn square(server: &str) -> &'static str {
    match server {
        "hybrid" => "🟦",
        "vanilla" => "🟩",
        "hybrid-paper" => "🟪",
        "paper" => "🟧",
        "hybrid-performance" => "🟫",
        "hybrid-proxy" => "🟨",
        _ => "⬛",
    }
}

/// The pairs shown side by side: what they compare, Hybrid's server, the reference.
pub(super) const PAIRS: &[(&str, &str, &str)] = &[
    (
        "Vanilla behaviour: Hybrid's `vanilla` profile vs Vanilla",
        "hybrid",
        "vanilla",
    ),
    (
        "Optimised defaults: Hybrid's `balanced` profile vs PaperMC",
        "hybrid-paper",
        "paper",
    ),
    (
        "Proxy: hybrid-proxy vs Velocity",
        "hybrid-proxy",
        "velocity",
    ),
];

pub(super) fn colour(server: &str) -> &'static str {
    SERVERS
        .iter()
        .find(|(id, _, _)| *id == server)
        .map_or("#888888", |(_, _, c)| c)
}

pub(super) fn display(server: &str) -> &str {
    SERVERS
        .iter()
        .find(|(id, _, _)| *id == server)
        .map_or(server, |(_, name, _)| name)
}

/// The test server target and the Hybrid rule profile of a server id.
pub(super) fn target_of(server: &str) -> Result<(Target, Option<&'static str>)> {
    Ok(match server {
        // Explicit (#319): the binary's default profile is balanced.
        "hybrid" => (Target::Hybrid, Some("vanilla")),
        "hybrid-paper" => (Target::Hybrid, Some("balanced")),
        "hybrid-performance" => (Target::Hybrid, Some("performance")),
        "paper" => (Target::Paper, None),
        "vanilla" => (Target::Vanilla, None),
        "velocity" => (Target::Velocity, None),
        "hybrid-proxy" => (Target::HybridProxy, None),
        s => return Err(format!("unknown server {s:?}")),
    })
}

/// The Hybrid rule profile variants: one binary, so each runs wherever one of them runs.
const PROFILE_VARIANTS: &[&str] = &["hybrid", "hybrid-paper", "hybrid-performance"];

/// The servers to measure in a scenario, and why requested servers are left out.
///
/// Without `only`: the scenario's own list. With `only` (`--servers`): every requested server
/// the scenario can run, in column order. A Hybrid profile variant runs in every scenario
/// that runs one of them, unless the scenario ignores rule profiles (`profiles` false), where
/// it would only repeat the `hybrid` measurement.
pub(super) fn select(
    scenario: &str,
    servers: &[&'static str],
    profiles: bool,
    only: Option<&[String]>,
) -> (Vec<&'static str>, Vec<String>) {
    let Some(only) = only else {
        return (servers.to_vec(), Vec::new());
    };
    let hybrid = servers.iter().any(|s| PROFILE_VARIANTS.contains(s));
    let mut run = Vec::new();
    let mut skipped = Vec::new();
    for requested in only {
        let id = SERVERS
            .iter()
            .map(|(id, _, _)| *id)
            .find(|id| id == requested);
        let Some(id) = id else {
            skipped.push(format!("skip {scenario} on {requested}: unknown server"));
            continue;
        };
        let variant = PROFILE_VARIANTS.contains(&id);
        if servers.contains(&id) || (variant && hybrid && profiles) {
            run.push(id);
        } else if variant && hybrid {
            skipped.push(format!(
                "skip {scenario} on {id}: this scenario does not use rule profiles, \
                 the result would be the same as hybrid's"
            ));
        } else {
            skipped.push(format!(
                "skip {scenario} on {id}: this scenario only runs on {}",
                servers.join(", ")
            ));
        }
    }
    run.sort_by_key(|id| SERVERS.iter().position(|(s, _, _)| s == id));
    run.dedup();
    (run, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn profile_variants_run_in_every_world_scenario() {
        let o = only(&["hybrid-paper", "hybrid-performance"]);
        let (run, skipped) = select("startup", WORLD_SERVERS, true, Some(&o));
        assert_eq!(run, ["hybrid-paper", "hybrid-performance"]);
        assert_eq!(skipped, Vec::<String>::new());
    }

    #[test]
    fn unavailable_servers_are_named() {
        let o = only(&["hybrid-paper", "velocity", "vanilla"]);
        let (run, skipped) = select(
            "pregen",
            &["hybrid", "paper", "vanilla"],
            false,
            Some(&o),
        );
        assert_eq!(run, ["vanilla"]);
        assert_eq!(skipped.len(), 2);
        assert!(skipped[0].starts_with("skip pregen on hybrid-paper:"));
        assert!(skipped[1].starts_with("skip pregen on velocity:"));
        let (run, skipped) = select("proxy", &["hybrid-proxy", "velocity"], true, Some(&o));
        assert_eq!(run, ["velocity"]);
        assert_eq!(skipped.len(), 2);
    }

    #[test]
    fn without_filter_the_scenario_list_is_kept() {
        let (run, skipped) = select("mobs", WORLD_SERVERS, true, None);
        assert_eq!(run, WORLD_SERVERS);
        assert_eq!(skipped, Vec::<String>::new());
    }
}
