//! Force-loaded chunks (`TicketStorage`'s `forced` tickets): each keeps its chunk loaded and
//! entity ticking (`ChunkMap.FORCED_TICKET_LEVEL`), and the codec of the dimension's saved
//! chunk tickets (`TicketStorage.CODEC`, saved data `minecraft:chunk_tickets`).

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::ChunkPos;
use hybrid_base::hash::FxHashMap;
use hybrid_data::names;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_world::chunks::{Chunks, TicketId};

/// `ChunkLevel.byStatus(FullChunkStatus.ENTITY_TICKING)`.
pub const FORCED_TICKET_LEVEL: u8 = 31;

/// The forced chunks of a level with their tickets.
#[derive(Debug, Default)]
pub struct ForcedChunks {
    tickets: FxHashMap<ChunkPos, (TicketId, TicketId)>,
    /// Changed since the last save.
    dirty: bool,
}

impl ForcedChunks {
    /// Whether `pos` is forced.
    pub fn contains(&self, pos: ChunkPos) -> bool {
        self.tickets.contains_key(&pos)
    }

    /// The number of forced chunks.
    pub fn len(&self) -> usize {
        self.tickets.len()
    }

    /// Whether no chunk is forced.
    pub fn is_empty(&self) -> bool {
        self.tickets.is_empty()
    }

    /// The forced chunks sorted like Vanilla's `forcedChunks.longStream().sorted()`.
    pub fn sorted(&self) -> Vec<ChunkPos> {
        let mut out: Vec<ChunkPos> = self.tickets.keys().copied().collect();
        out.sort_by_key(|p| p.as_long());
        out
    }

    /// `updateChunkForced`: adds or removes the ticket; whether anything changed.
    pub fn set(&mut self, chunks: &mut Chunks, pos: ChunkPos, forced: bool) -> bool {
        let changed = if forced {
            match self.tickets.entry(pos) {
                std::collections::hash_map::Entry::Occupied(_) => false,
                std::collections::hash_map::Entry::Vacant(slot) => {
                    let load = chunks.add_ticket(pos, FORCED_TICKET_LEVEL);
                    let simulation = chunks.add_simulation_ticket(pos, FORCED_TICKET_LEVEL);
                    slot.insert((load, simulation));
                    true
                }
            }
        } else if let Some((load, simulation)) = self.tickets.remove(&pos) {
            chunks.remove_ticket(load);
            chunks.remove_simulation_ticket(simulation);
            true
        } else {
            false
        };
        self.dirty |= changed;
        changed
    }

    /// Whether the set changed since the last call (`SavedData.isDirty`).
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }
}

/// The saved data id of the chunk tickets (`TicketStorage.TYPE`).
pub const SAVED_DATA: &str = "minecraft:chunk_tickets";

/// `TicketType.FORCED`.
const FORCED_TYPE: &str = names::ticket_type::FORCED;
/// `TicketType.PORTAL`, the other ticket type Vanilla persists.
const PORTAL_TYPE: &str = names::ticket_type::PORTAL;

/// A saved `portal` ticket: it keeps its chunks loaded for `ticks_left` more ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortalTicket {
    pub pos: ChunkPos,
    pub level: u8,
    pub ticks_left: i64,
}

/// The saved chunk tickets other than the forced ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedTickets {
    /// The `portal` tickets.
    pub portal: Vec<PortalTicket>,
    /// Tickets of types Hybrid does not know, written back unchanged.
    pub kept: Vec<Tag>,
}

/// `ChunkPos.CODEC`: an int array `[x, z]`; data older than `ChunkTicketUnpackPosFix` has the
/// packed long.
fn chunk_pos(entry: &Compound) -> Option<ChunkPos> {
    match entry.get("chunk_pos") {
        Some(Tag::IntArray(v)) => match v.as_slice() {
            [x, z] => Some(ChunkPos::new(*x, *z)),
            _ => None,
        },
        Some(Tag::Long(packed)) => Some(ChunkPos::from_long(*packed)),
        _ => None,
    }
}

