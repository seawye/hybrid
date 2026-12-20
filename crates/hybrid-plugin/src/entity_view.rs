//! [`EntityView`]: how one player sees a real entity ([`crate::Player::entity_view`]).

use crate::error::{Error, ErrorCode, Result};

/// How one player sees a real entity, otherwise than the others: each value set here replaces
/// the entity's own for that player; unset ones show the entity's own. The server keeps it
/// over the entity leaving and coming back into range, respawns and world changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntityView {
    /// Glowing outline.
    pub glowing: Option<bool>,
    /// Invisible.
    pub invisible: Option<bool>,
    /// Burning (without taking damage).
    pub on_fire: Option<bool>,
    /// Sneaking (also hides its name behind blocks).
    pub sneaking: Option<bool>,
    /// Sprinting.
    pub sprinting: Option<bool>,
    /// Swimming.
    pub swimming: Option<bool>,
    /// Flying with elytra.
    pub fall_flying: Option<bool>,
    /// Its name as plain text; `Some(None)` shows none.
    pub custom_name: Option<Option<String>>,
    /// Whether its name shows without looking at it.
    pub custom_name_visible: Option<bool>,
    /// Silent.
    pub silent: Option<bool>,
    /// Without gravity.
    pub no_gravity: Option<bool>,
    /// Frozen ticks (powder snow).
    pub ticks_frozen: Option<i32>,
    /// A pose name such as `sleeping`, `crouching` or `swimming`.
    pub pose: Option<String>,
}

/// NBT tag types.
const BYTE: u8 = 1;
const INT: u8 = 3;
const STRING: u8 = 8;
const COMPOUND: u8 = 10;

/// Appends a string as NBT writes it (length and modified UTF-8).
fn string(out: &mut Vec<u8>, s: &str) -> Result<()> {
    let mut bytes = Vec::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\0' => bytes.extend_from_slice(&[0xC0, 0x80]),
            c if u32::from(c) > 0xFFFF => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    let u = *unit;
                    bytes.extend_from_slice(&[
                        0xE0 | u8::try_from(u >> 12).unwrap_or(0),
                        0x80 | u8::try_from((u >> 6) & 0x3F).unwrap_or(0),
                        0x80 | u8::try_from(u & 0x3F).unwrap_or(0),
                    ]);
                }
            }
            c => bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    let len = u16::try_from(bytes.len())
        .map_err(|_| Error::new(ErrorCode::InvalidArgument, "the text is too long"))?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&bytes);
    Ok(())
}

impl EntityView {
    /// The view as the binary NBT `hybrid.client.entity_view` takes; empty for a view that
    /// sets nothing (the entity as it is).
    pub fn nbt(&self) -> Result<Vec<u8>> {
        let mut out = vec![COMPOUND, 0, 0];
        let flags = [
            ("Glowing", self.glowing),
            ("Invisible", self.invisible),
            ("HasVisualFire", self.on_fire),
            ("Sneaking", self.sneaking),
            ("Sprinting", self.sprinting),
            ("Swimming", self.swimming),
            ("FallFlying", self.fall_flying),
            ("CustomNameVisible", self.custom_name_visible),
            ("Silent", self.silent),
            ("NoGravity", self.no_gravity),
        ];
        for (key, value) in flags {
            if let Some(on) = value {
                out.push(BYTE);
                string(&mut out, key)?;
                out.push(u8::from(on));
            }
        }
        if let Some(name) = &self.custom_name {
            out.push(STRING);
            string(&mut out, "CustomName")?;
            string(&mut out, name.as_deref().unwrap_or(""))?;
        }
        if let Some(ticks) = self.ticks_frozen {
            out.push(INT);
            string(&mut out, "TicksFrozen")?;
            out.extend_from_slice(&ticks.to_be_bytes());
        }
        if let Some(pose) = &self.pose {
            out.push(STRING);
            string(&mut out, "Pose")?;
            string(&mut out, pose)?;
        }
        if out.len() == 3 {
            return Ok(Vec::new());
        }
        out.push(0);
        Ok(out)
    }
}
