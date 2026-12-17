//! Four `f32` lanes whose arithmetic is four scalar `f32` operations, lane by lane, with the
//! same IEEE results, and the AVX2 check of the eight-lane kernels.

/// Proof that the CPU supports AVX2: only [`avx2`] makes one, after checking. Code compiled
/// for AVX2 (`#[target_feature(enable = "avx2")]`) takes one to be callable safely.
#[cfg(target_arch = "x86_64")]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Avx2(());

/// An [`Avx2`] if the CPU supports AVX2 and the AVX2 kernel is not switched off (checked once,
/// then cached). `HYBRID_NOISE_LANES=sse` forces the four-lane path every x86-64 CPU has, so
/// the path of CPUs without AVX2 can be tested and measured on any machine (#291).
#[cfg(target_arch = "x86_64")]
#[inline]
pub(crate) fn avx2() -> Option<Avx2> {
    static AVX2: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let on = *AVX2.get_or_init(|| {
        hybrid_platform::env::var_os("HYBRID_NOISE_LANES").is_none_or(|lanes| lanes != "sse")
            && std::arch::is_x86_feature_detected!("avx2")
    });
    on.then_some(Avx2(()))
}

/// Arrays to AVX vectors and back: the same size, and every bit pattern is valid for both, so
/// `bytemuck` converts them without `unsafe` (a plain move, like an unaligned load or store).
#[cfg(target_arch = "x86_64")]
pub(crate) mod convert {
    use std::arch::x86_64::{__m256, __m256i};

    #[inline]
    pub(crate) fn m256(values: [f32; 8]) -> __m256 {
        bytemuck::cast(values)
    }

    #[inline]
    pub(crate) fn from_m256(vector: __m256) -> [f32; 8] {
        bytemuck::cast(vector)
    }

    #[inline]
    pub(crate) fn m256i(values: [i32; 8]) -> __m256i {
        bytemuck::cast(values)
    }
}

/// Four `f32` values, in one vector register (`wide`: SSE2 on x86-64, NEON on aarch64), whose
/// `fadd`, `fsub` and `fmul` round like the scalar instructions (no fused multiply-add is
/// formed from them).
#[derive(Clone, Copy, Debug)]
pub(super) struct F32x4(wide::f32x4);

impl F32x4 {
    #[inline(always)]
    pub fn new(values: [f32; 4]) -> Self {
        Self(wide::f32x4::new(values))
    }

    #[inline(always)]
    pub fn splat(value: f32) -> Self {
        Self(wide::f32x4::splat(value))
    }

    #[inline(always)]
    pub fn to_array(self) -> [f32; 4] {
        self.0.to_array()
    }

    #[inline(always)]
    pub fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }

    #[inline(always)]
    pub fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0)
    }

    #[inline(always)]
    pub fn mul(self, other: Self) -> Self {
        Self(self.0 * other.0)
    }
}

impl F32x4 {
    /// `Mth.smoothstep(float)` per lane.
    #[inline(always)]
    pub fn smoothstep(self) -> Self {
        let x = self;
        x.mul(x).mul(x).mul(
            x.mul(x.mul(Self::splat(6.0)).sub(Self::splat(15.0)))
                .add(Self::splat(10.0)),
        )
    }

    /// `Mth.lerp(alpha, p0, p1)` per lane.
    #[inline(always)]
    pub fn lerp(alpha: Self, p0: Self, p1: Self) -> Self {
        p0.add(alpha.mul(p1.sub(p0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mth::lerp_f;

    #[test]
    fn lanes_match_scalar_arithmetic() {
        let a = [0.1f32, -3.75, 1.0e-30, 7.0e20];
        let b = [0.3f32, 2.5, -1.0e-30, f32::MAX];
        let c = [0.7f32, 1.0 / 3.0, 0.5, -2.0];
        let lanes = F32x4::lerp(F32x4::new(a), F32x4::new(b), F32x4::new(c)).to_array();
        for i in 0..4 {
            assert_eq!(lanes[i].to_bits(), lerp_f(a[i], b[i], c[i]).to_bits());
        }
        let mixed = F32x4::new(a)
            .mul(F32x4::splat(3.0))
            .sub(F32x4::new(c))
            .to_array();
        for i in 0..4 {
            assert_eq!(mixed[i].to_bits(), (a[i] * 3.0 - c[i]).to_bits());
        }
    }
}
