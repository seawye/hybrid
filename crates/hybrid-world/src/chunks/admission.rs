//! Unified per-world chunk admission controller shared by Rust plugin requests,
//! Java `ChunkLoads`/plugin tickets, and background pregeneration.
//!
//! Ownership is tracked per `ChunkPos` with a bitmask so a chunk referenced by both
//! a plugin and pregeneration consumes exactly **one** global slot (no double reservation).
//! Plugins get reserved headroom above the pregeneration cap and pregeneration yields
//! immediately whenever plugin requests are waiting for admission.

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;

/// Default unified background chunk admission limit per world.
pub const DEFAULT_GLOBAL_LIMIT: usize = 256;

const BIT_PLUGIN: u8 = 1 << 0;
const BIT_PREGEN: u8 = 1 << 1;

/// Priority class of a chunk load/generation admission request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionKind {
    /// Player load/view tickets: never capped by background admission.
    Player,
    /// Java `ChunkLoads` / plugin tickets and Rust `ChunkRequests`.
    Plugin,
    /// Background chunk pregeneration (`/hybrid pregen`).
    Pregen,
}

impl AdmissionKind {
    fn bit(self) -> u8 {
        match self {
            Self::Player => 0,
            Self::Plugin => BIT_PLUGIN,
            Self::Pregen => BIT_PREGEN,
        }
    }
}

/// Result of a versioned global chunk admission attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdmissionResult {
    /// Slot reserved (or coalesced onto an existing reservation for the same chunk).
    Accepted,
    /// Temporarily deferred due to backpressure, priority yield, or memory pressure.
    /// Caller should keep the request in its bounded queue and retry without sync fallback.
    RetryLater,
    /// Permanently rejected (e.g. controller disabled/closed).
    Rejected,
}

/// Snapshot of global admission occupancy and counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AdmissionStats {
    pub active: usize,
    pub plugin_active: usize,
    pub pregen_active: usize,
    pub limit: usize,
    pub pregen_cap: usize,
    pub plugin_waiting: bool,
    pub memory_pressured: bool,
    pub closed: bool,
    pub admitted_total: u64,
    pub coalesced_total: u64,
    pub denied_backpressure: u64,
    pub retry_later_total: u64,
    pub rejected_total: u64,
    pub peak_active: usize,
}

/// Maximum consecutive yields by `Pregen` to waiting plugins before one fair slot turn.
const MAX_CONSECUTIVE_PREGEN_YIELDS: u32 = 16;

/// Unified per-world chunk admission controller owned by [`super::Chunks`].
#[derive(Debug)]
pub struct ChunkAdmission {
    limit: usize,
    pregen_cap: usize,
    active: FxHashMap<ChunkPos, u8>,
    plugin_active: usize,
    pregen_active: usize,
    plugin_waiting: bool,
    memory_pressured: bool,
    closed: bool,
    consecutive_pregen_yields: u32,
    admitted_total: u64,
    coalesced_total: u64,
    denied_backpressure: u64,
    retry_later_total: u64,
    rejected_total: u64,
    peak_active: usize,
}

impl Default for ChunkAdmission {
    fn default() -> Self {
        Self::new(configured_limit())
    }
}

fn configured_limit() -> usize {
    hybrid_platform::env::var("HYBRID_CHUNK_GLOBAL_MAX_IN_FLIGHT")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .map_or(DEFAULT_GLOBAL_LIMIT, |n| n.clamp(16, 2048))
}

fn compute_pregen_cap(limit: usize) -> usize {
    if limit <= 1 {
        return limit;
    }
    let headroom = (limit / 4).clamp(1, 64);
    limit.saturating_sub(headroom).max(1)
}

impl ChunkAdmission {
    pub fn new(limit: usize) -> Self {
        let limit = limit.max(1);
        Self {
            limit,
            pregen_cap: compute_pregen_cap(limit),
            active: FxHashMap::default(),
            plugin_active: 0,
            pregen_active: 0,
            plugin_waiting: false,
            memory_pressured: false,
            closed: false,
            consecutive_pregen_yields: 0,
            admitted_total: 0,
            coalesced_total: 0,
            denied_backpressure: 0,
            retry_later_total: 0,
            rejected_total: 0,
            peak_active: 0,
        }
    }

    pub fn set_memory_pressured(&mut self, pressured: bool) {
        self.memory_pressured = pressured;
    }

