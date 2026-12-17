//! Block actions, entity, sound, dimension, camera, form, map and book packets.

use super::{
    Metadata, StackRequest, Transaction, entity_flags, game_rule_bool, input, meta, read_block_pos,
    read_inventory_actions, read_legacy_slots, read_optional_flag, read_stack_request,
    read_use_item,
};
use crate::io::{self, Reader, Result};
use crate::version::Version;

/// A block action of `player_auth_input`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockAction {
    pub action: i32,
    pub pos: [i32; 3],
    pub face: i32,
}

/// The optional tail of `player_auth_input`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AuthInputExtra {
    pub item_interaction: Option<Transaction>,
    pub stack_request: Option<StackRequest>,
    pub block_actions: Vec<BlockAction>,
    /// Pitch and yaw of the vehicle the client predicts.
    pub vehicle_rotation: Option<[f32; 2]>,
}

/// Reads the optional parts of `player_auth_input` after the movement fields.
pub fn read_auth_input_extra(body: &[u8], v: &Version) -> Result<AuthInputExtra> {
    let mut r = Reader::new(body);
    // Skip the fixed fields read by `read_auth_input`.
    r.take(4 * 2 + 12 + 8 + 4)?;
    let n = if !v.before_26_50() || r.bool()? {
        r.len("input flags", usize::try_from(input::COUNT).unwrap_or(0))?
    } else {
        0
    };
    for _ in 0..n {
        r.vari32()?;
    }
    r.varu32()?;
    r.varu32()?;
    r.vari32()?;
    r.take(8)?;
    r.varu64()?;
    r.vec3()?;
    let mut extra = AuthInputExtra::default();
    if read_optional_flag(&mut r, v)? {
        read_legacy_slots(&mut r)?;
        // Before 1.26.50 the actions are an optional inside an optional.
        if !v.before_26_50() || read_optional_flag(&mut r, v)? {
            read_inventory_actions(&mut r, v)?;
        }
        extra.item_interaction = Some(read_use_item(&mut r, v)?);
    }
    if read_optional_flag(&mut r, v)? {
        extra.stack_request = Some(read_stack_request(&mut r, v)?);
    }
    if read_optional_flag(&mut r, v)? {
        let n = r.len("block actions", 64)?;
        for _ in 0..n {
            let action = r.vari32()?;
            let pos = read_block_pos(&mut r)?;
            let face = r.vari32()?;
            extra.block_actions.push(BlockAction { action, pos, face });
        }
    }
    if read_optional_flag(&mut r, v)? {
        extra.vehicle_rotation = Some([r.f32()?, r.f32()?]);
    }
    Ok(extra)
}

/// Reads `player_action`: action, block position and face.
pub fn read_player_action(body: &[u8]) -> Result<(i32, [i32; 3], i32)> {
    let mut r = Reader::new(body);
    r.varu64()?;
    let action = r.vari32()?;
    let pos = read_block_pos(&mut r)?;
    let _result = read_block_pos(&mut r)?;
    let face = r.vari32()?;
    Ok((action, pos, face))
}

/// `player_action` from the server: only the dimension change ack uses it.
pub fn player_action(runtime: u64, action: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    io::write_varu64(&mut out, runtime);
    io::write_vari32(&mut out, action);
    io::write_block_pos(&mut out, [0; 3]);
    io::write_block_pos(&mut out, [0; 3]);
    io::write_vari32(&mut out, 0);
    out
}

/// `set_actor_link` (kind 0 remove, 1 rider, 2 passenger).
pub fn set_actor_link(ridden: i64, rider: i64, kind: u8, immediate: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(24);
    io::write_vari64(&mut out, ridden);
    io::write_vari64(&mut out, rider);
    out.push(kind);
    out.push(u8::from(immediate));
    out.push(1); // rider initiated
    out.extend_from_slice(&0f32.to_le_bytes()); // vehicle angular velocity
    out
}

