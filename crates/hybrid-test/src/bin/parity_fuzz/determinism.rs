//! `--determinism N`: the Vanilla recordings of the replayed and generated scenarios must not
//! depend on how many recorders run at once. Every scenario is recorded on one recorder JVM,
//! one after the other, and again on `N` JVMs in parallel (the load of a busy host); the two
//! traces of a scenario must be the same frame by frame. A scenario whose recording differs
//! fails the run (exit 1) with its first differences in `<out>/summary.md`: a recording that
//! depends on the host's load or on what another recorder does makes parity results flaky.
//! Scenarios on generated terrain (`world.generated`) are left out: their chunks differ from
//! run to run anyway (#388). Hybrid does not run.

use std::fmt::Write as _;
use std::path::Path;

use hybrid_test::scenario::Scenario;

use super::{Args, DIFF_LIMIT, Recorders, record_vanilla, vanilla_trace};

/// Records the scenarios of `--replay` and `--generate` serially and on `jobs` recorders, then
/// compares the traces; the exit status of the run.
pub(super) fn run(args: &Args, jobs: usize) -> std::process::ExitCode {
    let started = std::time::Instant::now();
    let serial = args.out.join("serial");
    let parallel = args.out.join("parallel");
    // Traces and errors of an earlier run must not count.
    for dir in [&serial, &parallel] {
        let _ = std::fs::remove_dir_all(dir);
    }
    let mut names = Vec::new();
    let mut skipped = 0usize;
    for path in &args.replay {
        let Ok(text) = std::fs::read_to_string(path) else {
            eprintln!("parity-fuzz: cannot read {}", path.display());
            return std::process::ExitCode::from(3);
        };
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("replay")
            .to_owned();
        if Scenario::parse(&name, &text).is_ok_and(|s| s.world.generated) {
            skipped += 1;
            continue;
        }
        for dir in [&serial, &parallel] {
            let written = std::fs::create_dir_all(dir)
                .and_then(|()| std::fs::write(dir.join(format!("{name}.json")), &text));
            if let Err(e) = written {
                eprintln!("parity-fuzz: {}: {e}", dir.display());
                return std::process::ExitCode::from(3);
            }
        }
        names.push(name);
    }
    if names.is_empty() {
        eprintln!("parity-fuzz: --determinism: no scenario to record");
        return std::process::ExitCode::from(3);
    }
    let one = record_vanilla(args, &Recorders::new(1), &serial, &names, false);
    let many = record_vanilla(args, &Recorders::new(jobs), &parallel, &names, false);
    let mut differ = String::new();
    let mut not_recorded = 0usize;
    let mut differing = 0usize;
    for (i, name) in names.iter().enumerate() {
        let traces = one[i]
            .clone()
            .and_then(|()| vanilla_trace(&serial, name))
            .and_then(|a| {
                many[i]
                    .clone()
                    .and_then(|()| vanilla_trace(&parallel, name))
                    .map(|b| (a, b))
            });
        let (mut a, mut b) = match traces {
            Ok(t) => t,
            Err(e) => {
                eprintln!("parity-fuzz: {name}: {e}");
                not_recorded += 1;
                continue;
            }
        };
        if unordered(&serial, name) {
            a.sort_ticks();
            b.sort_ticks();
        }
        if let Some(tick) = a.first_divergence(&b) {
            differing += 1;
            let _ = writeln!(
                differ,
                "## {name}\n\nThe recording on {jobs} recorders differs at tick {tick}:\n\n```"
            );
            for line in a.diff(&b, DIFF_LIMIT) {
                let _ = writeln!(differ, "{line}");
            }
            differ.push_str("```\n\n");
        }
    }
    let (status, verdict) = if not_recorded > 0 {
        (3, format!("{not_recorded} scenario(s) not recorded"))
    } else if differing > 0 {
        (
            1,
            format!("{differing} recording(s) depend on the number of recorders"),
        )
    } else {
        (
            0,
            "ok: the recordings do not depend on the recorders".to_owned(),
        )
    };
    let summary = format!(
        "# Parity recording determinism\n\n{} scenarios recorded on 1 and on {jobs} \
         recorders, {skipped} on generated terrain left out, {:.0} s.\n\n**{verdict}**\n\n{differ}",
        names.len(),
        started.elapsed().as_secs_f64()
    );
    let _ = std::fs::write(args.out.join("summary.md"), &summary);
    println!("\n{summary}");
    if status != 0 {
        eprintln!("parity-fuzz: {verdict}");
    }
    std::process::ExitCode::from(status)
}

/// Whether the scenario's ticks compare as sets (`world.unordered_ticks`).
fn unordered(dir: &Path, name: &str) -> bool {
    std::fs::read_to_string(dir.join(format!("{name}.json")))
        .ok()
        .and_then(|text| Scenario::parse(name, &text).ok())
        .is_some_and(|s| s.world.unordered_ticks)
}
