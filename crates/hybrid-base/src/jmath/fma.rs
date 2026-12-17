//! The fast paths of pxfm's correctly rounded `sin`, `cos`, `sin_cos` and `pow`, compiled for
//! `x86_64` CPUs with FMA and chosen at run time. pxfm picks its FMA code at compile time, so
//! the baseline `x86-64` build would always run its FMA-free variant, which emulates every
//! fused multiply-add and is two to four times slower.
//!
//! Ported from pxfm 0.1.30 (<https://github.com/awxkee/pxfm>, Copyright (c) Radzivon
//! Bartoshyk, BSD-3-Clause OR Apache-2.0, used under Apache-2.0; listed in NOTICE), each path
//! with its error bound and Ziv rounding test, so a result that passes the test is the
//! correctly rounded one: the bits pxfm returns. Every other argument (tiny, huge, special)
//! and every failed test goes to pxfm itself. Changes: `pow` squares for integer exponents
//! only where no partial product underflows, and also when its logarithm path fails the test
//! for an integer exponent; rounding to an integer uses ties-to-even (one instruction), which
//! only moves a reduced argument between two equally accurate halves.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::inline_always,
    clippy::many_single_char_names,
    clippy::neg_cmp_op_on_partial_ord,
    clippy::suboptimal_flops,
    reason = "pxfm's numerics, operation for operation"
)]
#![allow(
    clippy::disallowed_methods,
    reason = "fused multiply-adds are the point of these kernels; Java's rounding is the \
              correctly rounded result they test for"
)]

mod tables;

use tables::{EXP_REDUCE_T0, EXP_REDUCE_T1, POW_INVERSE, POW_LOG_INV, SIN_K_PI_OVER_128};

/// Whether this CPU runs the kernels. `std` detects the features once; after that this is a
/// load and a test (and a constant in builds for `x86-64-v3` and up).
#[inline]
pub(super) fn available() -> bool {
    cfg!(target_feature = "fma") || std::arch::is_x86_feature_detected!("fma")
}

/// An unevaluated sum `hi + lo`.
#[derive(Clone, Copy)]
struct Dd {
    hi: f64,
    lo: f64,
}

/// A table entry `(lo, hi)`.
#[inline(always)]
fn dd(pair: (u64, u64)) -> Dd {
    Dd {
        hi: f64::from_bits(pair.1),
        lo: f64::from_bits(pair.0),
    }
}

/// `a + b` exactly, for `|a| >= |b|`.
#[inline(always)]
fn fast_two_sum(a: f64, b: f64) -> Dd {
    let hi = a + b;
    Dd {
        hi,
        lo: b - (hi - a),
    }
}

/// `a * b` exactly.
#[inline(always)]
fn two_prod(a: f64, b: f64) -> Dd {
    let hi = a * b;
    Dd {
        hi,
        lo: a.mul_add(b, -hi),
    }
}

/// `b + a` for `|b| >= |a.hi|`.
#[inline(always)]
fn add_f64(b: f64, a: Dd) -> Dd {
    let t = fast_two_sum(b, a.hi);
    Dd {
        hi: t.hi,
        lo: a.lo + t.lo,
    }
}

/// `a * b`, dropping `a.lo * b.lo` (pxfm's `quick_mult`).
#[inline(always)]
fn quick_mul(a: Dd, b: Dd) -> Dd {
    let r = two_prod(a.hi, b.hi);
    Dd {
        hi: r.hi,
        lo: a.lo.mul_add(b.hi, a.hi.mul_add(b.lo, r.lo)),
    }
}

/// `a * b` (pxfm's `quick_mult_f64`).
#[inline(always)]
fn quick_mul_f64(a: Dd, b: f64) -> Dd {
    let hi = b * a.hi;
    Dd {
        hi,
        lo: b.mul_add(a.lo, b.mul_add(a.hi, -hi)),
    }
}

/// `a * b`, renormalised (pxfm's `mult`).
#[inline(always)]
fn mul(a: Dd, b: Dd) -> Dd {
    let c = two_prod(a.hi, b.hi);
    let tl1 = a.hi.mul_add(b.lo, a.lo * b.lo);
    let cl2 = a.lo.mul_add(b.hi, tl1);
    fast_two_sum(c.hi, c.lo + cl2)
}

