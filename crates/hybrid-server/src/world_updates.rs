//! What players see of a world tick's simulation (`ChunkHolder.broadcastChanges`,
//! `ServerLevel.levelEvent`, `ServerLevel.runBlockEvents`): light updates, changed blocks per
//! section, block events and level events. Each packet is encoded once and sent to the players
//! that see it.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "packed section-relative coordinates: the low byte is meant"
)]

use hybrid_data::names;
use std::sync::Arc;

use hybrid_base::hash::{FxHashMap, FxHashSet};
use hybrid_base::{BlockPos, ChunkPos, SectionPos};
use hybrid_data::block::BlockState;
use hybrid_game::entities::Entities;
use hybrid_game::level::{
    EVENT_RANGE, EventKind, Level, LevelOutput, SectionChanges, level_event_packet,
    particles_reach, sound_packet, sound_range,
};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::codec::{write_varint, write_varlong};
use hybrid_protocol::ids::play::clientbound as ids;
use hybrid_protocol::packets::play::clientbound::AddEntityMotion;
use hybrid_protocol::types::LpVec3;
use hybrid_world::chunks::LightChange;

/// Scratch space of the broadcast, kept between ticks.
#[derive(Debug, Default)]
pub(crate) struct WorldUpdates {
    light: Vec<(ChunkPos, LightChange)>,
    per_chunk: FxHashMap<ChunkPos, ChunkUpdates>,
    /// The block changes up to this tick's [`Self::chunk_source_tick`], sent by
    /// [`Self::broadcast`]; later ones wait in the level's output for the next tick.
    ready: Changes,
    /// The states of the [`Self::ready`] positions at [`Self::chunk_source_tick`]: Vanilla's
    /// chunk holders read them there, so a block an entity or block entity changes again
    /// later in the tick goes out with its new state only the next tick. In the order of the
    /// section's positions.
    ready_states: FxHashMap<SectionPos, Vec<BlockState>>,
    /// Light changes of chunks a neighbour's light step may still change, held back until
    /// none can ([`Self::hold_light`]).
    held: FxHashMap<ChunkPos, LightChange>,
}

/// Changed positions per section, each once, in change order.
type Changes = FxHashMap<SectionPos, SectionChanges>;

/// What one chunk sends of a tick (`ChunkHolder.broadcastChanges`).
#[derive(Debug, Default)]
struct ChunkUpdates {
    /// The light update and its [`LightChange::stamp`], for the players the chunk is on the
    /// border of their view.
    light: Option<(Arc<SharedPacket>, u64)>,
    /// The changed blocks per section, each followed by the data of the block entities there.
    blocks: Vec<Arc<SharedPacket>>,
}

impl WorldUpdates {
    /// The light changes of this tick, for the chunk packet cache and the broadcast, and the
    /// block changes this tick's broadcast sends.
    pub(crate) fn light_and_ready(&mut self) -> (&mut Vec<(ChunkPos, LightChange)>, &mut Changes) {
        (&mut self.light, &mut self.ready)
    }

    /// `broadcastChangedChunks` in `ServerChunkCache.tick`: the block changes made so far
    /// (the previous tick's after this point, this tick's packets, scheduled and random ticks)
    /// go out with this tick's [`Self::broadcast`]. Those of block events, the dragon fight,
    /// entities, block entities and players later in the tick go out the next tick.
    pub(crate) fn chunk_source_tick(&mut self, level: &mut Level) {
        let out = level.output();
        out.before_chunks = out.order.len();
        let changed = std::mem::take(&mut out.changed);
        merge_changes(&mut self.ready, changed);
        for (&section, changes) in &self.ready {
            let states = changes.positions().iter().map(|&pos| level.block(pos));
            self.ready_states.insert(section, states.collect());
        }
    }

