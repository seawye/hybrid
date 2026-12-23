//! `hybrid.blocks` for plugins: block states by their run-scoped numeric ids, boxes
//! of states, block entities, biomes and light.

use hybrid_abi::blocks::{
    BellState, Light, ReadKey, block_limits, destroy_flag, set_mode, signal_kind, support_type,
    tick_kind,
};
use hybrid_abi::{
    Aabb, BlockBox, BlockPos, BlockState, DataValue, ItemStack as Handle, Key, Str, Uuid, Value,
    Vec3, WorldHandle, block_state, status,
};
use hybrid_base::Direction;
use hybrid_data::names;
use hybrid_game::level::update;
use hybrid_nbt::Tag;
use hybrid_plugin_host::SetMode;
use hybrid_plugin_host::api::{BlocksGlobal, BlocksRead, BlocksWrite, Caller, Error, Result, keys};

use super::{
    LevelView, LevelWrite, PluginWorld, ReadWorld, Services, biomes_light, block_data, block_spawn,
    parse_state, state_text,
};

/// A block state id from a plugin, if it is one.
pub(super) fn plugin_state(state: u32) -> Option<hybrid_data::block::BlockState> {
    let state = hybrid_data::block::BlockState(u16::try_from(state).ok()?);
    state.is_valid().then_some(state)
}

/// The `setBlock` flags of a plugin's block change. Without physics they are Paper API
/// semantics of `Block.setType(type, false)`: clients see the change, but neither the
/// neighbours (no neighbour or shape updates, so no observers) nor the new block itself
/// (no `onPlace`) react to it.
pub(super) fn set_flags(mode: SetMode) -> u32 {
    match mode {
        SetMode::Update => update::ALL,
        SetMode::NoPhysics => update::CLIENTS | update::KNOWN_SHAPE | update::SKIP_ON_PLACE,
    }
}

/// A state id a plugin passes, checked.
fn state(state: BlockState) -> Result<hybrid_data::block::BlockState> {
    plugin_state(state).ok_or_else(|| Error::invalid("unknown block state id"))
}

/// The `setBlock` flags of a plugin's [`set_mode`]: a mode, optionally with
/// [`set_mode::SKIP_BLOCK_ENTITY_DROPS`] and [`set_mode::LOAD_EDGE_CHUNKS`] (which `set`
/// handles); unknown modes and bits are invalid.
pub(super) fn mode_flags(mode: u32) -> Result<u32> {
    if mode & set_mode::VANILLA_FLAGS != 0 {
        let (low, flags) = (mode & 0xffff, mode >> 16);
        // The bits up to `UPDATE_SKIP_ON_PLACE` are Vanilla's.
        let known = (update::SKIP_ON_PLACE << 1) - 1;
        if low & !(set_mode::VANILLA_FLAGS | set_mode::LOAD_EDGE_CHUNKS) != 0 || flags & !known != 0
        {
            return Err(Error::invalid("unknown update flags"));
        }
        return Ok(flags);
    }
    let skip = mode & set_mode::SKIP_BLOCK_ENTITY_DROPS != 0;
    let flags = match mode & !(set_mode::SKIP_BLOCK_ENTITY_DROPS | set_mode::LOAD_EDGE_CHUNKS) {
        set_mode::UPDATE => set_flags(SetMode::Update),
        set_mode::NO_PHYSICS => set_flags(SetMode::NoPhysics),
        _ => return Err(Error::invalid("unknown set mode")),
    };
    Ok(if skip {
        flags | update::SKIP_BLOCK_ENTITY_SIDEEFFECTS
    } else {
        flags
    })
}

/// [`set_mode::LOAD_EDGE_CHUNKS`]: loads the chunks beside `pos` that a block physics
/// handler may read (as `chunks.load` would each that is not loaded); one that cannot load is
/// left out.
fn load_edge_chunks(level: &mut hybrid_game::level::Level, pos: hybrid_base::BlockPos) {
    let edge = |c: i32| match c & 15 {
        0 | 1 => -1,
        14 | 15 => 1,
        _ => 0,
    };
    let corner = |c: i32| matches!(c & 15, 0 | 15);
    let (dx, dz) = (edge(pos.x), edge(pos.z));
    let chunk = pos.chunk();
    let mut load = |dx: i32, dz: i32| {
        let at = hybrid_base::ChunkPos::new(chunk.x + dx, chunk.z + dz);
        if level.chunks.visibility(at) == hybrid_world::chunks::Visibility::Hidden
            && super::chunks::valid_chunk(at.x, at.z).is_ok()
        {
            level.load_chunk_for_plugin(at);
        }
    };
    if dx != 0 {
        load(dx, 0);
    }
    if dz != 0 {
        load(0, dz);
    }
    if dx != 0 && dz != 0 && corner(pos.x) && corner(pos.z) {
        load(dx, dz);
    }
}

/// A box a plugin passes as the host's type, with its volume: ordered and at most
/// [`block_limits::MAX_BOX_VOLUME`] blocks.
fn checked_box(area: BlockBox) -> Result<(hybrid_plugin_host::BlockBox, usize)> {
    let (min, max) = (area.min, area.max);
    let size = |lo: i32, hi: i32| (hi >= lo).then(|| u64::from(hi.abs_diff(lo)) + 1);
    let volume = size(min.x, max.x)
        .zip(size(min.y, max.y))
        .zip(size(min.z, max.z))
        .map(|((x, y), z)| x * y * z)
        .filter(|&v| v <= u64::from(block_limits::MAX_BOX_VOLUME))
        .and_then(|v| usize::try_from(v).ok())
        .ok_or_else(|| Error::invalid("the box is not ordered or too large"))?;
    let area = hybrid_plugin_host::BlockBox {
        min: [min.x, min.y, min.z],
        max: [max.x, max.y, max.z],
    };
    Ok((area, volume))
}

