//! UUIDs of component values (`UUIDUtil.CODEC`).

use hybrid_nbt::Tag;

use super::int;
use crate::codec::{Error, Result};

pub(super) fn uuid_from_tag(tag: &Tag) -> Result<u128> {
    match tag {
        // `UUIDUtil.CODEC` reads an int stream: an int array or a list of four ints (JSON).
        Tag::List(list) => {
            let ints = list.0.iter().map(int).collect::<Result<Vec<i32>>>()?;
            uuid_from_tag(&Tag::IntArray(ints))
        }
        Tag::IntArray(a) => {
            hybrid_nbt::uuid::from_ints(a).ok_or(Error::Invalid("uuid int array length"))
        }
        Tag::String(s) => {
            let hex: String = s.chars().filter(|c| *c != '-').collect();
            if hex.len() != 32 {
                return Err(Error::Invalid("uuid string"));
            }
            u128::from_str_radix(&hex, 16).map_err(|_| Error::Invalid("uuid string"))
        }
        _ => Err(Error::Invalid("expected uuid")),
    }
}
