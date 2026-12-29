//! Deterministic binary reader and writer for `scp:*` wire payloads.

use std::fmt;

/// Maximum `VarInt` bytes for a 32-bit unsigned value.
const MAX_VARINT_BYTES: usize = 5;
/// Maximum `VarLong` bytes for a 64-bit unsigned value.
const MAX_VARLONG_BYTES: usize = 10;

/// Wire decoding and encoding failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireError {
    /// Input buffer ended before the expected field could be read.
    UnexpectedEof,
    /// Trailing unread bytes remained after decoding a message.
    TrailingBytes(usize),
    /// Magic header did not equal [`crate::MAGIC`].
    BadMagic(u16),
    /// Schema version did not equal [`crate::SCHEMA_VERSION`].
    UnsupportedSchema(u16),
    /// Unknown message discriminator within the channel.
    UnknownMessageType { channel: &'static str, msg_type: u8 },
    /// Unknown or unsupported channel name.
    UnknownChannel(String),
    /// `VarInt` / `VarLong` exceeded canonical byte length or overflowed.
    MalformedVarInt,
    /// Boolean byte was neither `0` nor `1`.
    InvalidBool(u8),
    /// Invalid enum discriminant byte.
    InvalidEnum { kind: &'static str, value: u8 },
    /// UTF-8 decoding failed.
    InvalidUtf8,
    /// String or list exceeded its strict protocol limit.
    LengthLimitExceeded {
        field: &'static str,
        len: usize,
        max: usize,
    },
    /// Encoded payload exceeded transport limit.
    PayloadTooLarge { len: usize, max: usize },
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => f.write_str("unexpected end of wire buffer"),
            Self::TrailingBytes(n) => write!(f, "unexpected {n} trailing bytes in wire buffer"),
            Self::BadMagic(magic) => write!(f, "invalid wire magic: 0x{magic:04X}"),
            Self::UnsupportedSchema(v) => write!(f, "unsupported wire schema version: {v}"),
            Self::UnknownMessageType { channel, msg_type } => {
                write!(f, "unknown message type 0x{msg_type:02X} on {channel}")
            }
            Self::UnknownChannel(ch) => write!(f, "unknown scp channel: {ch}"),
            Self::MalformedVarInt => f.write_str("malformed VarInt/VarLong"),
            Self::InvalidBool(b) => write!(f, "invalid boolean byte: {b}"),
            Self::InvalidEnum { kind, value } => {
                write!(f, "invalid {kind} discriminant: {value}")
            }
            Self::InvalidUtf8 => f.write_str("invalid UTF-8 string"),
            Self::LengthLimitExceeded { field, len, max } => {
                write!(f, "field `{field}` length {len} exceeds maximum {max}")
            }
            Self::PayloadTooLarge { len, max } => {
                write!(f, "encoded payload size {len} exceeds limit {max}")
            }
        }
    }
}

impl std::error::Error for WireError {}

/// Deterministic big-endian + LEB128 buffer writer.
#[derive(Clone, Debug, Default)]
pub struct WireWriter {
    buf: Vec<u8>,
}

