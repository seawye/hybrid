//! NBT values: what [`crate::network::decode`] gives and [`crate::network::encode`] takes, in
//! the binary form of the ABI (a compound with an empty name, as Vanilla saves item stacks).

use crate::error::{Error, ErrorCode, Result};

/// An NBT value.
#[derive(Clone, Debug, PartialEq)]
pub enum Nbt {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(String),
    List(Vec<Nbt>),
    Compound(Compound),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

/// An NBT compound; entries keep their order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compound(Vec<(String, Nbt)>);

impl Compound {
    /// An empty compound.
    pub fn new() -> Compound {
        Compound(Vec::new())
    }

    /// Sets an entry (replacing one of the same name).
    pub fn insert(&mut self, name: impl Into<String>, value: impl Into<Nbt>) {
        let name = name.into();
        let value = value.into();
        match self.0.iter_mut().find(|(n, _)| *n == name) {
            Some(entry) => entry.1 = value,
            None => self.0.push((name, value)),
        }
    }

    /// With an entry set.
    #[must_use]
    pub fn with(mut self, name: impl Into<String>, value: impl Into<Nbt>) -> Compound {
        self.insert(name, value);
        self
    }

    /// An entry.
    pub fn get(&self, name: &str) -> Option<&Nbt> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    /// An entry to change.
    pub fn get_mut(&mut self, name: &str) -> Option<&mut Nbt> {
        self.0.iter_mut().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    /// Removes an entry.
    pub fn remove(&mut self, name: &str) -> Option<Nbt> {
        let i = self.0.iter().position(|(n, _)| n == name)?;
        Some(self.0.remove(i).1)
    }

    /// The entries.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Nbt)> {
        self.0.iter().map(|(n, v)| (n.as_str(), v))
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether it has no entries.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The binary form: a compound with an empty name.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = vec![10, 0, 0];
        write_compound(self, &mut out);
        out
    }

    /// Reads the binary form.
    pub fn from_bytes(bytes: &[u8]) -> Result<Compound> {
        let mut r = Reader(bytes);
        if r.u8()? != 10 {
            return Err(bad("the root is no compound"));
        }
        r.string()?;
        let c = read_compound(&mut r, 0)?;
        if r.0.is_empty() {
            Ok(c)
        } else {
            Err(bad("bytes after the root"))
        }
    }
}

impl Nbt {
    /// An integer value (also of a byte, short or long).
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Nbt::Byte(v) => Some(i64::from(v)),
            Nbt::Short(v) => Some(i64::from(v)),
            Nbt::Int(v) => Some(i64::from(v)),
            Nbt::Long(v) => Some(v),
            _ => None,
        }
    }

    /// A number (any numeric value).
    #[allow(
        clippy::cast_precision_loss,
        reason = "like Java's NumericTag.getAsDouble"
    )]
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Nbt::Float(v) => Some(f64::from(v)),
            Nbt::Double(v) => Some(v),
            _ => self.as_i64().map(|v| v as f64),
        }
    }

    /// A boolean (a non-zero integer).
    pub fn as_bool(&self) -> Option<bool> {
        self.as_i64().map(|v| v != 0)
    }

    /// A string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Nbt::String(s) => Some(s),
            _ => None,
        }
    }

    /// A compound.
    pub fn as_compound(&self) -> Option<&Compound> {
        match self {
            Nbt::Compound(c) => Some(c),
            _ => None,
        }
    }

    /// A list.
    pub fn as_list(&self) -> Option<&[Nbt]> {
        match self {
            Nbt::List(l) => Some(l),
            _ => None,
        }
    }

    /// A UUID as an int array of four (Vanilla's form).
    pub fn uuid(uuid: hybrid_abi::Uuid) -> Nbt {
        let v = uuid.to_u128();
        let part = |shift: u32| {
            let bytes = (v >> shift).to_be_bytes();
            i32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]])
        };
        Nbt::IntArray(vec![part(96), part(64), part(32), part(0)])
    }

    /// The UUID of an int array of four.
    pub fn as_uuid(&self) -> Option<hybrid_abi::Uuid> {
        match self {
            Nbt::IntArray(v) if v.len() == 4 => Some(hybrid_abi::Uuid::from_u128(
                v.iter()
                    .fold(0u128, |acc, p| (acc << 32) | u128::from(p.cast_unsigned())),
            )),
            _ => None,
        }
    }

    /// The NBT form of JSON (a text component in JSON, as [`crate::Text::json`] holds it):
    /// objects become compounds, arrays lists, booleans bytes, whole numbers ints or longs,
    /// other numbers doubles.
    pub fn from_json(json: &str) -> Result<Nbt> {
        let mut p = Json(json.trim_start());
        let v = p.value(0)?;
        if p.0.trim().is_empty() {
            Ok(v)
        } else {
            Err(bad("text after the JSON value"))
        }
    }

    fn id(&self) -> u8 {
        match self {
            Nbt::Byte(_) => 1,
            Nbt::Short(_) => 2,
            Nbt::Int(_) => 3,
            Nbt::Long(_) => 4,
            Nbt::Float(_) => 5,
            Nbt::Double(_) => 6,
            Nbt::ByteArray(_) => 7,
            Nbt::String(_) => 8,
            Nbt::List(_) => 9,
            Nbt::Compound(_) => 10,
            Nbt::IntArray(_) => 11,
            Nbt::LongArray(_) => 12,
        }
    }
}

