//! Step 26.3 (protocol 777) ↔ 26.4 (protocol 778).
//!
//! Ids come from the generated tables ([`crate::generated::v26_3`]); this module rewrites the
//! packets whose fields changed and the ones that carry registry ids. Everything else only gets
//! its packet id rewritten. The wire formats on both sides are this step's own knowledge: it
//! never uses the typed packets of `hybrid-protocol`, which follow the current version.
//!
//! Login: a 26.3 client gets the RSA login of 26.3 from the server (`hybrid-net` and the
//! proxy keep it for translated clients); this step only renames its packets.

use std::sync::{Arc, OnceLock};

use crate::chain::{ClientboundStep, Ctx, ServerboundStep};
use crate::chunk::{self, Kind};
use crate::common::{self, Registries};
use crate::entity_data::{self, Tables};
use crate::generated::v26_3 as g;
use crate::io;
use crate::items::{self, Maps};
use crate::looks;
use crate::portable;
use crate::table::{PacketTable, Remap};
use crate::{Result, State};
use g::new_configuration_clientbound as ncc;
use g::new_login_clientbound as nlc;
use g::new_play_clientbound as npc;
use g::old_configuration_serverbound as ocs;
use g::old_play_serverbound as ops;
use hybrid_protocol::Error;
use hybrid_protocol::codec::{Reader, write_str, write_varint};
use hybrid_protocol::components::Ref;

/// Opens both halves of the step for one connection.
///
/// `deep`: older steps follow, so the components whose codec changed in 26.4 keep it: the next
/// step reads 26.3 values with the current codecs and reshapes them. `blocks`: the block state table
/// with the server owner's stand-ins, if any apply to the client's version.
pub(crate) fn open(
    deep: bool,
    blocks: Option<Arc<[u16]>>,
) -> (Box<dyn ClientboundStep>, Box<dyn ServerboundStep>) {
    (
        Box::new(Clientbound {
            blocks,
            regs: Registries::default(),
            refs: Vec::new(),
            deep,
            player: None,
            knockback: None,
        }),
        Box::new(Serverbound),
    )
}

/// The step's static registry tables.
struct StaticMaps {
    /// Older steps follow.
    deep: bool,
}

/// Newer ids of the components whose codec changed in 26.4 and of the item model.
struct Changed {
    consumable: u16,
    equippable: u16,
    tooltip_display: u16,
    item_model: u16,
}

fn changed() -> &'static Changed {
    static IDS: OnceLock<Changed> = OnceLock::new();
    IDS.get_or_init(|| Changed {
        consumable: new_component("minecraft:consumable"),
        equippable: new_component("minecraft:equippable"),
        tooltip_display: new_component("minecraft:tooltip_display"),
        item_model: new_component("minecraft:item_model"),
    })
}

impl Maps for StaticMaps {
    fn registry(&self, name: &str) -> Option<&'static Remap> {
        (g::TABLES.remap)(name)
    }

    fn component(&self, t: u16) -> Option<u16> {
        g::DATA_COMPONENT_TYPE
            .older(i32::from(t))
            .and_then(|t| u16::try_from(t).ok())
    }

    fn convert(&self, t: u16, value: &[u8], out: &mut Vec<u8>) -> Option<Result<()>> {
        let c = changed();
        let empty = g::OLD_SOUND_EVENT_INTENTIONALLY_EMPTY;
        if t == c.item_model {
            Some(looks::item_model_to_old(value, g::PROTOCOL, out))
        } else if t == c.tooltip_display {
            Some(looks::tooltip::to_old(value, out, self.deep, &|t| {
                g::DATA_COMPONENT_TYPE.older(t)
            }))
        } else if self.deep {
            None
        } else if t == c.consumable {
            Some(items::remapped_value(t, value, self).and_then(|v| consumable(&v, out, empty)))
        } else if t == c.equippable {
            Some(items::remapped_value(t, value, self).and_then(|v| equippable(&v, out, empty)))
        } else {
            None
        }
    }
}

/// `consumable`: the sound is optional in 26.4 and required in 26.3. `empty`: the older id of
/// the `intentionally_empty` sound.
pub(crate) fn consumable(value: &[u8], out: &mut Vec<u8>, empty: i32) -> Result<()> {
    let mut r = Reader::new(value);
    io::bytes(&mut r, out, 4)?;
    io::varint(&mut r, out)?;
    required_sound(&mut r, out, empty)?;
    out.extend_from_slice(r.take_rest());
    Ok(())
}

/// `equippable`: the equip and shearing sounds are optional in 26.4 and required in 26.3.
pub(crate) fn equippable(value: &[u8], out: &mut Vec<u8>, empty: i32) -> Result<()> {
    let mut r = Reader::new(value);
    io::varint(&mut r, out)?;
    required_sound(&mut r, out, empty)?;
    for _ in 0..2 {
        if io::boolean(&mut r, out)? {
            io::string(&mut r, out)?;
        }
    }
    if io::boolean(&mut r, out)? {
        holder_set(&mut r, out)?;
    }
    io::bytes(&mut r, out, 5)?;
    required_sound(&mut r, out, empty)?;
    out.extend_from_slice(r.take_rest());
    Ok(())
}

