//! Chunk packets for the players' chunk sending: encoded once per chunk and tick, shared by
//! every player that receives it, and sent per player on the compute pool when many players
//! wait for chunks ([`ChunkPackets::send`]).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "block positions inside a chunk: masked to 0..16 before the cast"
)]

use std::cell::RefCell;
use std::sync::Arc;

use hybrid_base::ChunkPos;
use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_chunk::packet::BlockEntityWire;
use hybrid_game::player::{ChunkSource, PacketSink, PlayerChunks};
use hybrid_protocol::packets::play::clientbound::LevelChunkWithLight;
use hybrid_protocol::{Packet, SharedPacket};
use hybrid_world::chunks::{Chunks, ReadyChanges};

use crate::compute::Compute;

mod preencode;

/// Chunk packets for the players' chunk sending, encoded once per chunk and shared by every
/// player that receives it. Entries are dropped when a chunk's blocks or light change, and at
/// the next sweep ([`COMPACT_INTERVAL`]) once it unloaded. Once a writer built an entry's
/// compressed frame, the entry keeps only that ([`SharedPacket::compacted`]): at the next
/// request for it, or at the latest at the next sweep. An entry another player asks for is compressed again at
/// `performance.chunks.packet-recompression` by a background job and replaced by the smaller
/// copy if the chunk did not change meanwhile ([`ChunkPackets::recompress`]): the writers keep
/// their fast level, the players that load the chunk later get fewer bytes.
#[derive(Debug, Default)]
pub(crate) struct ChunkPackets {
    cache: RefCell<FxHashMap<ChunkPos, Arc<SharedPacket>>>,
    /// `performance.chunks.packet-recompression`: the libdeflate level, 0 = off.
    recompress_level: u8,
    /// Cached packets another player asked for, to compress again.
    reused: RefCell<Reused>,
    /// The result of the running recompression job.
    recompressing: Option<std::sync::mpsc::Receiver<Recompressed>>,
    /// Calls of [`ChunkPackets::invalidate`] (once per tick) until the next sweep.
    until_compact: u32,
    /// `anticheat.anti-xray`, `None` when disabled.
    anti_xray: Option<crate::anti_xray::AntiXray>,
    /// Block changes of the tick, for Anti-Xray.
    changes: Vec<hybrid_base::BlockPos>,
    /// The [`Chunks::light_stamp`] of cached packets encoded while their chunk had a light
    /// change not broadcast yet.
    stamps: RefCell<FxHashMap<ChunkPos, u64>>,
    /// `performance.chunks.fast-view-fill`: chunks go out once full, not once they tick.
    when_full: bool,
    /// `performance.chunks.trim-block-entities`.
    trim_block_entities: bool,
    /// Chunks whose packets were encoded for a send since [`ChunkPackets::mark_sent`].
    encoded: RefCell<Vec<ChunkPos>>,
    /// Packets encoded ahead on the workers ([`ChunkPackets::preencode`]).
    pre: RefCell<preencode::Preencoder>,
}

impl ChunkPackets {
    /// Drops the encoded chunk packets; they are encoded again when a player needs them.
    pub(crate) fn release_memory(&mut self) {
        *self.cache.get_mut() = FxHashMap::default();
        *self.reused.get_mut() = Reused::default();
        *self.stamps.get_mut() = FxHashMap::default();
        self.recompressing = None;
        self.changes.shrink_to_fit();
        self.pre.get_mut().clear();
    }

    /// Heap bytes of the cached packets (`/hybrid memory`); walks the cache, only on demand.
    /// A packet a player's queue shares is counted here once.
    pub(crate) fn memory_bytes(&self) -> usize {
        let Ok(cache) = self.cache.try_borrow() else {
            return 0;
        };
        // The map's slots (and their control bytes), the `Arc` counts, the packets.
        let slot = size_of::<(ChunkPos, Arc<SharedPacket>)>() + 1;
        cache.capacity() * slot
            + cache
                .values()
                .map(|p| 2 * size_of::<usize>() + p.heap_bytes())
                .sum::<usize>()
    }

    /// Applies `performance.chunks.packet-recompression` and `fast-view-fill`.
    pub(crate) fn set_rules(&mut self, rules: &hybrid_config::ChunkRules) {
        if self.when_full != rules.fast_view_fill
            || self.trim_block_entities != rules.trim_block_entities
        {
            self.pre.get_mut().clear();
        }
        self.when_full = rules.fast_view_fill;
        self.trim_block_entities = rules.trim_block_entities;
        let level = rules.packet_recompression;
        self.recompress_level = level;
        if level == 0 {
            *self.reused.get_mut() = Reused::default();
            self.recompressing = None;
        }
    }

