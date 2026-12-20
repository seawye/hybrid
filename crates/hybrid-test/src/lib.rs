//! Test harness: headless world builder, scenario runner, trace format, golden storage and in-memory clients.
//!
//! The Vanilla parity framework (architecture section 13):
//!
//! - [`scenario`]: scenarios (`scenarios/*.json`), shared by the Java recorder and the runner.
//! - [`trace`]: the tick-by-tick trace format both sides write, and its exact comparison.
//! - [`world`]: the observation API a scenario world implements ([`world::ScenarioWorld`]) and
//!   a flat stand-in world without mechanics.
//! - [`game_world`]: the scenario world on the real simulation (a headless game level).
//! - [`server_world`]: the scenario world across dimensions (the server, dimensions ticked in
//!   Vanilla's order).
//! - [`runner`]: runs a scenario serially and in parallel (verify mode) and compares the trace
//!   with its golden.
//! - [`packet_stream`]: packet-exact client parity: the packets a scenario player got, in
//!   order, byte for byte (`"client_packets"`).
//! - [`packet_class`]: the packets of one gesture (dig) the players got, compared without the
//!   rest of the stream (`"client_classes"`; session replays).
//! - [`fuzz`]: random scenarios with a packet-level player, and their shrinking (#132).
//! - [`session`]: recorded server sessions as scenarios on their world snapshot (#152).
//! - [`soak`]: long scenarios (game days) against Vanilla by per-tick checksums (#166).
//! - [`golden`]: golden storage keyed by (Minecraft version, jar SHA-1, harness version,
//!   scenario hash): small goldens in `goldens/`, bulk goldens in a cache directory.
//!
//! Goldens are recorded on the pinned Vanilla jar by `cargo xtask golden regen`; intended
//! differences are accepted with `cargo xtask golden bless <scenario>`.

#![forbid(unsafe_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test harness: a broken scenario or golden must stop the test run loudly"
)]

pub mod client_view;
pub mod expect;
pub mod farm;
pub mod fluid_fuzz;
pub mod follow;
pub mod fuzz;
pub mod game_world;
pub mod generate;
pub mod golden;
pub mod packet_class;
pub mod packet_stream;
pub mod recorded_version;
pub mod runner;
pub mod scenario;
pub mod server_world;
pub mod session;
mod snapshot;
pub mod soak;
pub mod stream_identity;
pub mod trace;
pub mod vanilla_cache;
mod watchdog;
pub mod world;

/// Why `profile` cannot run parity, if it cannot: parity runs on the `vanilla` profile only
/// (#319; the default is `balanced`).
pub fn check_vanilla_profile(profile: hybrid_config::Profile) -> Result<(), String> {
    if profile == hybrid_config::Profile::Vanilla {
        return Ok(());
    }
    Err(format!(
        "the parity harness runs profile \"{profile}\", but parity needs \"vanilla\": write \
         profile = \"vanilla\" into the server's hybrid.toml and unset HYBRID_PROFILE"
    ))
}

/// The guard of every server the harness starts: panics unless its configuration runs the
/// `vanilla` profile ([`check_vanilla_profile`]).
pub fn assert_vanilla_profile(profile: hybrid_config::Profile) {
    if let Err(e) = check_vanilla_profile(profile) {
        panic!("{e}");
    }
}

/// The guard of every scenario world: panics when `HYBRID_PROFILE` selects another profile
/// than `vanilla` (an empty variable is ignored, like the server does).
pub fn assert_vanilla_environment() {
    let Ok(name) = std::env::var("HYBRID_PROFILE") else {
        return;
    };
    if name.is_empty() {
        return;
    }
    match hybrid_config::Profile::parse(&name) {
        Some(profile) => assert_vanilla_profile(profile),
        None => panic!("HYBRID_PROFILE={name:?} is no profile; parity needs \"vanilla\""),
    }
}

#[cfg(test)]
mod tests {
    use hybrid_config::Profile;

    #[test]
    fn only_vanilla_runs_parity() {
        assert!(super::check_vanilla_profile(Profile::Vanilla).is_ok());
        for profile in Profile::ALL.into_iter().filter(|p| *p != Profile::Vanilla) {
            assert!(super::check_vanilla_profile(profile).is_err(), "{profile}");
        }
    }

    #[test]
    #[should_panic(expected = "parity needs \"vanilla\"")]
    fn balanced_fails_loudly() {
        super::assert_vanilla_profile(Profile::Balanced);
    }
}