/// An optional sound holder (26.4) as a required one (26.3): none is `intentionally_empty`.
fn required_sound(r: &mut Reader<'_>, out: &mut Vec<u8>, empty: i32) -> Result<()> {
    if r.u8()? == 0 {
        write_varint(out, empty.saturating_add(1));
        return Ok(());
    }
    if io::varint(r, out)? == 0 {
        io::string(r, out)?;
        if io::boolean(r, out)? {
            io::bytes(r, out, 4)?;
        }
    }
    Ok(())
}

/// A `HolderSet`: a tag name (0) or n - 1 ids.
fn holder_set(r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    let n = io::varint(r, out)?;
    if n == 0 {
        return io::string(r, out);
    }
    for _ in 1..n.min(1 << 16) {
        io::varint(r, out)?;
    }
    Ok(())
}

/// Index of a data component type of the newer version.
fn new_component(name: &str) -> u16 {
    g::NEW_DATA_COMPONENT_TYPES
        .iter()
        .position(|e| *e == name)
        .and_then(|i| u16::try_from(i).ok())
        .unwrap_or(u16::MAX)
}

fn tables<'a>(maps: &'a dyn Maps, blocks: &'a [u16]) -> Tables<'a> {
    Tables {
        maps,
        block_state: blocks,
        particle_type: &g::PARTICLE_TYPE,
        particle_names: g::NEW_PARTICLE_TYPES,
        profile_component: new_component("minecraft:profile"),
        painting_component: new_component("minecraft:painting/variant"),
    }
}

fn packets(state: State, clientbound: bool) -> Option<&'static PacketTable> {
    Some(match (state, clientbound) {
        (State::Login, true) => &g::LOGIN_CLIENTBOUND,
        (State::Login, false) => &g::LOGIN_SERVERBOUND,
        (State::Configuration, true) => &g::CONFIGURATION_CLIENTBOUND,
        (State::Configuration, false) => &g::CONFIGURATION_SERVERBOUND,
        (State::Play, true) => &g::PLAY_CLIENTBOUND,
        (State::Play, false) => &g::PLAY_SERVERBOUND,
        (State::Handshake | State::Status, _) => return None,
    })
}

/// Global palette sizes: block states on both sides.
fn block_kind() -> Kind {
    Kind {
        entries: 4096,
        max_indirect: 8,
        global_new: chunk::global_bits(g::BLOCK_STATE.to_old.len()),
        global_old: chunk::global_bits(g::BLOCK_STATE.to_new.len()),
    }
}

/// Block states, newer → older: the server owner's table, else the built-in one.
fn block_table(table: Option<&Arc<[u16]>>) -> &[u16] {
    table.map_or(g::BLOCK_STATE.to_old, |t| t)
}

#[derive(Debug)]
struct Clientbound {
    /// The block state table with the server owner's stand-ins (none: the built-in one).
    blocks: Option<Arc<[u16]>>,
    /// Synchronised registries as sent in this connection's configuration.
    regs: Registries,
    refs: Vec<Ref>,
    deep: bool,
    /// The client's own entity id (from `login`).
    player: Option<i32>,
    /// Explosion knockback of the client's player, sent by 26.4 as `add_entity_motion` before
    /// the `explode` that carries it in 26.3.
    knockback: Option<[f64; 3]>,
}

impl Clientbound {
    fn maps(&self) -> StaticMaps {
        StaticMaps { deep: self.deep }
    }

    fn block_state_to_old(&self, id: i32) -> i32 {
        crate::table::lookup(block_table(self.blocks.as_ref()), id).unwrap_or(0)
    }
}

impl ClientboundStep for Clientbound {
    fn translate(
        &mut self,
        state: State,
        body: &[u8],
        out: &mut Vec<u8>,
        ctx: &Ctx<'_>,
    ) -> Result<bool> {
        let Some(table) = packets(state, true) else {
            out.extend_from_slice(body);
            return Ok(true);
        };
        let mut r = Reader::new(body);
        let id = r.varint()?;
        match state {
            State::Login => return Ok(login(table, id, &mut r, out)),
            State::Play if id == npc::ADD_ENTITY_MOTION => {
                // The impulse of the client's own player goes with the next `explode`.
                let entity = r.varint()?;
                let v = common::read_lp_vec3(&mut r)?;
                if Some(entity) == self.player {
                    let k = self.knockback.get_or_insert([0.0; 3]);
                    for (a, b) in k.iter_mut().zip(v) {
                        *a += b;
                    }
                }
                return Ok(false);
            }
            _ => {}
        }
        let Some(old_id) = table.older(id) else {
            // A packet the older version does not have.
            return Ok(false);
        };
        write_varint(out, old_id);
        match state {
            State::Configuration => self.configuration(id, &mut r, out),
            State::Play => self.play(id, &mut r, out, ctx),
            _ => {
                out.extend_from_slice(r.take_rest());
                Ok(true)
            }
        }
    }