    pub fn close(&mut self) {
        self.closed = true;
        self.plugin_waiting = false;
    }

    pub fn limit(&self) -> usize {
        self.limit
    }

    pub fn pregen_cap(&self) -> usize {
        self.pregen_cap
    }

    pub fn set_plugin_waiting(&mut self, waiting: bool) {
        self.plugin_waiting = waiting;
    }

    /// Versioned admission check returning `Accepted`, `RetryLater`, or `Rejected`.
    /// Never triggers synchronous fallback; callers retain deferred items in bounded queues.
    pub fn try_acquire_result(&mut self, pos: ChunkPos, kind: AdmissionKind) -> AdmissionResult {
        if self.closed && kind != AdmissionKind::Player {
            self.rejected_total += 1;
            return AdmissionResult::Rejected;
        }
        if kind == AdmissionKind::Player {
            return AdmissionResult::Accepted;
        }
        let bit = kind.bit();
        let mut coalesce = false;
        if let Some(mask) = self.active.get_mut(&pos) {
            if *mask & bit != 0 {
                return AdmissionResult::Accepted;
            }
            *mask |= bit;
            coalesce = true;
        }
        if coalesce {
            self.bump_kind(kind);
            self.coalesced_total += 1;
            return AdmissionResult::Accepted;
        }
        let allowed = match kind {
            AdmissionKind::Player => true,
            AdmissionKind::Plugin => self.active.len() < self.limit,
            AdmissionKind::Pregen => {
                if self.memory_pressured
                    || self.active.len() >= self.limit
                    || self.pregen_active >= self.pregen_cap
                {
                    false
                } else if self.plugin_waiting {
                    if self.consecutive_pregen_yields >= MAX_CONSECUTIVE_PREGEN_YIELDS {
                        // Grant one fair turn to avoid permanent pregen starvation.
                        self.consecutive_pregen_yields = 0;
                        true
                    } else {
                        self.consecutive_pregen_yields += 1;
                        false
                    }
                } else {
                    self.consecutive_pregen_yields = 0;
                    true
                }
            }
        };
        if !allowed {
            self.denied_backpressure += 1;
            self.retry_later_total += 1;
            return AdmissionResult::RetryLater;
        }
        self.insert_new(pos, bit, kind);
        AdmissionResult::Accepted
    }

    /// Tries to reserve a global slot for `(pos, kind)`.
    ///
    /// Returns `true` if admitted (or already active / coalesced without consuming another slot),
    /// or `false` under backpressure / priority yield.
    pub fn try_acquire(&mut self, pos: ChunkPos, kind: AdmissionKind) -> bool {
        self.try_acquire_result(pos, kind) == AdmissionResult::Accepted
    }

    /// Registers an externally admitted ticket (such as Java `PluginTickets::set`) without
    /// rejecting it, so background admission counts it accurately without double reservation.
    pub fn register_external(&mut self, pos: ChunkPos, kind: AdmissionKind) {
        if kind == AdmissionKind::Player {
            return;
        }
        let bit = kind.bit();
        let mut found = false;
        let mut coalesce = false;
        if let Some(mask) = self.active.get_mut(&pos) {
            found = true;
            if *mask & bit == 0 {
                *mask |= bit;
                coalesce = true;
            }
        }
        if found {
            if coalesce {
                self.bump_kind(kind);
                self.coalesced_total += 1;
            }
            return;
        }
        self.insert_new(pos, bit, kind);
    }

    /// Releases `kind`'s ownership of `pos`; frees the global slot when no owner remains.
    pub fn release(&mut self, pos: ChunkPos, kind: AdmissionKind) {
        if kind == AdmissionKind::Player {
            return;
        }
        let bit = kind.bit();
        let mut dropped = false;
        let remove = if let Some(mask) = self.active.get_mut(&pos) {
            if *mask & bit != 0 {
                *mask &= !bit;
                dropped = true;
            }
            *mask == 0
        } else {
            false
        };
        if dropped {
            self.drop_kind(kind);
        }
        if remove {
            self.active.remove(&pos);
        }
    }

