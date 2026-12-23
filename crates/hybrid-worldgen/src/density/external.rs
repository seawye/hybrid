//! Density functions computed outside the engine: a plugin's density function types
//! (`<plugin>:<name>`), which stand in for named functions of a world's noise settings.
//!
//! The engine knows of such a function only its value bounds and the axes it depends on; it
//! samples it on whole volumes (the corners of interpolation cells, the columns of a slice),
//! never point by point inside a loop, so each call crosses into the plugin once per batch.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use super::function::ALL_AXES;
use crate::interval::Interval;
use crate::volume::DensityVolume;

/// A density function the engine samples through a call (a plugin's).
pub trait ExternalDensity: Send + Sync + fmt::Debug {
    /// Writes the values at the points of `volume` to `out` (`volume.len()` entries, in the
    /// volume's order). Each value is a pure function of its position (and, for a function
    /// that wraps another ([`super::DensityFunction::wrapping`]), of the wrapped function's
    /// value there, which `out` holds on entry; points outside a sampling mask may hold
    /// anything and their results are not used). Called from many threads at once.
    fn sample_volume(&self, out: &mut [f32], volume: &DensityVolume);

    /// Whether a call failed so far: what was computed since may be wrong.
    fn failed(&self) -> bool {
        false
    }
}

/// An external density function with what the compiler needs to know of it: compared and
/// hashed by identity, like a registry holder.
#[derive(Clone)]
pub struct External {
    /// Its name, for messages (`<plugin>:<name>`).
    name: Arc<str>,
    pub(crate) sampler: Arc<dyn ExternalDensity>,
    pub(crate) range: Interval,
    pub(crate) axes: u8,
}

impl External {
    /// `sampler` named `name`, with values in `[min, max]` that depend on the axes `axes`
    /// (bit 1 = X, 2 = Y, 4 = Z); `None` when the bounds are not finite and ordered.
    pub fn new(
        name: &str,
        sampler: Arc<dyn ExternalDensity>,
        min: f32,
        max: f32,
        axes: u8,
    ) -> Option<Self> {
        (min.is_finite() && max.is_finite() && min <= max).then(|| Self {
            name: name.into(),
            sampler,
            range: Interval::of(min, max),
            axes: axes & ALL_AXES,
        })
    }

    /// Its name.
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl PartialEq for External {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.sampler, &other.sampler)
    }
}

impl Eq for External {}

impl Hash for External {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.sampler).cast::<()>().hash(state);
    }
}

impl fmt::Debug for External {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)
    }
}
