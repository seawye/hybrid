//! JSON values as NBT.
//!
//! [`convert`] is Vanilla's `JsonOps.convertTo(NbtOps, …)` (`Dynamic.convert`), what
//! `CompoundTag.CODEC` and every other pass-through NBT field (`custom_data`, entity and block
//! entity data, `set_custom_data`, NBT predicates, `append_static`) produce from a data pack:
//! a whole number takes the smallest of byte, short, int and long that holds it, any other
//! number a float if that is exact, else a double.
//!
//! [`to_nbt`] is for values a typed codec reads back (component values, registry entries,
//! world generation settings): whole numbers as int (long when too large), others as double.
//! The codecs read any numeric type, and data the server writes keeps the usual int and double
//! forms there.
//!
//! Both read `null` as an empty compound and booleans as bytes.

use serde_json::{Number, Value};

use crate::{Compound, List, Tag};

/// Vanilla's `JsonOps` → `NbtOps` conversion of a pass-through NBT value.
pub fn convert(json: &Value) -> Tag {
    match json {
        Value::Number(n) => smallest(n),
        other => structure(other, convert),
    }
}

/// JSON for a typed codec: whole numbers as int or long, other numbers as double.
pub fn to_nbt(json: &Value) -> Tag {
    match json {
        Value::Number(n) => match n.as_i64() {
            Some(v) => i32::try_from(v).map_or(Tag::Long(v), Tag::Int),
            None => Tag::Double(n.as_f64().unwrap_or(0.0)),
        },
        other => structure(other, to_nbt),
    }
}

fn structure(json: &Value, number: fn(&Value) -> Tag) -> Tag {
    match json {
        Value::Null => Tag::Compound(Compound::new()),
        Value::Bool(b) => Tag::Byte(i8::from(*b)),
        Value::String(s) => Tag::String(s.clone()),
        Value::Array(items) => Tag::List(List(items.iter().map(number).collect())),
        Value::Object(map) => {
            let mut c = Compound::with_capacity(map.len());
            for (k, v) in map {
                c.insert(k.as_str(), number(v));
            }
            Tag::Compound(c)
        }
        Value::Number(_) => number(json),
    }
}

/// `BigDecimal.longValueExact()` narrowed to byte, short, int or long; a number with a
/// fraction or beyond a long is a float when `(float) d == d`, else a double.
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Java's narrowing casts and exactness checks, as documented"
)]
fn smallest(n: &Number) -> Tag {
    // 2^63, the first double beyond a long.
    const LONG: f64 = 9_223_372_036_854_775_808.0;
    let whole = n.as_i64().or_else(|| {
        let d = n.as_f64()?;
        (d.fract() == 0.0 && (-LONG..LONG).contains(&d)).then_some(d as i64)
    });
    if let Some(l) = whole {
        return if let Ok(b) = i8::try_from(l) {
            Tag::Byte(b)
        } else if let Ok(s) = i16::try_from(l) {
            Tag::Short(s)
        } else {
            i32::try_from(l).map_or(Tag::Long(l), Tag::Int)
        };
    }
    let d = n.as_f64().unwrap_or(0.0);
    let f = d as f32;
    if f64::from(f) == d {
        Tag::Float(f)
    } else {
        Tag::Double(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conv(json: &str) -> Tag {
        convert(&serde_json::from_str(json).unwrap_or(Value::Null))
    }

    #[test]
    fn convert_takes_the_smallest_type_like_json_ops() {
        assert_eq!(conv("1"), Tag::Byte(1));
        assert_eq!(conv("-128"), Tag::Byte(-128));
        assert_eq!(conv("200"), Tag::Short(200));
        assert_eq!(conv("40000"), Tag::Int(40000));
        assert_eq!(conv("3000000000"), Tag::Long(3_000_000_000));
        assert_eq!(conv("2.0"), Tag::Byte(2));
        assert_eq!(conv("0.5"), Tag::Float(0.5));
        assert_eq!(conv("0.1"), Tag::Double(0.1));
        assert_eq!(conv("1e20"), Tag::Double(1e20));
        assert_eq!(
            conv("1180591620717411303424"),
            Tag::Float(1_180_591_620_717_411_303_424.0)
        );
        assert_eq!(conv("true"), Tag::Byte(1));
        let Tag::Compound(c) = conv(r#"{"a": 1, "b": [1, 300]}"#) else {
            panic!("compound");
        };
        assert_eq!(c.get("a"), Some(&Tag::Byte(1)));
        assert_eq!(
            c.get("b"),
            Some(&Tag::List(List(vec![Tag::Byte(1), Tag::Short(300)])))
        );
    }

    #[test]
    fn to_nbt_keeps_ints_and_doubles() {
        let v = |s: &str| to_nbt(&serde_json::from_str(s).unwrap_or(Value::Null));
        assert_eq!(v("1"), Tag::Int(1));
        assert_eq!(v("3000000000"), Tag::Long(3_000_000_000));
        assert_eq!(v("0.5"), Tag::Double(0.5));
        assert_eq!(v("null"), Tag::Compound(Compound::new()));
    }
}