/// `1 / a` (pxfm's `recip`).
#[inline(always)]
fn recip(a: Dd) -> Dd {
    let y = 1.0 / a.hi;
    let e1 = (-a.hi).mul_add(y, 1.0);
    let e2 = (-a.lo).mul_add(y, e1);
    Dd { hi: y, lo: y * e2 }
}

const E_BIAS: u64 = 1023;
/// `|x| <= 0.0490874`: the polynomial without range reduction.
const SMALL: u64 = 0x3fa9_21fb_d34a_9550;
const TWO_M52: f64 = f64::from_bits(0x3cb0_0000_0000_0000);
const TWO_M65: f64 = f64::from_bits(0x3be0_0000_0000_0000);

/// For `2^-7 < |x| < 2^16`: `k = round(x * 128 / pi)` and `x - k * pi / 128` with an error
/// below `2^-111`.
#[inline(always)]
fn reduce(x: f64) -> (Dd, u64) {
    const MPI_OVER_128: [f64; 3] = [
        f64::from_bits(0xbf99_21fb_5440_0000),
        f64::from_bits(0xbd70_b461_1a60_0000),
        f64::from_bits(0xbb43_198a_2e03_7073),
    ];
    const ONE_TWENTY_EIGHT_OVER_PI: f64 = f64::from_bits(0x4044_5f30_6dc9_c883);
    let kd = (x * ONE_TWENTY_EIGHT_OVER_PI).round_ties_even();
    let y_hi = kd.mul_add(MPI_OVER_128[0], x);
    let u_hi = kd.mul_add(MPI_OVER_128[1], y_hi);
    let u1 = kd.mul_add(MPI_OVER_128[1], y_hi - u_hi);
    let u_lo = kd.mul_add(MPI_OVER_128[2], u1);
    (Dd { hi: u_hi, lo: u_lo }, kd as i64 as u64)
}

/// `sin(y)`, `cos(y)` for `|y| <= pi / 256` and the error bound of the results.
#[inline(always)]
fn eval(u: Dd) -> (Dd, Dd, f64) {
    let c = |bits: u64| f64::from_bits(bits);
    let u_hi_sq = u.hi * u.hi;
    let p1 = u_hi_sq.mul_add(c(0xbf2a_01a0_1a01_a01a), c(0x3f81_1111_1111_1111));
    let q1 = u_hi_sq.mul_add(c(0x3fa5_5555_5555_5555), c(0xbfe0_0000_0000_0000));
    let u_hi_3 = u_hi_sq * u.hi;
    let p2 = u_hi_sq.mul_add(p1, c(0xbfc5_5555_5555_5555));
    let q2 = u_hi_sq.mul_add(q1, 1.0);
    let sin_lo = u_hi_3.mul_add(p2, u.lo * q2);

    let u_hi_neg_half = -0.5 * u.hi;
    let v_hi = u.hi.mul_add(u_hi_neg_half, 1.0);
    let v_lo = u.hi.mul_add(u_hi_neg_half, 1.0 - v_hi);
    let r1 = u_hi_sq.mul_add(c(0x3efa_01a0_1a01_a01a), c(0xbf56_c16c_16c1_6c17));
    let s1 = u_hi_sq.mul_add(c(0x3fc5_5555_5555_5555), -1.0);
    let u_hi_4 = u_hi_sq * u_hi_sq;
    let r2 = u_hi_sq.mul_add(r1, c(0x3fa5_5555_5555_5555));
    let s2 = (u.hi * u.lo).mul_add(s1, v_lo);
    let cos_lo = u_hi_4.mul_add(r2, s2);

    let err = u_hi_3.mul_add(c(0x3cc0_0000_0000_0000), c(0x3960_0000_0000_0000));
    (fast_two_sum(u.hi, sin_lo), fast_two_sum(v_hi, cos_lo), err)
}

/// `a + b` with `|a.hi| >= |b.hi|`, rounded, if `err` cannot change the rounding.
#[inline(always)]
fn sum_rounded(a: Dd, b: Dd, err: f64) -> Option<f64> {
    let mut r = fast_two_sum(a.hi, b.hi);
    r.lo += a.lo + b.lo;
    (r.hi + (r.lo + err) == r.hi + (r.lo - err)).then_some(r.lo + r.hi)
}

