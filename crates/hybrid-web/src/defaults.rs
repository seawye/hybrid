//! The browser's defaults, applied to every configuration the server loads
//! ([`hybrid_server::ServerBuilder::configure`]): what a tab needs differently from a
//! dedicated server. Keys the operator set in `hybrid.toml` stay as they are.

use std::num::NonZeroUsize;

use hybrid_config::Config;
use hybrid_config::toml::Value;

/// Set to `1` by the runtime only for local end-to-end tests (an offline test bot through a
/// test relay): `online-mode` then stays as `server.properties` has it.
const TEST_ENV: &str = "HYBRID_WEB_TEST";

/// Tick helper threads at most: every thread takes a 16 MiB stack of the tab's memory.
const MAX_TICK_PHASES: usize = 4;

/// Changes `config` for the browser.
pub(crate) fn browser(config: &mut Config) {
    // Players join through the public relay, which must only carry encrypted play traffic,
    // and no one may join under another player's name.
    if hybrid_platform::env::var(TEST_ENV).as_deref() != Ok("1") {
        config.properties.online_mode = true;
    }
    // An exported world opens in Vanilla and every tool without a conversion.
    adapt(config, "storage.world-format", |_| {
        Some(Value::String("anvil".to_owned()))
    });
    // Friends join through the relay: the tab has no port of its own on the internet.
    adapt(config, "tunnel.enabled", |_| Some(Value::Boolean(true)));
    let cores = hybrid_platform::thread::cores().map_or(1, NonZeroUsize::get);
    adapt(config, "performance.threads.tick-phases", move |value| {
        (value.as_integer() == Some(0) && cores > MAX_TICK_PHASES)
            .then(|| Value::Integer(i64::try_from(MAX_TICK_PHASES).unwrap_or(1)))
    });
    // One disk thread: the host serves every file call on one worker anyway.
    adapt(config, "storage.io-threads", |value| {
        value
            .as_integer()
            .is_some_and(|n| n > 1)
            .then_some(Value::Integer(1))
    });
}

fn adapt(config: &mut Config, key: &str, change: impl Fn(&Value) -> Option<Value>) {
    match config.adapt_default(key, change) {
        Ok(Some((old, new))) => log::debug!("Browser default: {key} {old} -> {new}"),
        Ok(None) => {}
        Err(e) => log::warn!("Browser defaults: {e}"),
    }
}
