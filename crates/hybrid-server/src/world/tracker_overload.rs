//! Overload protection of the entity tracker: the movement update intervals follow the world
//! tick time averaged over a second.

use hybrid_config::TrackingRules;

use super::overload::CappedMean;

/// Overload protection of the entity tracker (`performance.entity-tracking.overload-*`):
/// scales the movement update intervals with the world tick time, one step per second at most,
/// judged by the mean of that second with each tick counted at most twice the limit, so single
/// slow ticks change nothing.
#[derive(Debug)]
pub(super) struct Overload {
    /// The tick times of the current second.
    window: CappedMean,
    /// The factor on the update intervals (1 = Vanilla).
    pub(super) scale: i32,
}

impl Default for Overload {
    fn default() -> Overload {
        Overload {
            window: CappedMean::default(),
            scale: 1,
        }
    }
}

impl Overload {
    /// Ticks between two steps of the scale.
    const STEP_TICKS: u32 = 20;

    pub(super) fn update(&mut self, millis: f64, rules: &TrackingRules, world: &str) {
        let Some(target) = rules.overload_tick_millis.get() else {
            self.scale = 1;
            self.window = CappedMean::default();
            return;
        };
        let target = f64::from(target);
        let Some(average) = self.window.push(millis, target * 2.0, Self::STEP_TICKS) else {
            return;
        };
        let max = i32::try_from(rules.overload_max_interval_scale)
            .unwrap_or(1)
            .max(1);
        let scale = if average > target && self.scale < max {
            self.scale + 1
        } else if average < target * 0.6 && self.scale > 1 {
            self.scale - 1
        } else {
            self.scale.min(max)
        };
        if scale != self.scale {
            if scale > self.scale {
                log::warn!(
                    "{world} is overloaded ({average:.1} ms per tick): entity movement updates \
                     are sent every {scale}x their interval"
                );
            } else {
                log::info!("{world}: entity movement updates every {scale}x their interval");
            }
            self.scale = scale;
        }
    }
}
