//! The time each plugin spends in calls from the server, measured only while the server
//! measures (`/hybrid lag`, `/hybrid profile`): without a measurement a call pays one
//! relaxed load. A plugin's time is its own: calls nested in it (another plugin's event handler
//! it caused) count for the nested plugin only.

use hybrid_platform::time::Duration;
use std::cell::Cell;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::PluginHost;

thread_local! {
    /// The time of the calls nested in the running timed call of this thread.
    static NESTED: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

/// A plugin's measured time.
#[derive(Debug, Default)]
pub(crate) struct Timing {
    on: AtomicBool,
    nanos: AtomicU64,
    calls: AtomicU64,
}

impl Timing {
    /// Whether calls are timed.
    #[inline]
    pub(crate) fn is_on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    /// Starts timing from zero.
    pub(crate) fn start(&self) {
        self.nanos.store(0, Ordering::Relaxed);
        self.calls.store(0, Ordering::Relaxed);
        self.on.store(true, Ordering::Release);
    }

    /// Stops timing: the own time and the number of calls since [`Timing::start`].
    pub(crate) fn stop(&self) -> (Duration, u64) {
        self.on.store(false, Ordering::Release);
        (
            Duration::from_nanos(self.nanos.swap(0, Ordering::Relaxed)),
            self.calls.swap(0, Ordering::Relaxed),
        )
    }

    /// Runs `f` and adds its time without the calls nested in it.
    pub(crate) fn time<R>(&self, f: impl FnOnce() -> R) -> R {
        let outer = NESTED.replace(Duration::ZERO);
        let start = hybrid_platform::time::now();
        let result = f();
        let spent = start.elapsed();
        let nested = NESTED.replace(outer.saturating_add(spent));
        let own = u64::try_from(spent.saturating_sub(nested).as_nanos()).unwrap_or(u64::MAX);
        self.nanos.fetch_add(own, Ordering::Relaxed);
        self.calls.fetch_add(1, Ordering::Relaxed);
        result
    }
}

/// A plugin's measured time (the Open Bukkit Layer counts as one plugin with the plugins it
/// hosts).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginTime {
    /// The plugin's name.
    pub name: String,
    /// The time of its calls without the calls nested in them, on every thread.
    pub time: Duration,
    /// The number of calls.
    pub calls: u64,
}

impl PluginHost {
    /// Starts timing every plugin's calls.
    pub fn start_timings(&self) {
        for plugin in self
            .inner
            .plugins
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
        {
            plugin.timing.start();
        }
    }

    /// Stops timing: the plugins that were called since [`PluginHost::start_timings`].
    pub fn stop_timings(&self) -> Vec<PluginTime> {
        self.inner
            .plugins
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter_map(|plugin| {
                let (time, calls) = plugin.timing.stop();
                (calls > 0).then(|| PluginTime {
                    name: plugin.manifest.name.clone(),
                    time,
                    calls,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg_attr(miri, ignore = "measures time")]
    fn nested_calls_count_for_the_inner_plugin_only() {
        let (outer, inner) = (Timing::default(), Timing::default());
        outer.start();
        inner.start();
        outer.time(|| {
            inner.time(|| hybrid_platform::thread::sleep(Duration::from_millis(20)));
        });
        let (outer_time, outer_calls) = outer.stop();
        let (inner_time, inner_calls) = inner.stop();
        assert_eq!((outer_calls, inner_calls), (1, 1));
        assert!(inner_time >= Duration::from_millis(20));
        assert!(outer_time < Duration::from_millis(20), "{outer_time:?}");
        assert!(!outer.is_on());
    }
}