    fn stateless(&self, state: State, id: i32) -> bool {
        // Packets that change or read per-connection state; all others translate the same for
        // every client of 26.3.
        !(state != State::Play
            || id == npc::LOGIN
            || id == npc::RESPAWN
            || id == npc::UPDATE_TAGS
            || id == npc::START_CONFIGURATION
            || id == npc::EXPLODE
            || id == npc::ADD_ENTITY_MOTION
            || id == npc::COMMANDS
            || id == npc::RECIPE_BOOK_ADD
            || id == npc::UPDATE_RECIPES
            || id == npc::PLACE_GHOST_RECIPE
            || id == npc::UPDATE_ADVANCEMENTS)
    }

    fn entity_type_older(&self, new: i32) -> Option<i32> {
        g::ENTITY_TYPE.older(new)
    }
}

/// Login: the 26.3 names of the RSA login packets the server sends translated clients, and
/// `login_finished` without the connection options (26.3 turns compression on when
/// `login_compression` arrives).
fn login(table: &PacketTable, id: i32, r: &mut Reader<'_>, out: &mut Vec<u8>) -> bool {
    let old = match id {
        nlc::KEY => g::old_login_clientbound::HELLO,
        nlc::SETUP_COMPRESSION => g::old_login_clientbound::LOGIN_COMPRESSION,
        nlc::APPLY_OPTIONS => return false,
        nlc::LOGIN_FINISHED => {
            write_varint(out, g::old_login_clientbound::LOGIN_FINISHED);
            let rest = r.take_rest();
            out.extend_from_slice(rest.get(..rest.len().saturating_sub(1)).unwrap_or(&[]));
            return true;
        }
        _ => match table.older(id) {
            Some(old) => old,
            None => return false,
        },
    };
    write_varint(out, old);
    out.extend_from_slice(r.take_rest());
    true
}

/// `transfer`: 26.4 added the properties the client sends on; 26.3 has host and port.
fn transfer(r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    io::string(r, out)?;
    io::varint(r, out)?;
    Ok(())
}