macro_rules! from_value {
    ($($t:ty => $v:ident),* $(,)?) => {$(
        impl From<$t> for Nbt {
            fn from(v: $t) -> Nbt {
                Nbt::$v(v.into())
            }
        }
    )*};
}

from_value!(i8 => Byte, i16 => Short, i32 => Int, i64 => Long, f32 => Float, f64 => Double,
    String => String, &str => String, Compound => Compound, Vec<Nbt> => List,
    Vec<i8> => ByteArray, Vec<i32> => IntArray, Vec<i64> => LongArray);

impl From<bool> for Nbt {
    fn from(v: bool) -> Nbt {
        Nbt::Byte(i8::from(v))
    }
}

fn bad(why: &str) -> Error {
    Error::new(ErrorCode::InvalidArgument, format!("NBT: {why}"))
}

/// The deepest nesting read (Vanilla's limit).
const MAX_DEPTH: u32 = 512;

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n).ok_or_else(|| bad("too short"))?;
        self.0 = tail;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut a = [0; N];
        a.copy_from_slice(self.take(N)?);
        Ok(a)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    fn len(&mut self, unit: usize) -> Result<usize> {
        let n = usize::try_from(i32::from_be_bytes(self.array()?))
            .map_err(|_| bad("negative length"))?;
        // Every element takes at least `unit` bytes: a length beyond the input is a lie.
        if n.saturating_mul(unit) > self.0.len() {
            return Err(bad("length beyond the input"));
        }
        Ok(n)
    }

    fn string(&mut self) -> Result<String> {
        let n = usize::from(u16::from_be_bytes(self.array()?));
        mutf8_decode(self.take(n)?)
    }
}

fn read_payload(r: &mut Reader<'_>, id: u8, depth: u32) -> Result<Nbt> {
    if depth > MAX_DEPTH {
        return Err(bad("nested too deep"));
    }
    Ok(match id {
        1 => Nbt::Byte(i8::from_be_bytes(r.array()?)),
        2 => Nbt::Short(i16::from_be_bytes(r.array()?)),
        3 => Nbt::Int(i32::from_be_bytes(r.array()?)),
        4 => Nbt::Long(i64::from_be_bytes(r.array()?)),
        5 => Nbt::Float(f32::from_be_bytes(r.array()?)),
        6 => Nbt::Double(f64::from_be_bytes(r.array()?)),
        7 => {
            let n = r.len(1)?;
            Nbt::ByteArray(r.take(n)?.iter().map(|b| b.cast_signed()).collect())
        }
        8 => Nbt::String(r.string()?),
        9 => {
            let element = r.u8()?;
            let n = r.len(1)?;
            let mut list = Vec::with_capacity(n);
            for _ in 0..n {
                list.push(unwrap_element(read_payload(r, element, depth + 1)?));
            }
            Nbt::List(list)
        }
        10 => Nbt::Compound(read_compound(r, depth + 1)?),
        11 => {
            let n = r.len(4)?;
            Nbt::IntArray(
                (0..n)
                    .map(|_| r.array().map(i32::from_be_bytes))
                    .collect::<Result<_>>()?,
            )
        }
        12 => {
            let n = r.len(8)?;
            Nbt::LongArray(
                (0..n)
                    .map(|_| r.array().map(i64::from_be_bytes))
                    .collect::<Result<_>>()?,
            )
        }
        _ => return Err(bad("unknown tag type")),
    })
}

/// A list element wrapped as `{"": value}` (Vanilla's form of mixed lists) unwrapped.
fn unwrap_element(v: Nbt) -> Nbt {
    match v {
        Nbt::Compound(mut c) if c.len() == 1 && c.get("").is_some() => {
            c.remove("").unwrap_or(Nbt::Compound(c))
        }
        v => v,
    }
}

