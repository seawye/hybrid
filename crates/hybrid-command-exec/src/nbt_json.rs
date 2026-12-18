//! JSON and NBT, converted the way Vanilla's codecs read them.

/// NBT as JSON for the data-driven parsers (numbers stay numbers, `Byte` too).
pub fn nbt_to_json(tag: &hybrid_nbt::Tag) -> serde_json::Value {
    use hybrid_nbt::Tag;
    use serde_json::Value;
    match tag {
        Tag::Byte(v) => Value::from(*v),
        Tag::Short(v) => Value::from(*v),
        Tag::Int(v) => Value::from(*v),
        Tag::Long(v) => Value::from(*v),
        Tag::Float(v) => Value::from(*v),
        Tag::Double(v) => Value::from(*v),
        Tag::String(s) => Value::String(s.clone()),
        Tag::ByteArray(v) => v.iter().map(|&b| Value::from(b)).collect(),
        Tag::IntArray(v) => v.iter().map(|&b| Value::from(b)).collect(),
        Tag::LongArray(v) => v.iter().map(|&b| Value::from(b)).collect(),
        Tag::List(list) => list.0.iter().map(nbt_to_json).collect(),
        Tag::Compound(c) => Value::Object(
            c.iter()
                .map(|(k, v)| (k.to_owned(), nbt_to_json(v)))
                .collect(),
        ),
    }
}
