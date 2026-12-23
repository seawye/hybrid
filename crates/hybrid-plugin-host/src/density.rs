//! Plugin density functions: the types plugins register as `<plugin>:<name>`
//! ([`slots::DensityFunctionSpec`]) and their instances for one world, which the built-in parts
//! of a plugin generator's world sample instead of named density functions
//! ([`slots::GenDensity`], [`GeneratorInstance::densities`]).
//!
//! A density function that fails fails the generator it was made for, like any of its calls.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, Weak};

use hybrid_abi::slots::{self, DensityFunctionSpec, DensityGrid, GenDensity, GenWorld};
use hybrid_abi::{self as abi, ItemsMut, status};
use sha2::{Digest, Sha256};

use crate::{GeneratorInstance, Inner, Plugin, SendPtr, Shared};

/// Every axis ([`slots::density_axis`]).
const ALL_AXES: u32 = slots::density_axis::X | slots::density_axis::Y | slots::density_axis::Z;

/// A registered density function type.
pub(crate) struct DensityType {
    /// `<plugin>:<name>`.
    pub(crate) key: String,
    /// The plugin that registered it.
    pub(crate) plugin: u32,
    pub(crate) spec: Shared<DensityFunctionSpec>,
}

/// Whether `name` can name a density function type in its plugin's namespace: 1 to 64
/// lowercase letters, digits, `_`, `-`, `.` and `/` (an identifier's path).
pub(crate) fn valid_density_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b'/')
        })
}

/// The push function of the sink a generator's `densities` callback writes to: copies each
/// record into the `Vec` behind `state` (`None` for a record too small or not UTF-8).
pub(crate) unsafe extern "C" fn push_density(
    state: *mut std::ffi::c_void,
    item: *const GenDensity,
) {
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: the host passes its own `Vec` as state for the call.
        let Some(out) = (unsafe { state.cast::<Vec<Option<(String, String)>>>().as_mut() }) else {
            return;
        };
        // SAFETY: the plugin passes a record valid for the call, or null.
        let entry = unsafe { item.as_ref() }
            .filter(|d| d.size as usize >= size_of::<GenDensity>())
            .and_then(|d| {
                // SAFETY: the record's strings are valid for the call.
                let (target, function) = unsafe { (d.target.to_str()?, d.function.to_str()?) };
                Some((target.to_owned(), function.to_owned()))
            });
        out.push(entry);
    });
}

/// The instance of a plugin density function type for one world, standing in for a named
/// density function of that world's built-in generator. Dropping it destroys the plugin's
/// instance.
pub struct PluginDensity {
    target: String,
    function: String,
    min: f32,
    max: f32,
    axes: u32,
    flags: u32,
    key: u64,
    failed: AtomicBool,
    plugin: Arc<Plugin>,
    spec: Shared<DensityFunctionSpec>,
    instance: SendPtr,
    /// The generator it was made for, which fails with it; weak, as the world's terrain
    /// generator (`/locate`) may outlive that.
    generator: Weak<GeneratorInstance>,
}

impl std::fmt::Debug for PluginDensity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PluginDensity")
            .field("target", &self.target)
            .field("function", &self.function)
            .finish_non_exhaustive()
    }
}