    /// Once per tick: takes the result of the finished recompression job (the copies of
    /// packets that are still cached replace them) and starts the next job for up to
    /// [`RECOMPRESS_BATCH`] packets another player asked for, one job per world at a time, at
    /// the lowest background priority. Only spare capacity compresses again: while background
    /// jobs wait for a worker (chunk generation, loading, light, saving) or for the CPU budget
    /// ([`Compute::background_waits`]), the packets asked for meanwhile stay at the writers'
    /// fast level.
    pub(crate) fn recompress(&mut self, compute: &Compute) {
        let cache = self.cache.get_mut();
        if let Some(rx) = &self.recompressing {
            match rx.try_recv() {
                Ok(done) => {
                    for (pos, old, new) in done {
                        if let Some(entry) = cache.get_mut(&pos)
                            && Arc::ptr_eq(entry, &old)
                        {
                            *entry = Arc::new(new);
                        }
                    }
                    self.recompressing = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.recompressing = None,
            }
        }
        let reused = &mut self.reused.get_mut().chunks;
        if self.recompress_level == 0 || reused.is_empty() {
            return;
        }
        if compute.background_waits() {
            reused.clear();
            return;
        }
        let mut batch = Vec::new();
        for pos in reused.iter().copied() {
            if batch.len() >= RECOMPRESS_BATCH {
                break;
            }
            if let Some(packet) = cache.get(&pos)
                && !packet.is_recompressed()
            {
                batch.push((pos, Arc::clone(packet)));
            }
        }
        if batch.len() < RECOMPRESS_BATCH {
            reused.clear();
        } else {
            for (pos, _) in &batch {
                reused.remove(pos);
            }
        }
        if batch.is_empty() {
            return;
        }
        let level = i32::from(self.recompress_level);
        let (tx, rx) = std::sync::mpsc::channel();
        self.recompressing = Some(rx);
        compute.spawn_background(u32::MAX, move || {
            let done = recompress_batch(batch, level);
            let _ = tx.send(done);
        });
    }

    /// Applies the world's `anticheat.anti-xray` rules; changed rules drop every packet.
    pub(crate) fn set_anti_xray(&mut self, rules: &hybrid_config::AntiXrayRules, dimension: &str) {
        let same = match &self.anti_xray {
            Some(current) => current.built_from(rules),
            None => rules.engine_mode == hybrid_config::AntiXrayMode::Disabled,
        };
        if !same {
            self.anti_xray = crate::anti_xray::AntiXray::new(rules, dimension);
            self.cache.get_mut().clear();
            self.pre.get_mut().clear();
        }
    }

    /// Tells `chunks` which chunks went to players since the last call ([`Chunks::note_sent`]).
    pub(crate) fn mark_sent(&mut self, chunks: &mut Chunks) {
        let encoded = self.encoded.get_mut();
        if !encoded.is_empty() {
            chunks.note_sent(encoded);
            encoded.clear();
        }
    }

    /// Drops the packets of changed and unloaded chunks. With Anti-Xray, the masked blocks
    /// around changed blocks are added to `changed` (the tick's block updates), and changes at a
    /// chunk border also drop the neighbour's packet (its blocks may now be exposed).
    pub(crate) fn invalidate(
        &mut self,
        chunks: &mut Chunks,
        light: &[(ChunkPos, hybrid_world::chunks::LightChange)],
        changed: &mut FxHashMap<hybrid_base::SectionPos, hybrid_game::level::SectionChanges>,
    ) {
        let cache = self.cache.get_mut();
        let pre = self.pre.get_mut();
        for (pos, _) in light {
            cache.remove(pos);
            pre.drop_chunk(*pos);
        }
        // Every stamp belonged to a change taken now: its packet left the cache above.
        self.stamps.get_mut().clear();
        let blocks = &mut self.changes;
        blocks.clear();
        chunks.take_block_changes(blocks);
        // A batch changes many blocks of a chunk one after the other.
        let mut last = None;
        for chunk in blocks.iter().map(|pos| pos.chunk()) {
            if last != Some(chunk) {
                last = Some(chunk);
                cache.remove(&chunk);
                pre.drop_chunk(chunk);
            }
        }
        if let Some(anti_xray) = &self.anti_xray {
            for pos in blocks.iter() {
                let chunk = pos.chunk();
                let dx = match pos.x & 15 {
                    0 => -1,
                    15 => 1,
                    _ => 0,
                };
                let dz = match pos.z & 15 {
                    0 => -1,
                    15 => 1,
                    _ => 0,
                };
                if dx != 0 {
                    let side = ChunkPos::new(chunk.x.wrapping_add(dx), chunk.z);
                    cache.remove(&side);
                    pre.drop_chunk(side);
                }
                if dz != 0 {
                    let side = ChunkPos::new(chunk.x, chunk.z.wrapping_add(dz));
                    cache.remove(&side);
                    pre.drop_chunk(side);
                }
            }
            anti_xray.reveal(chunks, blocks, changed);
        }
        if cache.len() > 4096 {
            cache.retain(|pos, _| chunks.is_loaded_full(*pos));
        }
        if self.until_compact == 0 {
            self.until_compact = COMPACT_INTERVAL;
            pre.sweep(cache);
            // Packets of unloaded chunks go too: after a fast flight thousands of them stayed
            // until the next cache overflow (#508).
            cache.retain(|pos, packet| {
                if !chunks.is_loaded_full(*pos) {
                    return false;
                }
                if let Some(compacted) = packet.compacted() {
                    *packet = Arc::new(compacted);
                }
                true
            });
            if cache.capacity() > 4 * cache.len().max(256) {
                cache.shrink_to_fit();
            }
            self.reused.get_mut().retain_cached(cache);
        }
        pre.retain_cached(cache);
        self.until_compact -= 1;
    }

    /// Drops the packet of one chunk (its block entity data changed).
    pub(crate) fn invalidate_chunk(&mut self, pos: ChunkPos) {
        self.cache.get_mut().remove(&pos);
        self.pre.get_mut().drop_chunk(pos);
    }

    /// After the chunk phase of a tick: encodes the packets of the chunks that may have become
    /// ready since the last chunk sending and that a player waits for on the workers, while the
    /// tick goes on ([`preencode`]). Not with Anti-Xray (a packet depends on the neighbours
    /// then) or on one phase thread (nothing to gain).
    pub(crate) fn preencode<'p>(
        &mut self,
        players: impl Iterator<Item = &'p PlayerChunks>,
        chunks: &Chunks,
        block_entities: &hybrid_game::level::BlockEntities,
        compute: &Compute,
    ) {
        if self.anti_xray.is_some() || compute.phase_threads() == 1 {
            return;
        }
        let Some(ready) = chunks.peek_ready_changes() else {
            return;
        };
        let encoder = self.encoder(chunks, block_entities);
        self.pre
            .borrow_mut()
            .start(ready, players, encoder, &self.cache.borrow(), compute);
    }