/// `spawn_particle_effect` of a vanilla particle effect without MoLang variables.
pub fn spawn_particle_effect(dimension: u8, pos: [f32; 3], name: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len().saturating_add(24));
    out.push(dimension);
    io::write_vari64(&mut out, -1);
    io::write_vec3(&mut out, pos);
    io::write_str(&mut out, name);
    out.push(0); // no MoLang variables
    out
}

/// Reads `interact`: action and target runtime id.
pub fn read_interact(body: &[u8]) -> Result<(u8, u64)> {
    let mut r = Reader::new(body);
    Ok((r.u8()?, r.varu64()?))
}

/// Reads `lectern_update`: the page (spread of two pages) and the lectern's position.
pub fn read_lectern_update(body: &[u8]) -> Result<(u8, [i32; 3])> {
    let mut r = Reader::new(body);
    let page = r.u8()?;
    let _count = r.u8()?;
    Ok((page, read_block_pos(&mut r)?))
}

/// Reads `player_toggle_crafter_slot_request`: the crafter, the slot and whether it is now
/// disabled.
pub fn read_toggle_crafter_slot(body: &[u8]) -> Result<([i32; 3], u8, bool)> {
    let mut r = Reader::new(body);
    let mut pos = [0i32; 3];
    for p in &mut pos {
        *p = i32::from_le_bytes(r.array::<4>()?);
    }
    Ok((pos, r.u8()?, r.bool()?))
}

/// Reads `block_pick_request`: the block position.
pub fn read_block_pick(body: &[u8]) -> Result<[i32; 3]> {
    read_block_pos(&mut Reader::new(body))
}

/// `add_item_actor` from a pre-encoded `ItemInstance`.
pub fn add_item_actor(entity_id: i64, item: &[u8], pos: [f32; 3], vel: [f32; 3]) -> Vec<u8> {
    let mut out = Vec::with_capacity(item.len().saturating_add(48));
    io::write_vari64(&mut out, entity_id);
    io::write_varu64(&mut out, u64::try_from(entity_id).unwrap_or(0));
    out.extend_from_slice(item);
    io::write_vec3(&mut out, pos);
    io::write_vec3(&mut out, vel);
    Metadata::default()
        .long(meta::FLAGS, entity_flags(false, false) & !name_flags())
        .write(&mut out);
    out.push(0); // not from fishing
    out
}

fn name_flags() -> i64 {
    1i64.wrapping_shl(meta::FLAG_ALWAYS_SHOW_NAME) | 1i64.wrapping_shl(meta::FLAG_SHOW_NAME)
}

/// `take_item_actor`.
pub fn take_item_actor(item: u64, taker: u64) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_varu64(&mut out, item);
    io::write_varu64(&mut out, taker);
    out
}

/// `set_actor_data`.
pub fn set_actor_data(runtime_id: u64, metadata: &Metadata) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_varu64(&mut out, runtime_id);
    metadata.write(&mut out);
    out.extend_from_slice(&[0, 0]); // no entity properties
    io::write_varu64(&mut out, 0);
    out
}

/// `set_actor_motion`.
pub fn set_actor_motion(runtime_id: u64, vel: [f32; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_varu64(&mut out, runtime_id);
    io::write_vec3(&mut out, vel);
    io::write_varu64(&mut out, 0);
    out
}

/// `animate` (1 = swing arm, 4 = critical hit, 3 = wake up).
pub fn animate(action: u8, runtime_id: u64, v: &Version) -> Vec<u8> {
    let mut out = vec![action];
    io::write_varu64(&mut out, runtime_id);
    out.extend_from_slice(&0f32.to_le_bytes());
    out.push(0); // no swing source
    if !v.before_26_60() {
        out.push(0); // main hand
    }
    out
}

/// `actor_event`.
pub fn actor_event(runtime_id: u64, event: u8, data: i32) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_varu64(&mut out, runtime_id);
    out.push(event);
    io::write_vari32(&mut out, data);
    out.push(0);
    out
}

/// `stop_sound`: one sound by name, or all.
pub fn stop_sound(name: &str, all: bool) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_str(&mut out, name);
    out.push(u8::from(all));
    out.push(0); // not the legacy music
    out
}

