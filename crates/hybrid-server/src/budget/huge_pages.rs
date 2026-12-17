//! `performance.memory.huge-pages`: transparent huge pages of the process.
//!
//! Where the system backs all anonymous memory with huge pages (`enabled` = `always`), the
//! kernel's khugepaged fills 2 MiB ranges in which a single 4 KiB page is in use up to whole
//! huge pages. The allocator keeps the address ranges of freed memory, so an idle server's
//! few MiB of live data spread over the ranges its start used grow back to the size of that
//! peak, and the allocator never hands those pages back: it counts them as returned already.

use hybrid_config::HugePages;
use std::sync::atomic::{AtomicBool, Ordering};

/// Memory budgets below which `auto` turns huge pages off for good: what they fill up would
/// take a large share of the limit and push the memory pressure relief into lowering the view
/// distance.
pub const HUGE_PAGES_MIN_MEMORY: u64 = 2 << 30;

/// Huge pages were turned off before the allocator started ([`huge_pages_off_at_start`]).
static OFF_AT_START: AtomicBool = AtomicBool::new(false);

/// Turns huge pages off for the process before the allocator maps its first memory: the release
/// builds call it from a constructor where `auto` would turn them off (`hybrid`'s
/// `alloc.rs`), so the start's memory is not backed by them either. The configuration file can
/// still turn them on again ([`HugePageState::setup`]). Allocates nothing.
pub fn huge_pages_off_at_start() {
    OFF_AT_START.store(true, Ordering::Relaxed);
    hybrid_platform::limits::set_huge_pages_off(true);
}

/// What `performance.memory.huge-pages` decided at the start.
#[derive(Debug, Default)]
pub(crate) struct HugePageState {
    /// Huge pages are turned off while the server is empty, and back on when a player joins.
    off_when_idle: AtomicBool,
    /// Huge pages are off for the process now.
    off: AtomicBool,
}

impl HugePageState {
    /// Applies `setting` for a server with the memory budget `memory` and logs what changed.
    pub(crate) fn setup(&self, setting: HugePages, memory: Option<u64>) {
        let always = hybrid_platform::limits::huge_pages_always();
        let at_start = OFF_AT_START.load(Ordering::Relaxed);
        match setting {
            HugePages::System => {
                if at_start {
                    self.set_off(false);
                }
            }
            HugePages::Off => {
                self.set_off(true);
                if always {
                    log::info!(
                        "Transparent huge pages: off for the process \
                         (performance.memory.huge-pages)"
                    );
                }
            }
            HugePages::Auto if !always => {}
            HugePages::Auto if memory.is_some_and(|m| m < HUGE_PAGES_MIN_MEMORY) => {
                self.set_off(true);
                log::info!(
                    "Transparent huge pages: off for the process (the system uses them always; \
                     memory budget below {} GiB)",
                    HUGE_PAGES_MIN_MEMORY >> 30
                );
            }
            HugePages::Auto => {
                if at_start {
                    self.set_off(false);
                }
                self.off_when_idle.store(true, Ordering::Relaxed);
                log::info!(
                    "Transparent huge pages: as the system sets them (always), off while the \
                     server is empty"
                );
            }
        }
    }

    /// The server is empty (`true`) or a player is online again (`false`): with `auto` on
    /// enough memory, huge pages are off while nobody plays. One atomic load when nothing
    /// changes.
    #[inline]
    pub(crate) fn set_idle(&self, idle: bool) {
        if self.off_when_idle.load(Ordering::Relaxed) && self.off.load(Ordering::Relaxed) != idle {
            self.set_off(idle);
        }
    }

    fn set_off(&self, off: bool) {
        self.off.store(off, Ordering::Relaxed);
        hybrid_platform::limits::set_huge_pages_off(off);
    }
}
