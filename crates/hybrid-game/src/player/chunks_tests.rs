//! The players' chunk sending with the world's readiness changes
//! ([`PlayerChunks::note_ready`]) against checking every pending chunk each time.

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use hybrid_base::ChunkPos;
use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_protocol::SharedPacket;
use hybrid_world::chunks::ReadyChanges;

use super::{ChunkSource, PlayerChunks};
use crate::player::sink::PacketSink;

/// Chunks that are ready by a set the test changes.
#[derive(Default)]
struct Source(RefCell<FxHashSet<ChunkPos>>);

impl ChunkSource for Source {
    fn chunk_packet(&self, pos: ChunkPos) -> Option<Arc<SharedPacket>> {
        self.0
            .borrow()
            .contains(&pos)
            .then(|| Arc::new(SharedPacket::new(pos.as_long().to_le_bytes().to_vec())))
    }
}

#[derive(Default)]
struct Sink(Mutex<Vec<Vec<u8>>>);

impl PacketSink for Sink {
    fn send_body(&self, body: Vec<u8>) -> bool {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(body);
        true
    }
    fn send_shared(&self, packet: &Arc<SharedPacket>) -> bool {
        self.send_body(packet.body().to_vec())
    }
    fn close(&self) {}
    fn is_closed(&self) -> bool {
        false
    }
    fn latency_ms(&self) -> u32 {
        0
    }
}

/// A small deterministic generator (64-bit LCG).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, bound: u32) -> i32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i32::try_from((self.0 >> 33).checked_rem(u64::from(bound)).unwrap_or(0)).unwrap_or(0)
    }
}

/// What the client holds after the reported sends and forgets; fails on a chunk sent while
/// the client has it, sent while not ready or outside the view, or forgotten while it lacks it.
fn follow(
    player: &mut PlayerChunks,
    held: &mut FxHashSet<ChunkPos>,
    ready: &FxHashSet<ChunkPos>,
    tick: i32,
) {
    for (pos, sent) in player.take_reported() {
        if sent {
            assert!(held.insert(pos), "{pos:?} sent twice (tick {tick})");
            assert!(
                ready.contains(&pos),
                "{pos:?} sent while not ready (tick {tick})"
            );
            assert!(
                player.view().is_some_and(|v| v.contains(pos, true)),
                "{pos:?} sent outside the view (tick {tick})"
            );
        } else {
            assert!(
                held.remove(&pos),
                "{pos:?} forgotten but not held (tick {tick})"
            );
        }
    }
}

/// Chunks become ready and stop being ready (they unload) at random while the view moves,
/// jumps and the client answers batches; between ticks chunks go out too. A player told only
/// which chunks became ready sends the same bytes in every tick as one that checks every
/// pending chunk (the polling before), never sends a chunk twice, outside its view or when it
/// is not ready, and in the end has every chunk of its view.
#[test]
fn readiness_changes_send_what_checking_everything_sends() {
    for seed in 0..8_u64 {
        let mut rng = Lcg(seed);
        let source = Source::default();
        let (fed_sink, polled_sink) = (Sink::default(), Sink::default());
        let mut fed = PlayerChunks::new(false);
        let mut polled = PlayerChunks::new(false);
        let (mut fed_held, mut polled_held) = (FxHashSet::default(), FxHashSet::default());
        let mut center = ChunkPos::new(0, 0);
        let mut since: FxHashMap<ChunkPos, bool> = FxHashMap::default();
        for tick in 0..600 {
            let settle = tick >= 500;
            if !settle && rng.next(10) == 0 {
                center = if rng.next(8) == 0 {
                    ChunkPos::new(rng.next(40) - 20, rng.next(40) - 20)
                } else {
                    ChunkPos::new(center.x + rng.next(3) - 1, center.z + rng.next(3) - 1)
                };
            }
            fed.update_view(center, 4, &fed_sink);
            polled.update_view(center, 4, &polled_sink);
            // Readiness changes: chunks around the view become ready, some unload again.
            {
                let mut ready = source.0.borrow_mut();
                for _ in 0..rng.next(30) {
                    let pos =
                        ChunkPos::new(center.x + rng.next(13) - 6, center.z + rng.next(13) - 6);
                    let unload = !settle && rng.next(5) == 0;
                    let changed = if unload {
                        ready.remove(&pos)
                    } else {
                        ready.insert(pos)
                    };
                    if changed {
                        since.insert(pos, !unload);
                    }
                }
                if settle {
                    for x in -6..=6 {
                        for z in -6..=6 {
                            let pos = ChunkPos::new(center.x + x, center.z + z);
                            if ready.insert(pos) {
                                since.insert(pos, true);
                            }
                        }
                    }
                }
            }
            let changes = ReadyChanges::listed(
                std::mem::take(&mut since)
                    .into_iter()
                    .filter_map(|(pos, ready)| ready.then_some(pos))
                    .collect(),
            );
            fed.note_ready(&changes);
            polled.note_ready(&ReadyChanges::ALL);
            if tick % 4 == 3 {
                // Between ticks: chunks that just went live go out to the waiting player.
                fed.send_ready_chunks(&source, &fed_sink);
                polled.send_ready_chunks(&source, &polled_sink);
            } else {
                fed.send_next_chunks(&source, &fed_sink);
                polled.send_next_chunks(&source, &polled_sink);
            }
            if rng.next(3) != 0 {
                fed.batch_received(9.0);
                polled.batch_received(9.0);
            }
            let ready = source.0.borrow().clone();
            follow(&mut fed, &mut fed_held, &ready, tick);
            follow(&mut polled, &mut polled_held, &ready, tick);
            let take = |sink: &Sink| {
                std::mem::take(
                    &mut *sink
                        .0
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner),
                )
            };
            assert_eq!(
                take(&fed_sink),
                take(&polled_sink),
                "seed {seed} tick {tick}"
            );
        }
        let mut in_view = 0;
        if let Some(view) = fed.view() {
            for x in -6..=6 {
                for z in -6..=6 {
                    let pos = ChunkPos::new(center.x + x, center.z + z);
                    if view.contains(pos, true) {
                        in_view += 1;
                        assert!(fed_held.contains(&pos), "seed {seed}: {pos:?} never sent");
                    }
                }
            }
        }
        assert!(in_view > 50, "seed {seed}: {in_view}");
    }
}
