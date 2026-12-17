//! Java's binary encoding as the mod writes it: big-endian numbers and `VarInt` lengths.

/// A message that ended early or broke a limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Malformed;

pub type Result<T> = std::result::Result<T, Malformed>;

/// Reads a byte slice from the front.
#[derive(Debug)]
pub struct Reader<'a> {
    buf: &'a [u8],
}

macro_rules! read_be {
    ($($name:ident: $ty:ty),*) => {$(
        pub fn $name(&mut self) -> Result<$ty> {
            Ok(<$ty>::from_be_bytes(self.array()?))
        }
    )*};
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Reader<'a> {
        Reader { buf }
    }

    /// The bytes not read yet.
    pub fn rest(&self) -> &'a [u8] {
        self.buf
    }

    pub fn remaining(&self) -> usize {
        self.buf.len()
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, tail) = self.buf.split_at_checked(n).ok_or(Malformed)?;
        self.buf = tail;
        Ok(head)
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let (head, tail) = self.buf.split_first_chunk::<N>().ok_or(Malformed)?;
        self.buf = tail;
        Ok(*head)
    }

    read_be!(u8: u8, i16: i16, i32: i32, i64: i64, u128: u128);

    /// A `VarInt` (at most 5 bytes).
    pub fn varint(&mut self) -> Result<i32> {
        let mut value: u32 = 0;
        for i in 0..5u32 {
            let b = self.u8()?;
            value |= u32::from(b & 0x7F).wrapping_shl(i.wrapping_mul(7));
            if b & 0x80 == 0 {
                return Ok(i32::from_ne_bytes(value.to_ne_bytes()));
            }
        }
        Err(Malformed)
    }

    /// A `VarInt` length of at most `max` elements of at least `min_elem_size` bytes each.
    pub fn len_prefix(&mut self, max: usize, min_elem_size: usize) -> Result<usize> {
        let len = usize::try_from(self.varint()?).map_err(|_| Malformed)?;
        if len > max || len.saturating_mul(min_elem_size) > self.remaining() {
            return Err(Malformed);
        }
        Ok(len)
    }

    /// A string of at most `max_chars` UTF-16 units.
    pub fn string(&mut self, max_chars: usize) -> Result<&'a str> {
        let len = self.len_prefix(max_chars.saturating_mul(3), 1)?;
        let s = std::str::from_utf8(self.take(len)?).map_err(|_| Malformed)?;
        if len > max_chars && s.encode_utf16().count() > max_chars {
            return Err(Malformed);
        }
        Ok(s)
    }
}

/// Appends a `VarInt`.
pub fn write_varint(out: &mut Vec<u8>, value: i32) {
    let mut v = u32::from_ne_bytes(value.to_ne_bytes());
    loop {
        let byte = u8::try_from(v & 0x7F).unwrap_or(0);
        v >>= 7;
        if v == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}