    /// The source over a world's chunks and their live block entities.
    pub(crate) fn source<'a>(
        &'a self,
        chunks: &'a Chunks,
        block_entities: &'a hybrid_game::level::BlockEntities,
    ) -> WorldChunkSource<'a> {
        WorldChunkSource {
            encoder: self.encoder(chunks, block_entities),
            cache: &self.cache,
            stamps: &self.stamps,
            encoded: &self.encoded,
            reused: (self.recompress_level > 0).then_some(&self.reused),
            pre: &self.pre,
        }
    }

    fn encoder<'a>(
        &'a self,
        chunks: &'a Chunks,
        block_entities: &'a hybrid_game::level::BlockEntities,
    ) -> Encoder<'a> {
        Encoder {
            chunks,
            block_entities,
            when_full: self.when_full,
            trim_block_entities: self.trim_block_entities,
            anti_xray: self.anti_xray.as_ref(),
        }
    }

    /// `ChunkMap.tick`'s chunk sending: one chunk batch per player
    /// ([`PlayerChunks::send_next_chunks`]); every player first hears which chunks may have
    /// become ready since the last sending (`ready`, [`PlayerChunks::note_ready`]).
    /// With several phase threads and enough players the players choose their batches in
    /// parallel, the chunk packets none of them has yet are encoded once each in parallel, and
    /// each connection gets its batch in parallel. Every connection gets the same packets in
    /// the same order as one player after the other, and the cache's bookkeeping (stamps,
    /// packets asked for again) follows the players' order.
    pub(crate) fn send(
        &mut self,
        players: &mut [(&mut PlayerChunks, &dyn PacketSink)],
        ready: &ReadyChanges,
        chunks: &Chunks,
        block_entities: &hybrid_game::level::BlockEntities,
        compute: &Compute,
    ) {
        // Field by field: the cache is written while the encoder reads the rules.
        let encoder = Encoder {
            chunks,
            block_entities,
            when_full: self.when_full,
            trim_block_entities: self.trim_block_entities,
            anti_xray: self.anti_xray.as_ref(),
        };
        self.pre.get_mut().finish(
            encoder,
            self.cache.get_mut(),
            self.stamps.get_mut(),
            compute,
        );
        if compute.phase_threads() == 1 || players.len() < PARALLEL_PLAYERS {
            let source = self.source(chunks, block_entities);
            for (player, sink) in players.iter_mut() {
                player.note_ready(ready);
                player.send_next_chunks(&source, *sink);
            }
            return;
        }
        {
            let frozen = Frozen {
                encoder,
                cache: self.cache.get_mut(),
                stamps: self.stamps.get_mut(),
            };
            compute.parts(players, PLAYERS_PER_PART, |_, part| {
                for (player, sink) in part.iter_mut() {
                    player.note_ready(ready);
                    player.choose_next_chunks(&frozen, *sink);
                }
            });
        }
        // The packets no player has yet, in the order the players ask for them. The first
        // request of an encoded-ahead packet counts as the one that encoded it.
        let cache = self.cache.get_mut();
        let pre = self.pre.get_mut();
        let mut seen = FxHashSet::default();
        let mut missing = Vec::new();
        let mut fresh = FxHashSet::default();
        for (player, _) in players.iter() {
            for &pos in player.chosen_chunks() {
                if !cache.contains_key(&pos) {
                    if seen.insert(pos) {
                        missing.push((pos, None));
                    }
                } else if pre.asked(pos) {
                    fresh.insert(pos);
                    self.encoded.get_mut().push(pos);
                }
            }
        }
        compute.parts(&mut missing, ENCODES_PER_PART, |_, part| {
            for (pos, packet) in part.iter_mut() {
                *packet = encoder.encode(*pos);
            }
        });
        let stamps = self.stamps.get_mut();
        for (pos, packet) in missing {
            if let Some(packet) = packet {
                cache.insert(pos, packet);
                self.encoded.get_mut().push(pos);
                let stamp = chunks.light_stamp(pos);
                if stamp != 0 {
                    stamps.insert(pos, stamp);
                }
                fresh.insert(pos);
            }
        }
        // What the players' requests do to the cache, one after the other: the first request
        // of a fresh packet encoded it, every other request is a hit.
        let mut reused = (self.recompress_level > 0).then(|| self.reused.get_mut());
        for (player, sink) in players.iter() {
            let receiver = receiver(*sink);
            for pos in player.chosen_chunks() {
                if fresh.remove(pos) {
                    if let Some(reused) = reused.as_deref_mut() {
                        reused.sent(*pos, receiver);
                    }
                    continue;
                }
                if let Some(packet) = cache.get_mut(pos) {
                    hit(*pos, packet, reused.as_deref_mut(), receiver);
                }
            }
        }
        let frozen = Frozen {
            encoder,
            cache,
            stamps,
        };
        compute.parts(players, PLAYERS_PER_PART, |_, part| {
            for (player, sink) in part.iter_mut() {
                player.send_chosen_chunks(&frozen, *sink);
            }
        });
    }
}