/// `sin(x)` and `cos(x) - 1` polynomials for `|x| <= 0.0490874`, with their error bound.
#[inline(always)]
fn small(x: f64) -> (Dd, Dd, f64) {
    let c = |bits: u64| f64::from_bits(bits);
    let x2 = x * x;
    let x4 = x2 * x2;
    let p01 = x2.mul_add(c(0x3f81_1111_1110_e45a), c(0xbfc5_5555_5555_5555));
    let p23 = x2.mul_add(c(0x3ec7_1819_b9bf_01ef), c(0xbf2a_019f_fd7f_daaf));
    let sin = fast_two_sum(x, x2 * x4.mul_add(p23, p01) * x);
    let p01 = x2.mul_add(c(0x3fa5_5555_5555_54a4), c(0xbfe0_0000_0000_0000));
    let p23 = x2.mul_add(c(0x3efa_013d_3d01_cf7f), c(0xbf56_c16c_1619_b84a));
    let cos = fast_two_sum(1.0, x2 * x4.mul_add(p23, p01));
    (sin, cos, x2.mul_add(TWO_M52, TWO_M65))
}

/// `v` rounded, if `err` cannot change the rounding.
#[inline(always)]
fn rounded(v: Dd, err: f64) -> Option<f64> {
    let up = v.hi + (v.lo + err);
    (up == v.hi + (v.lo - err)).then_some(up)
}

/// `Math.sin`.
#[target_feature(enable = "fma")]
pub(super) fn sin(x: f64) -> f64 {
    let x_e = (x.to_bits() >> 52) & 0x7ff;
    let r = if !(E_BIAS - 26..E_BIAS + 16).contains(&x_e) {
        None
    } else if x.to_bits() & 0x7fff_ffff_ffff_ffff <= SMALL {
        let (s, _, err) = small(x);
        rounded(s, err)
    } else {
        let (y, k) = reduce(x);
        let (sin_y, cos_y, err) = eval(y);
        let sin_k = dd(SIN_K_PI_OVER_128[(k & 255) as usize]);
        let cos_k = dd(SIN_K_PI_OVER_128[(k.wrapping_add(64) & 255) as usize]);
        sum_rounded(quick_mul(cos_y, sin_k), quick_mul(sin_y, cos_k), err)
    };
    r.unwrap_or_else(|| pxfm::f_sin(x))
}

/// `Math.cos`.
#[target_feature(enable = "fma")]
pub(super) fn cos(x: f64) -> f64 {
    let x_e = (x.to_bits() >> 52) & 0x7ff;
    let r = if !(E_BIAS - 27..E_BIAS + 16).contains(&x_e) {
        None
    } else if x.to_bits() & 0x7fff_ffff_ffff_ffff <= SMALL {
        let (_, c, err) = small(x);
        rounded(c, err)
    } else {
        let (y, k) = reduce(x);
        let (sin_y, cos_y, err) = eval(y);
        let msin_k = dd(SIN_K_PI_OVER_128[(k.wrapping_add(128) & 255) as usize]);
        let cos_k = dd(SIN_K_PI_OVER_128[(k.wrapping_add(64) & 255) as usize]);
        sum_rounded(quick_mul(cos_y, cos_k), quick_mul(sin_y, msin_k), err)
    };
    r.unwrap_or_else(|| pxfm::f_cos(x))
}

/// `(Math.sin(x), Math.cos(x))`.
#[target_feature(enable = "fma")]
pub(super) fn sin_cos(x: f64) -> (f64, f64) {
    let x_e = (x.to_bits() >> 52) & 0x7ff;
    let r = if !(E_BIAS - 27..E_BIAS + 16).contains(&x_e) {
        None
    } else if x.to_bits() & 0x7fff_ffff_ffff_ffff <= SMALL {
        let (s, c, err) = small(x);
        rounded(s, err).zip(rounded(c, err))
    } else {
        let (y, k) = reduce(x);
        let (sin_y, cos_y, err) = eval(y);
        let sin_k = dd(SIN_K_PI_OVER_128[(k & 255) as usize]);
        let cos_k = dd(SIN_K_PI_OVER_128[(k.wrapping_add(64) & 255) as usize]);
        let msin_k = Dd {
            hi: -sin_k.hi,
            lo: -sin_k.lo,
        };
        sum_rounded(quick_mul(cos_y, sin_k), quick_mul(sin_y, cos_k), err).zip(sum_rounded(
            quick_mul(cos_y, cos_k),
            quick_mul(sin_y, msin_k),
            err,
        ))
    };
    r.unwrap_or_else(|| pxfm::f_sincos(x))
}