impl Clientbound {
    fn configuration(&mut self, id: i32, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<bool> {
        match id {
            ncc::SELECT_KNOWN_PACKS => {
                common::known_packs(r, out, g::NEXT_PROTOCOL, g::PROTOCOL)?;
            }
            ncc::REGISTRY_DATA => return self.regs.registry_data(&g::TABLES, r, out),
            ncc::UPDATE_TAGS => self.regs.update_tags(&g::TABLES, r, out)?,
            ncc::TRANSFER => transfer(r, out)?,
            _ => out.extend_from_slice(r.take_rest()),
        }
        Ok(true)
    }

    fn play(
        &mut self,
        id: i32,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
        ctx: &Ctx<'_>,
    ) -> Result<bool> {
        match id {
            npc::LEVEL_CHUNK_WITH_LIGHT => {
                io::bytes(r, out, 8)?;
                chunk::heightmaps(r, out)?;
                let len = io::len(r, 2_097_152, 1)?;
                let data = r.take(len)?;
                let mut sections = Vec::with_capacity(len);
                self.sections(data, &mut sections, true)?;
                io::write_len(out, sections.len());
                out.extend_from_slice(&sections);
                out.extend_from_slice(r.take_rest());
            }
            npc::CHUNKS_BIOMES => {
                let n = io::len(r, 1024, 9)?;
                io::write_len(out, n);
                for _ in 0..n {
                    io::bytes(r, out, 8)?;
                    let len = io::len(r, 2_097_152, 1)?;
                    let data = r.take(len)?;
                    let mut sections = Vec::with_capacity(len);
                    self.sections(data, &mut sections, false)?;
                    io::write_len(out, sections.len());
                    out.extend_from_slice(&sections);
                }
            }
            npc::LOGIN => {
                let player = r.i32()?;
                self.player = Some(player);
                out.extend_from_slice(&player.to_be_bytes());
                io::bytes(r, out, 1)?;
                let n = io::len(r, 1024, 1)?;
                io::write_len(out, n);
                for _ in 0..n {
                    io::string(r, out)?;
                }
                for _ in 0..3 {
                    io::varint(r, out)?;
                }
                io::bytes(r, out, 3)?;
                spawn_info(r, out)?;
                out.extend_from_slice(r.take_rest());
            }
            npc::RESPAWN => {
                spawn_info(r, out)?;
                out.extend_from_slice(r.take_rest());
            }
            npc::TRANSFER => transfer(r, out)?,
            npc::EXPLODE => self.explode(r, out)?,
            npc::MOVE_ENTITY_POS | npc::MOVE_ENTITY_POS_ROT => {
                // 26.4 puts `startImmediately` in front of the steps of a stepped delta.
                io::varint(r, out)?;
                let props = io::varint(r, out)?;
                if u32::from_ne_bytes(props.to_ne_bytes()) >> 1 != 0 {
                    r.u8()?;
                }
                out.extend_from_slice(r.take_rest());
            }
            npc::ENTITY_POSITION_SYNC => {
                // 26.4: `startImmediately` after a stepped path, the head rotation at the end.
                io::varint(r, out)?;
                match io::varint(r, out)? {
                    0 => io::bytes(r, out, 24)?,
                    1 => {
                        let n = io::len(r, 1024, 25)?;
                        io::write_len(out, n);
                        for _ in 0..n {
                            io::bytes(r, out, 24)?;
                            io::varint(r, out)?;
                        }
                        r.u8()?;
                    }
                    _ => return Err(Error::Invalid("position path")),
                }
                // Rotations, the head rotation (26.4 only), on ground.
                io::bytes(r, out, 8)?;
                r.f32()?;
                io::bytes(r, out, 1)?;
            }
            npc::UPDATE_MOB_EFFECT | npc::REMOVE_MOB_EFFECT => {
                io::varint(r, out)?;
                let Some(effect) = g::MOB_EFFECT.older(r.varint()?) else {
                    return Ok(false);
                };
                write_varint(out, effect);
                out.extend_from_slice(r.take_rest());
            }
            npc::OPEN_SCREEN => {
                io::varint(r, out)?;
                let Some(menu) = g::MENU.older(r.varint()?) else {
                    return Ok(false);
                };
                write_varint(out, menu);
                out.extend_from_slice(r.take_rest());
            }
            _ => return self.play_world(id, r, out, ctx),
        }
        Ok(true)
    }

    fn play_world(
        &mut self,
        id: i32,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
        ctx: &Ctx<'_>,
    ) -> Result<bool> {
        let maps = self.maps();
        match id {
            npc::UPDATE_ADVANCEMENTS => self.advancements(r, out)?,
            npc::MERCHANT_OFFERS => {
                io::varint(r, out)?;
                let n = io::len(r, 1024, 4)?;
                io::write_len(out, n);
                for _ in 0..n {
                    item_cost(r, out, &maps, &mut self.refs)?;
                    items::stack_to_old(r, out, &maps, &mut self.refs)?;
                    if io::boolean(r, out)? {
                        item_cost(r, out, &maps, &mut self.refs)?;
                    }
                    io::bytes(r, out, 1 + 4 * 6)?;
                }
                out.extend_from_slice(r.take_rest());
            }
            npc::RECIPE_BOOK_ADD => {
                let n = io::len(r, 1 << 16, 3)?;
                io::write_len(out, n);
                for _ in 0..n {
                    self.display_entry(r, out)?;
                    io::bytes(r, out, 1)?;
                }
                io::bytes(r, out, 1)?;
            }
            npc::UPDATE_RECIPES => {
                let n = io::len(r, 1 << 16, 2)?;
                io::write_len(out, n);
                for _ in 0..n {
                    io::string(r, out)?;
                    let m = io::len(r, 1 << 16, 1)?;
                    let mut ids = Vec::with_capacity(m);
                    for _ in 0..m {
                        if let Some(id) = g::ITEM.older(r.varint()?) {
                            ids.push(id);
                        }
                    }
                    io::write_len(out, ids.len());
                    for id in ids {
                        write_varint(out, id);
                    }
                }
                let n = io::len(r, 1 << 16, 2)?;
                io::write_len(out, n);
                for _ in 0..n {
                    item_set(r, out)?;
                    self.slot_display(r, out, SLOT_DEPTH)?;
                }
            }
            npc::PLACE_GHOST_RECIPE => {
                io::varint(r, out)?;
                self.recipe_display(r, out)?;
            }
            npc::BLOCK_UPDATE => {
                io::bytes(r, out, 8)?;
                write_varint(out, self.block_state_to_old(r.varint()?));
            }
            npc::SECTION_BLOCKS_UPDATE => {
                io::bytes(r, out, 8)?;
                let n = io::len(r, 4096, 1)?;
                io::write_len(out, n);
                for _ in 0..n {
                    let v = r.varlong()?;
                    let state = i32::try_from(v >> 12).unwrap_or(0);
                    let packed = (i64::from(self.block_state_to_old(state)) << 12) | (v & 0xfff);
                    hybrid_protocol::codec::write_varlong(out, packed);
                }
            }
            npc::BLOCK_EVENT => {
                io::bytes(r, out, 10)?;
                write_varint(out, g::BLOCK.older(r.varint()?).unwrap_or(0));
            }
            npc::LEVEL_EVENT => {
                let event = r.i32()?;
                out.extend_from_slice(&event.to_be_bytes());
                io::bytes(r, out, 8)?;
                let data = r.i32()?;
                // 2001: block destroyed (particles and sound of a block state).
                let data = if event == 2001 {
                    self.block_state_to_old(data)
                } else {
                    data
                };
                out.extend_from_slice(&data.to_be_bytes());
                io::bytes(r, out, 1)?;
            }
            _ => return self.play_entities(id, r, out, ctx),
        }
        Ok(true)
    }

    fn play_entities(
        &mut self,
        id: i32,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
        ctx: &Ctx<'_>,
    ) -> Result<bool> {
        let maps = self.maps();
        match id {
            npc::ADD_ENTITY => {
                io::varint(r, out)?;
                io::bytes(r, out, 16)?;
                let kind = r.varint()?;
                let Some(old) = g::ENTITY_TYPE.older(kind) else {
                    // An entity type the client cannot show; later packets about it are ignored
                    // by the client.
                    return Ok(false);
                };
                write_varint(out, old);
                io::bytes(r, out, 24)?;
                common::lp_vec3(r, out)?;
                io::bytes(r, out, 3)?;
                let data = r.varint()?;
                let falling_block = g::NEW_ENTITY_TYPES
                    .get(usize::try_from(kind).unwrap_or(usize::MAX))
                    == Some(&"minecraft:falling_block");
                write_varint(
                    out,
                    if falling_block {
                        self.block_state_to_old(data)
                    } else {
                        data
                    },
                );
            }
            npc::SET_ENTITY_DATA => {
                let entity = io::varint(r, out)?;
                let layout = ctx
                    .entity_type(entity)
                    .and_then(|k| usize::try_from(k).ok())
                    .and_then(|k| g::ENTITY_DATA.get(k))
                    .copied();
                entity_data::entity_data_by_layout(
                    r,
                    out,
                    &tables(&maps, block_table(self.blocks.as_ref())),
                    layout,
                )?;
            }
            npc::SET_EQUIPMENT => {
                io::varint(r, out)?;
                loop {
                    let slot = r.u8()?;
                    out.push(slot);
                    items::stack_to_old(r, out, &maps, &mut self.refs)?;
                    if slot & 0x80 == 0 {
                        break;
                    }
                }
            }
            npc::CONTAINER_SET_CONTENT => {
                io::varint(r, out)?;
                io::varint(r, out)?;
                let n = io::len(r, 1024, 1)?;
                io::write_len(out, n);
                for _ in 0..n {
                    items::stack_to_old(r, out, &maps, &mut self.refs)?;
                }
                items::stack_to_old(r, out, &maps, &mut self.refs)?;
            }
            npc::CONTAINER_SET_SLOT => {
                io::varint(r, out)?;
                io::varint(r, out)?;
                io::bytes(r, out, 2)?;
                items::stack_to_old(r, out, &maps, &mut self.refs)?;
            }
            npc::SET_CURSOR_ITEM => items::stack_to_old(r, out, &maps, &mut self.refs)?,
            npc::SET_PLAYER_INVENTORY => {
                io::varint(r, out)?;
                items::stack_to_old(r, out, &maps, &mut self.refs)?;
            }
            npc::SOUND | npc::SOUND_ENTITY => {
                common::sound(&g::TABLES, r, out)?;
                out.extend_from_slice(r.take_rest());
            }
            npc::LEVEL_PARTICLES => {
                if !entity_data::particle(
                    r,
                    out,
                    &tables(&maps, block_table(self.blocks.as_ref())),
                    &mut self.refs,
                )? {
                    return Ok(false);
                }
                out.extend_from_slice(r.take_rest());
            }
            npc::UPDATE_TAGS => self.regs.update_tags(&g::TABLES, r, out)?,
            npc::AWARD_STATS => common::award_stats(&g::TABLES, r, out)?,
            npc::COMMANDS => commands(r, out)?,
            _ => out.extend_from_slice(r.take_rest()),
        }
        Ok(true)
    }

    /// Chunk section data until it ends: block states (and the counts in front of them) when
    /// `blocks`, then biomes per block (26.4) as biomes per cell (26.3).
    fn sections(&self, data: &[u8], out: &mut Vec<u8>, blocks: bool) -> Result<()> {
        let mut r = Reader::new(data);
        let biomes = self.regs.biome_kind();
        let map = self.regs.biome_map();
        while r.remaining() > 0 {
            if blocks {
                io::bytes(&mut r, out, 4)?;
                let table = block_table(self.blocks.as_ref());
                chunk::container(&mut r, out, block_kind(), &|id| {
                    crate::table::lookup(table, id).unwrap_or(0)
                })?;
            }
            chunk::block_biomes_to_cells(&mut r, out, biomes.global_new, biomes, &map)?;
        }
        Ok(())
    }

    /// `explode`: 26.4 sends optional particles and sound and the knockback separately
    /// (`add_entity_motion`); 26.3 the knockback, a particle, a sound, and whether it plays.
    fn explode(&mut self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        io::bytes(r, out, 24 + 4 + 4)?;
        match self.knockback.take() {
            Some(k) => {
                out.push(1);
                for v in k {
                    out.extend_from_slice(&v.to_be_bytes());
                }
            }
            None => out.push(0),
        }
        let maps = self.maps();
        let t = tables(&maps, block_table(self.blocks.as_ref()));
        let mut particle = Vec::new();
        if !(r.u8()? != 0 && entity_data::particle(r, &mut particle, &t, &mut self.refs)?) {
            particle.clear();
            write_varint(&mut particle, g::OLD_PARTICLE_TYPE_EXPLOSION.max(0));
        }
        out.extend_from_slice(&particle);
        let play_sound = r.u8()? != 0;
        if play_sound {
            common::sound(&g::TABLES, r, out)?;
        } else {
            write_varint(
                out,
                g::OLD_SOUND_EVENT_INTENTIONALLY_EMPTY.saturating_add(1),
            );
        }
        let n = io::len(r, 1024, 2)?;
        let mut list = Vec::new();
        let mut kept = 0usize;
        for _ in 0..n {
            let mut entry = Vec::new();
            let ok = entity_data::particle(r, &mut entry, &t, &mut self.refs)?;
            io::bytes(r, &mut entry, 8)?;
            io::varint(r, &mut entry)?;
            if ok {
                list.extend_from_slice(&entry);
                kept = kept.saturating_add(1);
            }
        }
        io::write_len(out, kept);
        out.extend_from_slice(&list);
        out.push(u8::from(play_sound));
        Ok(())
    }

    /// `update_advancements`: the same layout; item templates of the displays are rewritten.
    fn advancements(&mut self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        let maps = self.maps();
        io::bytes(r, out, 1)?;
        let n = io::len(r, 1 << 16, 2)?;
        io::write_len(out, n);
        for _ in 0..n {
            io::string(r, out)?;
            if io::boolean(r, out)? {
                io::string(r, out)?;
            }
            if io::boolean(r, out)? {
                io::nbt(r, out)?;
                io::nbt(r, out)?;
                items::template_to_old(r, out, &maps, &mut self.refs)?;
                io::varint(r, out)?;
                let flags = r.i32()?;
                out.extend_from_slice(&flags.to_be_bytes());
                if flags & 1 != 0 {
                    io::string(r, out)?;
                }
            }
            // Requirements: a list of lists of strings; then the telemetry flag.
            let groups = io::len(r, 1 << 16, 1)?;
            io::write_len(out, groups);
            for _ in 0..groups {
                let k = io::len(r, 1 << 16, 1)?;
                io::write_len(out, k);
                for _ in 0..k {
                    io::string(r, out)?;
                }
            }
            // The telemetry flag and the display position.
            io::bytes(r, out, 1 + 8)?;
        }
        out.extend_from_slice(r.take_rest());
        Ok(())
    }
}

/// `CommonPlayerSpawnInfo`: 26.3 has the hashed seed after the dimension and the debug flag
/// after the previous game mode.
fn spawn_info(r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    io::varint(r, out)?;
    io::string(r, out)?;
    out.extend_from_slice(&0i64.to_be_bytes());
    io::varint(r, out)?;
    io::varint(r, out)?;
    out.push(0);
    Ok(())
}

/// `commands`: 26.4 names the Brigadier parsers like its own (`minecraft:integer`, one string
/// parser per kind), gives `time` both bounds, `vec2`/`vec3` the centring flag and the loot
/// parsers their context key set, and sends custom suggestions as registry ids. 26.3 sends
/// suggestion providers by name.
fn commands(r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    const TYPE_MASK: u8 = 3;
    const ARGUMENT: u8 = 2;
    const LITERAL: u8 = 1;
    const REDIRECT: u8 = 8;
    const CUSTOM_SUGGESTIONS: u8 = 0x10;
    let n = io::len(r, 1 << 20, 2)?;
    io::write_len(out, n);
    for _ in 0..n {
        let flags = r.u8()?;
        out.push(flags);
        let children = io::len(r, 1 << 20, 1)?;
        io::write_len(out, children);
        for _ in 0..children {
            io::varint(r, out)?;
        }
        if flags & REDIRECT != 0 {
            io::varint(r, out)?;
        }
        match flags & TYPE_MASK {
            LITERAL => io::string(r, out)?,
            ARGUMENT => {
                io::string(r, out)?;
                argument(r, out)?;
                if flags & CUSTOM_SUGGESTIONS != 0 {
                    suggestions(r, out)?;
                }
            }
            _ => {}
        }
    }
    io::varint(r, out)?;
    Ok(())
}

/// One argument parser: its 26.3 id and properties.
fn argument(r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    let id = r.varint()?;
    let name = usize::try_from(id)
        .ok()
        .and_then(|i| g::NEW_COMMAND_ARGUMENT_TYPES.get(i))
        .copied()
        .ok_or(Error::Invalid("argument type"))?;
    let bounds = |r: &mut Reader<'_>, out: &mut Vec<u8>, size: usize| -> Result<()> {
        let f = r.u8()?;
        out.push(f);
        let n = usize::from(f & 1).saturating_add(usize::from((f >> 1) & 1));
        io::bytes(r, out, size.saturating_mul(n))
    };
    let string = |out: &mut Vec<u8>, kind: i32| {
        write_varint(out, g::OLD_STRING_PARSER);
        write_varint(out, kind);
    };
    let mut props = Vec::new();
    let old = match name {
        "minecraft:bool" => g::OLD_COMMAND_ARGUMENT_TYPE_BRIGADIER_BOOL,
        "minecraft:float" => {
            bounds(r, &mut props, 4)?;
            g::OLD_COMMAND_ARGUMENT_TYPE_BRIGADIER_FLOAT
        }
        "minecraft:integer" => {
            bounds(r, &mut props, 4)?;
            g::OLD_COMMAND_ARGUMENT_TYPE_BRIGADIER_INTEGER
        }
        "minecraft:double" => {
            bounds(r, &mut props, 8)?;
            g::OLD_COMMAND_ARGUMENT_TYPE_BRIGADIER_DOUBLE
        }
        "minecraft:long" => {
            bounds(r, &mut props, 8)?;
            g::OLD_COMMAND_ARGUMENT_TYPE_BRIGADIER_LONG
        }
        "minecraft:word" | "minecraft:quoted_string" | "minecraft:greedy_string" => {
            string(
                out,
                match name {
                    "minecraft:word" => 0,
                    "minecraft:quoted_string" => 1,
                    _ => 2,
                },
            );
            return Ok(());
        }
        _ => {
            let known = match name {
                "minecraft:entity" | "minecraft:score_holder" => {
                    io::bytes(r, &mut props, 1)?;
                    true
                }
                "minecraft:time" => {
                    // 26.3: the minimum only.
                    let f = r.u8()?;
                    let min = if f & 1 != 0 { r.i32()? } else { 0 };
                    if f & 2 != 0 {
                        r.i32()?;
                    }
                    props.extend_from_slice(&min.to_be_bytes());
                    true
                }
                "minecraft:vec2" | "minecraft:vec3" => {
                    r.u8()?;
                    true
                }
                "minecraft:resource_or_tag"
                | "minecraft:resource"
                | "minecraft:resource_selector" => {
                    let registry = r.string(io::MAX_STRING)?;
                    write_str(&mut props, registry);
                    g::TABLES.static_registries.contains(&registry)
                        || g::TABLES.synchronized.iter().any(|(n, _)| *n == registry)
                }
                "minecraft:loot_table"
                | "minecraft:loot_predicate"
                | "minecraft:loot_modifier"
                | "minecraft:slot_source"
                | "minecraft:context_float_provider"
                | "minecraft:context_int_provider" => {
                    r.varint()?;
                    true
                }
                // A pattern and an optional error component.
                "minecraft:pattern" => return Err(Error::Invalid("pattern argument")),
                _ => true,
            };
            let Some(old) = g::COMMAND_ARGUMENT_TYPE.older(id).filter(|_| known) else {
                string(out, 2);
                return Ok(());
            };
            old
        }
    };
    if old < 0 {
        string(out, 2);
        return Ok(());
    }
    write_varint(out, old);
    out.extend_from_slice(&props);
    Ok(())
}

