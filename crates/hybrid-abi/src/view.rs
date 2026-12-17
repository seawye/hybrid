//! Views of what the other side lends: the one place that turns the `(ptr, len)` pairs of the
//! ABI into Rust slices and strings. Both sides use these instead of their own pointer code.
//!
//! Each view is `unsafe` because only the caller knows that the pair came from the other side
//! during a call that keeps it valid for `'a` (the ABI's contract). A null pointer or a length
//! of 0 is the empty view, whatever the other value is.

use crate::{Bytes, Items, ItemsMut, Str};

macro_rules! slice_view {
    ($method:ident, $element:ty, $from:ident $(, $mutable:ident)?) => {
        /// The elements.
        ///
        /// # Safety
        /// Unless `ptr` is null or `len` is zero, it points to `len` initialised elements
        /// valid for `'a`. Shared views require unchanged data, mutable views exclusive access.
        pub unsafe fn $method<'a>(self) -> &'a $($mutable)? [$element] {
            if self.len == 0 || self.ptr.is_null() {
                return &$($mutable)? [];
            }
            // SAFETY: guaranteed by the caller.
            unsafe { core::slice::$from(self.ptr, self.len) }
        }
    };
}

impl Bytes {
    slice_view!(as_slice, u8, from_raw_parts);
}

impl Str {
    slice_view!(as_bytes, u8, from_raw_parts);

    /// The string, or `None` when it is not UTF-8.
    ///
    /// # Safety
    /// As [`Str::as_bytes`].
    pub unsafe fn to_str<'a>(self) -> Option<&'a str> {
        // SAFETY: guaranteed by the caller.
        core::str::from_utf8(unsafe { self.as_bytes() }).ok()
    }
}

impl<T> Items<T> {
    slice_view!(as_slice, T, from_raw_parts);
}

impl<T> ItemsMut<T> {
    slice_view!(as_mut_slice, T, from_raw_parts_mut, mut);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_round_trip_and_treat_null_as_empty() {
        let text = "héllo";
        let bytes = [1u8, 2, 3];
        let mut items = [4u32, 5];
        // SAFETY: every view borrows a local that outlives its use.
        unsafe {
            assert_eq!(Str::new(text).to_str(), Some(text));
            assert_eq!(Bytes::new(&bytes).as_slice(), &bytes);
            assert_eq!(Items::new(&items).as_slice(), &[4, 5]);
            let raw = ItemsMut {
                ptr: items.as_mut_ptr(),
                len: items.len(),
            };
            raw.as_mut_slice()[0] = 6;
            let null = Str {
                ptr: core::ptr::null(),
                len: 5,
            };
            assert_eq!(null.to_str(), Some(""));
            let invalid = [0xffu8];
            let invalid = Str {
                ptr: invalid.as_ptr(),
                len: 1,
            };
            assert_eq!(invalid.to_str(), None);
        }
        assert_eq!(items[0], 6);
    }
}