    /// Sends the light changes collected with [`Self::light_and_ready`] and the level's output,
    /// then clears both; block changes since [`Self::chunk_source_tick`] stay for the next
    /// tick.
    pub(crate) fn broadcast(
        &mut self,
        level: &mut Level,
        global: &crate::global::Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        world: crate::world::WorldId,
    ) {
        let mut output = std::mem::take(level.output());
        let later = std::mem::replace(&mut output.changed, std::mem::take(&mut self.ready));
        self.encode_chunks(level, &mut output);
        // `sendBlockUpdated` after `broadcastChangedChunks`: the block entity's data goes out
        // with its block in the next tick's broadcast.
        output
            .block_entity_updates
            .retain(|&pos| later.get(&pos.section()).is_none_or(|c| !c.contains(pos)));
        let entities = &level.entities;
        let targets = EventTargets::new(entities, &level.values, (global, frame), world);
        let mut done = Sent::default();
        // Vanilla sends events when they happen: those before `broadcastChangedChunks` (the
        // players' packets, scheduled and random ticks) before the chunk holders broadcast the
        // block changes of the tick, the block events and entities' after.
        let before = output.before_chunks.min(output.order.len());
        send_events_in_order(&output, &mut done, (0, before), &targets);
        if !self.per_chunk.is_empty() {
            let changed = ChangedChunks::new(&self.per_chunk);
            let mut near = Vec::new();
            for (_, player) in entities.all_players() {
                let chunks = &player.connection.chunks;
                let Some(view) = chunks.view() else {
                    continue;
                };
                // `ChunkMap.isChunkTracked`.
                let tracked = |pos: ChunkPos| view.contains(pos, true) && !chunks.is_pending(pos);
                for (pos, updates) in changed.near(view, &mut near) {
                    if !tracked(pos) {
                        continue;
                    }
                    // `ChunkMap.isChunkOnTrackedBorder`: the client lights the chunks inside
                    // its view itself. A chunk packet encoded after the light change holds its
                    // light.
                    if let Some((packet, stamp)) = &updates.light
                        && !chunks.has_light(pos, *stamp)
                        && (-1..=1).any(|dz| {
                            (-1..=1).any(|dx| !tracked(ChunkPos::new(pos.x + dx, pos.z + dz)))
                        })
                    {
                        player.connection.sink.send_shared(packet);
                    }
                    for packet in &updates.blocks {
                        player.connection.sink.send_shared(packet);
                    }
                }
            }
            self.per_chunk.clear();
        }
        // `sendBlockUpdated` of block entities: their data to the players tracking the chunk.
        let mut sent = std::collections::HashSet::new();
        for pos in output.block_entity_updates.drain(..) {
            if !sent.insert(pos) {
                continue;
            }
            let Some(packet) = block_entity_data(level, pos) else {
                continue;
            };
            let chunk = pos.chunk();
            for (_, player) in entities.all_players() {
                let chunks = &player.connection.chunks;
                if chunks
                    .view()
                    .is_some_and(|v| v.contains(chunk, true) && !chunks.is_pending(chunk))
                {
                    player.connection.sink.send_shared(&packet);
                }
            }
        }
        send_events_in_order(&output, &mut done, (before, output.order.len()), &targets);
        send_rest_and_clear(&mut output, &mut done, &targets);
        // Hand the emptied buffers back to the level.
        let reuse = level.output();
        if reuse.changed.is_empty()
            && reuse.block_events.is_empty()
            && reuse.level_events.is_empty()
            && reuse.sounds.is_empty()
            && reuse.particles.is_empty()
            && reuse.explosions.is_empty()
            && reuse.global_level_events.is_empty()
        {
            output.changed.clear();
            *reuse = output;
        }
        merge_changes(&mut level.output().changed, later);
        for (_, player) in level.entities.all_players_mut() {
            player.connection.chunks.clear_sent_light();
        }
    }

