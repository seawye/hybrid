//! Checks of Vanilla's side of a scenario before it is compared: a replay whose players
//! stray from the session, a build that does not do what it expects.

use serde_json::Value;
use hybrid_test::trace::Trace;

use super::{Args, Outcome};

/// Makes the run's `found` folder and starts its `function.txt` afresh.
pub(super) fn prepare(out: &std::path::Path, found: &std::path::Path) {
    let _ = std::fs::create_dir_all(found);
    let _ = std::fs::remove_file(out.join("function.txt"));
}

/// The scenario's expectations on Vanilla's trace, written to `<out>/function.txt`: what
/// failed, if anything.
pub(super) fn works(args: &Args, name: &str, text: &str, expected: &Trace) -> Option<String> {
    let scenario: Value = serde_json::from_str(text).ok()?;
    let report = hybrid_test::expect::check(&scenario, expected)?;
    let line = if report.works() {
        format!("{name}: works in Vanilla; {}\n", report.facts.join(", "))
    } else {
        format!(
            "{name}: does not work in Vanilla: {}\n",
            report.failures.join("; ")
        )
    };
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(args.out.join("function.txt"));
    if let Ok(mut f) = file {
        let _ = std::io::Write::write_all(&mut f, line.as_bytes());
    }
    (!report.works()).then(|| report.failures.join("; "))
}

/// Where a replayed player of the scenario `text` stops following its recorded moves in
/// Vanilla's trace `expected`.
pub(super) fn stray(text: &str, expected: &Trace) -> Option<(u32, String)> {
    let scenario: Value = serde_json::from_str(text).ok()?;
    let moves = hybrid_test::follow::stray(&scenario, expected).map(|s| (s.tick, s.to_string()));
    moves
        .into_iter()
        .chain(hybrid_test::follow::encounter_mismatch(
            &scenario, expected,
        ))
        .min_by_key(|s| s.0)
}

/// `outcome` for a replay whose player strays: a divergence or a Hybrid failure before the
/// stray stays, anything after it compares a session that did not happen.
pub(super) fn with_stray(outcome: Outcome, stray: Option<(u32, String)>) -> Outcome {
    let Some(stray) = stray else {
        return outcome;
    };
    let before = match &outcome {
        Outcome::Diverges(t, ..) => *t < stray.0,
        Outcome::HybridError(_) => true,
        _ => false,
    };
    if before {
        outcome
    } else {
        Outcome::Strays(stray.1)
    }
}