/// Custom suggestions: a `command_suggestion_type` id (26.4, fixed strings for `literal`) as
/// the provider name (26.3); `literal` asks the server.
fn suggestions(r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    let id = r.varint()?;
    let name = u16::try_from(id)
        .ok()
        .and_then(|i| hybrid_data::registry::COMMAND_SUGGESTION_TYPE.name(i))
        .ok_or(Error::Invalid("suggestion type"))?;
    if name == "minecraft:literal" {
        let n = io::len(r, 1 << 16, 1)?;
        for _ in 0..n {
            r.string(32767)?;
        }
        write_str(out, "minecraft:ask_server");
    } else {
        write_str(out, name);
    }
    Ok(())
}

/// Nesting limit of slot displays.
const SLOT_DEPTH: u8 = 16;

/// An item `HolderSet` (`Ingredient`): a tag name or a direct list of items.
fn item_set(r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
    let n = r.varint()?;
    // 0 is a tag name, n + 1 a list of n ids.
    if n == 0 {
        write_varint(out, 0);
        return io::string(r, out);
    }
    let n = usize::try_from(n.saturating_sub(1)).map_err(|_| Error::NegativeLength)?;
    if n > 1 << 16 || n > r.remaining() {
        return Err(Error::Invalid("item set"));
    }
    let mut ids = Vec::with_capacity(n);
    for _ in 0..n {
        if let Some(id) = g::ITEM.older(r.varint()?) {
            ids.push(id);
        }
    }
    io::write_len(out, ids.len().saturating_add(1));
    for id in ids {
        write_varint(out, id);
    }
    Ok(())
}

