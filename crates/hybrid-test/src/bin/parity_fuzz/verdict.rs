//! The exit status of a `parity_fuzz` run (#1036): a side that does not run fails it always,
//! divergences unless `--report-divergences`; even then a divergence that is not registered in
//! `scenarios/divergences/<name>.toml` (`<name>` as in `<out>/found/`) fails it, so no finding
//! of a nightly goes unnoticed. The summary marks those headings with [`UNREGISTERED`] and
//! counts them in a line starting with [`UNREGISTERED_LINE`].

/// The mark after the heading of a divergence that is not registered.
pub(super) const UNREGISTERED: &str = "(unregistered)";

/// The summary line with the number of unregistered divergences.
pub(super) const UNREGISTERED_LINE: &str = "Unregistered divergences:";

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
         (the replay strays), {distinct} distinct divergences, {:.0} s.\n\n{} {}\n\n\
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