impl PluginDensity {
    /// Creates the instance of the type `function` for `world`, replacing `target`.
    pub(crate) fn create(
        host: &Inner,
        generator: Weak<GeneratorInstance>,
        world: &GenWorld,
        target: String,
        function: String,
    ) -> Result<Self, String> {
        let found = host
            .density_functions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|t| t.key == function)
            .map(|t| (t.plugin, t.spec));
        let (plugin, spec) = found
            .and_then(|(local, spec)| Some((host.plugin(local)?, spec)))
            .ok_or_else(|| format!("unknown density function type {function:?} for {target}"))?;
        let mut out = slots::DensityInstance {
            size: abi::size_of::<slots::DensityInstance>(),
            instance: std::ptr::null_mut(),
            min: 0.0,
            max: 0.0,
            axes: ALL_AXES,
            flags: 0,
            key: 0,
        };
        let s = crate::generator::generating(&plugin, || {
            // SAFETY: the plugin's function and user data live as long as its library; the
            // world record and the output are valid for the call.
            unsafe { (spec.0.create)(spec.0.user, world, &raw mut out) }
        });
        if s != status::OK || out.instance.is_null() {
            return Err(format!(
                "plugin {} could not create density function {function} (status {s})",
                plugin.id()
            ));
        }
        // Made before the checks: dropping it destroys the instance.
        let density = PluginDensity {
            target,
            function,
            min: out.min,
            max: out.max,
            axes: out.axes,
            flags: out.flags,
            key: out.key,
            failed: AtomicBool::new(false),
            plugin,
            spec,
            instance: Shared(out.instance),
            generator,
        };
        if !(density.min.is_finite() && density.max.is_finite() && density.min <= density.max) {
            return Err(format!(
                "density function {} has invalid bounds [{}, {}]",
                density.function, density.min, density.max
            ));
        }
        if density.axes & !ALL_AXES != 0 {
            return Err(format!(
                "density function {} has invalid axes {:#x}",
                density.function, density.axes
            ));
        }
        if density.flags & !slots::density_flag::WRAP != 0 {
            return Err(format!(
                "density function {} has invalid flags {:#x}",
                density.function, density.flags
            ));
        }
        Ok(density)
    }

    /// What it replaces: a noise router field or a `worldgen/density_function` key.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// Its type, `<plugin>:<name>`.
    pub fn function(&self) -> &str {
        &self.function
    }

    /// The least and the greatest value it can have.
    pub fn bounds(&self) -> (f32, f32) {
        (self.min, self.max)
    }

    /// The axes its value depends on ([`slots::density_axis`] bits).
    pub fn axes(&self) -> u32 {
        self.axes
    }

    /// Whether it wraps what it replaces ([`slots::density_flag::WRAP`]): `out` holds the
    /// replaced function's values when it is sampled.
    pub fn wraps(&self) -> bool {
        self.flags & slots::density_flag::WRAP != 0
    }

    /// Identifies what it computes across starts: its plugin's code and version and the
    /// settings the plugin named ([`slots::DensityInstance::key`]); `None` when the plugin names
    /// none, or its code is not known.
    pub fn key(&self) -> Option<u64> {
        let plugins = std::iter::successors(Some(&*self.plugin), |p| p.parent.as_deref());
        code_key(
            self.key,
            plugins.map(|p| [p.id(), &p.manifest.version, &p.sha256]),
        )
    }

    /// Writes its values at the points of `grid` to `out` (one per point, in the grid's
    /// order; for one that [`Self::wraps`], `out` holds the replaced function's values on
    /// entry); `false` when it fails (its generator then fails: the world generates nothing
    /// more), its generator failed before, or `out` does not fit the grid.
    pub fn sample(&self, grid: &DensityGrid, out: &mut [f32]) -> bool {
        let sampled = self.try_sample(grid, out);
        if !sampled {
            self.failed.store(true, Ordering::Release);
        }
        sampled
    }

    /// Whether [`Self::sample`] returned `false` so far.
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    fn try_sample(&self, grid: &DensityGrid, out: &mut [f32]) -> bool {
        let points = [grid.count_x, grid.count_y, grid.count_z]
            .iter()
            .try_fold(1usize, |n, &c| n.checked_mul(c as usize));
        if points != Some(out.len()) {
            return false;
        }
        let generator = self.generator.upgrade();
        if generator.as_ref().is_some_and(|g| g.failed()) {
            return false;
        }
        let spec = self.spec;
        let s = crate::generator::generating(&self.plugin, || {
            // SAFETY: the instance comes from `create`; the grid and the array are valid for
            // the call.
            unsafe {
                (spec.0.sample)(
                    self.instance.0,
                    grid,
                    ItemsMut {
                        ptr: out.as_mut_ptr(),
                        len: out.len(),
                    },
                )
            }
        });
        if s != status::OK {
            if let Some(generator) = generator {
                generator.fail(&format!("density function {}", self.function), s);
            }
            return false;
        }
        true
    }
}

/// The key of `settings` together with the code that computes with them: id, version and
/// SHA-256 of the plugin and of the plugin that runs it.
fn code_key<'a>(settings: u64, code: impl Iterator<Item = [&'a str; 3]>) -> Option<u64> {
    if settings == 0 {
        return None;
    }
    let mut hash = Sha256::new();
    for plugin in code {
        let [_, _, sha256] = plugin;
        if sha256.is_empty() {
            return None;
        }
        for part in plugin {
            hash.update((part.len() as u64).to_le_bytes());
            hash.update(part);
        }
    }
    hash.update(settings.to_le_bytes());
    hash.finalize()
        .first_chunk()
        .copied()
        .map(u64::from_le_bytes)
}

impl Drop for PluginDensity {
    fn drop(&mut self) {
        let destroy = self.spec.0.destroy;
        crate::generator::generating(&self.plugin, || {
            // SAFETY: the instance comes from `create` and is destroyed once.
            unsafe { destroy(self.instance.0) };
            status::OK
        });
    }
}

#[cfg(test)]
mod tests {
    use super::code_key;

    #[test]
    fn a_key_names_the_code_and_its_settings() {
        let key = |settings, code: &[[&'static str; 3]]| code_key(settings, code.iter().copied());
        let base = key(5, &[["lands", "1.0", "ab"]]);
        assert!(base.is_some());
        assert_eq!(base, key(5, &[["lands", "1.0", "ab"]]));
        for other in [
            key(6, &[["lands", "1.0", "ab"]]),
            key(5, &[["lands", "1.1", "ab"]]),
            key(5, &[["lands", "1.0", "ac"]]),
            key(5, &[["lands", "1.0", "ab"], ["wasm", "1.0", "cd"]]),
        ] {
            assert!(other.is_some() && other != base);
        }
        assert_eq!(key(0, &[["lands", "1.0", "ab"]]), None);
        assert_eq!(key(5, &[["lands", "1.0", ""]]), None);
    }
}