impl Clientbound {
    /// `SlotDisplay` (the same types in 26.3 and 26.4): item ids are rewritten.
    fn slot_display(&mut self, r: &mut Reader<'_>, out: &mut Vec<u8>, depth: u8) -> Result<()> {
        let depth = depth
            .checked_sub(1)
            .ok_or(Error::Invalid("slot display depth"))?;
        let kind = r.varint()?;
        match kind {
            // empty, any_fuel
            0 | 1 => write_varint(out, kind),
            // with_any_potion
            2 => {
                write_varint(out, kind);
                self.slot_display(r, out, depth)?;
            }
            // only_with_component
            3 => {
                let mut inner = Vec::new();
                self.slot_display(r, &mut inner, depth)?;
                let component =
                    u16::try_from(r.varint()?).map_err(|_| Error::Invalid("component type"))?;
                match self.maps().component(component) {
                    Some(c) => {
                        write_varint(out, kind);
                        out.extend_from_slice(&inner);
                        write_varint(out, i32::from(c));
                    }
                    None => out.extend_from_slice(&inner),
                }
            }
            // item
            4 => {
                write_varint(out, kind);
                write_varint(out, g::ITEM.older(r.varint()?).unwrap_or(1));
            }
            // item_stack
            5 => {
                write_varint(out, kind);
                let maps = self.maps();
                items::template_to_old(r, out, &maps, &mut self.refs)?;
            }
            // tag: an item holder set
            6 => {
                write_varint(out, kind);
                item_set(r, out)?;
            }
            // dyed, with_remainder
            7 | 9 => {
                write_varint(out, kind);
                self.slot_display(r, out, depth)?;
                self.slot_display(r, out, depth)?;
            }
            // smithing_trim: base, material, `trim_pattern` holder
            8 => {
                let mut base = Vec::new();
                self.slot_display(r, &mut base, depth)?;
                let mut material = Vec::new();
                self.slot_display(r, &mut material, depth)?;
                let pattern = r
                    .varint()?
                    .checked_sub(1)
                    .filter(|i| *i >= 0)
                    .ok_or(Error::Invalid("inline trim pattern"))?;
                match self.regs.older("minecraft:trim_pattern", pattern) {
                    Some(p) => {
                        write_varint(out, kind);
                        out.extend_from_slice(&base);
                        out.extend_from_slice(&material);
                        write_varint(out, p.saturating_add(1));
                    }
                    None => out.extend_from_slice(&base),
                }
            }
            // composite
            10 => {
                write_varint(out, kind);
                let n = io::len(r, 1 << 16, 1)?;
                io::write_len(out, n);
                for _ in 0..n {
                    self.slot_display(r, out, depth)?;
                }
            }
            _ => return Err(Error::Invalid("slot display type")),
        }
        Ok(())
    }