    /// Releases every chunk held by `kind` (e.g. world shutdown or pregen cancellation),
    /// preserving slots still owned by other priority classes.
    pub fn release_kind(&mut self, kind: AdmissionKind) {
        if kind == AdmissionKind::Player {
            return;
        }
        let bit = kind.bit();
        let mut drop_count = 0usize;
        self.active.retain(|_, mask| {
            if *mask & bit != 0 {
                *mask &= !bit;
                drop_count += 1;
            }
            *mask != 0
        });
        match kind {
            AdmissionKind::Plugin => {
                self.plugin_active = self.plugin_active.saturating_sub(drop_count);
            }
            AdmissionKind::Pregen => {
                self.pregen_active = self.pregen_active.saturating_sub(drop_count);
            }
            AdmissionKind::Player => {}
        }
        if kind == AdmissionKind::Plugin {
            self.plugin_waiting = false;
        }
    }

    pub fn stats(&self) -> AdmissionStats {
        AdmissionStats {
            active: self.active.len(),
            plugin_active: self.plugin_active,
            pregen_active: self.pregen_active,
            limit: self.limit,
            pregen_cap: self.pregen_cap,
            plugin_waiting: self.plugin_waiting,
            memory_pressured: self.memory_pressured,
            closed: self.closed,
            admitted_total: self.admitted_total,
            coalesced_total: self.coalesced_total,
            denied_backpressure: self.denied_backpressure,
            retry_later_total: self.retry_later_total,
            rejected_total: self.rejected_total,
            peak_active: self.peak_active,
        }
    }

    fn insert_new(&mut self, pos: ChunkPos, bit: u8, kind: AdmissionKind) {
        self.active.insert(pos, bit);
        self.bump_kind(kind);
        self.admitted_total += 1;
        if self.active.len() > self.peak_active {
            self.peak_active = self.active.len();
        }
    }

    fn bump_kind(&mut self, kind: AdmissionKind) {
        match kind {
            AdmissionKind::Plugin => self.plugin_active += 1,
            AdmissionKind::Pregen => self.pregen_active += 1,
            AdmissionKind::Player => {}
        }
    }

