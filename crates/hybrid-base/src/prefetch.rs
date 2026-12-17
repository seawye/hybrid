//! Software prefetch hints for loops whose next reads are known ahead (chunk iteration).

/// Asks the CPU to start loading the cache line at `ptr`. Only a hint: it never reads in the
/// language sense, never faults (also for dangling or null pointers) and does nothing on
/// targets without a prefetch instruction.
#[inline(always)]
pub fn read<T>(ptr: *const T) {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: `prefetcht0` is part of SSE, which every x86_64 CPU has; a prefetch does not
    // access memory architecturally and cannot fault, whatever the address.
    unsafe {
        std::arch::x86_64::_mm_prefetch::<{ std::arch::x86_64::_MM_HINT_T0 }>(ptr.cast());
    }
    #[cfg(target_arch = "aarch64")]
    // SAFETY: `prfm` is a hint of every aarch64 CPU; it does not access memory
    // architecturally and cannot fault, whatever the address.
    unsafe {
        std::arch::asm!(
            "prfm pldl1keep, [{ptr}]",
            ptr = in(reg) ptr,
            options(nostack, preserves_flags, readonly)
        );
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    let _ = ptr;
}

/// [`read`] for every cache line of `value` (a struct or slice the code reads next).
#[inline]
pub fn lines<T: ?Sized>(value: &T) {
    let start: *const u8 = std::ptr::from_ref(value).cast();
    let bytes = std::mem::size_of_val(value);
    let mut offset = 0;
    while offset < bytes {
        read(start.wrapping_add(offset));
        offset += 64;
    }
}