/// Fewest players for the parallel chunk sending ([`ChunkPackets::send`]); fewer are sent to
/// one after the other, as are all on one phase thread.
const PARALLEL_PLAYERS: usize = 16;

/// Fewest players per part of the parallel chunk sending.
const PLAYERS_PER_PART: usize = 8;

/// Fewest chunk packets per part of the parallel encoding.
const ENCODES_PER_PART: usize = 2;

/// Ticks between the sweeps that compact the cached chunk packets.
const COMPACT_INTERVAL: u32 = 100;

/// Most cached chunk packets waiting to be compressed again.
const MAX_REUSED: usize = 4096;

/// The cached packets to compress again: those a second player asked for. A player whose view
/// left a chunk and came back to it asks for its packet again (a flying player does so for
/// about a tenth of its chunks at the edge of its view); that alone is no reason.
#[derive(Debug, Default)]
struct Reused {
    /// Packets another player asked for, to compress again (at most [`MAX_REUSED`]).
    chunks: FxHashSet<ChunkPos>,
    /// The [`receiver`] of each cached packet that only it asked for so far.
    first: FxHashMap<ChunkPos, usize>,
}

impl Reused {
    /// A fresh packet (encoded for the request, or encoded ahead and asked for the first
    /// time) went to `receiver`.
    fn sent(&mut self, pos: ChunkPos, receiver: usize) {
        if receiver == UNKNOWN_RECEIVER {
            self.first.remove(&pos);
        } else {
            self.first.insert(pos, receiver);
        }
    }

    /// `receiver` asked for a cached packet again: to compress again unless the packet went
    /// only to it so far.
    fn asked_again(&mut self, pos: ChunkPos, receiver: usize) {
        if receiver != UNKNOWN_RECEIVER && self.first.get(&pos) == Some(&receiver) {
            return;
        }
        self.first.remove(&pos);
        if self.chunks.len() < MAX_REUSED {
            self.chunks.insert(pos);
        }
    }

    /// Forgets the packets no longer in `cache`.
    fn retain_cached(&mut self, cache: &FxHashMap<ChunkPos, Arc<SharedPacket>>) {
        self.first.retain(|pos, _| cache.contains_key(pos));
        if self.first.capacity() > 4 * self.first.len().max(256) {
            self.first.shrink_to_fit();
        }
    }
}

/// [`Reused::first`] of a request whose player is not known: it counts as another player.
const UNKNOWN_RECEIVER: usize = 0;

/// Tells the players apart in [`Reused`]: the address of their connection's sink, which stays
/// put while the player is online.
fn receiver(sink: &dyn PacketSink) -> usize {
    std::ptr::from_ref(sink).cast::<()>().addr()
}

/// Most chunk packets one recompression job compresses.
const RECOMPRESS_BATCH: usize = 64;

/// A recompression job's copies: the position, the packet compressed again, its copy.
type Recompressed = Vec<(ChunkPos, Arc<SharedPacket>, SharedPacket)>;

/// Compresses the packets of `batch` again at `level`.
fn recompress_batch(batch: Vec<(ChunkPos, Arc<SharedPacket>)>, level: i32) -> Recompressed {
    let mut codec = None;
    let mut done = Vec::new();
    for (pos, old) in batch {
        let codec = codec.get_or_insert_with(|| hybrid_protocol::compress::Codec::owned(level));
        if let Some(new) = old.recompressed(codec) {
            done.push((pos, old, new));
        }
    }
    done
}

/// A request of `receiver` for a cached packet: once a writer built its compressed frame the
/// entry keeps only that, and a packet another player asks for is compressed again later
/// ([`ChunkPackets::reused`]).
fn hit(
    pos: ChunkPos,
    packet: &mut Arc<SharedPacket>,
    reused: Option<&mut Reused>,
    receiver: usize,
) {
    if let Some(compacted) = packet.compacted() {
        *packet = Arc::new(compacted);
    }
    if let Some(reused) = reused
        && !packet.is_recompressed()
    {
        reused.asked_again(pos, receiver);
    }
}

