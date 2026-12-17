//! Conversion of YAML values to TOML values.

use super::{Conv, Yaml};

/// A TOML key, quoted.
pub(super) fn toml_key(key: &str) -> String {
    toml::Value::String(key.to_owned()).to_string()
}

/// Converts a YAML value; `Ok(None)` keeps the value below.
pub(super) fn convert(value: &Yaml, conv: Conv) -> Result<Option<toml::Value>, String> {
    use toml::Value as T;
    let text = value.text();
    let number = |s: &str| -> Option<T> {
        s.parse::<i64>()
            .map(T::Integer)
            .ok()
            .or_else(|| s.parse::<f64>().ok().map(T::Float))
    };
    #[allow(
        clippy::cast_precision_loss,
        reason = "only compared with 0 or scaled; the nearest double is the meant value"
    )]
    let as_f64 = |v: &T| match v {
        T::Integer(i) => *i as f64,
        T::Float(f) => *f,
        _ => 0.0,
    };
    let vanilla = || T::String("vanilla".to_owned());
    let expect_number = |s: &str| number(s).ok_or_else(|| format!("{s:?} is no number"));
    if let Conv::Blocks = conv {
        let Yaml::List(items) = value else {
            return Err("expected a list".to_owned());
        };
        Ok(Some(T::Array(
            items
                .iter()
                .map(|b| T::String(hybrid_data::ident::qualify(b).into_owned()))
                .collect(),
        )))
    } else {
        let Some(s) = text else {
            return Err("expected a single value".to_owned());
        };
        let default = s.eq_ignore_ascii_case("default");
        match conv {
            Conv::Value
            | Conv::OrVanillaAt(_)
            | Conv::PositiveOrVanillaAt(_)
            | Conv::Positive
            | Conv::Ticks
            | Conv::DisabledOr
                if default =>
            {
                Ok(None)
            }
            Conv::Value => Ok(Some(match s {
                "true" => T::Boolean(true),
                "false" => T::Boolean(false),
                _ => number(s).unwrap_or_else(|| T::String(s.to_owned())),
            })),
            Conv::Not => match s {
                "true" => Ok(Some(T::Boolean(false))),
                "false" => Ok(Some(T::Boolean(true))),
                _ => Err(format!("{s:?} is no boolean")),
            },
            Conv::OrVanilla if default => Ok(Some(vanilla())),
            Conv::OrVanilla => {
                let n = expect_number(s)?;
                Ok(Some(if as_f64(&n) < 0.0 { vanilla() } else { n }))
            }
            Conv::OrVanillaAt(at) | Conv::PositiveOrVanillaAt(at) => {
                let n = expect_number(s)?;
                let below = as_f64(&n) < 0.0;
                Ok(match conv {
                    Conv::PositiveOrVanillaAt(_) if below => None,
                    _ if below || n == T::Integer(at) => Some(vanilla()),
                    _ => Some(n),
                })
            }
            Conv::Positive => {
                let n = expect_number(s)?;
                Ok((as_f64(&n) >= 0.0).then_some(n))
            }
            Conv::Radius => {
                let n = as_f64(&expect_number(s)?);
                Ok(Some(T::Float(n.max(0.5))))
            }
            Conv::Seconds => {
                let n = as_f64(&expect_number(s)?);
                Ok(Some(if n <= 0.0 {
                    T::String("disabled".to_owned())
                } else {
                    #[allow(
                        clippy::cast_possible_truncation,
                        reason = "a duration in seconds from milliseconds; saturating is right"
                    )]
                    let seconds = (n / 1000.0).round() as i64;
                    T::Integer(seconds.max(1))
                }))
            }
            Conv::Ticks => ticks(s)
                .map(|t| Some(T::Integer(t)))
                .ok_or_else(|| format!("{s:?} is no duration")),
            Conv::DisabledOr if s.eq_ignore_ascii_case("disabled") => {
                Ok(Some(T::String("disabled".to_owned())))
            }
            Conv::DisabledOr => expect_number(s).map(Some),
            Conv::Redstone => match s.to_ascii_uppercase().as_str() {
                "VANILLA" => Ok(Some(T::String("vanilla".to_owned()))),
                "ALTERNATE_CURRENT" => Ok(Some(T::String("alternate-current".to_owned()))),
                other => Err(format!(
                    "{other} has no equivalent (Hybrid has VANILLA and ALTERNATE_CURRENT)"
                )),
            },
            Conv::Blocks => unreachable!("handled above"),
        }
    }
}

/// A duration of Paper's configuration in ticks: `<n>t`, `<n>s`, `<n>m`, `<n>h`, `<n>d`, or a
/// number of seconds.
pub(super) fn ticks(s: &str) -> Option<i64> {
    let s = s.trim();
    let (number, factor) = match s.char_indices().last()? {
        (i, 't') => (&s[..i], 1),
        (i, 's') => (&s[..i], 20),
        (i, 'm') => (&s[..i], 20 * 60),
        (i, 'h') => (&s[..i], 20 * 3600),
        (i, 'd') => (&s[..i], 20 * 86_400),
        _ => (s, 20),
    };
    number.trim().parse::<i64>().ok()?.checked_mul(factor)
}
