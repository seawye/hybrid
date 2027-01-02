//! Destination queues for regional visibility changes.
use super::{FxHashMap, Mutex, PoisonError};

/// Queue section changes at the barrier, once per destination. A transfer carries
/// only a row borrowed for this update. The store retains ownership of the entity
/// and its connection. Unloaded destinations stay on the world thread.
pub(super) fn transfer_checks(
    fork: &crate::tracking::Fork<'_>,
    rows: &[u32],
    destination: impl Fn(u32) -> Option<crate::regions::RegionId>,
    out: &mut Vec<(u32, u32)>,
    check: impl Fn(&[u32], &mut Vec<(u32, u32)>) + Sync,
) {
    let mut queues = FxHashMap::<_, Vec<u32>>::default();
    let mut local = Vec::new();
    for &row in rows {
        if let Some(owner) = destination(row) {
            queues.entry(owner).or_default().push(row);
        } else {
            local.push(row);
        }
    }
    let jobs: Vec<_> = queues
        .into_values()
        .map(|queue| (queue, Mutex::new(Vec::new())))
        .collect();
    fork(jobs.len(), &|i| {
        let (queue, reply) = &jobs[i];
        let mut changes = Vec::new();
        check(queue, &mut changes);
        *reply.lock().unwrap_or_else(PoisonError::into_inner) = changes;
    });
    // Scatter by row, then drain in the original entity order. Viewer order
    // within a row is preserved, including removals at the source.
    let mut by_row = FxHashMap::<_, Vec<_>>::default();
    let mut changes = Vec::new();
    check(&local, &mut changes);
    for (row, slot) in changes.into_iter().chain(
        jobs.into_iter()
            .flat_map(|(_, reply)| reply.into_inner().unwrap_or_else(PoisonError::into_inner)),
    ) {
        by_row.entry(row).or_default().push((row, slot));
    }
    for row in rows {
        if let Some(mut pairs) = by_row.remove(row) {
            out.append(&mut pairs);
        }
    }
}