fn not_loaded() -> Error {
    Error::new(status::NOT_LOADED, "the chunk is not loaded")
}

/// A plugin's SNBT compound (empty text: an empty compound).
fn snbt(text: &str) -> Result<hybrid_nbt::Compound> {
    super::items::snbt_compound(text)
}

impl BlocksGlobal for Services {
    fn parse_state(&self, _caller: &Caller<'_>, text: &str) -> Result<BlockState> {
        parse_state(text)
            .map(|s| u32::from(s.0))
            .ok_or_else(|| Error::invalid(format!("unknown block state {text}")))
    }

    fn state_text(&self, _caller: &Caller<'_>, state: BlockState) -> Result<String> {
        self::state(state).map(state_text)
    }

    fn state_type(&self, _caller: &Caller<'_>, state: BlockState) -> Result<Key> {
        keys::intern(self::state(state)?.block().name())
    }

    fn face_sturdy(
        &self,
        _caller: &Caller<'_>,
        state: BlockState,
        face: u32,
        support: u32,
    ) -> Result<bool> {
        use hybrid_block::{SupportType, is_face_sturdy};
        let support = match support {
            support_type::FULL => SupportType::Full,
            support_type::CENTER => SupportType::Center,
            support_type::RIGID => SupportType::Rigid,
            _ => return Err(Error::invalid("unknown support type")),
        };
        Ok(is_face_sturdy(
            self::state(state)?,
            self::face(face)?,
            support,
        ))
    }

    fn state_shape(
        &self,
        _caller: &Caller<'_>,
        state: BlockState,
        pos: BlockPos,
        out: &mut dyn FnMut(&Aabb),
    ) -> Result<()> {
        let state = self::state(state)?;
        let offset = hybrid_game::mob::collision_offset(state, pos.x, pos.z);
        shape_out(state.collision_shape(), offset, out);
        Ok(())
    }

    fn state_outline(
        &self,
        _caller: &Caller<'_>,
        state: BlockState,
        pos: BlockPos,
        out: &mut dyn FnMut(&Aabb),
    ) -> Result<()> {
        let state = self::state(state)?;
        let offset = hybrid_game::mob::shape_offset(
            state,
            hybrid_data::block::flags::OUTLINE_OFFSET,
            pos.x,
            pos.z,
        );
        shape_out(state.outline_shape(), offset, out);
        Ok(())
    }
}

/// The boxes of a block-local shape moved by `(dx, dz)` into `out`.
fn shape_out(shape: &[[f64; 6]], (dx, dz): (f64, f64), out: &mut dyn FnMut(&Aabb)) {
    for b in shape {
        out(&Aabb {
            min: Vec3 {
                x: b[0] + dx,
                y: b[1],
                z: b[2] + dz,
            },
            max: Vec3 {
                x: b[3] + dx,
                y: b[4],
                z: b[5] + dz,
            },
        });
    }
}

fn get(w: &impl ReadWorld, pos: BlockPos) -> Result<BlockState> {
    w.level()?
        .loaded_block(hybrid_base::BlockPos::new(pos.x, pos.y, pos.z))
        .map(|s| u32::from(s.0))
        .ok_or_else(not_loaded)
}

fn get_box(w: &impl ReadWorld, area: BlockBox, out: &mut [BlockState]) -> Result<()> {
    let (area, volume) = checked_box(area)?;
    let out = out
        .get_mut(..volume)
        .ok_or_else(|| Error::invalid("the output has less room than the box's volume"))?;
    let level = w.level()?;
    if section_box(level, &area, out) {
        return Ok(());
    }
    for ([x, y, z], slot) in area.positions().zip(out) {
        *slot = level
            .loaded_block(hybrid_base::BlockPos::new(x, y, z))
            .map_or(block_state::NONE, |s| u32::from(s.0));
    }
    Ok(())
}

/// [`get_box`] of a box that is exactly one section inside the build height, with one chunk
/// lookup: the same states (none outside accessible chunks) and the same reads' effects as
/// one [`hybrid_game::level::Level::loaded_block`] per position. `false` for any other box.
fn section_box(
    level: &hybrid_game::level::Level,
    area: &hybrid_plugin_host::BlockBox,
    out: &mut [BlockState],
) -> bool {
    let [x, y, z] = area.min;
    let end = |a: i32| a.checked_add(15);
    if (x | y | z) & 15 != 0
        || [end(x), end(y), end(z)] != area.max.map(Some)
        || !level.in_height(y)
        || !level.in_height(y + 15)
        || out.len() != 4096
    {
        return false;
    }
    let chunk = hybrid_base::ChunkPos::new(x >> 4, z >> 4);
    let mut states = [0u16; 4096];
    if level.chunks.accessible_section(chunk, y >> 4, &mut states) {
        for (slot, state) in out.iter_mut().zip(states) {
            *slot = u32::from(state);
        }
    } else {
        out.fill(block_state::NONE);
    }
    true
}

/// The world's read key ([`hybrid_world::chunks::ChunkView::read_key`]).
fn read_key(w: &impl ReadWorld) -> Result<ReadKey> {
    let (table, epoch) = w.level()?.chunks.view().read_key();
    Ok(ReadKey { table, epoch })
}

fn entity_nbt(w: &impl ReadWorld, pos: BlockPos) -> Result<String> {
    let nbt = block_spawn::block_entity_nbt(w, [pos.x, pos.y, pos.z])?;
    Ok(hybrid_nbt::snbt::to_string(&Tag::Compound(nbt)))
}

fn biome(w: &impl ReadWorld, pos: BlockPos) -> Result<Key> {
    keys::intern(&biomes_light::biome(w, [pos.x, pos.y, pos.z])?)
}

