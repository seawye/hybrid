//! Java's `java.lang.Math` functions with the same bits on every platform, CPU and libc. Use
//! these wherever Vanilla calls `Math`; `Mth.sin`/`Mth.cos`/`Mth.atan2` are Vanilla's own
//! (`crate::math`), and `sqrt` is exact everywhere (`f64::sqrt`).
//!
//! On the reference JVM (`HotSpot` on `x86_64`) two kinds of functions exist (measured from
//! outside, #300):
//!
//! - `sin`, `cos`, `tan`, `tanh`, `exp`, `log`, `log10`, `pow` and `cbrt` run on platform
//!   intrinsics that are not correctly rounded. Ours are correctly rounded, which matches them
//!   best: they differ in the last ulp for 0 to 0.23 % of the arguments (per function; `log10`
//!   matched in every sample, `log` in all but one of 300 000). On `aarch64` the JVM's own results differ from `x86_64`
//!   for several percent of the arguments, so Vanilla itself is not the same everywhere there.
//!   Decisions that sit on that last ulp go through [`UlpSensitiveSinCos`], which asks Java
//!   ([`JavaMath`]) where it can.
//! - `asin`, `acos`, `atan`, `atan2`, `sinh`, `expm1` and `log1p` are fdlibm (`StrictMath`) on
//!   every JVM, and ours give fdlibm's bits. `hypot` is near fdlibm (one ulp off for some
//!   arguments).
//!
//! The JVM's code is GPLv2 with Classpath Exception: nothing of it is ported.

mod fdlibm;
#[cfg(target_arch = "x86_64")]
mod fma;
mod oracle;
mod sensitive;

pub use oracle::{JavaFn, JavaMath, MathOracle};
pub use sensitive::{
    TrigShift, UlpSensitiveSinCos, record_ulp_sensitive_inputs, set_trig_shift, trig_shift,
};

/// Calls the FMA kernel `$fma` where the CPU has FMA (`x86_64`), else pxfm's `$fallback`:
/// both give the same correctly rounded bits.
macro_rules! with_fma {
    ($fma:ident, $fallback:path, $($arg:expr),+) => {{
        #[cfg(target_arch = "x86_64")]
        if fma::available() {
            // SAFETY: `available` checked that the CPU has FMA.
            return unsafe { fma::$fma($($arg),+) };
        }
        $fallback($($arg),+)
    }};
}

/// `Math.sin`.
#[inline]
pub fn sin(x: f64) -> f64 {
    with_fma!(sin, pxfm::f_sin, x)
}

/// `Math.cos`.
#[inline]
pub fn cos(x: f64) -> f64 {
    with_fma!(cos, pxfm::f_cos, x)
}

/// `(Math.sin(x), Math.cos(x))`, faster than both calls.
#[inline]
pub fn sin_cos(x: f64) -> (f64, f64) {
    with_fma!(sin_cos, pxfm::f_sincos, x)
}

/// `Math.tan`.
#[inline]
pub fn tan(x: f64) -> f64 {
    pxfm::f_tan(x)
}

/// `Math.tanh`.
#[inline]
pub fn tanh(x: f64) -> f64 {
    pxfm::f_tanh(x)
}

/// `Math.exp`.
#[inline]
pub fn exp(x: f64) -> f64 {
    pxfm::f_exp(x)
}

/// `Math.log`.
#[inline]
pub fn log(x: f64) -> f64 {
    pxfm::f_log(x)
}

/// `Math.log10`.
#[inline]
pub fn log10(x: f64) -> f64 {
    pxfm::f_log10(x)
}

/// `Math.pow`: unlike C's `pow`, a NaN exponent and `(±1) ^ ±∞` give NaN.
#[inline]
#[allow(
    clippy::float_cmp,
    clippy::cast_possible_truncation,
    reason = "Java's special case is a base of exactly ±1; `2^k` checks its integer exponent"
)]
pub fn pow(base: f64, exponent: f64) -> f64 {
    if exponent.is_nan() || (exponent.is_infinite() && base.abs() == 1.0) {
        return f64::NAN;
    }
    if base == 2.0 {
        // `2^k` for a normal result is exact: build it.
        let k = exponent as i32;
        if f64::from(k) == exponent && (-1022..=1023).contains(&k) {
            return f64::from_bits(u64::from((k + 1023).unsigned_abs()) << 52);
        }
    }
    with_fma!(pow, pxfm::f_pow, base, exponent)
}

/// `Math.cbrt`.
#[inline]
pub fn cbrt(x: f64) -> f64 {
    pxfm::f_cbrt(x)
}

/// `Math.asin` (fdlibm).
#[inline]
pub fn asin(x: f64) -> f64 {
    libm::asin(x)
}

/// `Math.acos` (fdlibm).
#[inline]
pub fn acos(x: f64) -> f64 {
    libm::acos(x)
}

/// `Math.atan` (fdlibm).
#[inline]
pub fn atan(x: f64) -> f64 {
    libm::atan(x)
}

/// `Math.atan2(y, x)` (fdlibm). Vanilla's `Mth.atan2` is `crate::math::atan2`.
#[inline]
pub fn atan2(y: f64, x: f64) -> f64 {
    libm::atan2(y, x)
}

/// `Math.sinh` (fdlibm).
#[inline]
pub fn sinh(x: f64) -> f64 {
    libm::sinh(x)
}

/// `Math.expm1` (fdlibm).
#[inline]
pub fn expm1(x: f64) -> f64 {
    libm::expm1(x)
}

/// `Math.log1p` (fdlibm).
#[inline]
pub fn log1p(x: f64) -> f64 {
    fdlibm::log1p(x)
}

/// `Math.hypot`: near fdlibm's (it can be one ulp off).
#[inline]
pub fn hypot(x: f64, y: f64) -> f64 {
    libm::hypot(x, y)
}