/// What a world's chunk packets are encoded from; only reads.
#[derive(Clone, Copy)]
struct Encoder<'a> {
    chunks: &'a Chunks,
    block_entities: &'a hybrid_game::level::BlockEntities,
    /// [`ChunkPackets::when_full`].
    when_full: bool,
    /// [`ChunkPackets::trim_block_entities`].
    trim_block_entities: bool,
    anti_xray: Option<&'a crate::anti_xray::AntiXray>,
}

impl Encoder<'_> {
    fn is_ready(&self, pos: ChunkPos) -> bool {
        if self.when_full {
            self.chunks.is_loaded_full(pos)
        } else {
            self.chunks.is_ready_to_send(pos)
        }
    }

    /// The `level_chunk_with_light` packet of a loaded chunk.
    fn encode(&self, pos: ChunkPos) -> Option<Arc<SharedPacket>> {
        let chunk = self.chunks.chunk(pos)?;
        let mut tags = self.live_tags(pos);
        add_stored_tags(&mut tags, chunk);
        // Anti-Xray: one check per chunk; masked sections are copies.
        let masked = self
            .anti_xray
            .and_then(|anti_xray| anti_xray.mask(self.chunks, pos, &chunk.chunk));
        if let Some(sections) = &masked {
            // Block entities of masked blocks would give them away.
            let min_section = chunk.chunk.min_section();
            tags.retain(|(bpos, _, _)| {
                let index = usize::try_from((bpos.y >> 4).wrapping_sub(min_section)).ok();
                match (
                    index.and_then(|i| sections.get(i)),
                    index.and_then(|i| chunk.chunk.sections().get(i)),
                ) {
                    (Some(sent), Some(real)) => {
                        Arc::ptr_eq(sent, real) || {
                            let (x, y, z) = (
                                (bpos.x & 15) as u32,
                                (bpos.y & 15) as u32,
                                (bpos.z & 15) as u32,
                            );
                            sent.block(x, y, z) == real.block(x, y, z)
                        }
                    }
                    _ => true,
                }
            });
        }
        Some(encode_packet(
            pos,
            &chunk.chunk,
            masked.as_deref().unwrap_or(chunk.chunk.sections()),
            &mut tags,
            self.trim_block_entities,
        ))
    }

    /// The update tags of the live block entities of a chunk (`getUpdateTag`), from the level.
    fn live_tags(&self, pos: ChunkPos) -> Vec<BlockEntityTag> {
        let mut tags = Vec::new();
        for (bpos, entity) in self.block_entities.in_chunk(pos) {
            let Some(id) = self.chunks.block(bpos) else {
                continue;
            };
            let state = hybrid_data::block::BlockState(id);
            let kind = state.block().info().block_entity;
            if kind == u16::MAX {
                continue;
            }
            let mut nbt = Vec::new();
            // An empty update tag goes out as no tag at all (`BlockEntityInfo.create`).
            match hybrid_game::level::block_entity_update_tag(entity, state) {
                Some(tag) if !tag.is_empty() => {
                    if hybrid_nbt::write::write_network_compound(&tag, &mut nbt).is_err() {
                        nbt = vec![0];
                    }
                }
                _ => nbt.push(0),
            }
            tags.push((bpos, u32::from(kind), nbt));
        }
        tags
    }
}

/// A block entity in a chunk packet: position, type and update tag.
type BlockEntityTag = (hybrid_base::BlockPos, u32, Vec<u8>);

/// Adds the stored block entities of kinds the level does not model, with their type only,
/// after the live ones ([`Encoder::live_tags`]).
fn add_stored_tags(tags: &mut Vec<BlockEntityTag>, chunk: &hybrid_chunk::ProtoChunk) {
    for be in &chunk.block_entities {
        if tags.iter().any(|(p, _, _)| *p == be.pos) {
            continue;
        }
        if let Some(kind) = be.kind {
            tags.push((be.pos, u32::from(kind), vec![0]));
        }
    }
}

/// The `level_chunk_with_light` packet of `chunk` with `sections` (the chunk's, or masked
/// copies) and the block entities `tags`; reads nothing of the world.
fn encode_packet(
    pos: ChunkPos,
    chunk: &hybrid_chunk::Chunk,
    sections: &[Arc<hybrid_chunk::Section>],
    tags: &mut [BlockEntityTag],
    trim_block_entities: bool,
) -> Arc<SharedPacket> {
    if trim_block_entities {
        crate::oversized_chunks::trim_block_entities(tags, pos);
    }
    let block_entities: Vec<BlockEntityWire<'_>> = tags
        .iter()
        .filter_map(|(bpos, kind, nbt)| {
            Some(BlockEntityWire {
                packed_xz: (((bpos.x & 15) << 4) | (bpos.z & 15)) as u8,
                y: i16::try_from(bpos.y).ok()?,
                type_id: *kind,
                nbt,
            })
        })
        .collect();
    let mut body = Vec::with_capacity(16 * 1024);
    hybrid_protocol::codec::write_varint(&mut body, LevelChunkWithLight::ID);
    hybrid_chunk::packet::encode_chunk_with_sections(
        &mut body,
        pos.x,
        pos.z,
        chunk,
        sections,
        &block_entities,
    );
    Arc::new(SharedPacket::new(body))
}

