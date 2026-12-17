//! UUIDs as NBT: Vanilla's int array of four (`UUIDUtil.uuidToIntArray`,
//! `UUIDUtil.uuidFromIntArray`), most significant int first. See also [`crate::Tag::uuid`],
//! [`crate::Tag::as_uuid`] and [`crate::Compound::get_uuid`].

/// `UUIDUtil.uuidToIntArray`.
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "each int is 32 bits of the UUID, cut out like Java's (int) casts"
)]
pub fn to_ints(uuid: u128) -> [i32; 4] {
    let int = |shift: u32| ((uuid >> shift) as u32).cast_signed();
    [int(96), int(64), int(32), int(0)]
}

/// `UUIDUtil.uuidFromIntArray` of exactly four ints; `None` for another length.
pub fn from_ints(ints: &[i32]) -> Option<u128> {
    let &[a, b, c, d] = ints else {
        return None;
    };
    let part = |v: i32| u128::from(v.cast_unsigned());
    Some((part(a) << 96) | (part(b) << 64) | (part(c) << 32) | part(d))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_ints_round_trip_most_significant_first() {
        let u = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210_u128;
        let ints = to_ints(u);
        assert_eq!(ints[0], 0x0123_4567);
        assert_eq!(ints[3], 0x7654_3210);
        assert_eq!(from_ints(&ints), Some(u));
        assert_eq!(from_ints(&ints[..3]), None);
    }
}
