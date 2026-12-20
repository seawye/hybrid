//! Composite wire types shared by many packets.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "wire packing: Vanilla's casts of the packed velocity and LpVec3 encoding, bit for bit"
)]

use crate::codec::{Decode, DecodeLimited, Encode, Error, Reader, Result, write_len, write_varint};
use hybrid_base::jcast;
use hybrid_nbt::{Budget, Tag};
use std::fmt;

/// Vanilla's limit for strings without an explicit one (`readUtf()`).
pub const MAX_STRING: usize = 32767;

/// A namespaced identifier (`minecraft:stone`), validated like Vanilla's `Identifier`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Identifier(String);

impl Identifier {
    /// Parses and validates `namespace:path` (namespace defaults to `minecraft`).
    pub fn new(s: &str) -> Result<Self> {
        let (ns, path) = hybrid_data::registry::split_identifier(s);
        let ns_ok = ns
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-'));
        let path_ok = path
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'/'));
        if !ns_ok || !path_ok {
            return Err(Error::Invalid("identifier"));
        }
        Ok(Self(format!("{ns}:{path}")))
    }

    /// An identifier from trusted static text in `namespace:path` form.
    pub fn vanilla(path: &str) -> Self {
        Self(hybrid_data::registry::qualify(path).into_owned())
    }

    /// The full `namespace:path` text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The namespace.
    pub fn namespace(&self) -> &str {
        self.0.split_once(':').map_or("minecraft", |(n, _)| n)
    }

    /// The path.
    pub fn path(&self) -> &str {
        self.0.split_once(':').map_or(self.0.as_str(), |(_, p)| p)
    }

    /// A custom payload channel plugins get: any outside `minecraft`, and the client's
    /// `minecraft:register`/`unregister` of those (Bukkit's `getListeningPluginChannels`).
    pub fn is_plugin_channel(&self) -> bool {
        self.namespace() != "minecraft" || matches!(self.path(), "register" | "unregister")
    }
}

impl fmt::Display for Identifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Encode for Identifier {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
    }
}

impl Decode for Identifier {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Self::new(r.string(MAX_STRING)?)
    }
}

impl DecodeLimited for Identifier {
    fn decode_limited(r: &mut Reader<'_>, max: usize) -> Result<Self> {
        Self::new(r.string(max)?)
    }
}

/// A UUID as two big-endian longs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Uuid(pub u128);

impl Uuid {
    /// Parses the hyphenated or the plain 32-digit hex form (the session server uses the latter).
    pub fn parse(s: &str) -> Option<Self> {
        // 32 digits besides the hyphens.
        if s.len() < 32 {
            return None;
        }
        let mut hex = [0u8; 32];
        let mut len = 0usize;
        for b in s.bytes().filter(|b| *b != b'-') {
            *hex.get_mut(len)? = b;
            len = len.saturating_add(1);
        }
        if len != 32 {
            return None;
        }
        let hex = std::str::from_utf8(&hex).ok()?;
        u128::from_str_radix(hex, 16).ok().map(Self)
    }

    /// Vanilla's offline-mode UUID: version 3 (MD5) of `OfflinePlayer:<name>`.
    pub fn offline(name: &str) -> Self {
        Self::from_name_bytes(format!("OfflinePlayer:{name}").as_bytes())
    }

    /// Java's `UUID.nameUUIDFromBytes`: a version 3 (MD5) UUID.
    pub fn from_name_bytes(name: &[u8]) -> Self {
        let digest = md5(name);
        let mut v = u128::from_be_bytes(digest);
        v &= !(0xF000u128 << 64);
        v |= 0x3000u128 << 64;
        v &= !(0xC000_0000_0000_0000u128);
        v |= 0x8000_0000_0000_0000u128;
        Self(v)
    }

    /// The 32-digit form without hyphens.
    pub fn simple(&self) -> String {
        format!("{:032x}", self.0)
    }
}