    fn slot_displays(&mut self, r: &mut Reader<'_>, out: &mut Vec<u8>, n: usize) -> Result<()> {
        for _ in 0..n {
            self.slot_display(r, out, SLOT_DEPTH)?;
        }
        Ok(())
    }

    /// `RecipeDisplay`: the same five types in 26.3 and 26.4.
    fn recipe_display(&mut self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        match io::varint(r, out)? {
            0 => {
                let n = io::len(r, 1 << 16, 1)?;
                io::write_len(out, n);
                self.slot_displays(r, out, n)?;
                self.slot_displays(r, out, 2)
            }
            1 => {
                io::varint(r, out)?;
                io::varint(r, out)?;
                let n = io::len(r, 1 << 16, 1)?;
                io::write_len(out, n);
                self.slot_displays(r, out, n)?;
                self.slot_displays(r, out, 2)
            }
            2 => {
                self.slot_displays(r, out, 4)?;
                io::varint(r, out)?;
                io::bytes(r, out, 4)
            }
            3 => self.slot_displays(r, out, 3),
            4 => self.slot_displays(r, out, 5),
            _ => Err(Error::Invalid("recipe display type")),
        }
    }

    /// `RecipeDisplayEntry`: id, display, group, book category, crafting requirements.
    fn display_entry(&mut self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        io::varint(r, out)?;
        self.recipe_display(r, out)?;
        io::varint(r, out)?;
        io::varint(r, out)?;
        if io::boolean(r, out)? {
            let n = io::len(r, 1 << 16, 1)?;
            io::write_len(out, n);
            for _ in 0..n {
                item_set(r, out)?;
            }
        }
        Ok(())
    }
}