/// `Math.pow` for `x > 0` normal and finite, `x != 1`, `y` finite with `2^-969 <= |y| <=
/// 0x1.74910d52d3052p+62`, `y` not `0`, `±1/2`, `±1` or `±2`: everything else (and every
/// failed rounding test) goes to pxfm, which also keeps Java's rules for NaN and `±1 ^ ±∞`
/// to the caller.
#[target_feature(enable = "fma")]
pub(super) fn pow(x: f64, y: f64) -> f64 {
    const ONE: u64 = 0x3ff0_0000_0000_0000;
    let x_u = x.to_bits();
    let y_a = y.to_bits() & 0x7fff_ffff_ffff_ffff;
    let normal_positive = x_u.wrapping_sub(0x0010_0000_0000_0000) < 0x7fe0_0000_0000_0000;
    let r = if !normal_positive
        || x_u == ONE
        || (y_a >> 52) < 0x36
        || y_a > 0x43d7_4910_d52d_3052
        || matches!(y_a, 0x3fe0_0000_0000_0000 | ONE | 0x4000_0000_0000_0000)
    {
        None
    } else if y == y.round_ties_even()
        && y_a <= 0x4020_0000_0000_0000
        && (0x3bf0_0000_0000_0000..=0x43f0_0000_0000_0000).contains(&x_u)
    {
        // Squaring beats log and exp up to |y| = 8. With 2^-64 <= x <= 2^64 every partial
        // product and its low part stay normal (pxfm takes this path for |y| <= 102 and
        // 2^-51 < |x| <= 2^10, where a subnormal low part can pass the rounding test with a
        // wrong last bit).
        powi(x, y)
    } else {
        let (l, cancel) = log_1(x);
        let y_log_x = quick_mul_f64(l, y);
        let res = exp_1(y_log_x);
        let err = f64::from_bits(if cancel {
            0x3c55_7000_0000_0000
        } else {
            0x3bf2_7000_0000_0000
        });
        let res_min = res.hi + err.mul_add(-res.hi, res.lo);
        let res_max = res.hi + err.mul_add(res.hi, res.lo);
        if res_min == res_max {
            Some(res_max)
        } else if y == y.round_ties_even()
            && y_a <= 0x4130_0000_0000_0000
            && y_log_x.hi.abs() < 600.0
        {
            // Near 1 the logarithm's wider bound fails often (0.997^n). Squaring with at most
            // 40 double-double products for |y| <= 2^20 stays within 2^-97 of x^y, far inside
            // its 2^-59 test, and |y log x| < 600 keeps every partial power and its low part
            // normal.
            powi(x, y)
        } else {
            None
        }
    };
    r.unwrap_or_else(|| pxfm::f_pow(x, y))
}

/// `x^y` for integer `y` by squaring in double-double.
#[inline(always)]
fn powi(x: f64, y: f64) -> Option<f64> {
    const ERR: f64 = f64::from_bits(0x3c40_0000_0000_0000);
    let mut n = y.abs() as u32;
    let mut s = Dd { hi: x, lo: 0.0 };
    let mut acc = if n & 1 != 0 {
        s
    } else {
        Dd { hi: 1.0, lo: 0.0 }
    };
    loop {
        n >>= 1;
        if n == 0 {
            break;
        }
        s = mul(s, s);
        if n & 1 != 0 {
            acc = mul(acc, s);
        }
    }
    let z = if y.is_sign_negative() {
        recip(acc)
    } else {
        acc
    };
    let ub = z.hi + ERR.mul_add(-z.hi, z.lo);
    let lb = z.hi + ERR.mul_add(z.hi, z.lo);
    (ub == lb).then_some(z.lo + z.hi)
}