impl Uuid {
    /// The text form (`8-4-4-4-12` lowercase hex digits) without an allocation.
    pub fn text(self) -> UuidText {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        // Where the two digits of each byte go (`8-4-4-4-12`).
        const AT: [usize; 16] = [0, 2, 4, 6, 9, 11, 14, 16, 19, 21, 24, 26, 28, 30, 32, 34];
        let mut out = [b'-'; 36];
        for (b, at) in self.0.to_be_bytes().into_iter().zip(AT) {
            let digit = |n: u8| HEX.get(usize::from(n)).copied().unwrap_or(b'0');
            if let Some([hi, lo]) = out.get_mut(at..).and_then(|s| s.first_chunk_mut::<2>()) {
                *hi = digit(b >> 4);
                *lo = digit(b & 0xf);
            }
        }
        UuidText(out)
    }
}

/// The text of a [`Uuid`] on the stack ([`Uuid::text`]).
#[derive(Clone, Copy, Debug)]
pub struct UuidText([u8; 36]);

impl UuidText {
    pub fn as_str(&self) -> &str {
        // ASCII digits and hyphens only.
        std::str::from_utf8(&self.0).unwrap_or_default()
    }
}

impl fmt::Display for Uuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text().as_str())
    }
}

impl Encode for Uuid {
    fn encode(&self, out: &mut Vec<u8>) {
        self.0.encode(out);
    }
}

impl Decode for Uuid {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        r.u128().map(Self)
    }
}

/// Raw bytes: as a field with `max_len` a VarInt-prefixed byte array; [`RawBytes::decode_rest`]
/// takes the rest of the packet (custom payloads).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RawBytes(pub Vec<u8>);

impl RawBytes {
    /// Takes the rest of the packet, at most `max` bytes.
    pub fn decode_rest(r: &mut Reader<'_>, max: usize) -> Result<Self> {
        if r.remaining() > max {
            return Err(Error::TooLong {
                what: "payload",
                len: r.remaining(),
                max,
            });
        }
        Ok(Self(r.take_rest().to_vec()))
    }

    /// Writes the bytes without a length prefix.
    pub fn encode_rest(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.0);
    }
}

impl Encode for RawBytes {
    fn encode(&self, out: &mut Vec<u8>) {
        write_len(out, self.0.len());
        out.extend_from_slice(&self.0);
    }
}

impl DecodeLimited for RawBytes {
    fn decode_limited(r: &mut Reader<'_>, max: usize) -> Result<Self> {
        let len = r.len_prefix("byte array", max, 1)?;
        Ok(Self(r.take(len)?.to_vec()))
    }
}

/// A network NBT value (nameless root); `None` is the `TAG_End` root. The limit given to
/// [`DecodeLimited`] is the memory quota in bytes; the depth limit is Vanilla's 512.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Nbt(pub Option<Tag>);

impl Encode for Nbt {
    fn encode(&self, out: &mut Vec<u8>) {
        match &self.0 {
            // Values in packets come from the server; an unencodable string is a server bug and
            // degrades to an empty compound instead of a corrupt stream.
            Some(tag) => {
                let start = out.len();
                if hybrid_nbt::write::write_network(tag, out).is_err() {
                    out.truncate(start);
                    out.extend_from_slice(&[10, 0]);
                }
            }
            None => out.push(0),
        }
    }
}

impl DecodeLimited for Nbt {
    fn decode_limited(r: &mut Reader<'_>, max: usize) -> Result<Self> {
        let mut budget = Budget::new(
            u64::try_from(max).unwrap_or(u64::MAX),
            hybrid_nbt::read::MAX_DEPTH,
        );
        let mut input = r.rest();
        let before = input.len();
        let tag = hybrid_nbt::read::read_network(&mut input, &mut budget)?;
        r.skip(before.saturating_sub(input.len()))?;
        Ok(Self(tag))
    }
}

/// Network NBT kept as validated bytes, for values the server passes through or pre-encodes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawNbt(pub Vec<u8>);

impl Default for RawNbt {
    fn default() -> Self {
        Self(vec![0])
    }
}

impl Encode for RawNbt {
    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.0);
    }
}

