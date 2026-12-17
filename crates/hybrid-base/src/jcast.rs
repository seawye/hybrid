//! Java's primitive conversions by their bytecode names (`l2i`, `d2i`, …), plus the two
//! conversions between Java `int`s and Rust lengths and indices.
//!
//! Each one is exactly Rust's `as` cast, which already behaves like Java here: integer narrowing
//! keeps the low bits (wraps), float to integer truncates towards zero, saturates and maps NaN to
//! 0, and integer to float rounds to nearest even. Vanilla code calls them where Java casts, so
//! the intent is named and the lossy cast lints stay meaningful everywhere else.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "this module is the one place that spells out Java's lossy primitive conversions"
)]

/// Java `(int) d`: truncates towards zero, saturates, NaN becomes 0.
#[inline(always)]
pub const fn d2i(d: f64) -> i32 {
    d as i32
}

/// Java `(long) d`: truncates towards zero, saturates, NaN becomes 0.
#[inline(always)]
pub const fn d2l(d: f64) -> i64 {
    d as i64
}

/// Java `(float) d`: rounds to the nearest float (ties to even).
#[inline(always)]
pub const fn d2f(d: f64) -> f32 {
    d as f32
}

/// Java `(int) f`: truncates towards zero, saturates, NaN becomes 0.
#[inline(always)]
pub const fn f2i(f: f32) -> i32 {
    f as i32
}

/// Java `(long) f`: truncates towards zero, saturates, NaN becomes 0.
#[inline(always)]
pub const fn f2l(f: f32) -> i64 {
    f as i64
}

/// Java `(int) l`: keeps the low 32 bits.
#[inline(always)]
pub const fn l2i(l: i64) -> i32 {
    l as i32
}

/// Java `(float) l`: rounds to the nearest float (ties to even).
#[inline(always)]
pub const fn l2f(l: i64) -> f32 {
    l as f32
}

/// Java `(double) l`: rounds to the nearest double (ties to even).
#[inline(always)]
pub const fn l2d(l: i64) -> f64 {
    l as f64
}

/// Java `(float) i`: rounds to the nearest float (ties to even).
#[inline(always)]
pub const fn i2f(i: i32) -> f32 {
    i as f32
}

/// Java `(byte) i`: keeps the low 8 bits.
#[inline(always)]
pub const fn i2b(i: i32) -> i8 {
    i as i8
}

/// Java `(short) i`: keeps the low 16 bits.
#[inline(always)]
pub const fn i2s(i: i32) -> i16 {
    i as i16
}

/// Java `(char) i`: keeps the low 16 bits, unsigned.
#[inline(always)]
pub const fn i2c(i: i32) -> u16 {
    i as u16
}

/// A Java `int` index or size as a Rust index. Like `as`, it sign-extends: a negative value
/// becomes huge and fails a bounds check instead of wrapping into range.
#[inline(always)]
pub const fn index(i: i32) -> usize {
    i as usize
}

/// A Rust length or index as a Java `int`, as `List.size()` returns it: keeps the low 32 bits
/// like `as` (collections here stay far below `i32::MAX`).
#[inline(always)]
pub const fn len(n: usize) -> i32 {
    n as i32
}