/// [`ChunkSource`] over the full chunks of a world.
pub(crate) struct WorldChunkSource<'a> {
    encoder: Encoder<'a>,
    cache: &'a RefCell<FxHashMap<ChunkPos, Arc<SharedPacket>>>,
    stamps: &'a RefCell<FxHashMap<ChunkPos, u64>>,
    /// [`ChunkPackets::encoded`].
    encoded: &'a RefCell<Vec<ChunkPos>>,
    /// [`ChunkPackets::reused`], `None` without recompression.
    reused: Option<&'a RefCell<Reused>>,
    /// [`ChunkPackets::pre`].
    pre: &'a RefCell<preencode::Preencoder>,
}

impl ChunkSource for WorldChunkSource<'_> {
    fn is_ready(&self, pos: ChunkPos) -> bool {
        self.encoder.is_ready(pos)
    }

    fn light_stamp(&self, pos: ChunkPos) -> u64 {
        self.stamps.borrow().get(&pos).copied().unwrap_or(0)
    }

    fn chunk_packet(&self, pos: ChunkPos) -> Option<Arc<SharedPacket>> {
        self.packet(pos, UNKNOWN_RECEIVER)
    }

    fn chunk_packet_for(&self, pos: ChunkPos, sink: &dyn PacketSink) -> Option<Arc<SharedPacket>> {
        self.packet(pos, receiver(sink))
    }
}

impl WorldChunkSource<'_> {
    /// [`ChunkSource::chunk_packet`] for `receiver` ([`Reused`]).
    fn packet(&self, pos: ChunkPos, receiver: usize) -> Option<Arc<SharedPacket>> {
        if !self.is_ready(pos) {
            return None;
        }
        if let Some(packet) = self.cache.borrow_mut().get_mut(&pos) {
            // An encoded-ahead packet's first request is the one that encoded it.
            if self.pre.borrow_mut().asked(pos) {
                self.encoded.borrow_mut().push(pos);
                if let Some(reused) = self.reused {
                    reused.borrow_mut().sent(pos, receiver);
                }
                return Some(Arc::clone(packet));
            }
            match self.reused {
                Some(reused) => hit(pos, packet, Some(&mut reused.borrow_mut()), receiver),
                None => hit(pos, packet, None, receiver),
            }
            return Some(Arc::clone(packet));
        }
        let packet = self.encoder.encode(pos)?;
        self.cache.borrow_mut().insert(pos, Arc::clone(&packet));
        self.encoded.borrow_mut().push(pos);
        if let Some(reused) = self.reused {
            reused.borrow_mut().sent(pos, receiver);
        }
        let stamp = self.encoder.chunks.light_stamp(pos);
        if stamp != 0 {
            self.stamps.borrow_mut().insert(pos, stamp);
        }
        Some(packet)
    }
}

/// [`ChunkSource`] over the cached packets only, for the parallel parts of
/// [`ChunkPackets::send`]: the packets of the chunks the players chose are cached by then.
struct Frozen<'a> {
    encoder: Encoder<'a>,
    cache: &'a FxHashMap<ChunkPos, Arc<SharedPacket>>,
    stamps: &'a FxHashMap<ChunkPos, u64>,
}