fn read_compound(r: &mut Reader<'_>, depth: u32) -> Result<Compound> {
    let mut c = Compound::new();
    loop {
        let id = r.u8()?;
        if id == 0 {
            return Ok(c);
        }
        let name = r.string()?;
        let value = read_payload(r, id, depth)?;
        c.insert(name, value);
    }
}

fn write_len(out: &mut Vec<u8>, n: usize) {
    out.extend_from_slice(&i32::try_from(n).unwrap_or(i32::MAX).to_be_bytes());
}

fn write_string(s: &str, out: &mut Vec<u8>) {
    let bytes = mutf8_encode(s);
    let n = u16::try_from(bytes.len()).unwrap_or(u16::MAX);
    out.extend_from_slice(&n.to_be_bytes());
    out.extend_from_slice(bytes.get(..usize::from(n)).unwrap_or(&bytes));
}

fn write_payload(v: &Nbt, out: &mut Vec<u8>) {
    match v {
        Nbt::Byte(v) => out.extend_from_slice(&v.to_be_bytes()),
        Nbt::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
        Nbt::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
        Nbt::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
        Nbt::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
        Nbt::Double(v) => out.extend_from_slice(&v.to_be_bytes()),
        Nbt::ByteArray(v) => {
            write_len(out, v.len());
            out.extend(v.iter().map(|b| b.cast_unsigned()));
        }
        Nbt::String(s) => write_string(s, out),
        Nbt::List(l) => {
            let first = l.first().map_or(0, Nbt::id);
            if l.iter().all(|e| e.id() == first) {
                out.push(first);
                write_len(out, l.len());
                for e in l {
                    write_payload(e, out);
                }
            } else {
                // Mixed lists as Vanilla writes them: every element in a compound.
                out.push(10);
                write_len(out, l.len());
                for e in l {
                    match e {
                        Nbt::Compound(c) => write_compound(c, out),
                        e => write_compound(&Compound::new().with("", e.clone()), out),
                    }
                }
            }
        }
        Nbt::Compound(c) => write_compound(c, out),
        Nbt::IntArray(v) => {
            write_len(out, v.len());
            for i in v {
                out.extend_from_slice(&i.to_be_bytes());
            }
        }
        Nbt::LongArray(v) => {
            write_len(out, v.len());
            for i in v {
                out.extend_from_slice(&i.to_be_bytes());
            }
        }
    }
}

fn write_compound(c: &Compound, out: &mut Vec<u8>) {
    for (name, v) in c.iter() {
        out.push(v.id());
        write_string(name, out);
        write_payload(v, out);
    }
    out.push(0);
}

/// Java's modified UTF-8: NUL as two bytes, characters beyond the BMP as two surrogates.
#[allow(
    clippy::cast_possible_truncation,
    reason = "each byte takes the masked bits of one UTF-16 unit"
)]
fn mutf8_encode(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut units = [0u16; 2];
    for ch in s.chars() {
        for &u in ch.encode_utf16(&mut units).iter() {
            let u = u32::from(u);
            match u {
                1..=0x7f => out.push(u as u8),
                0 | 0x80..=0x7ff => {
                    out.push(0xc0 | (u >> 6) as u8);
                    out.push(0x80 | (u & 0x3f) as u8);
                }
                _ => {
                    out.push(0xe0 | (u >> 12) as u8);
                    out.push(0x80 | ((u >> 6) & 0x3f) as u8);
                    out.push(0x80 | (u & 0x3f) as u8);
                }
            }
        }
    }
    out
}

fn mutf8_decode(b: &[u8]) -> Result<String> {
    let mut units = Vec::with_capacity(b.len());
    let mut i = 0;
    let at = |i: usize| {
        b.get(i)
            .copied()
            .map(u16::from)
            .ok_or_else(|| bad("broken string"))
    };
    while i < b.len() {
        let c = at(i)?;
        let (unit, n) = match c {
            0..=0x7f => (c, 1),
            0xc0..=0xdf => (((c & 0x1f) << 6) | (at(i + 1)? & 0x3f), 2),
            0xe0..=0xef => (
                ((c & 0x0f) << 12) | ((at(i + 1)? & 0x3f) << 6) | (at(i + 2)? & 0x3f),
                3,
            ),
            _ => return Err(bad("broken string")),
        };
        units.push(unit);
        i += n;
    }
    String::from_utf16(&units).map_err(|_| bad("broken string"))
}