    /// The level events, particles, explosions and sounds of the players' ticks, which run
    /// after [`Self::broadcast`]: Vanilla sends them when they happen, in the connection tick
    /// (block changes and block events still wait for the next broadcast).
    pub(crate) fn send_events(
        level: &mut Level,
        global: &crate::global::Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        world: crate::world::WorldId,
    ) {
        let out = level.output();
        if out.global_level_events.is_empty()
            && out.level_events.is_empty()
            && out.particles.is_empty()
            && out.explosions.is_empty()
            && out.sounds.is_empty()
            && out.nearby_packets.is_empty()
        {
            return;
        }
        let mut output = LevelOutput {
            global_level_events: std::mem::take(&mut out.global_level_events),
            level_events: std::mem::take(&mut out.level_events),
            particles: std::mem::take(&mut out.particles),
            explosions: std::mem::take(&mut out.explosions),
            sounds: std::mem::take(&mut out.sounds),
            nearby_packets: std::mem::take(&mut out.nearby_packets),
            order: std::mem::take(&mut out.order),
            ..LevelOutput::default()
        };
        out.before_chunks = 0;
        let targets = EventTargets::new(&level.entities, &level.values, (global, frame), world);
        let mut sent = Sent::default();
        // Block events of the connection tick run with the next tick's.
        output.order.retain(|&k| k != EventKind::Block);
        send_events_in_order(&output, &mut sent, (0, output.order.len()), &targets);
        send_rest_and_clear(&mut output, &mut sent, &targets);
    }

    /// Light updates first, then the changed blocks of each section, per chunk, each followed
    /// by the data of its block entities (`ChunkHolder.broadcastBlockEntityIfNeeded`).
    fn encode_chunks(&mut self, level: &Level, output: &mut LevelOutput) {
        self.hold_light(level);
        for (pos, change) in self.light.drain(..) {
            // Kept layers that only came or went change no levels: nothing to send.
            if change.is_empty() {
                continue;
            }
            let Some(chunk) = level.chunks.chunk(pos) else {
                continue;
            };
            let mut body = Vec::with_capacity(1024);
            write_varint(&mut body, ids::LIGHT_UPDATE);
            hybrid_chunk::packet::encode_light_update_filtered(
                &mut body,
                pos.x,
                pos.z,
                chunk.chunk.light(),
                &change.sky,
                &change.block,
            );
            self.per_chunk.entry(pos).or_default().light =
                Some((Arc::new(SharedPacket::new(body)), change.stamp));
        }
        let mut sections: Vec<_> = output.changed.drain().collect();
        let mut states = std::mem::take(&mut self.ready_states);
        if sections.is_empty() {
            return;
        }
        // The states of the current section's changed blocks, by their place in it.
        let mut by_place = Box::new([BlockState::AIR; 4096]);
        // The block entities sent with their blocks.
        let mut inline = FxHashSet::default();
        // By section: a chunk's sections from the bottom up.
        sections.sort_unstable_by_key(|(s, _)| (s.x, s.z, s.y));
        for (section, positions) in sections {
            let chunk = section.chunk();
            if !level.chunks.is_loaded_full(chunk) || positions.is_empty() {
                continue;
            }
            let known = states.remove(&section).unwrap_or_default();
            for (i, &pos) in positions.positions().iter().enumerate() {
                // Positions added after the chunk source tick (masked blocks revealed) send
                // their current state.
                by_place[SectionChanges::place(pos)] =
                    known.get(i).copied().unwrap_or_else(|| level.block(pos));
            }
            let state = |pos: BlockPos| by_place[SectionChanges::place(pos)];
            let order = vanilla_order(section, positions.positions());
            let blocks = &mut self.per_chunk.entry(chunk).or_default().blocks;
            blocks.push(if let [pos] = order[..] {
                block_update(pos, state(pos).0)
            } else {
                section_blocks_update(section, &order, |pos| state(pos).0)
            });
            for &pos in &order {
                if state(pos).block().info().block_entity != u16::MAX
                    && let Some(packet) = block_entity_data(level, pos)
                {
                    blocks.push(packet);
                    inline.insert(pos);
                }
            }
        }
        if !inline.is_empty() {
            output
                .block_entity_updates
                .retain(|pos| !inline.contains(pos));
        }
    }
}

impl WorldUpdates {
    /// `fast-view-fill` sends a chunk once it is full, before the chunks around it are lit,
    /// and each of their light steps then changes its light. Its light changes wait until no
    /// neighbour's light step is still to come ([`Chunks::neighbours_lit`]) and go out as one
    /// light update; Vanilla sends a chunk only once its neighbours are full and lit, so its
    /// clients get none of these. When to send chunks stays as it is.
    ///
    /// [`Chunks::neighbours_lit`]: hybrid_world::chunks::Chunks::neighbours_lit
    fn hold_light(&mut self, level: &Level) {
        if self.light.is_empty() && self.held.is_empty() {
            return;
        }
        let chunks = &level.chunks;
        let (light, held) = (&mut self.light, &mut self.held);
        light.retain_mut(|(pos, change)| {
            if !chunks.neighbours_lit(*pos) {
                held.entry(*pos).or_default().add(change);
                return false;
            }
            if let Some(earlier) = held.remove(pos) {
                change.add(&earlier);
            }
            true
        });
        held.retain(|&pos, change| {
            if !chunks.is_loaded_full(pos) {
                return false;
            }
            if chunks.neighbours_lit(pos) {
                light.push((pos, *change));
                return false;
            }
            true
        });
    }
}