impl DecodeLimited for RawNbt {
    fn decode_limited(r: &mut Reader<'_>, max: usize) -> Result<Self> {
        let mut budget = Budget::new(
            u64::try_from(max).unwrap_or(u64::MAX),
            hybrid_nbt::read::MAX_DEPTH,
        );
        let len = hybrid_nbt::read::skip_network(r.rest(), &mut budget)?;
        Ok(Self(r.take(len)?.to_vec()))
    }
}

/// Java's `BitSet` as `ByteBufCodecs.BIT_SET` writes it: a VarInt-prefixed byte array in
/// `BitSet.toByteArray()` order (little-endian). The limit is in bytes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BitSet(pub Vec<u8>);

impl Encode for BitSet {
    fn encode(&self, out: &mut Vec<u8>) {
        write_len(out, self.0.len());
        out.extend_from_slice(&self.0);
    }
}

impl DecodeLimited for BitSet {
    fn decode_limited(r: &mut Reader<'_>, max: usize) -> Result<Self> {
        let len = r.len_prefix("bit set", max, 1)?;
        Ok(Self(r.take(len)?.to_vec()))
    }
}

/// A block position, on the wire as `BlockPos.asLong` (protocol `Position`).
pub use hybrid_base::BlockPos;

impl Encode for BlockPos {
    #[inline]
    fn encode(&self, out: &mut Vec<u8>) {
        self.as_long().encode(out);
    }
}

impl Decode for BlockPos {
    #[inline]
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        r.i64().map(Self::from_long)
    }
}

/// A profile property (`textures` with its Mojang signature).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    pub name: String,
    pub value: String,
    pub signature: Option<String>,
}

impl Encode for Property {
    fn encode(&self, out: &mut Vec<u8>) {
        self.name.encode(out);
        self.value.encode(out);
        self.signature.encode(out);
    }
}

impl Decode for Property {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            name: String::decode_limited(r, 64)?,
            value: String::decode_limited(r, MAX_STRING)?,
            signature: Option::<String>::decode_limited(r, 1024)?,
        })
    }
}

/// A key and a value of a `Map<String, String>` (e.g. `transfer` properties).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StringPair {
    pub key: String,
    pub value: String,
}

impl Encode for StringPair {
    fn encode(&self, out: &mut Vec<u8>) {
        self.key.encode(out);
        self.value.encode(out);
    }
}

impl Decode for StringPair {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            key: String::decode_limited(r, MAX_STRING)?,
            value: String::decode_limited(r, MAX_STRING)?,
        })
    }
}

/// A game profile: UUID, name (max 16) and at most 16 properties.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GameProfile {
    pub id: Uuid,
    pub name: String,
    pub properties: Vec<Property>,
}

impl Encode for GameProfile {
    fn encode(&self, out: &mut Vec<u8>) {
        self.id.encode(out);
        self.name.encode(out);
        self.properties.encode(out);
    }
}

impl Decode for GameProfile {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            id: Uuid::decode(r)?,
            name: String::decode_limited(r, 16)?,
            properties: Vec::decode_limited(r, 16)?,
        })
    }
}

/// A data pack the client may already know (`minecraft:core` of the same version).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KnownPack {
    pub namespace: String,
    pub id: String,
    pub version: String,
}

impl Encode for KnownPack {
    fn encode(&self, out: &mut Vec<u8>) {
        self.namespace.encode(out);
        self.id.encode(out);
        self.version.encode(out);
    }
}

impl Decode for KnownPack {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            namespace: String::decode_limited(r, MAX_STRING)?,
            id: String::decode_limited(r, MAX_STRING)?,
            version: String::decode_limited(r, MAX_STRING)?,
        })
    }
}

/// Writes a VarInt-prefixed list of VarInts.
pub fn write_varint_list(out: &mut Vec<u8>, values: &[i32]) {
    write_len(out, values.len());
    for v in values {
        write_varint(out, *v);
    }
}