/// `toast_request`.
pub fn toast_request(title: &str, message: &str) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_str(&mut out, title);
    io::write_str(&mut out, message);
    out
}

/// `transfer` to another server.
pub fn transfer(host: &str, port: u16, v: &Version) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_str(&mut out, host);
    out.extend_from_slice(&port.to_le_bytes());
    out.push(0); // no world reload
    out.push(0); // no gathering
    if !v.before_26_70() {
        out.push(0); // no UI options
    }
    out
}

/// `level_event`.
pub fn level_event(event: i32, pos: [f32; 3], data: i32) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_vari32(&mut out, event);
    io::write_vec3(&mut out, pos);
    io::write_vari32(&mut out, data);
    out
}

/// `level_sound_event` without an entity (e.g. `break` with a block runtime id).
pub fn level_sound_event(sound: &str, pos: [f32; 3], data: i32) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_str(&mut out, sound);
    io::write_vec3(&mut out, pos);
    io::write_vari32(&mut out, data);
    io::write_str(&mut out, "");
    out.push(0); // not a baby mob
    out.push(0); // relative volume
    out.extend_from_slice(&(-1i64).to_le_bytes());
    out.push(0); // no fire position
    out
}

/// `play_sound`.
pub fn play_sound(name: &str, pos: [f32; 3], volume: f32, pitch: f32, v: &Version) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_str(&mut out, name);
    let eighths = pos.map(|v| crate::num::floor_i32(f64::from(v) * 8.0));
    io::write_block_pos(&mut out, eighths);
    out.extend_from_slice(&volume.to_le_bytes());
    out.extend_from_slice(&pitch.to_le_bytes());
    io::write_vari32(&mut out, 0); // loop count
    if v.before_26_50() {
        out.push(0); // no handle
    } else {
        out.extend_from_slice(&[0, 0, 0]); // in range only, no handle, no playback position
    }
    if !v.before_26_70() {
        out.extend_from_slice(&[0, 0]); // no start delay, not attached to an entity
    }
    out
}

/// `set_time`.
pub fn set_time(time: i32) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_vari32(&mut out, time);
    out
}

/// `game_rules_changed` with one boolean rule.
pub fn game_rule_changed(name: &str, value: bool) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_varu32(&mut out, 1);
    game_rule_bool(&mut out, name, value);
    out
}

/// `show_credits` (status 0: start).
pub fn show_credits(runtime_id: u64, status: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(12);
    io::write_varu64(&mut out, runtime_id);
    io::write_vari32(&mut out, status);
    out
}

/// Reads `show_credits`: the status (1: the client finished or skipped the credits).
pub fn read_show_credits(body: &[u8]) -> Result<i32> {
    let mut r = Reader::new(body);
    r.varu64()?;
    r.vari32()
}

/// `movement_effect` of type `kind` (0: glide boost) for `duration` ticks.
pub fn movement_effect(runtime_id: u64, kind: i32, duration: i32, tick: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(20);
    io::write_varu64(&mut out, runtime_id);
    io::write_vari32(&mut out, kind);
    io::write_vari32(&mut out, duration);
    io::write_varu64(&mut out, tick);
    out
}

/// Reads `position_tracking_db_client_request`: the tracking id of a query (action 0).
pub fn read_tracking_request(body: &[u8]) -> Result<Option<i32>> {
    let mut r = Reader::new(body);
    let action = r.u8()?;
    let id = r.vari32()?;
    Ok((action == 0).then_some(id))
}

/// `position_tracking_db_server_broadcast`: the position of a tracking id (lodestone
/// compasses), or `None`: not found.
pub fn tracking_broadcast(id: i32, target: Option<(i32, [i32; 3])>) -> Vec<u8> {
    let mut out = Vec::with_capacity(96);
    out.push(if target.is_some() { 0 } else { 2 });
    io::write_vari32(&mut out, id);
    let mut c = crate::nbt::Compound::default();
    let (dim, pos) = target.unwrap_or_default();
    c.int("dim", dim)
        .string("id", &format!("0x{id:08X}"))
        .int_list("pos", &pos)
        .byte("status", if target.is_some() { 0 } else { 2 })
        .byte("version", 1);
    out.extend_from_slice(&c.root());
    out
}

