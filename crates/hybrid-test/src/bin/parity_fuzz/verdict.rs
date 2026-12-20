//! The exit status of a `parity_fuzz` run (#1036): a side that does not run fails it always,
//! divergences unless `--report-divergences`; even then a divergence that is not registered in
//! `scenarios/divergences/<name>.toml` (`<name>` as in `<out>/found/`) fails it, so no finding
//! of a nightly goes unnoticed. The summary marks those headings with [`UNREGISTERED`] and
//! counts them in a line starting with [`UNREGISTERED_LINE`].

/// The mark after the heading of a divergence that is not registered.
pub(super) const UNREGISTERED: &str = "(unregistered)";

/// The summary line with the number of unregistered divergences.
pub(super) const UNREGISTERED_LINE: &str = "Unregistered divergences:";

/// Separate scoped exceptions before keeping only the smallest case per signature.
pub(super) fn finding_key(name: &str, outcome: &super::Outcome) -> Option<String> {
    match outcome {
        super::Outcome::Diverges(tick, sig, _) if sig == "block" && name.starts_with("gen_") => {
            Some(format!("block_{tick}_{name}"))
        }
        super::Outcome::Diverges(0, sig, diff)
            if sig == "block"
                && matches!(
                    name,
                    "session_30100_2026_11_30_10_53_50"
                        | "session_30100_2026_12_05_12_07_08_resync1"
                )
                && diff.first().is_some_and(|line| generation_difference(line)) =>
        {
            Some("block_generation".into())
        }
        super::Outcome::Diverges(1, sig, diff)
            if sig == "block"
                && diff.first().is_some_and(|line| {
                    let prefix = match name {
                        "session_30100_2026_12_02_19_56_47_s1" => "tick 1 block -64,71,-81: ",
                        "session_30100_2026_12_05_22_25_01" => "tick 1 block 215,77,-768: ",
                        _ => return false,
                    };
                    line.strip_prefix(prefix)
                        .is_some_and(leaves_distance_difference)
                }) =>
        {
            Some("block_leaves".into())
        }
        super::Outcome::Diverges(34, sig, diff)
            if name == "fuzz_20800024"
                && sig == "entities missing: [EntityObs"
                && sand_rail_drops_only(diff) =>
        {
            Some("sand_rail_drops".into())
        }
        super::Outcome::Diverges(3716, sig, diff)
            if name == "session_30100_2026_12_05_12_07_08_s2"
                && sig == "entities missing: [EntityObs"
                && silverfish_rng_only(diff) =>
        {
            Some("silverfish_rng_s2_3716".into())
        }
        _ => outcome.signature(),
    }
}

fn generation_difference(line: &str) -> bool {
    let Some((actual, expected)) = line
        .strip_prefix("tick 0 block ")
        .and_then(|line| line.split_once(": "))
        .and_then(|(_, states)| states.split_once(", expected "))
    else {
        return false;
    };
    let blocks = [actual, expected].map(|state| state.split('[').next().unwrap_or_default());
    blocks.contains(&"minecraft:leaf_litter")
        || (blocks.contains(&"minecraft:grass_block") && blocks.contains(&"minecraft:dirt"))
        || (blocks.contains(&"minecraft:coal_ore") && blocks.contains(&"minecraft:stone"))
}

fn leaves_distance_difference(states: &str) -> bool {
    fn distance(state: &str) -> Option<(&str, u8, &str)> {
        let (before, rest) = state.split_once("distance=")?;
        let (value, after) = rest.split_at_checked(1)?;
        Some((before, value.parse().ok()?, after))
    }
    let Some((actual, expected)) = states.split_once(", expected ") else {
        return false;
    };
    let (Some((a, x, b)), Some((c, y, d))) = (distance(actual), distance(expected)) else {
        return false;
    };
    a.contains("_leaves[") && a == c && b == d && x.abs_diff(y) == 1
}