/// MD5 for offline UUIDs (RFC 1321). Small enough to keep a dependency out.
fn md5(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: Vec<u32> = (0..64u32)
        .map(|i| {
            let v = (f64::from(i) + 1.0).sin().abs() * 4_294_967_296.0;
            #[allow(
                clippy::as_conversions,
                reason = "truncation to u32 is the definition of the MD5 constants"
            )]
            let k = v as u64 as u32;
            k
        })
        .collect();
    let mut msg = input.to_vec();
    let bit_len = u64::try_from(input.len()).unwrap_or(0).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    let (mut a0, mut b0, mut c0, mut d0) = (
        0x6745_2301u32,
        0xefcd_ab89u32,
        0x98ba_dcfeu32,
        0x1032_5476u32,
    );
    for chunk in msg.as_chunks::<64>().0 {
        let m: Vec<u32> = chunk
            .as_chunks::<4>()
            .0
            .iter()
            .map(|w| u32::from_le_bytes(*w))
            .collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64usize {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => (
                    (d & b) | (!d & c),
                    (5usize.wrapping_mul(i).wrapping_add(1)) % 16,
                ),
                2 => (b ^ c ^ d, (3usize.wrapping_mul(i).wrapping_add(5)) % 16),
                _ => (c ^ (b | !d), (7usize.wrapping_mul(i)) % 16),
            };
            let f = f
                .wrapping_add(a)
                .wrapping_add(k.get(i).copied().unwrap_or(0))
                .wrapping_add(m.get(g).copied().unwrap_or(0));
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S.get(i).copied().unwrap_or(0)));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    for (dst, word) in out.as_chunks_mut::<4>().0.iter_mut().zip([a0, b0, c0, d0]) {
        *dst = word.to_le_bytes();
    }
    out
}

impl crate::codec::Rest for RawBytes {
    fn decode_rest(r: &mut Reader<'_>, max: usize) -> Result<Self> {
        Self::decode_rest(r, max)
    }

    fn encode_rest(&self, out: &mut Vec<u8>) {
        Self::encode_rest(self, out);
    }
}

/// A nullable rest-of-packet payload (login plugin answers): a presence flag, then the bytes.
impl crate::codec::Rest for Option<RawBytes> {
    fn decode_rest(r: &mut Reader<'_>, max: usize) -> Result<Self> {
        if bool::decode(r)? {
            RawBytes::decode_rest(r, max).map(Some)
        } else {
            Ok(None)
        }
    }

    fn encode_rest(&self, out: &mut Vec<u8>) {
        match self {
            Some(b) => {
                out.push(1);
                b.encode_rest(out);
            }
            None => out.push(0),
        }
    }
}

/// A VarInt-prefixed list of VarInts; the limit is the element count.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VarIntList(pub Vec<i32>);

impl Encode for VarIntList {
    fn encode(&self, out: &mut Vec<u8>) {
        write_varint_list(out, &self.0);
    }
}

impl DecodeLimited for VarIntList {
    fn decode_limited(r: &mut Reader<'_>, max: usize) -> Result<Self> {
        let len = r.len_prefix("VarInt list", max, 1)?;
        let mut v = Vec::with_capacity(len);
        for _ in 0..len {
            v.push(r.varint()?);
        }
        Ok(Self(v))
    }
}

/// A position or velocity of three doubles.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    /// A vector.
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
}

impl Encode for Vec3 {
    fn encode(&self, out: &mut Vec<u8>) {
        self.x.encode(out);
        self.y.encode(out);
        self.z.encode(out);
    }
}

impl Decode for Vec3 {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            x: r.f64()?,
            y: r.f64()?,
            z: r.f64()?,
        })
    }
}

/// A velocity in Vanilla's compact `LpVec3` form: 15 bits per axis scaled by a shared factor.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LpVec3(pub Vec3);

const LP_MAX: f64 = 1.717_986_918_3E10;
const LP_MIN: f64 = 3.051_944_088_384_301E-5;