/// The changed positions of a section in the order Vanilla sends them: the iteration order of
/// the `ShortOpenHashSet` they were added to (`ChunkHolder.blockChanged`, keys
/// `SectionPos.sectionRelativePos`), which follows from the keys and their insertion order.
fn vanilla_order(section: SectionPos, positions: &[BlockPos]) -> Vec<BlockPos> {
    let relative =
        |pos: &BlockPos| (((pos.x & 15) << 8) | ((pos.z & 15) << 4) | (pos.y & 15)) as u16;
    let at = |key: u16| {
        let key = i32::from(key);
        BlockPos::new(
            section.x * 16 + (key >> 8 & 15),
            section.y * 16 + (key & 15),
            section.z * 16 + (key >> 4 & 15),
        )
    };
    // `HashCommon.mix`.
    let mix = |key: u16| {
        let h = u32::from(key).wrapping_mul(0x9E37_79B9);
        (h ^ (h >> 16)) as usize
    };
    // `HashCommon.arraySize(expected, 0.75)`.
    let array_size = |expected: usize| (expected * 4).div_ceil(3).next_power_of_two().max(2);
    let insert = |table: &mut [u16], key: u16| {
        let mask = table.len() - 1;
        let mut at = mix(key) & mask;
        while table[at] != 0 {
            at = (at + 1) & mask;
        }
        table[at] = key;
    };
    // Key 0 is fastutil's null key, kept apart and iterated first.
    let mut zero = None;
    let mut table = vec![0u16; array_size(16)];
    let mut size = 0;
    for pos in positions {
        let key = relative(pos);
        if key == 0 {
            zero = Some(*pos);
            size += 1;
            continue;
        }
        insert(&mut table, key);
        size += 1;
        // `maxFill`: three quarters of the table; then it grows, moving the keys from the top.
        if size > table.len() * 3 / 4 {
            let mut grown = vec![0u16; array_size(size + 1)];
            for &key in table.iter().rev().filter(|&&key| key != 0) {
                insert(&mut grown, key);
            }
            table = grown;
        }
    }
    zero.into_iter()
        .chain(
            table
                .iter()
                .rev()
                .filter(|&&key| key != 0)
                .map(|&key| at(key)),
        )
        .collect()
}

/// `block_entity_data` of the block entity at `pos` (`BlockEntity.getUpdatePacket`): none for
/// a block entity without client data (a command block); the packet needs a compound, the
/// client disconnects on anything else.
fn block_entity_data(level: &Level, pos: BlockPos) -> Option<Arc<SharedPacket>> {
    hybrid_game::level::block_entity_update_packet(level, pos)
        .map(|packet| SharedPacket::of(&packet))
}

/// Adds the changed positions of `from` to `into`, each position once per section.
fn merge_changes(into: &mut Changes, from: Changes) {
    if into.is_empty() {
        *into = from;
        return;
    }
    for (section, positions) in from {
        let list = into.entry(section).or_default();
        for &pos in positions.positions() {
            list.insert(pos);
        }
    }
}

/// Sends `packet` to the players within [`EVENT_RANGE`] of `pos`, except `except`.
fn send_near(
    entities: &Entities,
    pos: BlockPos,
    except: Option<hybrid_world::entity::EntityId>,
    packet: &Arc<SharedPacket>,
) {
    let at = (f64::from(pos.x), f64::from(pos.y), f64::from(pos.z));
    send_within(entities, at, EVENT_RANGE, except, packet);
}