/// `set_difficulty`.
pub fn set_difficulty(difficulty: u32) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_varu32(&mut out, difficulty);
    out
}

/// One attribute of `update_attributes`.
#[derive(Debug, Clone, Copy)]
pub struct Attribute<'a> {
    pub name: &'a str,
    pub min: f32,
    pub max: f32,
    pub value: f32,
    pub default: f32,
}

/// `update_attributes`.
pub fn update_attributes(runtime_id: u64, attributes: &[Attribute<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_varu64(&mut out, runtime_id);
    io::write_len(&mut out, attributes.len());
    for a in attributes {
        for v in [a.min, a.max, a.value, a.min, a.max, a.default] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        io::write_str(&mut out, a.name);
        io::write_varu32(&mut out, 0);
    }
    io::write_varu64(&mut out, 0);
    out
}

/// `respawn` (state 0 searching, 1 ready, 2 client ready).
pub fn respawn(pos: [f32; 3], state: u8, runtime_id: u64) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_vec3(&mut out, pos);
    out.push(state);
    io::write_varu64(&mut out, runtime_id);
    out
}

/// Reads `respawn` from the client: the state.
pub fn read_respawn_state(body: &[u8]) -> Result<u8> {
    let mut r = Reader::new(body);
    r.vec3()?;
    r.u8()
}

/// `change_dimension`.
pub fn change_dimension(dimension: i32, pos: [f32; 3], respawn: bool) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_vari32(&mut out, dimension);
    io::write_vec3(&mut out, pos);
    out.push(u8::from(respawn));
    out.push(0); // no loading screen id
    out
}

/// `death_info`.
pub fn death_info(cause: &str) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_str(&mut out, cause);
    io::write_varu32(&mut out, 0);
    out
}

/// `set_spawn_position` (type 1: world spawn).
pub fn set_spawn_position(pos: [i32; 3], dimension: i32) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_vari32(&mut out, 1);
    io::write_block_pos(&mut out, pos);
    io::write_vari32(&mut out, dimension);
    io::write_block_pos(&mut out, pos);
    out
}

/// `mob_effect` (operation 1 add, 2 modify, 3 remove).
pub fn mob_effect(
    runtime_id: u64,
    operation: u8,
    effect: i32,
    amplifier: i32,
    particles: bool,
    duration: i32,
) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_varu64(&mut out, runtime_id);
    out.push(operation);
    io::write_vari32(&mut out, effect);
    io::write_vari32(&mut out, amplifier);
    out.push(u8::from(particles));
    io::write_vari32(&mut out, duration);
    io::write_varu64(&mut out, 0);
    out.push(0);
    out
}