fn light(w: &impl ReadWorld, pos: BlockPos) -> Result<Light> {
    let (sky, block) = biomes_light::light(w, [pos.x, pos.y, pos.z])?;
    Ok(Light { sky, block })
}

/// The item stacks plugins hold, as a world sees them.
pub trait HeldStacks {
    fn stacks(&self) -> &super::items::Stacks;
}

impl HeldStacks for PluginWorld<'_> {
    fn stacks(&self) -> &super::items::Stacks {
        &self.1.plugin().item_stacks
    }
}

impl HeldStacks for LevelView<'_> {
    fn stacks(&self) -> &super::items::Stacks {
        self.stacks
    }
}

/// A face a plugin passes ([`hybrid_abi::face`]).
fn face(face: u32) -> Result<Direction> {
    usize::try_from(face)
        .ok()
        .and_then(|i| Direction::ALL.get(i).copied())
        .ok_or_else(|| Error::invalid("unknown face"))
}

/// The entity a plugin names as the breaker (nil: none).
fn breaker(w: &impl ReadWorld, uuid: Uuid) -> Result<Option<hybrid_world::entity::EntityId>> {
    if uuid.is_nil() {
        return Ok(None);
    }
    w.entities()?
        .store
        .by_uuid(uuid.to_u128())
        .map(Some)
        .ok_or_else(|| Error::not_found("the breaker is not in the world"))
}

fn drops(
    w: &impl ReadWorld,
    stacks: &super::items::Stacks,
    pos: BlockPos,
    tool: Handle,
    by: Uuid,
    out: &mut dyn FnMut(&Handle),
) -> Result<()> {
    let level = w.level()?;
    let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
    let state = level.loaded_block(at).ok_or_else(not_loaded)?;
    let tool = stacks.get(tool)?;
    // A breaker of another world (as on Paper): the loot knows that there is one.
    let by = (breaker(w, by).unwrap_or_default(), !by.is_nil());
    let data = crate::game_data_of(w)
        .ok_or_else(|| Error::new(status::WRONG_PHASE, "the game data is not loaded yet"))?;
    // `RandomSource.create()`: a random of its own (a read changes no level random).
    let seed = hybrid_platform::time::wall()
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .map_or(0, |d| {
            i64::from(d.subsec_nanos()) ^ d.as_secs().cast_signed()
        });
    let mut random = hybrid_base::random::LegacyRandom::new(seed);
    let mut loot = Vec::new();
    hybrid_game::block::block_loot(level, at, state, &tool, by, &data, &mut random, &mut loot);
    for stack in loot.into_iter().filter(|s| !s.is_empty()) {
        out(&stacks.insert(stack)?);
    }
    Ok(())
}

fn signal(w: &impl ReadWorld, pos: BlockPos, face: u32, kind: u32) -> Result<u32> {
    let level = w.level()?;
    let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
    if level.loaded_block(at).is_none() {
        return Err(not_loaded());
    }
    let power = match kind {
        signal_kind::DIRECT_TO => level.direct_signal_to(at),
        signal_kind::NEIGHBOR => level.best_neighbor_signal(at),
        signal_kind::SIGNAL => level.signal(at, self::face(face)?),
        signal_kind::DIRECT => level.direct_signal(at, self::face(face)?),
        _ => return Err(Error::invalid("unknown signal kind")),
    };
    Ok(u32::try_from(power.clamp(0, 15)).unwrap_or(0))
}

fn can_survive(w: &impl ReadWorld, pos: BlockPos, state: BlockState) -> Result<bool> {
    let state = self::state(state)?;
    let level = w.level()?;
    let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
    if level.loaded_block(at).is_none() {
        return Err(not_loaded());
    }
    Ok(level.can_survive(state, at))
}

/// The state of the bell at `pos` (`BellBlockEntity`).
fn bell(w: &impl ReadWorld, pos: BlockPos) -> Result<BellState> {
    let level = w.level()?;
    let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
    if level.loaded_block(at).is_none() {
        return Err(not_loaded());
    }
    match level.block_entity(at) {
        Some(hybrid_game::level::BlockEntity::Bell(b)) => Ok(BellState {
            shaking: u32::from(b.shaking),
            shaking_ticks: b.ticks,
            resonating: u32::from(b.resonating),
            resonating_ticks: b.resonation_ticks,
        }),
        _ => Err(Error::not_found("the block is no bell")),
    }
}

/// The block facts of the game rules' tags (`#causes_suffocation`): the server's, which a view
/// while the world ticks does not reach.
trait Facts {
    fn facts(&self) -> Result<&hybrid_game::survival::BlockFacts>;
}

impl Facts for PluginWorld<'_> {
    fn facts(&self) -> Result<&hybrid_game::survival::BlockFacts> {
        Ok(&self.1.parts().world.level.block_facts)
    }
}

impl Facts for LevelView<'_> {
    fn facts(&self) -> Result<&hybrid_game::survival::BlockFacts> {
        Err(Error::wrong_owner())
    }
}

/// `BlockState.isSuffocating` of the block at `pos`.
fn is_suffocating(w: &(impl ReadWorld + Facts), pos: BlockPos) -> Result<bool> {
    let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
    let state = w.level()?.loaded_block(at).ok_or_else(not_loaded)?;
    Ok(w.facts()?.is_suffocating(state))
}