impl ChunkSource for Frozen<'_> {
    fn is_ready(&self, pos: ChunkPos) -> bool {
        self.encoder.is_ready(pos)
    }

    fn light_stamp(&self, pos: ChunkPos) -> u64 {
        self.stamps.get(&pos).copied().unwrap_or(0)
    }

    fn chunk_packet(&self, pos: ChunkPos) -> Option<Arc<SharedPacket>> {
        if !self.is_ready(pos) {
            return None;
        }
        self.cache.get(&pos).cloned()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use hybrid_base::ChunkPos;
    use hybrid_config::RuleSet;
    use hybrid_game::player::{PacketSink, PlayerChunks};
    use hybrid_protocol::SharedPacket;
    use hybrid_world::chunks::ReadyChanges;

    use super::ChunkPackets;
    use crate::compute::{Compute, ComputePool};

    /// Records every packet body it gets, in order.
    #[derive(Default)]
    struct Recorder(Mutex<Vec<Vec<u8>>>);

    impl Recorder {
        fn push(&self, body: &[u8]) -> bool {
            self.0.lock().expect("recorder").push(body.to_vec());
            true
        }
    }

    impl PacketSink for Recorder {
        fn send_body(&self, body: Vec<u8>) -> bool {
            self.push(&body)
        }
        fn send_shared(&self, packet: &Arc<SharedPacket>) -> bool {
            self.push(packet.body())
        }
        fn close(&self) {}
        fn is_closed(&self) -> bool {
            false
        }
        fn latency_ms(&self) -> u32 {
            0
        }
    }

    /// What 40 players with overlapping views get over four ticks of chunk sending.
    fn streams(compute: &Compute) -> Vec<Vec<Vec<u8>>> {
        let chunks = crate::anti_xray::tests::flat_chunks();
        let block_entities = hybrid_game::level::BlockEntities::default();
        let mut packets = ChunkPackets::default();
        let mut rules =
            hybrid_config::WorldRules::for_profile(hybrid_config::Profile::Balanced).chunks;
        rules.packet_recompression = 4;
        packets.set_rules(&rules);
        let sinks: Vec<Recorder> = (0..40).map(|_| Recorder::default()).collect();
        let mut players: Vec<PlayerChunks> = (0..40_i32)
            .map(|i| {
                let mut player = PlayerChunks::new(false);
                let center = ChunkPos::new(i % 5 - 2, i / 8 - 2);
                player.update_view(center, 2 + i % 3, &sinks[i as usize]);
                player
            })
            .collect();
        for _ in 0..4 {
            let mut rows: Vec<(&mut PlayerChunks, &dyn PacketSink)> = players
                .iter_mut()
                .zip(&sinks)
                .map(|(player, sink)| (player, sink as &dyn PacketSink))
                .collect();
            packets.send(
                &mut rows,
                &ReadyChanges::default(),
                &chunks,
                &block_entities,
                compute,
            );
            for player in &mut players {
                player.batch_received(5.0);
            }
        }
        sinks
            .into_iter()
            .map(|sink| sink.0.into_inner().expect("recorder"))
            .collect()
    }

    /// Only spare capacity compresses packets again: while a background job waits for the
    /// only worker, the packets asked for meanwhile stay as they are; once nothing waits, the
    /// packets another player asks for are compressed again.
    #[test]
    fn recompression_skips_while_background_jobs_wait() {
        let compute =
            Compute::new(Arc::new(ComputePool::new(1).expect("pool"))).with_phase_threads(1);
        let chunks = crate::anti_xray::tests::flat_chunks();
        let block_entities = hybrid_game::level::BlockEntities::default();
        let mut packets = ChunkPackets::default();
        let mut rules =
            hybrid_config::WorldRules::for_profile(hybrid_config::Profile::Balanced).chunks;
        rules.packet_recompression = 4;
        packets.set_rules(&rules);
        let sinks: Vec<Recorder> = (0..3).map(|_| Recorder::default()).collect();
        let mut players: Vec<PlayerChunks> = sinks
            .iter()
            .map(|sink| {
                let mut player = PlayerChunks::new(false);
                player.update_view(ChunkPos::new(0, 0), 2, sink);
                player
            })
            .collect();
        let send = |player: &mut PlayerChunks, sink: &Recorder, packets: &mut ChunkPackets| {
            let mut rows: Vec<(&mut PlayerChunks, &dyn PacketSink)> = vec![(player, sink)];
            packets.send(
                &mut rows,
                &ReadyChanges::default(),
                &chunks,
                &block_entities,
                &compute,
            );
        };
        let (first, rest) = players.split_first_mut().expect("players");
        send(first, &sinks[0], &mut packets);
        send(&mut rest[0], &sinks[1], &mut packets);
        assert!(
            !packets.reused.get_mut().chunks.is_empty(),
            "the second player reused packets"
        );

        // The only worker runs a job and another one waits behind it.
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        compute.spawn_background(0, move || {
            let _ = started_tx.send(());
            let _ = release_rx.recv();
        });
        started_rx.recv().expect("worker started");
        compute.spawn_background(0, || {});
        assert!(compute.background_waits());
        packets.recompress(&compute);
        assert!(
            packets.recompressing.is_none(),
            "compressed while a job waited"
        );
        assert!(packets.reused.get_mut().chunks.is_empty());

        release_tx.send(()).expect("release");
        let start = std::time::Instant::now();
        while compute.background_waits() {
            assert!(start.elapsed().as_secs() < 10, "the jobs never ran");
            std::thread::yield_now();
        }
        send(&mut rest[1], &sinks[2], &mut packets);
        packets.recompress(&compute);
        assert!(
            packets.recompressing.is_some(),
            "a free pool compresses again"
        );
        while packets.recompressing.is_some() {
            assert!(
                start.elapsed().as_secs() < 10,
                "the recompression never ran"
            );
            std::thread::yield_now();
            packets.recompress(&compute);
        }
    }

    /// Only another player's request compresses a cached packet again: neither the first
    /// request of a packet encoded ahead nor the same player asking again after its view left
    /// the chunk and came back.
    #[test]
    fn only_another_player_compresses_a_packet_again() {
        let compute =
            Compute::new(Arc::new(ComputePool::new(2).expect("pool"))).with_phase_threads(4);
        let chunks = crate::anti_xray::tests::flat_chunks();
        let block_entities = hybrid_game::level::BlockEntities::default();
        let mut packets = ChunkPackets::default();
        let mut rules =
            hybrid_config::WorldRules::for_profile(hybrid_config::Profile::Balanced).chunks;
        rules.packet_recompression = 4;
        packets.set_rules(&rules);
        let sinks: Vec<Recorder> = (0..2).map(|_| Recorder::default()).collect();
        let send = |player: &mut PlayerChunks, sink: &Recorder, packets: &mut ChunkPackets| {
            for _ in 0..4 {
                let mut rows: Vec<(&mut PlayerChunks, &dyn PacketSink)> =
                    vec![(&mut *player, sink)];
                packets.send(
                    &mut rows,
                    &ReadyChanges::default(),
                    &chunks,
                    &block_entities,
                    &compute,
                );
                player.batch_received(64.0);
            }
        };

        let mut first = PlayerChunks::new(false);
        first.update_view(ChunkPos::new(0, 0), 2, &sinks[0]);
        packets.preencode(std::iter::once(&first), &chunks, &block_entities, &compute);
        assert!(
            !packets.pre.get_mut().wait().is_empty(),
            "packets encoded ahead"
        );
        send(&mut first, &sinks[0], &mut packets);
        first.update_view(ChunkPos::new(2, 0), 2, &sinks[0]);
        send(&mut first, &sinks[0], &mut packets);
        first.update_view(ChunkPos::new(0, 0), 2, &sinks[0]);
        send(&mut first, &sinks[0], &mut packets);
        let mut sent = std::collections::HashMap::<ChunkPos, u32>::new();
        for (pos, _) in first.take_reported().into_iter().filter(|(_, sent)| *sent) {
            *sent.entry(pos).or_default() += 1;
        }
        assert!(sent.values().any(|&n| n > 1), "the player got chunks again");
        assert!(
            packets.reused.get_mut().chunks.is_empty(),
            "one player alone compressed packets again"
        );

        let mut second = PlayerChunks::new(false);
        second.update_view(ChunkPos::new(0, 0), 2, &sinks[1]);
        send(&mut second, &sinks[1], &mut packets);
        assert!(
            !packets.reused.get_mut().chunks.is_empty(),
            "the second player's packets are compressed again"
        );
    }

    /// What `players` players at the origin get from one chunk sending after a block of the
    /// origin chunk changed; with `preencode`, the packets were encoded ahead before the change.
    /// Also the packets encoded ahead and the cache after the sending.
    #[allow(clippy::type_complexity, reason = "test helper")]
    fn send_after_change(
        players: usize,
        preencode: bool,
    ) -> (
        Vec<Vec<Vec<u8>>>,
        Vec<(ChunkPos, Arc<SharedPacket>)>,
        std::collections::HashMap<ChunkPos, Arc<SharedPacket>>,
    ) {
        let compute =
            Compute::new(Arc::new(ComputePool::new(2).expect("pool"))).with_phase_threads(4);
        let mut chunks = crate::anti_xray::tests::flat_chunks();
        let block_entities = hybrid_game::level::BlockEntities::default();
        let mut packets = ChunkPackets::default();
        let sinks: Vec<Recorder> = (0..players).map(|_| Recorder::default()).collect();
        let mut views: Vec<PlayerChunks> = sinks
            .iter()
            .map(|sink| {
                let mut player = PlayerChunks::new(false);
                player.update_view(ChunkPos::new(0, 0), 2, sink);
                player
            })
            .collect();
        let mut ahead = Vec::new();
        if preencode {
            assert!(
                chunks
                    .peek_ready_changes()
                    .is_some_and(|ready| !ready.is_empty()),
                "the chunks became ready"
            );
            packets.preencode(views.iter(), &chunks, &block_entities, &compute);
            ahead = packets.pre.get_mut().wait();
        }
        let stone = hybrid_data::block::BlockId::by_name("minecraft:stone")
            .expect("stone")
            .default_state()
            .0;
        chunks
            .set_block(hybrid_base::BlockPos::new(3, 0, 5), stone)
            .expect("loaded");
        let mut rows: Vec<(&mut PlayerChunks, &dyn PacketSink)> = views
            .iter_mut()
            .zip(&sinks)
            .map(|(player, sink)| (player, sink as &dyn PacketSink))
            .collect();
        packets.send(
            &mut rows,
            &ReadyChanges::default(),
            &chunks,
            &block_entities,
            &compute,
        );
        let cache = packets
            .cache
            .borrow()
            .iter()
            .map(|(pos, packet)| (*pos, Arc::clone(packet)))
            .collect();
        let streams = sinks
            .into_iter()
            .map(|sink| sink.0.into_inner().expect("recorder"))
            .collect();
        (streams, ahead, cache)
    }

    /// A block that changes between the encoding ahead and the sending: the players get the
    /// changed chunk, never the packet encoded ahead, and the other packets encoded ahead are
    /// the ones sent, byte for byte what the sending encodes itself.
    #[test]
    fn a_change_after_the_encoding_ahead_never_sends_the_stale_packet() {
        for players in [1, 20] {
            let (expected, _, _) = send_after_change(players, false);
            let (got, ahead, cache) = send_after_change(players, true);
            assert!(expected.iter().all(|stream| stream.len() > 3));
            assert_eq!(got, expected, "{players} players");
            let changed = ChunkPos::new(0, 0);
            assert!(ahead.iter().any(|(pos, _)| *pos == changed));
            assert!(ahead.len() > 1, "{players} players");
            for (pos, packet) in &ahead {
                let sent = Arc::ptr_eq(&cache[pos], packet);
                assert_eq!(sent, *pos != changed, "{players} players, {pos:?}");
            }
        }
    }

    #[test]
    fn parallel_chunk_sending_sends_what_one_thread_sends() {
        let one = streams(&Compute::inline().with_phase_threads(1));
        let pool = ComputePool::new(3).expect("pool");
        let many = streams(&Compute::new(Arc::new(pool)).with_phase_threads(4));
        // Centre, batch start, chunks, batch end: every player got chunks.
        assert!(one.iter().all(|stream| stream.len() > 3));
        assert_eq!(one, many);
    }
}
