//! Parsing a whole trace frame by frame (#675): only one frame at a time is a JSON value, so
//! a long session replay's trace does not first become a JSON tree several times its size.
//! The header (`format`, `region`, `palette`, `blessed_for`) comes before the frames, as both
//! the recorder and [`Trace::to_json`] write it.

use std::fmt;

use serde::de::{self, DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

use super::{Blocks, FORMAT, Trace, pos};

pub(super) fn trace(text: &str) -> Result<Trace, String> {
    let mut json = serde_json::Deserializer::from_str(text);
    let trace = (&mut json)
        .deserialize_map(Header)
        .map_err(|e| e.to_string())?;
    json.end().map_err(|e| e.to_string())?;
    Ok(trace)
}

/// The trace object: its header, then [`Frames`].
struct Header;

impl<'de> Visitor<'de> for Header {
    type Value = Trace;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a trace object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Trace, A::Error> {
        let mut format = None;
        let mut region = None;
        let mut blessed_for = None;
        let mut palette = None;
        let mut trace = None;
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "format" => format = Some(map.next_value::<Value>()?),
                "region" => region = Some(map.next_value::<Value>()?),
                "blessed_for" => blessed_for = Some(map.next_value::<Value>()?),
                "palette" => palette = Some(map.next_value::<Value>()?),
                "frames" => {
                    let empty = start(
                        format.as_ref(),
                        region.as_ref(),
                        blessed_for.as_ref(),
                        palette.as_ref(),
                    )
                    .map_err(de::Error::custom)?;
                    trace = Some(map.next_value_seed(Frames(empty))?);
                }
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        trace.ok_or_else(|| de::Error::custom("frames"))
    }
}

/// The trace without frames from its header.
fn start(
    format: Option<&Value>,
    region: Option<&Value>,
    blessed_for: Option<&Value>,
    palette: Option<&Value>,
) -> Result<Trace, String> {
    if format.and_then(Value::as_u64) != Some(FORMAT) {
        return Err(format!("trace format is not {FORMAT}"));
    }
    let region = region.ok_or("region is missing")?;
    let mut trace = Trace::new(pos(&region[0])?, pos(&region[1])?);
    trace.blessed_for = blessed_for.and_then(Value::as_str).map(str::to_owned);
    for s in palette.and_then(Value::as_array).ok_or("palette")? {
        trace.intern(s.as_str().ok_or("palette entries are strings")?);
    }
    Ok(trace)
}

/// The frames, added to the trace one at a time.
struct Frames(Trace);

impl<'de> DeserializeSeed<'de> for Frames {
    type Value = Trace;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Trace, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for Frames {
    type Value = Trace;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the frames")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Trace, A::Error> {
        let mut trace = self.0;
        let mut last = Blocks::default();
        while let Some(f) = seq.next_element::<Value>()? {
            let frame = trace.frame_of(&f, &last).map_err(de::Error::custom)?;
            last.clone_from(&frame.blocks);
            trace.frames.push(frame);
        }
        Ok(trace)
    }
}
