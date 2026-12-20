//! The Minecraft version a session recording was made under, against the version this build
//! replays it on (`data/vanilla/version.toml`): a recording of another version is replayed
//! only through a registered version adapter ([`ADAPTERS`]), and says so; any other one is not
//! compared at all but reported as a version mismatch, so no replay compares across versions
//! unnoticed.
//!
//! The version comes from `meta.json` (`minecraft`, `protocol`, `data_version`); recordings made
//! before `protocol` and `data_version` were recorded have the data version of their snapshot's
//! `level/level.dat` instead.

use std::path::Path;

use hybrid_data::version::{DATA_VERSION, PROTOCOL_VERSION, VERSION_ID};
use serde_json::Value;

/// A version whose recordings replay on this build, and why that comparison holds.
#[derive(Debug)]
pub struct Adapter {
    /// The recorded Minecraft version.
    pub minecraft: &'static str,
    /// Its data version (for recordings without `minecraft` in `meta.json`).
    pub data_version: i64,
    /// Recorded packets (`packet` of `packets.jsonl`) whose bodies changed since that version:
    /// a recording with one of them is a version mismatch after all.
    pub changed_packets: &'static [&'static str],
    /// Why its recordings compare on this build.
    pub why: &'static str,
}

/// The registered version adapters. A new pinned version adds the previous one here only when
/// its recordings still replay correctly; otherwise they are reported as version mismatches.
/// An entry of the build's own version is unused.
pub const ADAPTERS: &[Adapter] = &[
    Adapter {
        minecraft: "26.3",
        data_version: 5023,
        changed_packets: &[],
        why: "both servers load the same snapshot upgraded from 26.3 and get the same inputs; \
              chunks missing from the snapshot get the newer terrain, divergences from that \
              are registered per recording",
    },
    Adapter {
        minecraft: "26.4",
        data_version: 5136,
        changed_packets: &["set_game_rule"],
        why: "26.4.1 only re-encodes set_game_rule (the rule by registry id); every other \
              serverbound packet is wire-identical",
    },
];

/// What a recording says about its version (each part when known).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recorded {
    /// The Minecraft version id.
    pub minecraft: Option<String>,
    /// The protocol version.
    pub protocol: Option<i64>,
    /// The data version.
    pub data_version: Option<i64>,
}

impl Recorded {
    /// The version of the recording in `dir`.
    pub fn of(dir: &Path) -> Recorded {
        let meta: Value = std::fs::read_to_string(dir.join("meta.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        let data_version = meta["data_version"].as_i64().or_else(|| {
            hybrid_storage::level_dat::LevelData::read(&dir.join("level"))
                .ok()
                .flatten()
                .map(|l| i64::from(l.data_version))
                .filter(|&v| v > 0)
        });
        Recorded {
            minecraft: meta["minecraft"].as_str().map(str::to_owned),
            protocol: meta["protocol"].as_i64(),
            data_version,
        }
    }

    /// `Minecraft 26.3 (protocol 777, data version 5023)`, with what is known.
    fn describe(&self) -> String {
        let mut parts = Vec::new();
        if let Some(p) = self.protocol {
            parts.push(format!("protocol {p}"));
        }
        if let Some(d) = self.data_version {
            parts.push(format!("data version {d}"));
        }
        let id = self.minecraft.as_deref().unwrap_or("of unknown id");
        if parts.is_empty() {
            format!("Minecraft {id}")
        } else {
            format!("Minecraft {id} ({})", parts.join(", "))
        }
    }

    fn known(&self) -> bool {
        self.minecraft.is_some() || self.protocol.is_some() || self.data_version.is_some()
    }

    fn is_build(&self) -> bool {
        self.minecraft.as_deref().is_none_or(|m| m == VERSION_ID)
            && self
                .protocol
                .is_none_or(|p| p == i64::from(PROTOCOL_VERSION))
            && self
                .data_version
                .is_none_or(|d| d == i64::from(DATA_VERSION))
    }

    fn adapter(&self) -> Option<&'static Adapter> {
        ADAPTERS
            .iter()
            .filter(|a| a.minecraft != VERSION_ID)
            .find(|a| match (&self.minecraft, self.data_version) {
                (Some(m), _) => m == a.minecraft,
                (None, Some(d)) => d == a.data_version,
                (None, None) => false,
            })
    }
}

/// How a recording's version relates to this build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Check {
    /// Recorded under this build's version.
    Same,
    /// Recorded under another version with a registered adapter: replayed, with this note.
    Adapter(String),
    /// Not to be compared: why.
    Mismatch(String),
}