/// `log(x)` for normal positive `x`, with a relative error below `2^-67.05`, and whether
/// cancellation (x near 1) needs the wider rounding bound.
#[inline(always)]
fn log_1(x: f64) -> (Dd, bool) {
    const LOG2_HI: f64 = f64::from_bits(0x3fe6_2e42_fefa_3800);
    const LOG2_LO: f64 = f64::from_bits(0x3d2e_f357_93c7_6730);
    let x_u = x.to_bits();
    let m = (x_u & 0x000f_ffff_ffff_ffff) + (1 << 52);
    let mut t = f64::from_bits((x_u & 0x000f_ffff_ffff_ffff) | (0x3ff << 52));
    let mut e = ((x_u >> 52) & 0x7ff) as i64 - 0x3ff;
    // Keep 1/sqrt(2) < t < sqrt(2).
    let i = if m >= 0x16_a09e_667f_3bcd {
        e += 1;
        t *= 0.5;
        m >> 45
    } else {
        m >> 44
    };
    let i = i as usize - 181;
    let r = f64::from_bits(POW_INVERSE[i]);
    let l = dd(POW_LOG_INV[i]);
    let z = r.mul_add(t, -1.0);
    let th = (e as f64).mul_add(LOG2_HI, l.hi);
    let tl = (e as f64).mul_add(LOG2_LO, l.lo);
    let v = add_f64(th, Dd { hi: z, lo: tl });
    let p = log_poly_1(z);
    let v = add_f64(
        v.hi,
        Dd {
            hi: p.hi,
            lo: v.lo + p.lo,
        },
    );
    if e == 0 && v.lo.abs() > v.hi.abs() * f64::from_bits(0x3e70_0000_0000_0000) {
        return (fast_two_sum(v.hi, v.lo), true);
    }
    (v, false)
}

/// `log(1 + z) - z` for `|z| < 0.0040283203125`.
#[inline(always)]
fn log_poly_1(z: f64) -> Dd {
    let c = |bits: u64| f64::from_bits(bits);
    let w = two_prod(z, z);
    let t = c(0xbfc0_001f_0c80_e8ce).mul_add(z, c(0x3fc2_4945_26fd_4a06));
    let u = c(0xbfc5_5555_553d_1eb4).mul_add(z, c(0x3fc9_9999_9981_f535));
    let v = c(0xbfd0_0000_0000_0003).mul_add(z, c(0x3fd5_5555_5555_5558));
    let u = t.mul_add(w.hi, u);
    let v = u.mul_add(w.hi, v);
    let u = v * w.hi;
    Dd {
        hi: -0.5 * w.hi,
        lo: u.mul_add(z, -0.5 * w.lo),
    }
}

/// `exp(r)` with a relative error below `2^-64.9`; NaN where the result may overflow or
/// underflow, which fails the rounding test.
#[inline(always)]
fn exp_1(r: Dd) -> Dd {
    const RHO0: f64 = f64::from_bits(0xc087_4910_ee4e_8a27);
    const RHO1: f64 = f64::from_bits(0xc084_83b8_cca4_21af);
    const RHO2: f64 = f64::from_bits(0x4086_2e42_e709_a95b);
    const RHO3: f64 = f64::from_bits(0x4086_2e43_16ea_5df9);
    const INVLOG2: f64 = f64::from_bits(0x40b7_1547_652b_82fe);
    const LOG2H: f64 = f64::from_bits(0x3f26_2e42_fefa_39ef);
    const LOG2L: f64 = f64::from_bits(0x3bba_bc9e_3b39_803f);
    if !(r.hi <= RHO2) {
        let v = if r.hi > RHO3 { f64::MAX } else { f64::NAN };
        return Dd { hi: v, lo: v };
    }
    if r.hi < RHO1 {
        return if r.hi < RHO0 {
            Dd {
                hi: 0.0,
                lo: f64::from_bits(1) * 0.5,
            }
        } else {
            Dd {
                hi: f64::NAN,
                lo: f64::NAN,
            }
        };
    }
    let k = (r.hi * INVLOG2).round_ties_even();
    let zh = LOG2H.mul_add(-k, r.hi);
    let zl = LOG2L.mul_add(-k, r.lo);
    let bk = k as i64;
    let t0 = dd(EXP_REDUCE_T0[((bk >> 6) & 0x3f) as usize]);
    let t1 = dd(EXP_REDUCE_T1[(bk & 0x3f) as usize]);
    let de = quick_mul(quick_mul(t1, t0), exp_poly_1(zh + zl));
    let scale = f64::from_bits((((bk >> 12) + 0x3ff) as u64) << 52);
    Dd {
        hi: de.hi * scale,
        lo: de.lo * scale,
    }
}

/// `exp(z)` for `|z| < 2^-12.905`.
#[inline(always)]
fn exp_poly_1(z: f64) -> Dd {
    let c = |bits: u64| f64::from_bits(bits);
    let q = c(0x3fa5_5555_5584_9d8d).mul_add(z, c(0x3fc5_5555_5599_7996));
    let q = q.mul_add(z, 0.5);
    let h0 = q.mul_add(z, 1.0);
    add_f64(1.0, two_prod(z, h0))
}