/// `set_title` (0 clear, 1 reset, 2 title, 3 subtitle, 4 action bar, 5 durations).
pub fn set_title(action: i32, text: &str, times: [i32; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_vari32(&mut out, action);
    io::write_str(&mut out, text);
    for t in times {
        io::write_vari32(&mut out, t);
    }
    for _ in 0..3 {
        io::write_str(&mut out, "");
    }
    out
}

/// `update_client_input_locks` (a bit set of locked inputs).
pub fn input_locks(locks: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    io::write_varu32(&mut out, locks);
    out
}

/// The input lock of jumping.
pub const LOCK_JUMP: u32 = 1 << 6;

/// Camera preset ids of [`camera_presets`].
pub mod camera {
    pub const FIRST_PERSON: u32 = 0;
    pub const FREE: u32 = 1;
}

/// `camera_presets` (1.26.60 layout): the vanilla first-person and free presets, without
/// overrides.
pub fn camera_presets() -> Vec<u8> {
    let mut out = Vec::with_capacity(96);
    io::write_varu32(&mut out, 2);
    for name in ["minecraft:first_person", "minecraft:free"] {
        io::write_str(&mut out, name);
        io::write_str(&mut out, ""); // parent
        // 20 absent optional overrides (position ... control scheme), no inherited starting
        // rotation and no starting rotation.
        out.extend_from_slice(&[0; 22]);
    }
    out
}

/// `camera_instruction` (1.26.60 layout) setting a preset: at `pos` with `rot` (pitch, yaw)
/// eased linearly over `ease` seconds, or the plain preset (`None`) as the new default.
pub fn camera_set(preset: u32, view: Option<([f32; 3], [f32; 2], f32)>) -> Vec<u8> {
    let mut out = Vec::with_capacity(48);
    out.push(1); // set
    out.extend_from_slice(&preset.to_le_bytes());
    if let Some((pos, rot, ease)) = view {
        out.extend_from_slice(&[1, 0]); // linear ease
        out.extend_from_slice(&ease.to_le_bytes());
        out.push(1);
        io::write_vec3(&mut out, pos);
        out.push(1);
        for v in rot {
            out.extend_from_slice(&v.to_le_bytes());
        }
        // No facing, view offset, entity offset or default flag.
        out.extend_from_slice(&[0; 4]);
    } else {
        // No ease, position, rotation, facing, view offset or entity offset; default.
        out.extend_from_slice(&[0; 6]);
        out.extend_from_slice(&[1, 1]);
    }
    out.push(0); // ignore starting values component
    // No clear, fade, target, remove target, field of view, spline, attach or detach.
    out.extend_from_slice(&[0; 8]);
    out
}

/// `camera_instruction` (1.26.60 layout) clearing the camera back to the player's own.
pub fn camera_clear() -> Vec<u8> {
    let mut out = vec![0, 1, 1];
    // No fade, target, remove target, field of view, spline, attach or detach.
    out.extend_from_slice(&[0; 7]);
    out
}

/// `boss_event` show (0), hide (2), health (4) or title (5).
pub fn boss_event(
    entity_id: i64,
    event: u8,
    title: &str,
    health: f32,
    colour: u8,
    v: &Version,
) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_vari64(&mut out, entity_id);
    if v.before_26_50() {
        io::write_vari64(&mut out, 0); // player id
    }
    out.push(event);
    io::write_str(&mut out, title);
    io::write_str(&mut out, title);
    out.extend_from_slice(&health.to_le_bytes());
    out.push(colour);
    out.push(0);
    out
}

/// `modal_form_request`.
pub fn modal_form_request(id: u32, json: &str) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_varu32(&mut out, id);
    io::write_str(&mut out, json);
    out
}

/// Reads `modal_form_response`: form id and the response JSON (`None` when closed).
pub fn read_modal_form_response(body: &[u8]) -> Result<(u32, Option<String>)> {
    let mut r = Reader::new(body);
    let id = r.varu32()?;
    let data = if r.bool()? {
        Some(r.string("form response", 64 << 10)?.to_owned())
    } else {
        None
    };
    Ok((id, data))
}

/// `player_skin`.
pub fn player_skin(uuid: u128, skin: &crate::skin::Skin, v: &Version) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_uuid(&mut out, uuid);
    skin.write(&mut out, v);
    io::write_str(&mut out, "");
    io::write_str(&mut out, "");
    out
}

// ---- Utility items ------------------------------------------------------------------------------

/// `player_start_item_cooldown`: a cool-down category and its duration in ticks.
pub fn start_item_cooldown(category: &str, ticks: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(category.len().saturating_add(8));
    io::write_str(&mut out, category);
    io::write_vari32(&mut out, ticks);
    out
}

/// One map decoration (`MapDecoration`): image, rotation, position, label and colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapDecoration {
    pub image: u8,
    pub rotation: u8,
    pub x: u8,
    pub y: u8,
    pub label: String,
    /// ARGB.
    pub color: u32,
}