/// `ServerLevel.globalLevelEvent`: with `global_sound_events` every player of the server hears
/// it, players of this world from at most 32 blocks away in its direction, the others at their
/// own position; without, it is an ordinary level event.
fn global_level_event(
    entities: &Entities,
    global: &crate::global::Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
    world: crate::world::WorldId,
    global_sounds: bool,
    (event, pos, data): (i32, BlockPos, i32),
) {
    if !global_sounds {
        let packet = level_event(event, pos, data);
        send_near(entities, pos, None, &packet);
        return;
    }
    let center = hybrid_base::Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
    );
    for (id, player) in entities.all_players() {
        let Some(p) = entities.store.get(id).map(|e| e.pos()) else {
            continue;
        };
        let at = if p.distance_to_sqr(center) < 32.0 * 32.0 {
            center
        } else {
            p + (center - p).normalize() * 32.0
        };
        let at = BlockPos::containing(at.x, at.y, at.z);
        player
            .connection
            .sink
            .send_shared(&Arc::new(level_event_packet(event, at, data, true)));
    }
    for index in global.world.dimensions.worlds().map(|w| w.0) {
        let other = crate::world::WorldId(index);
        if other == world {
            continue;
        }
        frame.run_in_world(other, move |w| {
            let entities = w.entities();
            for (id, player) in entities.all_players() {
                if let Some(p) = entities.store.get(id).map(|e| e.pos()) {
                    let at = BlockPos::containing(p.x, p.y, p.z);
                    player
                        .connection
                        .sink
                        .send_shared(&Arc::new(level_event_packet(event, at, data, true)));
                }
            }
        });
    }
}

/// `ServerLevel.sendParticles`: to the players whose block centre is closer than 32 blocks
/// (512 when the packet overrides the client's limiter).
fn send_particles(entities: &Entities, particles: &hybrid_game::level::LevelParticles) {
    let packet = SharedPacket::of(particles);
    for (id, player) in entities.all_players() {
        if entities
            .store
            .get(id)
            .is_some_and(|e| particles_reach(e.pos(), particles))
        {
            player.connection.sink.send_shared(&packet);
        }
    }
}

/// `PlayerList.broadcast(except, x, y, z, range, dimension, packet)`.
fn send_within(
    entities: &Entities,
    (x, y, z): (f64, f64, f64),
    range: f64,
    except: Option<hybrid_world::entity::EntityId>,
    packet: &Arc<SharedPacket>,
) {
    for (id, player) in entities.all_players() {
        if Some(id) != except
            && let Some(entity) = entities.store.get(id)
            && hybrid_game::level::live_within(entity.pos(), (x, y, z), range)
        {
            player.connection.sink.send_shared(packet);
        }
    }
}

/// `SectionPos.asLong`.
fn section_pos_long(pos: SectionPos) -> i64 {
    ((i64::from(pos.x) & 0x3F_FFFF) << 42)
        | ((i64::from(pos.z) & 0x3F_FFFF) << 20)
        | (i64::from(pos.y) & 0xF_FFFF)
}

/// `block_update`.
fn block_update(pos: BlockPos, state: u16) -> Arc<SharedPacket> {
    let mut body = Vec::with_capacity(16);
    write_varint(&mut body, ids::BLOCK_UPDATE);
    body.extend_from_slice(&pos.as_long().to_be_bytes());
    write_varint(&mut body, i32::from(state));
    Arc::new(SharedPacket::new(body))
}

/// `section_blocks_update`.
fn section_blocks_update(
    section: SectionPos,
    positions: &[BlockPos],
    state: impl Fn(BlockPos) -> u16,
) -> Arc<SharedPacket> {
    let mut body = Vec::with_capacity(16 + positions.len() * 4);
    write_varint(&mut body, ids::SECTION_BLOCKS_UPDATE);
    body.extend_from_slice(&section_pos_long(section).to_be_bytes());
    write_varint(
        &mut body,
        i32::try_from(positions.len()).unwrap_or(i32::MAX),
    );
    for &pos in positions {
        // `SectionPos.sectionRelativePos`.
        let relative = ((pos.x & 15) << 8) | ((pos.z & 15) << 4) | (pos.y & 15);
        write_varlong(
            &mut body,
            (i64::from(state(pos)) << 12) | i64::from(relative),
        );
    }
    Arc::new(SharedPacket::new(body))
}