impl WireWriter {
    /// Creates an empty writer with preallocated capacity.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: Vec::with_capacity(capacity),
        }
    }

    /// Consumes the writer and returns the encoded bytes.
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    /// Borrows the encoded bytes so far.
    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }

    pub fn write_u8(&mut self, value: u8) {
        self.buf.push(value);
    }

    pub fn write_bool(&mut self, value: bool) {
        self.buf.push(u8::from(value));
    }

    pub fn write_u16(&mut self, value: u16) {
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_u32(&mut self, value: u32) {
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_u64(&mut self, value: u64) {
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_i32(&mut self, value: i32) {
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_f32(&mut self, value: f32) {
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_f64(&mut self, value: f64) {
        self.buf.extend_from_slice(&value.to_be_bytes());
    }

    pub fn write_bytes_fixed<const N: usize>(&mut self, bytes: &[u8; N]) {
        self.buf.extend_from_slice(bytes);
    }

    /// Writes an unsigned LEB128 32-bit `VarInt`.
    pub fn write_var_u32(&mut self, mut value: u32) {
        loop {
            let byte = (value & 0x7F) as u8;
            value >>= 7;
            if value == 0 {
                self.buf.push(byte);
                break;
            }
            self.buf.push(byte | 0x80);
        }
    }

    /// Writes an unsigned LEB128 64-bit `VarLong`.
    pub fn write_var_u64(&mut self, mut value: u64) {
        loop {
            let byte = (value & 0x7F) as u8;
            value >>= 7;
            if value == 0 {
                self.buf.push(byte);
                break;
            }
            self.buf.push(byte | 0x80);
        }
    }

    /// Writes a bounded `VarInt`-prefixed UTF-8 string.
    pub fn write_str(
        &mut self,
        field: &'static str,
        value: &str,
        max_bytes: usize,
    ) -> Result<(), WireError> {
        let len = value.len();
        if len > max_bytes {
            return Err(WireError::LengthLimitExceeded {
                field,
                len,
                max: max_bytes,
            });
        }
        let len_u32 = u32::try_from(len).map_err(|_| WireError::LengthLimitExceeded {
            field,
            len,
            max: max_bytes,
        })?;
        self.write_var_u32(len_u32);
        self.buf.extend_from_slice(value.as_bytes());
        Ok(())
    }
}

/// Zero-panic deterministic reader over a byte slice.
#[derive(Clone, Debug)]
pub struct WireReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> WireReader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    pub fn ensure_finished(&self) -> Result<(), WireError> {
        let rem = self.remaining();
        if rem == 0 {
            Ok(())
        } else {
            Err(WireError::TrailingBytes(rem))
        }
    }

    pub fn read_exact(&mut self, len: usize) -> Result<&'a [u8], WireError> {
        let end = self.pos.checked_add(len).ok_or(WireError::UnexpectedEof)?;
        let slice = self
            .buf
            .get(self.pos..end)
            .ok_or(WireError::UnexpectedEof)?;
        self.pos = end;
        Ok(slice)
    }

    pub fn read_u8(&mut self) -> Result<u8, WireError> {
        let slice = self.read_exact(1)?;
        Ok(slice[0])
    }

    pub fn read_bool(&mut self) -> Result<bool, WireError> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(WireError::InvalidBool(other)),
        }
    }

    pub fn read_u16(&mut self) -> Result<u16, WireError> {
        let slice = self.read_exact(2)?;
        let arr: [u8; 2] = slice.try_into().map_err(|_| WireError::UnexpectedEof)?;
        Ok(u16::from_be_bytes(arr))
    }

    pub fn read_u32(&mut self) -> Result<u32, WireError> {
        let slice = self.read_exact(4)?;
        let arr: [u8; 4] = slice.try_into().map_err(|_| WireError::UnexpectedEof)?;
        Ok(u32::from_be_bytes(arr))
    }

    pub fn read_u64(&mut self) -> Result<u64, WireError> {
        let slice = self.read_exact(8)?;
        let arr: [u8; 8] = slice.try_into().map_err(|_| WireError::UnexpectedEof)?;
        Ok(u64::from_be_bytes(arr))
    }

    pub fn read_i32(&mut self) -> Result<i32, WireError> {
        let slice = self.read_exact(4)?;
        let arr: [u8; 4] = slice.try_into().map_err(|_| WireError::UnexpectedEof)?;
        Ok(i32::from_be_bytes(arr))
    }

    pub fn read_f32(&mut self) -> Result<f32, WireError> {
        let slice = self.read_exact(4)?;
        let arr: [u8; 4] = slice.try_into().map_err(|_| WireError::UnexpectedEof)?;
        Ok(f32::from_be_bytes(arr))
    }

    pub fn read_f64(&mut self) -> Result<f64, WireError> {
        let slice = self.read_exact(8)?;
        let arr: [u8; 8] = slice.try_into().map_err(|_| WireError::UnexpectedEof)?;
        Ok(f64::from_be_bytes(arr))
    }

    pub fn read_bytes_fixed<const N: usize>(&mut self) -> Result<[u8; N], WireError> {
        let slice = self.read_exact(N)?;
        slice.try_into().map_err(|_| WireError::UnexpectedEof)
    }

    /// Reads an unsigned LEB128 32-bit `VarInt` (max 5 bytes, non-overflowing).
    pub fn read_var_u32(&mut self) -> Result<u32, WireError> {
        let mut result = 0u32;
        for index in 0..MAX_VARINT_BYTES {
            let byte = self.read_u8()?;
            if index == MAX_VARINT_BYTES - 1 && (byte & 0xF0) != 0 {
                return Err(WireError::MalformedVarInt);
            }
            result |= u32::from(byte & 0x7F) << (index * 7);
            if (byte & 0x80) == 0 {
                return Ok(result);
            }
        }
        Err(WireError::MalformedVarInt)
    }

    /// Reads an unsigned LEB128 64-bit `VarLong` (max 10 bytes, non-overflowing).
    pub fn read_var_u64(&mut self) -> Result<u64, WireError> {
        let mut result = 0u64;
        for index in 0..MAX_VARLONG_BYTES {
            let byte = self.read_u8()?;
            if index == MAX_VARLONG_BYTES - 1 && (byte & 0xFE) != 0 {
                return Err(WireError::MalformedVarInt);
            }
            result |= u64::from(byte & 0x7F) << (index * 7);
            if (byte & 0x80) == 0 {
                return Ok(result);
            }
        }
        Err(WireError::MalformedVarInt)
    }

    /// Reads a bounded `VarInt`-prefixed UTF-8 string.
    pub fn read_str(&mut self, field: &'static str, max_bytes: usize) -> Result<String, WireError> {
        let len = self.read_var_u32()? as usize;
        if len > max_bytes {
            return Err(WireError::LengthLimitExceeded {
                field,
                len,
                max: max_bytes,
            });
        }
        let bytes = self.read_exact(len)?;
        let s = std::str::from_utf8(bytes).map_err(|_| WireError::InvalidUtf8)?;
        Ok(s.to_owned())
    }

    /// Reads a bounded `VarInt`-prefixed count for a list.
    pub fn read_list_len(
        &mut self,
        field: &'static str,
        max_items: usize,
    ) -> Result<usize, WireError> {
        let count = self.read_var_u32()? as usize;
        if count > max_items {
            return Err(WireError::LengthLimitExceeded {
                field,
                len: count,
                max: max_items,
            });
        }
        Ok(count)
    }
}