fn sand_rail_drops_only(diff: &[String]) -> bool {
    let [missing, unexpected, rest @ ..] = diff else {
        return false;
    };
    let drops = |line: &str| {
        line.matches("EntityObs { ").count() == 2
            && line
                .matches(r#"EntityObs { kind: "minecraft:item","#)
                .count()
                == 2
            && line.contains(r#""item": String("minecraft:sand")"#)
            && line.contains(r#""item": String("minecraft:rail")"#)
            && line.matches(r#""count": Number(1)"#).count() == 2
    };
    missing.starts_with("tick 34 entities missing: [")
        && unexpected.starts_with("tick 34 entities unexpected: [")
        && drops(missing)
        && drops(unexpected)
        && !rest
            .first()
            .is_some_and(|line| line.starts_with("tick 34 "))
}

fn silverfish_rng_only(diff: &[String]) -> bool {
    fn fish(obs: &str) -> Option<(&str, u64, &str)> {
        let detail = obs.strip_prefix("kind: \"minecraft:silverfish\"")?;
        let (before, tail) = detail.split_once("\"rng\": Number(")?;
        let (rng, after) = tail.split_once(')')?;
        Some((before, rng.parse().ok()?, after))
    }
    fn pair(line: &str) -> Option<(&str, &str)> {
        let (first, second) = line
            .strip_prefix("EntityObs { ")?
            .split_once(", EntityObs { ")?;
        (!second.contains("EntityObs { ")).then_some((first, second))
    }

    let [missing, unexpected, rest @ ..] = diff else {
        return false;
    };
    let (Some(a), Some(b)) = (
        missing.strip_prefix("tick 3716 entities missing: ["),
        unexpected.strip_prefix("tick 3716 entities unexpected: ["),
    ) else {
        return false;
    };
    if rest
        .first()
        .is_some_and(|line| line.starts_with("tick 3716 "))
    {
        return false;
    }
    let (Some((a1, a2)), Some((b1, b2))) = (pair(a), pair(b)) else {
        return false;
    };
    [(a1, b1), (a2, b2)].into_iter().all(|(x, y)| {
        matches!((fish(x), fish(y)), (Some((p, r, s)), Some((q, t, u))) if p == q && s == u && r != t)
    })
}

/// Whether the found divergence `name` is registered with its cause and owner
/// (`scenarios/divergences/<name>.toml`).
pub(super) fn registered(name: &str) -> bool {
    hybrid_test::scenario::Scenario::dir()
        .join("divergences")
        .join(format!("{name}.toml"))
        .is_file()
}

/// What the scenarios of a run did (shrinking not counted), for its summary and exit status.
#[derive(Debug, Default)]
pub(super) struct Tally {
    pub(super) ran: u64,
    pub(super) same: u64,
    pub(super) diverged: u64,
    /// Rejected by Vanilla.
    pub(super) invalid: u64,
    /// Of those, the scenarios generated from the game's data (`--generate`): Vanilla runs
    /// every one of them unless their generator is broken.
    pub(super) generated_invalid: u64,
    pub(super) hybrid_errors: u64,
    /// Not recorded: the recorder JVM did not start or died.
    pub(super) recorder_errors: u64,
    /// Replays whose players did not follow their recorded moves (`hybrid_test::follow`).
    pub(super) strays: u64,
    /// Scenarios whose build does not do what it expects in Vanilla (`hybrid_test::expect`).
    pub(super) build_errors: u64,
    /// Distinct divergences not registered in `scenarios/divergences/`.
    pub(super) unregistered: u64,
}

/// The run's exit status and its reason (see the module docs): `recorder_failures` and
/// `skipped_inputs` from [`Stats`] (they include the shrinking and resync recordings).
pub(super) fn verdict(
    tally: &Tally,
    recorder_failures: u64,
    skipped_inputs: u64,
    report_divergences: bool,
) -> (u8, String) {
    let missing = 3;
    if recorder_failures > 0 {
        return (
            missing,
            format!(
                "FAILED: the Vanilla recorder could not record {recorder_failures} scenario(s) \
                 (its JVM did not start or died; the messages above have its last log lines)"
            ),
        );
    }
    if skipped_inputs > 0 {
        return (
            missing,
            format!(
                "FAILED: {skipped_inputs} input(s) could not be queued (see the messages above)"
            ),
        );
    }
    if tally.generated_invalid > 0 {
        return (
            missing,
            format!(
                "FAILED: Vanilla rejected {} generated scenario(s): their generator writes \
                 scenarios Vanilla cannot run (see the messages above)",
                tally.generated_invalid
            ),
        );
    }
    if tally.build_errors > 0 {
        return (
            missing,
            format!(
                "FAILED: {} scenario(s) do not do in Vanilla what they expect: their builds are \
                 broken, so they test nothing (see the messages above and function.txt)",
                tally.build_errors
            ),
        );
    }
    if tally.strays > 0 {
        return (
            missing,
            format!(
                "FAILED: {} replay(s) do not follow their recorded moves or encounters: \
                 the replay lost what the session had there (see the messages above)",
                tally.strays
            ),
        );
    }
    if tally.ran == 0 {
        return (missing, "FAILED: no scenario ran".to_owned());
    }
    if tally.same + tally.diverged == 0 {
        return (
            missing,
            format!(
                "FAILED: no scenario was compared ({} rejected by Vanilla, {} failed in \
                 Hybrid)",
                tally.invalid, tally.hybrid_errors
            ),
        );
    }
    let findings = tally.diverged + tally.hybrid_errors;
    match (findings, report_divergences) {
        (0, _) => (0, "ok: no divergence".to_owned()),
        (n, true) if tally.unregistered > 0 => (
            1,
            format!(
                "FAILED: {} distinct divergence(s) not registered: fix them or add \
                 scenarios/divergences/<name>.toml with tick, cause and owner ({n} scenario(s) \
                 diverge or fail in Hybrid)",
                tally.unregistered
            ),
        ),
        (n, true) => (
            0,
            format!(
                "{n} scenario(s) diverge or fail in Hybrid, all registered (reported only: \
                 --report-divergences)"
            ),
        ),
        (n, false) => (
            1,
            format!("FAILED: {n} scenario(s) diverge or fail in Hybrid"),
        ),
    }
}

/// The head of the summary: what ran, what it gave and the verdict.
pub(super) fn summary_head(
    args: &super::Args,
    ran: u64,
    tally: &Tally,
    distinct: usize,
    elapsed: std::time::Duration,
    verdict: &str,
) -> String {
    format!(
        "# Parity fuzz{}\n\n{ran} scenarios (seeds from {}, profiles {}), {} equal, {} \
         invalid (Vanilla rejected them), {} not recorded (recorder failed), {} not compared \
         (the replay strays), {} not compared (the build does not work in Vanilla), {distinct} \
         distinct divergences, {:.0} s.\n\n{} {}\n\n\
         **{verdict}**\n\n",
        if args.fluids.is_some() {
            " (fluids, #372)"
        } else {
            ""
        },
        args.seed,
        args.profiles.join(", "),
        tally.same,
        tally.invalid,
        tally.recorder_errors,
        tally.strays,
        tally.build_errors,
        elapsed.as_secs_f64(),
        UNREGISTERED_LINE,
        tally.unregistered
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tally(same: u64, diverged: u64, invalid: u64, hybrid_errors: u64) -> Tally {
        Tally {
            ran: same + diverged + invalid + hybrid_errors,
            same,
            diverged,
            invalid,
            hybrid_errors,
            generated_invalid: 0,
            recorder_errors: 0,
            strays: 0,
            build_errors: 0,
            unregistered: 0,
        }
    }

    #[test]
    fn a_side_that_does_not_run_fails_even_when_only_reporting() {
        let ok = tally(5, 0, 0, 0);
        assert_eq!(verdict(&ok, 1, 0, true).0, 3, "recorder failure");
        assert_eq!(verdict(&ok, 0, 1, true).0, 3, "input not queued");
        assert_eq!(verdict(&Tally::default(), 0, 0, true).0, 3, "nothing ran");
        // A broken class path used to give "0 equal, N invalid" and exit 0.
        assert_eq!(verdict(&tally(0, 0, 7, 0), 0, 0, true).0, 3, "all rejected");
        let generated = Tally {
            generated_invalid: 1,
            ..tally(5, 0, 1, 0)
        };
        assert_eq!(
            verdict(&generated, 0, 0, true).0,
            3,
            "a generated one rejected"
        );
        assert_eq!(
            verdict(&tally(0, 0, 0, 7), 0, 0, true).0,
            3,
            "Hybrid ran none"
        );
        let strays = Tally {
            strays: 1,
            ..tally(5, 0, 0, 0)
        };
        assert_eq!(verdict(&strays, 0, 0, true).0, 3, "a replay strays");
        let broken = Tally {
            build_errors: 1,
            ..tally(4, 0, 0, 0)
        };
        assert_eq!(
            verdict(&broken, 0, 0, true).0,
            3,
            "a build does not work in Vanilla"
        );
    }

    #[test]
    fn minecart_registration_does_not_hide_other_block_failures() {
        let key = |name, tick| {
            let outcome = super::super::Outcome::Diverges(tick, "block".to_owned(), Vec::new());
            finding_key(name, &outcome).expect("block divergence")
        };
        let cart = "gen_vehicles_stack_tnt_minecart";
        let torch = "fuzz_20803126";
        assert_ne!(key(cart, 2), key(torch, 63));
        for (name, tick, known) in [
            (cart, 2, true),
            (cart, 3, false),
            ("gen_vehicles_other", 2, false),
            (torch, 63, false),
        ] {
            assert_eq!(
                registered(&super::super::found_name(name, &key(name, tick))),
                known
            );
        }
    }

    #[test]
    fn sand_rail_registration_excludes_other_drops() {
        let name = "fuzz_20800024";
        let sand = r#"EntityObs { kind: "minecraft:item", detail: Some({"item": String("minecraft:sand"), "count": Number(1)}) }"#;
        let rail = sand.replace("sand", "rail");
        let known = |scenario, tick, item| {
            let diff = vec![
                format!("tick {tick} entities missing: [{sand}, {item}]"),
                format!("tick {tick} entities unexpected: [{item}, {sand}]"),
            ];
            let outcome =
                super::super::Outcome::Diverges(tick, "entities missing: [EntityObs".into(), diff);
            let key = finding_key(scenario, &outcome).expect("drop divergence");
            registered(&super::super::found_name(scenario, &key))
        };
        assert!(known(name, 34, &rail));
        assert!(!known("fuzz_28513", 34, &rail));
        assert!(!known(name, 35, &rail));
        assert!(!known(name, 34, &sand.replace("sand", "shield")));
    }

    #[test]
    fn silverfish_registration_excludes_other_replay_differences() {
        let name = "session_30100_2026_12_05_12_07_08_s2";
        let fish = r#"EntityObs { kind: "minecraft:silverfish", "rng": Number(1) }"#;
        let missing = format!("tick 3716 entities missing: [{fish}, {fish}]");
        let unexpected = missing
            .replace("missing", "unexpected")
            .replace("(1)", "(2)");
        let known = |scenario, tick, a, b| {
            let outcome = super::super::Outcome::Diverges(
                tick,
                "entities missing: [EntityObs".into(),
                vec![a, b],
            );
            let key = finding_key(scenario, &outcome).expect("session divergence");
            registered(&super::super::found_name(scenario, &key))
        };
        assert!(known(name, 3716, missing.clone(), unexpected.clone()));
        assert!(!known(
            "session_other_s2",
            3716,
            missing.clone(),
            unexpected.clone()
        ));
        assert!(!known(name, 3717, missing.clone(), unexpected.clone()));
        assert!(!known(
            name,
            3716,
            missing.replace("silverfish", "item"),
            unexpected.replace("silverfish", "item")
        ));
        assert!(!known(
            name,
            3716,
            missing,
            unexpected.replace("kind", "motion")
        ));
    }

    #[test]
    fn session_blocks_only_match_recorded_snapshot_differences() {
        let known = |name, tick, block: &str| {
            let diff = vec![format!("tick {tick} block {block}")];
            let outcome = super::super::Outcome::Diverges(tick, "block".into(), diff);
            let key = finding_key(name, &outcome).expect("block divergence");
            registered(&super::super::found_name(name, &key))
        };
        let terrain = "session_30100_2026_11_30_10_53_50";
        let grass = "0,64,0: minecraft:grass_block, expected minecraft:dirt";
        let snapshot = "session_30100_2026_12_02_19_56_47_s1";
        let leaves = "-64,71,-81: minecraft:oak_leaves[distance=2], expected minecraft:oak_leaves[distance=1]";
        assert!(known(terrain, 0, grass));
        assert!(known(snapshot, 1, leaves));
        assert!(!known(terrain, 1, grass));
        assert!(!known(snapshot, 2, leaves));
        assert!(!known(
            snapshot,
            1,
            &leaves.replace("distance=2", "distance=3")
        ));
        assert!(!known("session_other", 1, leaves));
        let farm = "268,71,-435: minecraft:farmland[moisture=7], expected minecraft:dirt";
        assert!(!known(terrain, 0, farm));
        assert!(!known("session_30100_2026_12_05_20_16_51", 1079, farm));
    }

    #[test]
    fn late_session_random_divergence_fails_even_when_only_reporting() {
        let name = "session_example_p1";
        let outcome = super::super::Outcome::Diverges(242, "level random state".into(), Vec::new());
        let key = finding_key(name, &outcome).expect("session divergence");
        let finding = super::super::found_name(name, &key);
        let replay = Tally {
            unregistered: u64::from(!registered(&finding)),
            ..tally(0, 1, 0, 0)
        };
        assert_eq!(verdict(&replay, 0, 0, true).0, 1, "{finding}");
    }

    #[test]
    fn divergences_gate_unless_reported_only() {
        assert_eq!(verdict(&tally(5, 0, 2, 0), 0, 0, false).0, 0);
        assert_eq!(verdict(&tally(5, 1, 0, 0), 0, 0, false).0, 1);
        assert_eq!(verdict(&tally(5, 0, 0, 1), 0, 0, false).0, 1);
        assert_eq!(verdict(&tally(5, 1, 0, 1), 0, 0, true).0, 0);
        let unregistered = Tally {
            unregistered: 1,
            ..tally(5, 1, 0, 0)
        };
        assert_eq!(verdict(&unregistered, 0, 0, true).0, 1, "unregistered");
    }
}