/// `getDestroyProgress` of the block at `pos` for the player `player`: from its data in the
/// level, or as the hook site lends it (the acting player, out of the level during its events).
fn destroy_progress(w: &impl ReadWorld, pos: BlockPos, player: Uuid) -> Result<f32> {
    let level = w.level()?;
    let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
    let state = level.loaded_block(at).ok_or_else(not_loaded)?;
    let id = level
        .entities
        .player_by_uuid(player.to_u128())
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    let gone = || Error::not_found("no such player in this world");
    let entity = level.entities.store.get(id).ok_or_else(gone)?;
    let data =
        crate::game_data_of(w).ok_or_else(|| Error::new(status::WRONG_PHASE, "no game data"))?;
    let (game_mode, survival, inventory, on_ground) = if let Some(p) = level.entities.player(id) {
        (p.game_mode, &p.survival, &p.inventory, None)
    } else {
        let lent = w.lent_attributes(player.to_u128()).ok_or_else(gone)?;
        let inventory = w.lent_inventory(player.to_u128()).ok_or_else(gone)?;
        (lent.game_mode, lent.survival, inventory, lent.on_ground)
    };
    let mut actor =
        hybrid_game::player::player_actor(Some(&*data), &entity, game_mode, survival, inventory, 0);
    actor.on_ground = on_ground.unwrap_or(actor.on_ground);
    // As on Paper the attributes count the equipment of the player's last tick, also when a
    // handler just changed the tool.
    let attribute = |name: &str| -> Result<f32> {
        let (_, value) = super::entity_props::attribute(w, player.to_u128(), name)?;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::as_conversions,
            reason = "Java's `(float)` of the attribute value"
        )]
        Ok(value as f32)
    };
    Ok(hybrid_game::player::progress_with(
        &actor,
        inventory.selected_item(),
        &data,
        state,
        [
            attribute(names::attribute::MINING_EFFICIENCY)?,
            attribute(names::attribute::BLOCK_BREAK_SPEED)?,
            attribute(names::attribute::SUBMERGED_MINING_SPEED)?,
        ],
    ))
}

macro_rules! blocks_read {
    ($ty:ty) => {
        impl BlocksRead for $ty {
            fn get(&self, _world: WorldHandle, pos: BlockPos) -> Result<BlockState> {
                get(self, pos)
            }

            fn get_box(
                &self,
                _world: WorldHandle,
                area: BlockBox,
                out: &mut [BlockState],
            ) -> Result<()> {
                get_box(self, area, out)
            }

            fn read_key(&self, _world: WorldHandle) -> Result<ReadKey> {
                read_key(self)
            }

            fn heights(
                &self,
                _world: WorldHandle,
                chunk_x: i32,
                chunk_z: i32,
                heightmap: u32,
                out: &mut [i32],
            ) -> Result<()> {
                block_data::heights(self, [chunk_x, chunk_z], heightmap, out)
            }

            fn data(
                &self,
                _world: WorldHandle,
                pos: BlockPos,
                key: &str,
                out: &mut dyn FnMut(&DataValue),
            ) -> Result<()> {
                block_data::data(self, pos, key, out)
            }

            fn data_keys(
                &self,
                _world: WorldHandle,
                pos: BlockPos,
                out: &mut dyn FnMut(&Str),
            ) -> Result<()> {
                block_data::data_keys(self, pos, out)
            }

            fn entity_nbt_bytes(&self, _world: WorldHandle, pos: BlockPos) -> Result<Vec<u8>> {
                block_data::entity_nbt_bytes(self, pos)
            }

            fn entity_nbt(&self, _world: WorldHandle, pos: BlockPos) -> Result<String> {
                entity_nbt(self, pos)
            }

            fn biome(&self, _world: WorldHandle, pos: BlockPos) -> Result<Key> {
                biome(self, pos)
            }

            fn light(&self, _world: WorldHandle, pos: BlockPos) -> Result<Light> {
                light(self, pos)
            }

            fn drops(
                &self,
                _world: WorldHandle,
                pos: BlockPos,
                tool: Handle,
                breaker: Uuid,
                out: &mut dyn FnMut(&Handle),
            ) -> Result<()> {
                drops(self, self.stacks(), pos, tool, breaker, out)
            }

            fn signal(
                &self,
                _world: WorldHandle,
                pos: BlockPos,
                face: u32,
                kind: u32,
            ) -> Result<u32> {
                signal(self, pos, face, kind)
            }

            fn bell(&self, _world: WorldHandle, pos: BlockPos) -> Result<BellState> {
                bell(self, pos)
            }

            fn can_survive(
                &self,
                _world: WorldHandle,
                pos: BlockPos,
                state: BlockState,
            ) -> Result<bool> {
                can_survive(self, pos, state)
            }

            fn destroy_progress(
                &self,
                _world: WorldHandle,
                pos: BlockPos,
                player: Uuid,
            ) -> Result<f32> {
                destroy_progress(self, pos, player)
            }

            fn is_suffocating(&self, _world: WorldHandle, pos: BlockPos) -> Result<bool> {
                is_suffocating(self, pos)
            }

            fn prop(&self, _world: WorldHandle, pos: BlockPos, prop: u32) -> Result<Value> {
                super::block_props::get(self, pos, prop)
            }
        }
    };
}