/// `block_event`: the block's registry id.
fn block_event(pos: BlockPos, block: u16, a: i32, b: i32) -> Arc<SharedPacket> {
    let mut body = Vec::with_capacity(16);
    write_varint(&mut body, ids::BLOCK_EVENT);
    body.extend_from_slice(&pos.as_long().to_be_bytes());
    body.push(a as u8);
    body.push(b as u8);
    write_varint(&mut body, i32::from(block));
    Arc::new(SharedPacket::new(body))
}

/// `ServerLevel.explode`: `add_entity_motion` to each player that controls something the
/// explosion pushed (`ServerExplosion.hurtEntities`, sent while the explosion runs), then the
/// explosion packet to every player within 64 blocks of the centre.
fn send_explosion(entities: &Entities, explosion: &hybrid_game::level::ExplosionEvent) {
    for &(controller, pushed, k) in &explosion.hit_players {
        let Some(player) = entities.all_players().find(|(id, _)| *id == controller) else {
            continue;
        };
        let Some(entity) = entities.store.get(pushed) else {
            continue;
        };
        player
            .1
            .connection
            .sink
            .send_shared(&SharedPacket::of(&AddEntityMotion {
                entity_id: entity.network_id().0,
                impulse: LpVec3(hybrid_protocol::types::Vec3 {
                    x: k.x,
                    y: k.y,
                    z: k.z,
                }),
            }));
    }
    let center = explosion.center;
    let packet = explode_packet(explosion);
    for (id, player) in entities.all_players() {
        let Some(entity) = entities.store.get(id) else {
            continue;
        };
        if entity.pos().distance_to_sqr(center) >= 4096.0 {
            continue;
        }
        player.connection.sink.send_shared(&packet);
    }
}

/// `explode` (`ClientboundExplodePacket`) with Vanilla's default particles and sound.
fn explode_packet(explosion: &hybrid_game::level::ExplosionEvent) -> Arc<SharedPacket> {
    use hybrid_data::registry::{PARTICLE_TYPE, SOUND_EVENT};
    let particle = |name: &str| i32::from(PARTICLE_TYPE.id(name).unwrap_or(0));
    let mut body = Vec::with_capacity(96);
    write_varint(&mut body, ids::EXPLODE);
    for v in [explosion.center.x, explosion.center.y, explosion.center.z] {
        body.extend_from_slice(&v.to_be_bytes());
    }
    body.extend_from_slice(&explosion.radius.to_be_bytes());
    body.extend_from_slice(&explosion.block_count.to_be_bytes());
    if let Some(look) = &explosion.look {
        // An enchantment's `explode`: its particles and sound.
        let main = if explosion.small {
            &look.small
        } else {
            &look.large
        };
        // Optional particle and optional sound: both present.
        body.push(1);
        write_varint(&mut body, main.kind);
        body.extend_from_slice(&main.options);
        body.push(1);
        if let Some(id) = SOUND_EVENT.id(&look.sound) {
            write_varint(&mut body, i32::from(id) + 1);
        } else {
            // A direct `SoundEvent` without a fixed range.
            write_varint(&mut body, 0);
            write_varint(&mut body, i32::try_from(look.sound.len()).unwrap_or(0));
            body.extend_from_slice(look.sound.as_bytes());
            body.push(0);
        }
        write_varint(
            &mut body,
            i32::try_from(look.block_particles.len()).unwrap_or(0),
        );
        for (p, scaling, speed, weight) in &look.block_particles {
            write_varint(&mut body, p.kind);
            body.extend_from_slice(&p.options);
            body.extend_from_slice(&scaling.to_be_bytes());
            body.extend_from_slice(&speed.to_be_bytes());
            write_varint(&mut body, *weight);
        }
        return Arc::new(SharedPacket::new(body));
    }
    // `isSmall() ? EXPLOSION : EXPLOSION_EMITTER` (simple particles without options).
    let main = match (explosion.wind_sound.is_some(), explosion.small) {
        (true, true) => names::particle_type::GUST_EMITTER_SMALL,
        (true, false) => names::particle_type::GUST_EMITTER_LARGE,
        (false, true) => names::particle_type::EXPLOSION,
        (false, false) => names::particle_type::EXPLOSION_EMITTER,
    };
    body.push(1);
    write_varint(&mut body, particle(main));
    // `SoundEvents.GENERIC_EXPLODE` (or the wind burst) as a registry holder.
    body.push(1);
    let sound = SOUND_EVENT
        .id(explosion
            .wind_sound
            .unwrap_or(names::sound_event::ENTITY_GENERIC_EXPLODE))
        .unwrap_or(0);
    write_varint(&mut body, i32::from(sound) + 1);
    if explosion.wind_sound.is_some() {
        // Wind charges have no block particles (`WeightedList.of()`).
        write_varint(&mut body, 0);
    } else {
        // `DEFAULT_EXPLOSION_BLOCK_PARTICLES`: poof (0.5, 1.0) and smoke (1.0, 1.0), weight 1.
        write_varint(&mut body, 2);
        for (name, scaling) in [
            (names::particle_type::POOF, 0.5_f32),
            (names::particle_type::SMOKE, 1.0_f32),
        ] {
            write_varint(&mut body, particle(name));
            body.extend_from_slice(&scaling.to_be_bytes());
            body.extend_from_slice(&1.0_f32.to_be_bytes());
            write_varint(&mut body, 1);
        }
    }
    Arc::new(SharedPacket::new(body))
}

