//! `[handover]`: how `proxy upgrade` moves players to the new proxy process.

use std::time::Duration;

use toml::Table;

use super::{boolean, int, no_unknown};

/// Settings of the upgrade without disconnects (`proxy upgrade`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handover {
    /// Move players whose client can (1.20.5 and newer) to the new process with a transfer
    /// packet; otherwise they stay on the old process until they leave. Default true.
    pub transfer: bool,
    /// Time after the new process took over before the first transfer. Default 2 s.
    pub transfer_after: Duration,
    /// Players moved per second. Default 10.
    pub transfers_per_second: usize,
}

impl Default for Handover {
    fn default() -> Self {
        Self {
            transfer: true,
            transfer_after: Duration::from_secs(2),
            transfers_per_second: 10,
        }
    }
}

impl Handover {
    pub(super) fn parse(t: &mut Table) -> Result<Self, String> {
        let d = Self::default();
        let h = Self {
            transfer: boolean(t, "transfer", d.transfer)?,
            transfer_after: Duration::from_secs(
                u64::try_from(int(t, "transfer-after", 2, 0, 3600)?).unwrap_or(2),
            ),
            transfers_per_second: usize::try_from(int(t, "transfers-per-second", 10, 1, 1000)?)
                .unwrap_or(10),
        };
        no_unknown(t, "handover")?;
        Ok(h)
    }
}
