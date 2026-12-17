//! `sin`/`cos` for decisions on their last ulp (#300), and the world generation sweep's probe
//! for them.

use std::cell::{Cell, RefCell};

use super::{JavaFn, MathOracle};

/// A 1-ulp probe for the known sin/cos limit (#300): [`UlpSensitiveSinCos`] adds `sin` and `cos`
/// ulps (away from zero for positive values) to its values for exactly `input`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrigShift {
    pub input: f64,
    pub sin: i8,
    pub cos: i8,
}

thread_local! {
    /// The probe of this thread; `None` except in the world generation sweep (#300).
    static TRIG_SHIFT: Cell<Option<TrigShift>> = const { Cell::new(None) };
    /// Whether [`UlpSensitiveSinCos::new`] records its angles on this thread.
    static TRIG_RECORDING: Cell<bool> = const { Cell::new(false) };
    static TRIG_RECORDED: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
}

/// How close to a threshold a value of [`UlpSensitiveSinCos::eval`] must be before one ulp of
/// `sin` or `cos` is checked: far above what one ulp moves the values of its call sites.
const ULP_NEAR: f64 = 1e-9;

/// `(Math.sin(angle), Math.cos(angle))` for a call site whose decisions can sit on their last ulp
/// (#300): values computed from them are compared with thresholds, and a value can land right on
/// one (an iceberg ellipse with `a == c` puts lattice points exactly on its rim).
///
/// [`eval`](Self::eval) uses Java's exact results from the [`MathOracle`] (only given in the
/// `vanilla` profile) when shifting `sin` or `cos` by one ulp would change a comparison;
/// everywhere else, and without an oracle, it costs one call of the closure.
#[derive(Debug)]
pub struct UlpSensitiveSinCos<'o> {
    angle: f64,
    sin_cos: Cell<(f64, f64)>,
    /// `None` without an oracle and once Java was asked for `angle`.
    oracle: Cell<Option<&'o dyn MathOracle>>,
}

impl<'o> UlpSensitiveSinCos<'o> {
    /// Records `angle` for the sweep's probe while recording is on.
    pub fn new(angle: f64, oracle: Option<&'o dyn MathOracle>) -> Self {
        if TRIG_RECORDING.get() {
            TRIG_RECORDED.with_borrow_mut(|r| {
                if r.last().is_none_or(|l| l.to_bits() != angle.to_bits()) {
                    r.push(angle);
                }
            });
        }
        Self {
            angle,
            sin_cos: Cell::new(probed(angle, super::sin_cos(angle))),
            oracle: Cell::new(oracle),
        }
    }

    /// `value(sin, cos)`, which the caller only compares (`<`, `>`, `==`) with `thresholds`:
    /// computed from Java's exact `sin` and `cos` when one ulp of ours could change a comparison
    /// and an oracle answers.
    pub fn eval(&self, thresholds: &[f64], value: impl Fn(f64, f64) -> f64) -> f64 {
        let (sin, cos) = self.sin_cos.get();
        let v = value(sin, cos);
        let Some(oracle) = self.oracle.get() else {
            return v;
        };
        if !thresholds.iter().any(|&t| (v - t).abs() <= ULP_NEAR) {
            return v;
        }
        let sides = |v: f64| thresholds.iter().map(move |&t| v.partial_cmp(&t));
        let sensitive = [-1, 0, 1]
            .into_iter()
            .flat_map(|ds| [-1, 0, 1].into_iter().map(move |dc| (ds, dc)))
            .filter(|&shift| shift != (0, 0))
            .any(|(ds, dc)| !sides(value(shift_ulps(sin, ds), shift_ulps(cos, dc))).eq(sides(v)));
        if !sensitive {
            return v;
        }
        self.oracle.set(None);
        let calls = [
            (JavaFn::Sin, self.angle, 0.0),
            (JavaFn::Cos, self.angle, 0.0),
        ];
        match oracle.eval(&calls).as_deref() {
            Some(&[sin, cos]) => {
                self.sin_cos.set((sin, cos));
                value(sin, cos)
            }
            _ => v,
        }
    }
}

/// The 1-ulp probe of this thread (#300).
pub fn trig_shift() -> Option<TrigShift> {
    TRIG_SHIFT.get()
}

/// Sets the 1-ulp probe of this thread; only for the world generation sweep (#300).
pub fn set_trig_shift(shift: Option<TrigShift>) {
    TRIG_SHIFT.set(shift);
}

/// Starts (`true`) or stops recording the angles of [`UlpSensitiveSinCos`] on this thread
/// and returns those recorded so far; only for the world generation sweep (#300).
pub fn record_ulp_sensitive_inputs(on: bool) -> Vec<f64> {
    TRIG_RECORDING.set(on);
    TRIG_RECORDED.take()
}

/// `sin_cos` of `angle`, shifted by the probe of this thread if it is for `angle`.
fn probed(angle: f64, (sin, cos): (f64, f64)) -> (f64, f64) {
    match TRIG_SHIFT.get() {
        Some(s) if s.input.to_bits() == angle.to_bits() => {
            (shift_ulps(sin, s.sin), shift_ulps(cos, s.cos))
        }
        _ => (sin, cos),
    }
}

#[inline]
fn shift_ulps(value: f64, ulps: i8) -> f64 {
    if ulps == 0 || value == 0.0 || !value.is_finite() {
        return value;
    }
    f64::from_bits(value.to_bits().wrapping_add_signed(i64::from(ulps)))
}
