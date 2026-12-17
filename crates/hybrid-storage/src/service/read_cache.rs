//! The record cache of the storage service: records read ahead of moving players, first in
//! first out under a byte budget and an age limit.

use std::collections::VecDeque;

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_chunk::store::Stream;

use super::Record;

/// Records read ahead but not asked for within this time are dropped: the chunk they were
/// read ahead for went the other way.
const READ_AHEAD_AGE: std::time::Duration = std::time::Duration::from_secs(60);

/// Records read ahead, first in first out under a byte budget and [`READ_AHEAD_AGE`].
#[derive(Default)]
pub(super) struct ReadCache {
    map: FxHashMap<(Stream, ChunkPos), Record>,
    order: VecDeque<((Stream, ChunkPos), hybrid_platform::time::Instant)>,
    bytes: usize,
    budget: usize,
}

impl ReadCache {
    /// An empty cache of at most `budget` bytes.
    pub(super) fn with_budget(budget: usize) -> Self {
        ReadCache {
            budget,
            ..ReadCache::default()
        }
    }

    pub(super) fn take(&mut self, key: (Stream, ChunkPos)) -> Option<Record> {
        let record = self.map.remove(&key)?;
        self.bytes -= record.1.len();
        Some(record)
    }

    pub(super) fn insert(&mut self, key: (Stream, ChunkPos), record: Record) {
        if record.1.len() > self.budget {
            return;
        }
        self.bytes += record.1.len();
        if let Some(old) = self.map.insert(key, record) {
            self.bytes -= old.1.len();
        }
        let now = hybrid_platform::time::now();
        self.order.push_back((key, now));
        while let Some(&(oldest, at)) = self.order.front()
            && (self.bytes > self.budget || now.duration_since(at) > READ_AHEAD_AGE)
        {
            self.order.pop_front();
            self.take(oldest);
        }
        if self.order.len() > self.map.len() * 4 + 64 {
            let map = &self.map;
            self.order.retain(|(k, _)| map.contains_key(k));
        }
    }

    /// Drops every record and gives back the room.
    pub(super) fn clear(&mut self) {
        self.map = FxHashMap::default();
        self.order = VecDeque::new();
        self.bytes = 0;
    }
}