fn int(entry: &Compound, key: &str) -> Option<i64> {
    match entry.get(key)? {
        Tag::Byte(v) => Some(i64::from(*v)),
        Tag::Short(v) => Some(i64::from(*v)),
        Tag::Int(v) => Some(i64::from(*v)),
        Tag::Long(v) => Some(*v),
        _ => None,
    }
}

impl ForcedChunks {
    /// Restores the saved chunk tickets (`TicketStorage.fromPacked` and
    /// `activateAllDeactivatedTickets`): the `forced` ones become forced chunks of this set,
    /// which is not dirty afterwards; the others are returned. Entries Vanilla's codec rejects
    /// (no position, a negative level) are dropped.
    pub fn load_tickets(&mut self, chunks: &mut Chunks, data: &Compound) -> SavedTickets {
        let mut saved = SavedTickets::default();
        if let Some(Tag::List(tickets)) = data.get("tickets") {
            for ticket in &tickets.0 {
                let Tag::Compound(entry) = ticket else {
                    continue;
                };
                let (Some(pos), Some(level)) = (chunk_pos(entry), int(entry, "level")) else {
                    continue;
                };
                if level < 0 {
                    continue;
                }
                match entry.get("type") {
                    Some(Tag::String(t)) if t == FORCED_TYPE => {
                        self.set(chunks, pos, true);
                    }
                    Some(Tag::String(t)) if t == PORTAL_TYPE => {
                        saved.portal.push(PortalTicket {
                            pos,
                            level: u8::try_from(level).unwrap_or(u8::MAX),
                            ticks_left: int(entry, "ticks_left").unwrap_or(0),
                        });
                    }
                    _ => saved.kept.push(ticket.clone()),
                }
            }
        }
        // `ForcedChunkToTicketFix`: data of `ForcedChunksSavedData` lists the forced chunks
        // packed.
        if let Some(Tag::LongArray(packed)) = data.get("Forced") {
            for &p in packed {
                self.set(chunks, ChunkPos::from_long(p), true);
            }
        }
        // Loading is not a change.
        self.dirty = false;
        saved
    }

