//! Player input: the auth input packet and its optional fields.

use super::input;
use crate::io::{self, Reader, Result};
use crate::version::Version;

/// The fields of `player_auth_input` the frontend uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AuthInput {
    pub pitch: f32,
    pub yaw: f32,
    /// Eye position.
    pub position: [f32; 3],
    /// Movement keys: x left (+) / right (-), y forward (+) / back (-).
    pub move_vector: [f32; 2],
    pub head_yaw: f32,
    /// Input flag bits (index = flag id).
    pub flags: u128,
    pub tick: u64,
    pub delta: [f32; 3],
}

impl AuthInput {
    /// Whether flag `bit` is set.
    pub fn has(&self, bit: u32) -> bool {
        self.flags.wrapping_shr(bit) & 1 != 0
    }
}

/// Reads the leading fields of `player_auth_input` (the rest is not needed).
pub fn read_auth_input(body: &[u8], v: &Version) -> Result<AuthInput> {
    let mut r = Reader::new(body);
    let pitch = r.f32()?;
    let yaw = r.f32()?;
    let position = r.vec3()?;
    let move_vector = [r.f32()?, r.f32()?];
    let head_yaw = r.f32()?;
    let n = if !v.before_26_50() || r.bool()? {
        r.varu32()?
    } else {
        0
    };
    if n > input::COUNT {
        return Err(io::Error::TooLong("input flags"));
    }
    let mut flags = 0u128;
    for _ in 0..n {
        let bit = r.vari32()?;
        let bit = u32::try_from(bit).map_err(|_| io::Error::Invalid("input flag"))?;
        if bit >= input::COUNT {
            return Err(io::Error::Invalid("input flag"));
        }
        flags |= 1u128.wrapping_shl(bit);
    }
    let _input_mode = r.varu32()?;
    let _play_mode = r.varu32()?;
    let _interaction_model = r.vari32()?;
    let _interact_rot = [r.f32()?, r.f32()?];
    let tick = r.varu64()?;
    let delta = r.vec3()?;
    for v in position
        .iter()
        .chain(&delta)
        .chain(&move_vector)
        .chain(&[pitch, yaw, head_yaw])
    {
        if !v.is_finite() {
            return Err(io::Error::Invalid("non-finite movement"));
        }
    }
    Ok(AuthInput {
        pitch,
        yaw,
        position,
        move_vector,
        head_yaw,
        flags,
        tick,
        delta,
    })
}

/// Writes `player_auth_input` (test client): movement and block actions, no other optional
/// parts.
pub fn write_auth_input(i: &AuthInput, v: &Version, blocks: &[(i32, [i32; 3], i32)]) -> Vec<u8> {
    write_auth_input_with(i, v, blocks, None)
}

/// A block use of the test client: action, position, face, hotbar slot, click position and the
/// Bedrock block the client sees.
pub type UseItemData = (u32, [i32; 3], u8, i32, [f32; 3], u32);

/// Encodes the use item data of a transaction (read by `read_use_item`).
pub fn write_use_item(out: &mut Vec<u8>, v: &Version, data: UseItemData) {
    // Player input, holding air (not checked).
    write_use_item_with(out, v, data, 1, &[0; 8]);
}

/// [`write_use_item`] with its trigger and the encoded item the client holds.
pub fn write_use_item_with(
    out: &mut Vec<u8>,
    v: &Version,
    data: UseItemData,
    trigger: u8,
    held: &[u8],
) {
    let (action, pos, face, hotbar, click, block) = data;
    io::write_vari32(out, i32::try_from(action).unwrap_or(0));
    out.push(trigger);
    io::write_block_pos(out, pos);
    out.push(face);
    io::write_vari32(out, hotbar);
    if !v.before_26_50() {
        out.push(0); // main hand
    }
    out.extend_from_slice(held);
    io::write_vec3(out, [0.0; 3]);
    io::write_vec3(out, click);
    io::write_varu32(out, block);
    out.push(0);
    out.push(0);
}

/// Encodes `player_auth_input` with block actions and an item interaction (test client).
pub fn write_auth_input_with(
    i: &AuthInput,
    v: &Version,
    blocks: &[(i32, [i32; 3], i32)],
    interaction: Option<UseItemData>,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&i.pitch.to_le_bytes());
    out.extend_from_slice(&i.yaw.to_le_bytes());
    io::write_vec3(&mut out, i.position);
    for m in i.move_vector {
        out.extend_from_slice(&m.to_le_bytes());
    }
    out.extend_from_slice(&i.head_yaw.to_le_bytes());
    if v.before_26_50() {
        out.push(1);
    }
    let bits: Vec<u32> = (0..input::COUNT).filter(|&b| i.has(b)).collect();
    io::write_len(&mut out, bits.len());
    for b in bits {
        io::write_vari32(&mut out, i32::try_from(b).unwrap_or(0));
    }
    io::write_varu32(&mut out, 1);
    io::write_varu32(&mut out, 0);
    io::write_vari32(&mut out, 0);
    out.extend_from_slice(&[0; 8]);
    io::write_varu64(&mut out, i.tick);
    io::write_vec3(&mut out, i.delta);
    write_optional_flag(&mut out, interaction.is_some(), v);
    if let Some(data) = interaction {
        io::write_vari32(&mut out, 0); // legacy request id
        out.push(0); // no legacy slots
        if v.before_26_50() {
            write_optional_flag(&mut out, true, v);
        }
        io::write_varu32(&mut out, 0); // no inventory actions
        write_use_item(&mut out, v, data);
    }
    write_optional_flag(&mut out, false, v); // item stack request
    write_optional_flag(&mut out, !blocks.is_empty(), v);
    if !blocks.is_empty() {
        io::write_len(&mut out, blocks.len());
        for (a, pos, face) in blocks {
            io::write_vari32(&mut out, *a);
            io::write_block_pos(&mut out, *pos);
            io::write_vari32(&mut out, *face);
        }
    }
    write_optional_flag(&mut out, false, v); // vehicle rotation
    write_optional_flag(&mut out, false, v); // predicted vehicle
    out.extend_from_slice(&[0; 8 + 12 + 8]);
    out
}

/// The presence flag of an optional field (inside an always-present outer optional before
/// 1.26.50).
pub fn write_optional_flag(out: &mut Vec<u8>, present: bool, v: &Version) {
    if v.before_26_50() {
        out.push(1);
    }
    out.push(u8::from(present));
}

/// Reads the presence flag of an optional field (see [`write_optional_flag`]).
pub(super) fn read_optional_flag(r: &mut Reader<'_>, v: &Version) -> Result<bool> {
    Ok((!v.before_26_50() || r.bool()?) && r.bool()?)
}

// ---- Gameplay -----------------------------------------------------------------------------------
