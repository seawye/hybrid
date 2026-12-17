//! [`Value`]: a property value of an entity or player ([`abi::entities::prop`]).

use hybrid_abi::{self as abi, Uuid, Vec3, value_tag};

use crate::key::Key;

/// A property value.
#[derive(Clone, Debug)]
pub enum Value {
    /// None.
    None,
    /// A boolean.
    Bool(bool),
    /// An integer.
    Int(i64),
    /// A number.
    Float(f64),
    /// A vector.
    Vec3(Vec3),
    /// A UUID.
    Uuid(Uuid),
    /// A key.
    Key(Key),
    /// A text.
    Text(String),
}

impl Value {
    /// A number.
    pub fn float(v: f64) -> Value {
        Value::Float(v)
    }

    /// An integer.
    pub fn int(v: i64) -> Value {
        Value::Int(v)
    }

    /// The value as a number (integers and booleans too).
    #[allow(clippy::cast_precision_loss, reason = "property integers are small")]
    pub fn as_f64(&self) -> Option<f64> {
        match *self {
            Value::Float(v) => Some(v),
            Value::Int(v) => Some(v as f64),
            Value::Bool(v) => Some(f64::from(u8::from(v))),
            _ => None,
        }
    }

    /// The value as an integer (booleans too).
    pub fn as_i64(&self) -> Option<i64> {
        match *self {
            Value::Int(v) => Some(v),
            Value::Bool(v) => Some(i64::from(v)),
            _ => None,
        }
    }

    /// The value as a boolean (integers too).
    pub fn as_bool(&self) -> Option<bool> {
        match *self {
            Value::Bool(v) => Some(v),
            Value::Int(v) => Some(v != 0),
            _ => None,
        }
    }

    /// The value as the ABI passes it, borrowed from `self`.
    pub fn to_raw(&self) -> abi::Value {
        let mut raw = abi::Value {
            tag: value_tag::NONE,
            i: 0,
            f: 0.0,
            v: Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            uuid: Uuid::NIL,
            key: abi::key::NONE,
            text: abi::Str::EMPTY,
        };
        match self {
            Value::None => {}
            Value::Bool(v) => {
                raw.tag = value_tag::BOOL;
                raw.i = i64::from(*v);
            }
            Value::Int(v) => {
                raw.tag = value_tag::INT;
                raw.i = *v;
            }
            Value::Float(v) => {
                raw.tag = value_tag::FLOAT;
                raw.f = *v;
            }
            Value::Vec3(v) => {
                raw.tag = value_tag::VEC3;
                raw.v = *v;
            }
            Value::Uuid(v) => {
                raw.tag = value_tag::UUID;
                raw.uuid = *v;
            }
            Value::Key(v) => {
                raw.tag = value_tag::KEY;
                raw.key = v.raw();
            }
            Value::Text(v) => {
                raw.tag = value_tag::TEXT;
                raw.text = abi::Str::new(v);
            }
        }
        raw
    }

    /// A value the host wrote (its text copied).
    pub fn from_raw(raw: &abi::Value) -> Value {
        match raw.tag {
            value_tag::BOOL => Value::Bool(raw.i != 0),
            value_tag::INT => Value::Int(raw.i),
            value_tag::FLOAT => Value::Float(raw.f),
            value_tag::VEC3 => Value::Vec3(raw.v),
            value_tag::UUID => Value::Uuid(raw.uuid),
            value_tag::KEY => Value::Key(Key::from_raw(raw.key)),
            // SAFETY: the host's text is valid until its next call on this thread.
            value_tag::TEXT => Value::Text(unsafe { crate::text::str(raw.text) }.to_owned()),
            _ => Value::None,
        }
    }
}