    /// The saved chunk tickets (`TicketStorage.packTickets`): the forced chunks, then `others`.
    /// `ticks_left` is left out when it is 0, like Vanilla's optional field.
    pub fn save_tickets(&self, others: &SavedTickets) -> Compound {
        let entry = |pos: ChunkPos, kind: &str, level: u8, ticks_left: i64| {
            let c = Compound::with_capacity(4)
                .with("chunk_pos", vec![pos.x, pos.z])
                .with("type", kind)
                .with("level", i32::from(level));
            Tag::Compound(if ticks_left == 0 {
                c
            } else {
                c.with("ticks_left", ticks_left)
            })
        };
        let mut tickets: Vec<Tag> = self
            .sorted()
            .into_iter()
            .map(|pos| entry(pos, FORCED_TYPE, FORCED_TICKET_LEVEL, 0))
            .collect();
        tickets.extend(
            others
                .portal
                .iter()
                .map(|t| entry(t.pos, PORTAL_TYPE, t.level, t.ticks_left)),
        );
        tickets.extend(others.kept.iter().cloned());
        Compound::with_capacity(1).with("tickets", List(tickets))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Level;

    fn ticket(pos: Tag, kind: &str, level: i32) -> Compound {
        Compound::with_capacity(3)
            .with("chunk_pos", pos)
            .with("type", kind)
            .with("level", level)
    }

    /// Forced and portal tickets come back, unknown ones are kept, and saving writes what was
    /// read (forced chunks in packed order); packed positions and the `Forced` list of older
    /// data are read too.
    #[test]
    fn chunk_tickets_round_trip() {
        let mut level = crate::level::tests::flat_level();
        let unknown = Tag::Compound(ticket(vec![7, 8].into(), "mod:keep", 20).with("extra", 1i8));
        let data = Compound::with_capacity(2)
            .with(
                "tickets",
                List(vec![
                    Tag::Compound(ticket(vec![3, -4].into(), FORCED_TYPE, 31)),
                    Tag::Compound(ticket(
                        ChunkPos::new(-1, 2).as_long().into(),
                        FORCED_TYPE,
                        31,
                    )),
                    Tag::Compound(
                        ticket(vec![5, 6].into(), PORTAL_TYPE, 30).with("ticks_left", 120i64),
                    ),
                    unknown.clone(),
                    Tag::Compound(ticket(vec![1, 1].into(), FORCED_TYPE, -1)),
                ]),
            )
            .with("Forced", vec![ChunkPos::new(9, 9).as_long()]);
        let Level { chunks, forced, .. } = &mut level;
        let others = forced.load_tickets(chunks, &data);
        assert!(!forced.take_dirty());
        assert_eq!(
            forced.sorted(),
            vec![
                ChunkPos::new(3, -4),
                ChunkPos::new(-1, 2),
                ChunkPos::new(9, 9)
            ]
        );
        assert_eq!(
            others.portal,
            vec![PortalTicket {
                pos: ChunkPos::new(5, 6),
                level: 30,
                ticks_left: 120
            }]
        );
        assert_eq!(others.kept, vec![unknown]);

        let saved = forced.save_tickets(&others);
        let mut again = crate::level::tests::flat_level();
        let Level { chunks, forced, .. } = &mut again;
        assert_eq!(forced.load_tickets(chunks, &saved), others);
        assert_eq!(forced.save_tickets(&others), saved);
        let Some(Tag::List(list)) = saved.get("tickets") else {
            panic!("no tickets");
        };
        assert_eq!(
            list.0[0],
            Tag::Compound(ticket(vec![3, -4].into(), FORCED_TYPE, 31))
        );
    }

    /// `setChunkForced` loads a newly forced chunk right away: a `fill` after
    /// `/forceload add` in the same tick reaches it (it did not wait for the ticket).
    #[test]
    fn forcing_a_chunk_loads_it_at_once() {
        let mut level = crate::level::tests::flat_level();
        let far = ChunkPos::new(40, 40);
        let pos = hybrid_base::BlockPos::new(far.min_block_x(), -60, far.min_block_z());
        assert!(!level.is_loaded(pos));
        assert!(level.set_chunk_forced(far, true));
        assert!(level.is_loaded(pos));
        assert!(!level.set_chunk_forced(far, true));
    }

    #[test]
    fn forcing_a_batch_loads_all_chunks_and_skips_duplicates() {
        let mut level = crate::level::tests::flat_level();
        let batch = vec![
            ChunkPos::new(41, 41),
            ChunkPos::new(41, 42),
            ChunkPos::new(42, 41),
            ChunkPos::new(41, 41),
        ];
        let changed = level.set_chunks_forced_batch(&batch, true);
        assert_eq!(changed.len(), 3);
        for &c in &changed {
            let pos = hybrid_base::BlockPos::new(c.min_block_x(), -60, c.min_block_z());
            assert!(level.is_loaded(pos));
        }
        assert_eq!(
            level.set_chunks_forced_batch(&batch, true),
            [] as [ChunkPos; 0]
        );
        let removed = level.set_chunks_forced_batch(&batch, false);
        assert_eq!(removed.len(), 3);
        assert_eq!(
            level.set_chunks_forced_batch(&batch, false),
            [] as [ChunkPos; 0]
        );
    }

    #[test]
    fn forcing_large_batch_256_chunks_loads_and_cleans_tickets() {
        let mut level = crate::level::tests::flat_level();
        let mut batch = Vec::with_capacity(256);
        for x in 50..66 {
            for z in 50..66 {
                batch.push(ChunkPos::new(x, z));
            }
        }
        let changed = level.set_chunks_forced_batch(&batch, true);
        assert_eq!(changed.len(), 256);
        for &c in &changed {
            let pos = hybrid_base::BlockPos::new(c.min_block_x(), -60, c.min_block_z());
            assert!(level.is_loaded(pos));
        }
        let removed = level.set_chunks_forced_batch(&batch, false);
        assert_eq!(removed.len(), 256);
    }
}