/// `level_event` (not global).
fn level_event(event: i32, pos: BlockPos, data: i32) -> Arc<SharedPacket> {
    Arc::new(level_event_packet(event, pos, data, false))
}

/// How far [`send_events_in_order`] got through each kind of event of an output.
#[derive(Debug, Default)]
struct Sent {
    global: usize,
    level: usize,
    particles: usize,
    explosions: usize,
    sounds: usize,
    nearby: usize,
    block: usize,
}

/// Where the events of an output go.
struct EventTargets<'a> {
    entities: &'a Entities,
    global: &'a crate::global::Global,
    frame: &'a std::sync::Arc<crate::frame::Frame>,
    world: crate::world::WorldId,
    /// `globalSoundEvents`.
    global_sounds: bool,
}

impl<'a> EventTargets<'a> {
    fn new(
        entities: &'a Entities,
        values: &hybrid_game::level::WorldValues,
        (global, frame): (
            &'a crate::global::Global,
            &'a std::sync::Arc<crate::frame::Frame>,
        ),
        world: crate::world::WorldId,
    ) -> Self {
        let global_sounds = values
            .rules
            .bool(hybrid_game::survival::Rule::GLOBAL_SOUND_EVENTS);
        EventTargets {
            entities,
            global,
            frame,
            world,
            global_sounds,
        }
    }
}

/// Sends the events `output.order[from..to]` names, each the next of its kind: Vanilla sends
/// them as they happen (level events, particles, explosions, sounds, entity packets and the
/// block events that ran).
/// The chunks with block or light updates of a broadcast, in the map's order, in cells of
/// [`ChangedChunks::CELL`] chunks, so each player looks only at those near its view.
struct ChangedChunks<'a> {
    list: Vec<(ChunkPos, &'a ChunkUpdates)>,
    cells: FxHashMap<(i32, i32), Vec<usize>>,
}

impl<'a> ChangedChunks<'a> {
    /// Cells of 16 × 16 chunks (`pos >> 4`).
    const CELL: u32 = 4;

    fn new(per_chunk: &'a FxHashMap<ChunkPos, ChunkUpdates>) -> Self {
        let list: Vec<(ChunkPos, &ChunkUpdates)> = per_chunk.iter().map(|(&p, u)| (p, u)).collect();
        let mut cells: FxHashMap<(i32, i32), Vec<usize>> = FxHashMap::default();
        for (i, (pos, _)) in list.iter().enumerate() {
            cells
                .entry((pos.x >> Self::CELL, pos.z >> Self::CELL))
                .or_default()
                .push(i);
        }
        Self { list, cells }
    }