// Float/integer conversions below follow Java's casts and `Math.round` exactly; the values are
// clamped first, so they stay in range.
#[allow(
    clippy::as_conversions,
    reason = "follows Java's casts and `Math.round`; the values are clamped first"
)]
impl Encode for LpVec3 {
    fn encode(&self, out: &mut Vec<u8>) {
        let sanitize = |v: f64| {
            if v.is_nan() {
                0.0
            } else {
                v.clamp(-LP_MAX, LP_MAX)
            }
        };
        let (x, y, z) = (sanitize(self.0.x), sanitize(self.0.y), sanitize(self.0.z));
        let len = x.abs().max(y.abs()).max(z.abs());
        if len < LP_MIN {
            out.push(0);
            return;
        }
        let scale = jcast::d2l(len.ceil());
        let partial = (scale & 3) != scale;
        let markers = if partial { (scale & 3) | 4 } else { scale };
        let pack = |v: f64| ((v / jcast::l2d(scale) * 0.5 + 0.5) * 32766.0 + 0.5).floor() as i64;
        let buffer =
            markers | pack(x).wrapping_shl(3) | pack(y).wrapping_shl(18) | pack(z).wrapping_shl(33);
        out.push(buffer as u8);
        out.push(buffer.wrapping_shr(8) as u8);
        out.extend_from_slice(&jcast::l2i(buffer.wrapping_shr(16)).to_be_bytes());
        if partial {
            write_varint(out, jcast::l2i(scale.wrapping_shr(2)));
        }
    }
}

#[allow(
    clippy::as_conversions,
    reason = "follows Java's casts and `Math.round`; the values are clamped first"
)]
impl Decode for LpVec3 {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let lowest = r.u8()?;
        if lowest == 0 {
            return Ok(Self(Vec3::default()));
        }
        let middle = r.u8()?;
        let highest = u64::from((r.i32()?).cast_unsigned());
        let buffer =
            highest.wrapping_shl(16) | u64::from(middle).wrapping_shl(8) | u64::from(lowest);
        let mut scale = u64::from(lowest & 3);
        if lowest & 4 != 0 {
            scale |= u64::from((r.varint()?).cast_unsigned()).wrapping_shl(2);
        }
        let unpack =
            |v: u64| (((v & 32767) as f64).min(32766.0) * 2.0 / 32766.0 - 1.0) * scale as f64;
        Ok(Self(Vec3::new(
            unpack(buffer.wrapping_shr(3)),
            unpack(buffer.wrapping_shr(18)),
            unpack(buffer.wrapping_shr(33)),
        )))
    }
}

/// A dimension and a block position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalPos {
    pub dimension: Identifier,
    pub pos: BlockPos,
}

impl Encode for GlobalPos {
    fn encode(&self, out: &mut Vec<u8>) {
        self.dimension.encode(out);
        self.pos.encode(out);
    }
}

impl Decode for GlobalPos {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        Ok(Self {
            dimension: Identifier::decode(r)?,
            pos: BlockPos::decode(r)?,
        })
    }
}

#[cfg(test)]
mod uuid_tests {
    use super::Uuid;

    /// The hyphenated form and its parse match Java's `UUID.toString`/`fromString` shapes.
    #[test]
    fn uuid_text_round_trips() {
        for v in [
            0u128,
            1,
            u128::MAX,
            0x0123_4567_89ab_cdef_fedc_ba98_7654_3210,
        ] {
            let hex = format!("{v:032x}");
            let expected = format!(
                "{}-{}-{}-{}-{}",
                &hex[0..8],
                &hex[8..12],
                &hex[12..16],
                &hex[16..20],
                &hex[20..32]
            );
            assert_eq!(Uuid(v).to_string(), expected);
            assert_eq!(Uuid::parse(&expected), Some(Uuid(v)));
            assert_eq!(Uuid::parse(&hex), Some(Uuid(v)));
        }
        assert_eq!(Uuid::parse("0123"), None);
        assert_eq!(Uuid::parse(&"a".repeat(33)), None);
        assert_eq!(
            Uuid::parse(&format!("+{}", "f".repeat(31))),
            Some(Uuid(u128::MAX >> 4))
        );
    }
}
