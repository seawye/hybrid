//! How long a timeline (`minecraft:timeline`) takes to repeat.

use serde_json::Value;

/// `period_ticks` of a timeline (`ExtraCodecs.POSITIVE_INT`), `None` without one. An error for
/// any other value: Vanilla does not load such a timeline.
pub fn timeline_period(json: &Value) -> Result<Option<i32>, String> {
    let Some(period) = json.get("period_ticks") else {
        return Ok(None);
    };
    period
        .as_i64()
        .and_then(|p| i32::try_from(p).ok())
        .filter(|p| *p > 0)
        .map(Some)
        .ok_or_else(|| format!("`period_ticks` must be a positive number: {period}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_periods_are_positive() {
        let period = |json: &str| {
            let json: Value = serde_json::from_str(json).unwrap_or_default();
            timeline_period(&json).ok()
        };
        assert_eq!(period("{}"), Some(None));
        assert_eq!(period(r#"{"period_ticks":1}"#), Some(Some(1)));
        for wrong in ["0", "-24000", "2147483648", "1.5", r#""1""#] {
            assert_eq!(period(&format!(r#"{{"period_ticks":{wrong}}}"#)), None);
        }
    }
}
