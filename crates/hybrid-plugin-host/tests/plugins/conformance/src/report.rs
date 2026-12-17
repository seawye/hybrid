//! The summary of a run (`conformance-report.txt`): per interface and per tier, how many
//! functions the server serves, answers `UNSUPPORTED`, lacks, or answers wrongly.

use std::fmt::Write as _;

use hybrid_abi::tiers::{self, Tier};
use hybrid_abi::{Status, status};

/// The answers of one interface or tier.
#[derive(Default, Clone, Copy)]
struct Count {
    /// Answered with a status of the ABI other than `UNSUPPORTED` and `PANICKED`.
    served: u32,
    /// `UNSUPPORTED`.
    unsupported: u32,
    /// Not in the server's table, or the whole interface missing.
    absent: u32,
    /// `PANICKED` or a status the ABI does not know: the server must fix these.
    wrong: u32,
}

impl Count {
    fn add(&mut self, answer: Status) {
        match answer {
            super::ABSENT => self.absent += 1,
            status::UNSUPPORTED => self.unsupported += 1,
            status::PANICKED => self.wrong += 1,
            0..=status::DENIED => self.served += 1,
            _ => self.wrong += 1,
        }
    }

    fn line(&self, out: &mut String, name: &str, tier: &str) {
        let _ = writeln!(
            out,
            "{name:<26} {tier:<10} {:>7} {:>12} {:>7} {:>6}",
            self.served, self.unsupported, self.absent, self.wrong
        );
    }
}

/// The report of the `enable` phase's calls (`<Table>.<function>` or `<Table> (missing)`).
pub(super) fn render(calls: &[(&str, Status)]) -> String {
    let interfaces: Vec<_> = hybrid_abi::UNITS
        .iter()
        .flat_map(|(_, u)| u.interfaces)
        .collect();
    let mut per_interface: Vec<Count> = vec![Count::default(); interfaces.len()];
    let mut per_tier = [Count::default(); 3];
    for &(call, answer) in calls {
        let (table, function) = call.split_once('.').unwrap_or((call, ""));
        let table = table.trim_end_matches(" (missing)");
        let Some(index) = interfaces.iter().position(|i| i.table == table) else {
            continue;
        };
        let interface = interfaces[index];
        if function.is_empty() {
            // The whole interface is missing: each of its functions is absent.
            for f in interface.functions {
                per_interface[index].add(answer);
                per_tier[tier_index(tiers::function(interface.name, f.name))].add(answer);
            }
            continue;
        }
        per_interface[index].add(answer);
        per_tier[tier_index(tiers::function(interface.name, function))].add(answer);
    }
    let mut out = String::from(
        "Hybrid plugin API conformance: every function called with empty arguments.\n\
         served: answered (a status of the ABI); unsupported: UNSUPPORTED; absent: not in the\n\
         server's table; wrong: PANICKED or an unknown status (must be fixed).\n\n",
    );
    let _ = writeln!(
        out,
        "{:<26} {:<10} {:>7} {:>12} {:>7} {:>6}",
        "tier", "", "served", "unsupported", "absent", "wrong"
    );
    for (tier, count) in [Tier::Core, Tier::Common, Tier::Extension]
        .iter()
        .zip(per_tier)
    {
        count.line(&mut out, tier.name(), "");
    }
    let _ = writeln!(
        out,
        "\n{:<26} {:<10} {:>7} {:>12} {:>7} {:>6}",
        "interface", "tier", "served", "unsupported", "absent", "wrong"
    );
    for (interface, count) in interfaces.iter().zip(&per_interface) {
        count.line(
            &mut out,
            interface.name,
            tiers::interface(interface.name).name(),
        );
    }
    out
}

fn tier_index(tier: Tier) -> usize {
    match tier {
        Tier::Core => 0,
        Tier::Common => 1,
        Tier::Extension => 2,
    }
}