/// `ItemCost`: item id, count, exact component predicate.
fn item_cost(
    r: &mut Reader<'_>,
    out: &mut Vec<u8>,
    maps: &dyn Maps,
    refs: &mut Vec<Ref>,
) -> Result<()> {
    write_varint(out, g::ITEM.older(r.varint()?).unwrap_or(1));
    io::varint(r, out)?;
    items::exact_to_old(r, out, maps, refs)
}

#[derive(Debug)]
struct Serverbound;

impl ServerboundStep for Serverbound {
    fn translate(
        &mut self,
        state: State,
        body: &[u8],
        out: &mut Vec<u8>,
        _extra: &mut Vec<Vec<u8>>,
    ) -> Result<bool> {
        let Some(table) = packets(state, false) else {
            out.extend_from_slice(body);
            return Ok(true);
        };
        let mut r = Reader::new(body);
        let id = r.varint()?;
        let new_id = table
            .newer(id)
            .ok_or(Error::Invalid("packet unknown to the server's version"))?;
        write_varint(out, new_id);
        match state {
            State::Configuration if id == ocs::SELECT_KNOWN_PACKS => {
                common::known_packs(&mut r, out, g::PROTOCOL, g::NEXT_PROTOCOL)?;
            }
            State::Play if id == ops::PLAYER_ACTION => {
                // 26.4 inserted CANCEL_USE_ITEM at 7.
                let action = r.varint()?;
                write_varint(
                    out,
                    if action >= 7 {
                        action.saturating_add(1)
                    } else {
                        action
                    },
                );
                out.extend_from_slice(r.take_rest());
            }
            State::Play if id == ops::CONTAINER_CLICK => {
                common::hashed_click(&g::TABLES, &mut r, out, |id| {
                    g::DATA_COMPONENT_TYPE.newer(id)
                })?;
                r.finish(id)?;
            }
            State::Play if id == ops::SET_CREATIVE_MODE_SLOT => {
                io::bytes(&mut r, out, 2)?;
                return Ok(portable::creative_stack(&g::TABLES, &mut r, out));
            }
            _ => out.extend_from_slice(r.take_rest()),
        }
        Ok(true)
    }
}