blocks_read!(PluginWorld<'_>);
blocks_read!(LevelView<'_>);

/// The block writes of a world that lends its level writable ([`LevelWrite`]): one
/// implementation for tasks ([`PluginWorld`]) and events whose hook site lends its level
/// ([`LevelView`]); `$own` adds the writes only tasks make.
macro_rules! blocks_write {
    ($ty:ty { $($own:tt)* }) => {
        impl BlocksWrite for $ty {
            fn update_state(&mut self, _world: WorldHandle, pos: BlockPos,
                spec: &hybrid_abi::blocks::BlockUpdate) -> Result<bool> {
                block_data::update_state(self, pos, spec)
            }

            fn set_prop(
                &mut self,
                _world: WorldHandle,
                pos: BlockPos,
                prop: u32,
                value: &Value,
            ) -> Result<()> {
                super::block_props::set(self, pos, prop, value)
            }

            fn act(
                &mut self,
                _world: WorldHandle,
                pos: BlockPos,
                spec: &hybrid_abi::blocks::BlockActionSpec,
            ) -> Result<Value> {
                super::block_acts::act(self, pos, spec)
            }

            fn set(
                &mut self,
                _world: WorldHandle,
                pos: BlockPos,
                state: BlockState,
                mode: u32,
            ) -> Result<bool> {
                let (state, flags) = (self::state(state)?, mode_flags(mode)?);
                let pos = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
                let level = self.level_mut()?;
                let updates = flags & update::NEIGHBORS != 0 || flags & update::KNOWN_SHAPE == 0;
                if mode & set_mode::LOAD_EDGE_CHUNKS != 0 && updates {
                    load_edge_chunks(level, pos);
                }
                if !level.is_loaded(pos) {
                    return Err(not_loaded());
                }
                Ok(level.set_block(pos, state, flags))
            }

            fn set_box(
                &mut self,
                _world: WorldHandle,
                area: BlockBox,
                states: &[BlockState],
                mode: u32,
            ) -> Result<u64> {
                let (area, volume) = checked_box(area)?;
                let flags = mode_flags(mode)?;
                if states.len() != volume {
                    return Err(Error::invalid("the states do not match the box's volume"));
                }
                if states
                    .iter()
                    .any(|&s| s != block_state::NONE && plugin_state(s).is_none())
                {
                    return Err(Error::invalid("unknown block state id"));
                }
                let level = self.level_mut()?;
                let mut changed = 0;
                for ([x, y, z], &state) in area.positions().zip(states) {
                    let pos = hybrid_base::BlockPos::new(x, y, z);
                    if let Some(state) = plugin_state(state)
                        && level.is_loaded(pos)
                        && level.set_block(pos, state, flags)
                    {
                        changed += 1;
                    }
                }
                Ok(changed)
            }

            fn set_data(
                &mut self,
                _world: WorldHandle,
                pos: BlockPos,
                key: &str,
                value: &DataValue,
            ) -> Result<()> {
                block_data::set_data(self, pos, key, value)
            }

            fn remove_data(&mut self, _world: WorldHandle, pos: BlockPos, key: &str) -> Result<()> {
                block_data::remove_data(self, pos, key)
            }

            fn merge_entity_nbt_bytes(
                &mut self,
                _world: WorldHandle,
                pos: BlockPos,
                nbt: &[u8],
            ) -> Result<()> {
                block_data::merge_entity_nbt_bytes(self, pos, nbt)
            }

            fn merge_entity_nbt(&mut self, _world: WorldHandle, pos: BlockPos, text: &str) -> Result<()> {
                let nbt = snbt(text)?;
                Ok(block_spawn::merge_block_entity_nbt(
                    self,
                    [pos.x, pos.y, pos.z],
                    &nbt,
                )?)
            }

            fn destroy(
                &mut self,
                _world: WorldHandle,
                pos: BlockPos,
                tool: Handle,
                breaker: Uuid,
                flags: u32,
            ) -> Result<bool> {
                let known = destroy_flag::DROP_ITEMS
                    | destroy_flag::DROP_XP
                    | destroy_flag::EFFECTS
                    | destroy_flag::CHECK_TOOL;
                if flags & !known != 0 {
                    return Err(Error::invalid("unknown destroy flags"));
                }
                let (tool, breaker) = (self.stacks().get(tool)?, self::breaker(self, breaker)?);
                let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
                let level = self.level_mut()?;
                let Some(state) = level.loaded_block(at) else {
                    return Err(not_loaded());
                };
                let mut drop = flags & destroy_flag::DROP_ITEMS != 0;
                if flags & destroy_flag::CHECK_TOOL != 0
                    && state.has(hybrid_data::block::flags::REQUIRES_CORRECT_TOOL)
                {
                    drop &= level
                        .game_data()
                        .is_some_and(|data| data.tools.is_correct_for_drops(&tool, state));
                }
                Ok(hybrid_game::block::break_naturally(
                    level,
                    at,
                    &tool,
                    breaker,
                    drop,
                    flags & destroy_flag::DROP_XP != 0,
                    flags & destroy_flag::EFFECTS != 0,
                ))
            }

            fn bone_meal(&mut self, _world: WorldHandle, pos: BlockPos, face: u32) -> Result<bool> {
                let (at, face) = (
                    hybrid_base::BlockPos::new(pos.x, pos.y, pos.z),
                    self::face(face)?,
                );
                let level = self.level_mut()?;
                if !level.is_loaded(at) {
                    return Err(not_loaded());
                }
                Ok(hybrid_game::block::bonemeal_apply(level, at, face))
            }

            fn dispense(&mut self, _world: WorldHandle, pos: BlockPos) -> Result<bool> {
                let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
                let level = self.level_mut()?;
                level.loaded_block(at).ok_or_else(not_loaded)?;
                Ok(hybrid_game::block::dispense_from(level, at))
            }

            fn stop_jukebox(&mut self, _world: WorldHandle, pos: BlockPos) -> Result<bool> {
                let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
                let level = self.level_mut()?;
                level.loaded_block(at).ok_or_else(not_loaded)?;
                Ok(hybrid_game::block::stop_playing(level, at))
            }

            fn ring_bell(
                &mut self,
                _world: WorldHandle,
                pos: BlockPos,
                entity: Uuid,
                face: u32,
            ) -> Result<bool> {
                let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
                let entity = breaker(self, entity)?;
                let direction = usize::try_from(face)
                    .ok()
                    .and_then(|i| Direction::ALL.get(i).copied());
                let level = self.level_mut()?;
                if !level.is_loaded(at) {
                    return Err(not_loaded());
                }
                Ok(hybrid_game::block::attempt_to_ring(
                    level, entity, at, direction,
                ))
            }

            fn release_bees(
                &mut self,
                _world: WorldHandle,
                pos: BlockPos,
                out: &mut dyn FnMut(&Uuid),
            ) -> Result<()> {
                let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
                let level = self.level_mut()?;
                if !level.is_loaded(at) {
                    return Err(not_loaded());
                }
                let bees = hybrid_game::block::release_bees_forced(level, at)
                    .ok_or_else(|| Error::not_found("the block is no beehive"))?;
                for id in bees {
                    if let Some(e) = level.entities.store.get(id) {
                        out(&Uuid::from_u128(e.uuid()));
                    }
                }
                Ok(())
            }

            fn tick_block(&mut self, _world: WorldHandle, pos: BlockPos, kind: u32) -> Result<()> {
                let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
                let level = self.level_mut()?;
                if !level.is_loaded(at) {
                    return Err(not_loaded());
                }
                match kind {
                    tick_kind::SCHEDULED => level.block_tick_now(at),
                    tick_kind::RANDOM => level.block_random_tick_now(at),
                    tick_kind::FLUID => level.fluid_tick_now(at),
                    _ => return Err(Error::invalid("unknown tick kind")),
                }
                Ok(())
            }

                    $($own)*
                }
    };
}

blocks_write!(PluginWorld<'_> {
    fn set_biome(&mut self, _world: WorldHandle, area: BlockBox, biome: Key) -> Result<()> {
        let (area, _) = checked_box(area)?;
        Ok(biomes_light::set_biome(self, area, keys::require(biome)?)?)
    }

    fn add_bee(&mut self, _world: WorldHandle, pos: BlockPos, bee: Uuid) -> Result<bool> {
        let at = hybrid_base::BlockPos::new(pos.x, pos.y, pos.z);
        let level = self.0.level();
        if !level.is_loaded(at) {
            return Err(not_loaded());
        }
        let Some(hive) = hybrid_game::block::hive(level, at) else {
            return Err(Error::not_found("the block is no beehive"));
        };
        if hive.is_full() {
            return Ok(false);
        }
        super::goals::with_mob(self, bee.to_u128(), |t| {
            if t.mob_ref().kind != hybrid_game::mob::Kind::Bee {
                return Err(status::INVALID_ARGUMENT);
            }
            hybrid_game::mob::enter_hive(t, at);
            Ok(true)
        })
        .map_err(Error::code)
    }
});

// Biomes (`set_biome` resends chunks) and bees entering a hive (a mob leaves the world) stay
// with tasks.
blocks_write!(LevelView<'_> {});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_state_and_inventory_commit_together() {
        use hybrid_abi::blocks::BlockUpdate;
        use hybrid_data::block::ids;
        let mut level = crate::test_level::flat_level();
        let stacks = super::super::items::Stacks::default();
        let world = WorldHandle {
            index: 0,
            generation: 0,
        };
        let pos = BlockPos { x: 2, y: -59, z: 2 };
        let at = hybrid_base::BlockPos::new(2, -59, 2);
        let before = level.block(at);
        let chest = ids::CHEST.default_state();
        let mut view = LevelView::new(hybrid_game::hooks::HookWorld::NONE, 0, 0, &stacks);
        view.level_mut = Some(&mut level);
        let write = |v: &mut LevelView<'_>, slot: i8, force: u32, identity: u32, mode: u32| {
            let fields = snbt(&format!(r#"{{Items:[{{Slot:{slot}b,id:"minecraft:stone",count:12}}],PublicBukkitValues:{{test:1}}}}"#)).expect("fields");
            let bytes = super::super::items::named_nbt(&fields).expect("nbt");
            let spec = BlockUpdate {
                size: hybrid_abi::size_of::<BlockUpdate>(),
                state: u32::from(chest.0),
                mode,
                force,
                identity,
                nbt: hybrid_abi::Bytes::new(&bytes),
                remove: hybrid_abi::Items::new(&[]),
            };
            v.update_state(world, pos, &spec).expect("update")
        };
        assert!(!write(&mut view, 0, 0, 0, set_mode::UPDATE));
        assert!(!write(&mut view, 27, 1, 0, set_mode::UPDATE));
        assert_eq!(view.level().expect("level").block(at), before);
        assert!(write(&mut view, 0, 1, 0, set_mode::NO_PHYSICS));
        let level = view.level().expect("level");
        let id = level.block_entity_identity(at).expect("identity");
        let saved = level.block_entity_nbt(at).expect("chest");
        assert!(saved.get("PublicBukkitValues").is_some());
        assert!(!write(&mut view, 2, 1, id + 1, set_mode::UPDATE));
        assert!(!write(&mut view, 30, 1, id, set_mode::UPDATE));
        assert_eq!(
            view.level().expect("level").block_entity_nbt(at).as_ref(),
            Some(&saved)
        );
        assert!(write(&mut view, 2, 0, id, set_mode::UPDATE));
        let level = view.level().expect("level");
        assert_eq!(level.block_entity_identity(at), Some(id));
        assert_ne!(level.block_entity_nbt(at).as_ref(), Some(&saved));
    }

    /// Block writes of an event's handlers: `WRONG_OWNER` in a read-only view; applied at once
    /// and counted on the level ([`Level::plugin_writes`]) where the hook site lends its level.
    #[test]
    fn lent_level_takes_block_writes() {
        use hybrid_data::block::BlockId;
        use hybrid_game::hooks::HookWorld;
        let mut level = crate::test_level::flat_level();
        let stacks = super::super::items::Stacks::default();
        let stone = BlockId::by_name("minecraft:stone")
            .expect("block")
            .default_state();
        let world = WorldHandle {
            index: 0,
            generation: 0,
        };
        let pos = BlockPos { x: 2, y: -59, z: 2 };
        let at = hybrid_base::BlockPos::new(2, -59, 2);
        let mut read_only = LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
        let refused = read_only.set(world, pos, u32::from(stone.0), set_mode::UPDATE);
        assert_eq!(refused.map_err(|e| e.code), Err(status::WRONG_OWNER));
        let before = level.plugin_writes();
        let lent = hybrid_game::hooks::LentLevel::of(&mut level);
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.level_mut = Some(&mut *lent.level);
        assert_eq!(
            view.set(world, pos, u32::from(stone.0), set_mode::UPDATE)
                .map_err(|e| e.code),
            Ok(true)
        );
        // The handler reads its own write back.
        assert_eq!(
            view.get(world, pos).map_err(|e| e.code),
            Ok(u32::from(stone.0))
        );
        assert_eq!(level.block(at), stone);
        assert_eq!(level.plugin_writes(), before + 1);
    }

    /// A level lent for chunk plugin data only (block change and fluid flow events): the
    /// chunk's data takes the write at once, uncounted; block writes stay `WRONG_OWNER`.
    #[test]
    fn plugin_data_lending_takes_chunk_data_only() {
        use hybrid_abi::worlds::data_scope;
        use hybrid_data::block::BlockId;
        use hybrid_game::hooks::HookWorld;
        use hybrid_plugin_host::api::{WorldsRead, WorldsWrite};
        let mut level = crate::test_level::flat_level();
        let stacks = super::super::items::Stacks::default();
        let stone = BlockId::by_name("minecraft:stone")
            .expect("block")
            .default_state();
        let world = WorldHandle {
            index: 0,
            generation: 0,
        };
        let mut data = Vec::new();
        let mut marker = hybrid_nbt::Compound::new();
        marker.insert("eco:placed", hybrid_nbt::Tag::Byte(1));
        hybrid_nbt::write::write_named("", &marker, &mut data).expect("nbt");
        let mut read_only = LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
        let refused = read_only.set_plugin_data(world, data_scope::CHUNK, 0, 0, &data);
        assert_eq!(refused.map_err(|e| e.code), Err(status::WRONG_OWNER));
        let before = level.plugin_writes();
        let lent = hybrid_game::hooks::LentLevel::plugin_data(&mut level);
        let mut view = LevelView::new(HookWorld::NONE, 0, 0, &stacks);
        view.level_mut = Some(&mut *lent.level);
        view.writes = lent.writes;
        let pos = BlockPos { x: 2, y: -59, z: 2 };
        let block = view.set(world, pos, u32::from(stone.0), set_mode::UPDATE);
        assert_eq!(block.map_err(|e| e.code), Err(status::WRONG_OWNER));
        assert!(
            view.set_plugin_data(world, data_scope::CHUNK, 0, 0, &data)
                .is_ok()
        );
        assert_eq!(
            view.plugin_data(world, data_scope::CHUNK, 0, 0)
                .map_err(|e| e.code),
            Ok(data.clone())
        );
        // Removing it again (the marker of a block a fluid flows into).
        assert!(
            view.set_plugin_data(world, data_scope::CHUNK, 0, 0, &[])
                .is_ok()
        );
        let world_scope = view.set_plugin_data(world, data_scope::WORLD, 0, 0, &data);
        assert_eq!(world_scope.map_err(|e| e.code), Err(status::WRONG_OWNER));
        let chunk = level.chunks.chunk(hybrid_base::ChunkPos::new(0, 0));
        assert!(chunk.is_some_and(|c| c.extra.is_none()));
        assert_eq!(level.plugin_writes(), before);
    }

    /// The section fast path of `get_box` gives what one `loaded_block` per position gives:
    /// paletted and single-value sections, the lowest and highest section of the build
    /// height and a chunk that is not loaded.
    #[test]
    fn section_box_matches_block_reads() {
        use hybrid_data::block::BlockId;
        let mut level = crate::test_level::flat_level();
        let stone = BlockId::by_name("minecraft:stone")
            .expect("block")
            .default_state();
        level.set_block(
            hybrid_base::BlockPos::new(3, -60, 5),
            stone,
            set_flags(SetMode::NoPhysics),
        );
        let (min, max) = (level.min_y(), level.max_y());
        let corners = [
            [0, -64, 0],
            [0, min, 16],
            [16, max - 15, 0],
            [0, 0, 0],
            [16_000, 0, 16_000],
        ];
        for [x, y, z] in corners {
            let area = hybrid_plugin_host::BlockBox {
                min: [x, y, z],
                max: [x + 15, y + 15, z + 15],
            };
            let mut fast = vec![0; 4096];
            assert!(section_box(&level, &area, &mut fast), "{area:?}");
            let slow: Vec<BlockState> = area
                .positions()
                .map(|[x, y, z]| {
                    level
                        .loaded_block(hybrid_base::BlockPos::new(x, y, z))
                        .map_or(block_state::NONE, |s| u32::from(s.0))
                })
                .collect();
            assert_eq!(fast, slow, "{area:?}");
        }
        let mut out = vec![0; 4096];
        let unaligned = hybrid_plugin_host::BlockBox {
            min: [1, 0, 0],
            max: [16, 15, 15],
        };
        assert!(!section_box(&level, &unaligned, &mut out));
        let above = hybrid_plugin_host::BlockBox {
            min: [0, max + 1, 0],
            max: [15, max + 16, 15],
        };
        assert!(!section_box(&level, &above, &mut out));
    }

    /// `set` without physics leaves the new block's `onPlace` out: a sponge beside water stays
    /// dry and TNT beside a redstone block stays unprimed, while `UPDATE` runs both.
    #[test]
    fn no_physics_skips_on_place() {
        use hybrid_data::block::BlockId;
        let mut level = crate::test_level::flat_level();
        let block = |name: &str| BlockId::by_name(name).expect("block").default_state();
        let (sponge, tnt) = (block("minecraft:sponge"), block("minecraft:tnt"));
        let mut place = |x: i32, mode: u32, beside: &str, new| {
            let (at, next) = (
                hybrid_base::BlockPos::new(x, -59, 8),
                hybrid_base::BlockPos::new(x + 1, -59, 8),
            );
            level.set_block(next, block(beside), set_flags(SetMode::NoPhysics));
            assert!(level.set_block(at, new, mode_flags(mode).expect("mode")));
            (level.block(at), level.block(next))
        };
        let water = block("minecraft:water");
        let redstone = block("minecraft:redstone_block");
        let quiet = set_mode::NO_PHYSICS;
        assert_eq!(place(2, quiet, "minecraft:water", sponge), (sponge, water));
        assert_eq!(
            place(6, quiet, "minecraft:redstone_block", tnt),
            (tnt, redstone)
        );
        let (soaked, drained) = place(10, set_mode::UPDATE, "minecraft:water", sponge);
        assert_eq!(soaked, block("minecraft:wet_sponge"));
        assert_ne!(drained.block(), water.block());
        let (primed, _) = place(14, set_mode::UPDATE, "minecraft:redstone_block", tnt);
        assert_ne!(primed, tnt);
    }

    /// `set` replacing a filled chest: with [`set_mode::SKIP_BLOCK_ENTITY_DROPS`] the contents
    /// are lost as on Bukkit's `Block.setType` (#834), without it they drop as in Vanilla.
    #[test]
    fn skip_block_entity_drops_bit() {
        use hybrid_data::block::BlockId;
        let mut level = crate::test_level::flat_level();
        let chest = BlockId::by_name("minecraft:chest").expect("block");
        let air = BlockId::by_name("minecraft:air").expect("block");
        let nbt =
            hybrid_nbt::snbt::parse_compound("{Items:[{Slot:0b,id:\"minecraft:stone\",count:64}]}")
                .expect("snbt");
        let mut dropped = |at: hybrid_base::BlockPos, mode: u32| {
            level.set_block(at, chest.default_state(), set_flags(SetMode::Update));
            assert_eq!(block_spawn::merge_into(&mut level, at, &nbt), Ok(()));
            let flags = mode_flags(mode).expect("mode");
            assert!(level.set_block(at, air.default_state(), flags));
            let around = hybrid_base::Aabb::new(
                f64::from(at.x) - 2.0,
                f64::from(at.y) - 2.0,
                f64::from(at.z) - 2.0,
                f64::from(at.x) + 3.0,
                f64::from(at.y) + 3.0,
                f64::from(at.z) + 3.0,
            );
            hybrid_game::block::count_entities(&level, &around, false)
        };
        let skip = set_mode::UPDATE | set_mode::SKIP_BLOCK_ENTITY_DROPS;
        assert_eq!(dropped(hybrid_base::BlockPos::new(2, -59, 2), skip), 0);
        let no_physics = set_mode::NO_PHYSICS | set_mode::SKIP_BLOCK_ENTITY_DROPS;
        assert_eq!(
            dropped(hybrid_base::BlockPos::new(6, -59, 2), no_physics),
            0
        );
        assert!(dropped(hybrid_base::BlockPos::new(10, -59, 2), set_mode::UPDATE) > 0);
        // Vanilla's flags as they are, alone in the upper half of the mode.
        let vanilla = |flags: u32| set_mode::VANILLA_FLAGS | flags << 16;
        assert_eq!(mode_flags(vanilla(818)).ok(), Some(818));
        assert_eq!(
            mode_flags(vanilla(3) | set_mode::LOAD_EDGE_CHUNKS).ok(),
            Some(update::ALL)
        );
        assert_eq!(
            dropped(hybrid_base::BlockPos::new(2, -59, 6), vanilla(256 | 3)),
            0
        );
        for bad in [
            vanilla(1 << 10),
            vanilla(3) | set_mode::NO_PHYSICS,
            vanilla(3) | set_mode::SKIP_BLOCK_ENTITY_DROPS,
            3 << 16,
        ] {
            assert!(mode_flags(bad).is_err(), "{bad:#x}");
        }
        assert!(mode_flags(2 | set_mode::SKIP_BLOCK_ENTITY_DROPS).is_err());
    }

    /// [`set_mode::LOAD_EDGE_CHUNKS`] loads the chunks beside a position near a chunk's edge
    /// (the diagonal one only on both edges) and nothing inside a chunk.
    #[test]
    fn load_edge_chunks_loads_the_chunks_beside() {
        use hybrid_base::{BlockPos, ChunkPos};
        use hybrid_world::chunks::Visibility;
        let mut level = crate::test_level::flat_level();
        let loaded = |level: &hybrid_game::level::Level, x: i32, z: i32| {
            level.chunks.visibility(ChunkPos::new(x, z)) != Visibility::Hidden
        };
        assert!(!loaded(&level, 19, 0) && !loaded(&level, 21, 0));
        load_edge_chunks(&mut level, BlockPos::new(20 * 16 + 8, 0, 8));
        assert!(!loaded(&level, 19, 0) && !loaded(&level, 21, 0));
        load_edge_chunks(&mut level, BlockPos::new(20 * 16 + 14, 0, 8));
        assert!(loaded(&level, 21, 0) && !loaded(&level, 20, 1));
        load_edge_chunks(&mut level, BlockPos::new(30 * 16 + 1, 0, 1));
        assert!(loaded(&level, 29, 0) && loaded(&level, 30, -1));
        assert!(!loaded(&level, 29, -1));
        load_edge_chunks(&mut level, BlockPos::new(40 * 16, 0, 0));
        assert!(loaded(&level, 39, 0) && loaded(&level, 40, -1) && loaded(&level, 39, -1));
    }
}