/// A small JSON reader for [`Nbt::from_json`].
struct Json<'a>(&'a str);

impl Json<'_> {
    fn skip_ws(&mut self) {
        self.0 = self.0.trim_start();
    }

    fn eat(&mut self, c: char) -> bool {
        self.skip_ws();
        match self.0.strip_prefix(c) {
            Some(rest) => {
                self.0 = rest;
                true
            }
            None => false,
        }
    }

    fn value(&mut self, depth: u32) -> Result<Nbt> {
        if depth > MAX_DEPTH {
            return Err(bad("JSON nested too deep"));
        }
        self.skip_ws();
        if self.eat('{') {
            let mut c = Compound::new();
            if self.eat('}') {
                return Ok(Nbt::Compound(c));
            }
            loop {
                self.skip_ws();
                let key = self.string()?;
                if !self.eat(':') {
                    return Err(bad("JSON: expected ':'"));
                }
                c.insert(key, self.value(depth + 1)?);
                if self.eat('}') {
                    return Ok(Nbt::Compound(c));
                }
                if !self.eat(',') {
                    return Err(bad("JSON: expected ',' or '}'"));
                }
            }
        }
        if self.eat('[') {
            let mut l = Vec::new();
            if self.eat(']') {
                return Ok(Nbt::List(l));
            }
            loop {
                l.push(self.value(depth + 1)?);
                if self.eat(']') {
                    return Ok(Nbt::List(l));
                }
                if !self.eat(',') {
                    return Err(bad("JSON: expected ',' or ']'"));
                }
            }
        }
        if self.0.starts_with('"') {
            return self.string().map(Nbt::String);
        }
        for (word, v) in [("true", Nbt::Byte(1)), ("false", Nbt::Byte(0))] {
            if let Some(rest) = self.0.strip_prefix(word) {
                self.0 = rest;
                return Ok(v);
            }
        }
        let end = self
            .0
            .find(|c: char| !(c.is_ascii_digit() || "+-.eE".contains(c)))
            .unwrap_or(self.0.len());
        let (num, rest) = self.0.split_at(end);
        self.0 = rest;
        if let Ok(v) = num.parse::<i64>() {
            return Ok(i32::try_from(v).map_or(Nbt::Long(v), Nbt::Int));
        }
        num.parse::<f64>()
            .map(Nbt::Double)
            .map_err(|_| bad("JSON: unexpected text"))
    }

    fn string(&mut self) -> Result<String> {
        let rest = self
            .0
            .strip_prefix('"')
            .ok_or_else(|| bad("JSON: expected a string"))?;
        let mut out = String::new();
        let mut chars = rest.char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => {
                    self.0 = &rest[i + 1..];
                    return Ok(out);
                }
                '\\' => match chars.next().map(|(_, e)| e) {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('b') => out.push('\u{8}'),
                    Some('f') => out.push('\u{c}'),
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).map(|(_, h)| h).collect();
                        let unit =
                            u32::from_str_radix(&hex, 16).map_err(|_| bad("JSON: bad escape"))?;
                        out.push(char::from_u32(unit).unwrap_or('\u{fffd}'));
                    }
                    Some(e) => out.push(e),
                    None => return Err(bad("JSON: unterminated string")),
                },
                c => out.push(c),
            }
        }
        Err(bad("JSON: unterminated string"))
    }
}

#[cfg(test)]
mod tests {
    use super::{Compound, Nbt};

    #[test]
    fn binary_round_trip() {
        let c = Compound::new()
            .with("a", 1i8)
            .with("text", "Grüße \u{0} 🎉")
            .with("list", vec![Nbt::Int(1), Nbt::String("x".into())])
            .with("ints", vec![1i32, -2])
            .with("nested", Compound::new().with("d", 0.5f64));
        assert_eq!(Compound::from_bytes(&c.to_bytes()).expect("read"), c);
        assert!(Compound::from_bytes(&[10, 0, 0, 9, 0, 1, 1, 0x7f, 0xff, 0xff, 0xff]).is_err());
    }

    #[test]
    fn json_text() {
        let v =
            Nbt::from_json(r#"{"text":"Hi \"you\"","bold":true,"extra":[{"text":"!"}],"n":1.5}"#)
                .expect("json");
        let c = v.as_compound().expect("compound");
        assert_eq!(c.get("text").and_then(Nbt::as_str), Some("Hi \"you\""));
        assert_eq!(c.get("bold"), Some(&Nbt::Byte(1)));
        assert_eq!(c.get("n"), Some(&Nbt::Double(1.5)));
    }
}