    fn drop_kind(&mut self, kind: AdmissionKind) {
        match kind {
            AdmissionKind::Plugin => self.plugin_active = self.plugin_active.saturating_sub(1),
            AdmissionKind::Pregen => self.pregen_active = self.pregen_active.saturating_sub(1),
            AdmissionKind::Player => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_double_reservation_across_plugin_and_pregen() {
        let mut adm = ChunkAdmission::new(4);
        let p = ChunkPos::new(10, 20);
        assert!(adm.try_acquire(p, AdmissionKind::Plugin));
        assert!(adm.try_acquire(p, AdmissionKind::Pregen));
        let s = adm.stats();
        assert_eq!(s.active, 1, "shared chunk counts once");
        assert_eq!(s.plugin_active, 1);
        assert_eq!(s.pregen_active, 1);
        assert_eq!(s.coalesced_total, 1);
        adm.release(p, AdmissionKind::Pregen);
        assert_eq!(adm.stats().active, 1, "plugin still holds slot");
        adm.release(p, AdmissionKind::Plugin);
        assert_eq!(adm.stats().active, 0);
    }

    #[test]
    fn pregen_respects_headroom_and_yields_to_waiting_plugins() {
        let mut adm = ChunkAdmission::new(4); // pregen_cap = 3, headroom = 1
        assert!(adm.try_acquire(ChunkPos::new(0, 0), AdmissionKind::Pregen));
        assert!(adm.try_acquire(ChunkPos::new(1, 0), AdmissionKind::Pregen));
        assert!(adm.try_acquire(ChunkPos::new(2, 0), AdmissionKind::Pregen));
        assert!(!adm.try_acquire(ChunkPos::new(3, 0), AdmissionKind::Pregen));
        // Plugin immediately gets the reserved headroom slot.
        assert!(adm.try_acquire(ChunkPos::new(3, 0), AdmissionKind::Plugin));
        assert_eq!(adm.stats().active, 4);
        // When plugins are waiting, pregen yields even if a slot frees up.
        adm.release(ChunkPos::new(0, 0), AdmissionKind::Pregen);
        adm.set_plugin_waiting(true);
        assert!(!adm.try_acquire(ChunkPos::new(4, 0), AdmissionKind::Pregen));
        adm.set_plugin_waiting(false);
        assert!(adm.try_acquire(ChunkPos::new(4, 0), AdmissionKind::Pregen));
    }

    #[test]
    fn release_kind_preserves_other_owners_and_players_bypass() {
        let mut adm = ChunkAdmission::new(2);
        let shared = ChunkPos::new(5, 5);
        adm.register_external(shared, AdmissionKind::Plugin);
        assert!(adm.try_acquire(shared, AdmissionKind::Pregen));
        assert!(adm.try_acquire(ChunkPos::new(9, 9), AdmissionKind::Player));
        adm.release_kind(AdmissionKind::Pregen);
        assert_eq!(adm.stats().pregen_active, 0);
        assert_eq!(adm.stats().plugin_active, 1);
        assert_eq!(adm.stats().active, 1);
        adm.release_kind(AdmissionKind::Plugin);
        assert_eq!(adm.stats().active, 0);
    }

    #[test]
    fn backpressure_denies_excess_and_recovers_after_release() {
        let mut adm = ChunkAdmission::new(2);
        assert!(adm.try_acquire(ChunkPos::new(0, 0), AdmissionKind::Plugin));
        assert!(adm.try_acquire(ChunkPos::new(1, 0), AdmissionKind::Plugin));
        assert!(!adm.try_acquire(ChunkPos::new(2, 0), AdmissionKind::Plugin));
        assert_eq!(adm.stats().denied_backpressure, 1);
        adm.release(ChunkPos::new(0, 0), AdmissionKind::Plugin);
        assert!(adm.try_acquire(ChunkPos::new(2, 0), AdmissionKind::Plugin));
        assert_eq!(adm.stats().peak_active, 2);
    }

    #[test]
    fn accepted_retry_later_rejected_and_fairness() {
        let mut adm = ChunkAdmission::new(4);
        assert_eq!(
            adm.try_acquire_result(ChunkPos::new(0, 0), AdmissionKind::Plugin),
            AdmissionResult::Accepted
        );
        adm.set_plugin_waiting(true);
        // Yields MAX_CONSECUTIVE_PREGEN_YIELDS times, then receives one fair turn.
        for i in 1..=MAX_CONSECUTIVE_PREGEN_YIELDS {
            assert_eq!(
                adm.try_acquire_result(
                    ChunkPos::new(i32::try_from(i).expect("bounded fairness counter"), 0),
                    AdmissionKind::Pregen
                ),
                AdmissionResult::RetryLater
            );
        }
        assert_eq!(
            adm.try_acquire_result(ChunkPos::new(99, 0), AdmissionKind::Pregen),
            AdmissionResult::Accepted
        );
        // Memory pressure pauses pregen only; players and plugins stay accepted.
        adm.set_memory_pressured(true);
        assert_eq!(
            adm.try_acquire_result(ChunkPos::new(100, 0), AdmissionKind::Pregen),
            AdmissionResult::RetryLater
        );
        assert_eq!(
            adm.try_acquire_result(ChunkPos::new(101, 0), AdmissionKind::Plugin),
            AdmissionResult::Accepted
        );
        assert_eq!(
            adm.try_acquire_result(ChunkPos::new(102, 0), AdmissionKind::Player),
            AdmissionResult::Accepted
        );
        // Closed controller rejects non-player requests cleanly.
        adm.close();
        assert_eq!(
            adm.try_acquire_result(ChunkPos::new(103, 0), AdmissionKind::Plugin),
            AdmissionResult::Rejected
        );
        assert_eq!(
            adm.try_acquire_result(ChunkPos::new(104, 0), AdmissionKind::Player),
            AdmissionResult::Accepted
        );
    }

    #[test]
    fn stress_shared_plugin_and_pregen_never_double_counts() {
        let mut adm = ChunkAdmission::new(32);
        for i in 0..200_i32 {
            let p = ChunkPos::new(i % 24, i / 24);
            let _ = adm.try_acquire_result(p, AdmissionKind::Plugin);
            let _ = adm.try_acquire_result(p, AdmissionKind::Pregen);
            assert!(adm.stats().active <= 32);
            if i % 3 == 0 {
                adm.release(p, AdmissionKind::Pregen);
            }
            if i % 4 == 0 {
                adm.release(p, AdmissionKind::Plugin);
            }
        }
        adm.release_kind(AdmissionKind::Pregen);
        adm.release_kind(AdmissionKind::Plugin);
        assert_eq!(adm.stats().active, 0);
        assert_eq!(adm.stats().plugin_active, 0);
        assert_eq!(adm.stats().pregen_active, 0);
    }
}