/// What `clientbound_map_item_data` carries besides the map id.
#[derive(Debug, Clone, Default)]
pub struct MapUpdate<'a> {
    pub dimension: u8,
    pub locked: bool,
    pub scale: u8,
    pub decorations: Option<&'a [MapDecoration]>,
    /// Start x, start y, width, height and the ARGB pixels of the rectangle (row by row).
    pub texture: Option<(u8, u8, u8, u8, &'a [u32])>,
}

/// `clientbound_map_item_data` (the optional-field layout of all supported protocols): the
/// map tracks itself (`MapsIncludedIn`, required since 1.19.50); each decoration gets a
/// tracked object as Bedrock needs one to show it.
pub fn map_item_data(map_id: i64, u: &MapUpdate<'_>) -> Vec<u8> {
    let pixels = u.texture.map_or(0, |t| t.4.len());
    let mut out = Vec::with_capacity(pixels.saturating_mul(4).saturating_add(64));
    io::write_vari64(&mut out, map_id);
    out.push(u.dimension);
    out.push(u8::from(u.locked));
    io::write_block_pos(&mut out, [0, 0, 0]);
    out.push(1);
    io::write_varu32(&mut out, 1);
    io::write_vari64(&mut out, map_id);
    out.push(1);
    out.push(u.scale);
    match u.decorations {
        Some(list) => {
            out.push(1);
            io::write_len(&mut out, list.len());
            for i in 0..list.len() {
                // Type entity, the entity id, no block.
                out.extend_from_slice(&0i32.to_le_bytes());
                out.push(1);
                io::write_vari64(&mut out, i64::try_from(i).unwrap_or(0));
                out.push(0);
            }
            out.push(1);
            io::write_len(&mut out, list.len());
            for d in list {
                out.extend_from_slice(&[d.image, d.rotation, d.x, d.y]);
                io::write_str(&mut out, &d.label);
                out.extend_from_slice(&d.color.to_le_bytes());
            }
        }
        None => out.extend_from_slice(&[0, 0]),
    }
    match u.texture {
        Some((x, y, w, h, colors)) => {
            for v in [w, h, x, y] {
                out.push(1);
                io::write_vari32(&mut out, i32::from(v));
            }
            out.push(1);
            io::write_len(&mut out, colors.len());
            for c in colors {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        None => out.extend_from_slice(&[0; 5]),
    }
    out
}

/// Reads the map id of `map_info_request` (the client's pixel hints are not needed).
pub fn read_map_info_request(body: &[u8]) -> Result<i64> {
    Reader::new(body).vari64()
}

/// A `book_edit` action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookAction {
    ReplacePage { page: i32, text: String },
    AddPage { page: i32, text: String },
    DeletePage { page: i32 },
    SwapPages { a: i32, b: i32 },
    Sign { title: String },
}

/// Most bytes of a page or title string from the client (Java pages hold 1024 characters).
const MAX_BOOK_TEXT: usize = 1024 * 4;

/// Reads `book_edit`: the inventory slot and the action.
pub fn read_book_edit(body: &[u8]) -> Result<(i32, BookAction)> {
    let mut r = Reader::new(body);
    let slot = r.vari32()?;
    let action = r.varu32()?;
    let action = match action {
        0 | 1 => {
            let page = r.vari32()?;
            let text = r.string("book page", MAX_BOOK_TEXT)?.to_owned();
            r.string("book photo", MAX_BOOK_TEXT)?;
            if action == 0 {
                BookAction::ReplacePage { page, text }
            } else {
                BookAction::AddPage { page, text }
            }
        }
        2 => BookAction::DeletePage { page: r.vari32()? },
        3 => BookAction::SwapPages {
            a: r.vari32()?,
            b: r.vari32()?,
        },
        4 => {
            let title = r.string("book title", MAX_BOOK_TEXT)?.to_owned();
            r.string("book author", MAX_BOOK_TEXT)?;
            r.string("book xuid", MAX_BOOK_TEXT)?;
            BookAction::Sign { title }
        }
        _ => return Err(io::Error::Invalid("book edit action")),
    };
    Ok((slot, action))
}