    /// The changed chunks [`ChunkView::contains`] (with neighbours) may accept, in the map's
    /// order: those in the cells overlapping the view's square grown by the neighbour buffer.
    fn near<'s>(
        &'s self,
        view: hybrid_game::player::ChunkView,
        near: &'s mut Vec<usize>,
    ) -> impl Iterator<Item = (ChunkPos, &'a ChunkUpdates)> + 's {
        near.clear();
        let reach = view.view_distance.max(0).saturating_add(2);
        let cell = |v: i32, d: i32| v.saturating_add(d) >> Self::CELL;
        for x in cell(view.center.x, -reach)..=cell(view.center.x, reach) {
            for z in cell(view.center.z, -reach)..=cell(view.center.z, reach) {
                if let Some(found) = self.cells.get(&(x, z)) {
                    near.extend_from_slice(found);
                }
            }
        }
        near.sort_unstable();
        near.iter().filter_map(|&i| self.list.get(i).copied())
    }
}

fn send_events_in_order(
    output: &LevelOutput,
    sent: &mut Sent,
    (from, to): (usize, usize),
    targets: &EventTargets<'_>,
) {
    for &kind in output.order.get(from..to).unwrap_or(&[]) {
        send_event(output, sent, kind, targets);
    }
}

/// Sends the next event of `kind`, if there is one.
fn send_event(output: &LevelOutput, sent: &mut Sent, kind: EventKind, targets: &EventTargets<'_>) {
    let entities = targets.entities;
    match kind {
        EventKind::Global => {
            if let Some(&event) = output.global_level_events.get(sent.global) {
                sent.global += 1;
                global_level_event(
                    entities,
                    targets.global,
                    targets.frame,
                    targets.world,
                    targets.global_sounds,
                    event,
                );
            }
        }
        EventKind::Level => {
            if let Some(event) = output.level_events.get(sent.level) {
                sent.level += 1;
                let packet = level_event(event.event, event.pos, event.data);
                send_near(entities, event.pos, event.source, &packet);
            }
        }
        EventKind::Particles => {
            if let Some(particles) = output.particles.get(sent.particles) {
                sent.particles += 1;
                send_particles(entities, particles);
            }
        }
        EventKind::Explosion => {
            if let Some(explosion) = output.explosions.get(sent.explosions) {
                sent.explosions += 1;
                send_explosion(entities, explosion);
            }
        }
        EventKind::Sound => {
            if let Some(sound) = output.sounds.get(sent.sounds) {
                sent.sounds += 1;
                let packet = sound_packet(sound);
                send_within(
                    entities,
                    (sound.x, sound.y, sound.z),
                    sound_range(sound.volume),
                    sound.except,
                    &packet,
                );
            }
        }
        EventKind::Nearby => {
            if let Some((pos, range, packet, except)) = output.nearby_packets.get(sent.nearby) {
                sent.nearby += 1;
                send_within(entities, (pos.x, pos.y, pos.z), *range, *except, packet);
            }
        }
        EventKind::Block => {
            if let Some(event) = output.block_events.get(sent.block) {
                sent.block += 1;
                let packet = block_event(event.pos, event.block.0, event.a, event.b);
                send_near(entities, event.pos, None, &packet);
            }
        }
    }
}

/// Sends the events no entry of `output.order` named, kind by kind, then empties the
/// output's events (keeping their buffers).
fn send_rest_and_clear(output: &mut LevelOutput, sent: &mut Sent, targets: &EventTargets<'_>) {
    let rest = [
        (
            EventKind::Global,
            output.global_level_events.len(),
            sent.global,
        ),
        (EventKind::Level, output.level_events.len(), sent.level),
        (EventKind::Particles, output.particles.len(), sent.particles),
        (EventKind::Block, output.block_events.len(), sent.block),
        (
            EventKind::Explosion,
            output.explosions.len(),
            sent.explosions,
        ),
        (EventKind::Sound, output.sounds.len(), sent.sounds),
        (EventKind::Nearby, output.nearby_packets.len(), sent.nearby),
    ];
    for (kind, len, done) in rest {
        for _ in done..len {
            send_event(output, sent, kind, targets);
        }
    }
    output.global_level_events.clear();
    output.level_events.clear();
    output.particles.clear();
    output.block_events.clear();
    output.explosions.clear();
    output.sounds.clear();
    output.nearby_packets.clear();
    output.order.clear();
    output.before_chunks = 0;
}