/// This build's version, described like a recording's.
fn build() -> String {
    format!("{VERSION_ID} (protocol {PROTOCOL_VERSION}, data version {DATA_VERSION})")
}

/// Whether the recording in `dir` replays on this build.
pub fn check(dir: &Path) -> Check {
    check_recorded(dir, &Recorded::of(dir))
}

/// [`check`] of a known [`Recorded`] of the recording in `dir`.
pub fn check_recorded(dir: &Path, recorded: &Recorded) -> Check {
    if !recorded.known() {
        return Check::Mismatch(format!(
            "version mismatch: the recording names no Minecraft version (meta.json without \
             `minecraft`, no level/level.dat); this build replays {}",
            build()
        ));
    }
    if recorded.is_build() {
        return Check::Same;
    }
    let changed = recorded.adapter().and_then(|a| {
        let packets = std::fs::read_to_string(dir.join("packets.jsonl")).ok()?;
        a.changed_packets
            .iter()
            .find(|p| packets.contains(&format!("\"packet\":\"{p}\"")))
    });
    match (recorded.adapter(), changed) {
        (Some(_), Some(packet)) => Check::Mismatch(format!(
            "version mismatch: recorded under {}, this build replays {}; the recording has \
             {packet} packets, whose encoding changed since",
            recorded.describe(),
            build()
        )),
        (Some(a), None) => Check::Adapter(format!(
            "recorded under {}, replayed on {} through the registered version adapter: {}",
            recorded.describe(),
            build(),
            a.why
        )),
        (None, _) => Check::Mismatch(format!(
            "version mismatch: recorded under {}, this build replays {} and no version adapter \
             is registered for it (hybrid_test::recorded_version::ADAPTERS)",
            recorded.describe(),
            build()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recorded(minecraft: Option<&str>, protocol: Option<i64>, data: Option<i64>) -> Recorded {
        Recorded {
            minecraft: minecraft.map(str::to_owned),
            protocol,
            data_version: data,
        }
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn versions_compare_only_through_a_registered_adapter() {
        let dir = temp("recorded-version-check");
        let check = |r: &Recorded| check_recorded(&dir, r);
        let build = recorded(
            Some(VERSION_ID),
            Some(i64::from(PROTOCOL_VERSION)),
            Some(i64::from(DATA_VERSION)),
        );
        assert_eq!(check(&build), Check::Same);
        // Older recordings name the version alone, or only their level.dat's data version.
        assert_eq!(check(&recorded(Some(VERSION_ID), None, None)), Check::Same);
        assert_eq!(
            check(&recorded(None, None, Some(i64::from(DATA_VERSION)))),
            Check::Same
        );
        // The same id with another protocol is no longer the same version.
        assert!(matches!(
            check(&recorded(Some(VERSION_ID), Some(1), None)),
            Check::Mismatch(_)
        ));
        for adapted in [
            recorded(Some("26.3"), Some(777), Some(5023)),
            recorded(None, None, Some(5023)),
        ] {
            let Check::Adapter(note) = check(&adapted) else {
                panic!("26.3 has an adapter");
            };
            assert!(note.contains("recorded under Minecraft "), "{note}");
        }
        let Check::Mismatch(why) = check(&recorded(Some("1.21.4"), Some(769), None)) else {
            panic!("1.21.4 has no adapter");
        };
        assert!(why.contains("Minecraft 1.21.4 (protocol 769)"), "{why}");
        assert!(matches!(check(&Recorded::default()), Check::Mismatch(_)));
        // A recording with a packet whose encoding changed is not compared through the adapter.
        for a in ADAPTERS.iter().filter(|a| a.minecraft != VERSION_ID) {
            let old = recorded(Some(a.minecraft), None, Some(a.data_version));
            for packet in a.changed_packets {
                let line = format!("{{\"tick\":3,\"player\":\"p0\",\"packet\":\"{packet}\"}}\n");
                std::fs::write(dir.join("packets.jsonl"), line).unwrap();
                assert!(matches!(check(&old), Check::Mismatch(_)), "{packet}");
            }
            std::fs::write(dir.join("packets.jsonl"), "").unwrap();
            assert!(matches!(check(&old), Check::Adapter(_)), "{}", a.minecraft);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn version_of_a_recording_folder() {
        let dir = temp("recorded-version-of");
        std::fs::write(
            dir.join("meta.json"),
            r#"{"format":2,"minecraft":"26.3","protocol":777,"data_version":5023,"seed":1}"#,
        )
        .unwrap();
        let of = Recorded::of(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(of, recorded(Some("26.3"), Some(777), Some(5023)));
    }
}
