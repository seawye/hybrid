//! The plugin's `config.toml` and the server settings the voice chat depends on (the game
//! port and address, Bedrock's UDP port, the tunnel), resolved into [`VoiceSettings`].
//!
//! An environment variable `HYBRID_VOICE__<KEY>` (`HYBRID_VOICE__PORT`; hosting panels
//! set them, as for the built-in voice chat before) wins over the key of `config.toml`.

use std::path::Path;

use hybrid_plugin::Config;

use crate::voice::{VoiceSettings, bind_address, codec_id};

/// What the voice chat starts with, or why it stays off.
pub(crate) type Resolved = Result<Start, String>;

/// A voice chat ready to start.
#[derive(Clone, Debug)]
pub(crate) struct Start {
    pub(crate) settings: VoiceSettings,
    /// `port` as configured (-1 = the game port), for the messages.
    pub(crate) port: i64,
    /// The tunnel carries the game connection and no `host` is set: the log says how players
    /// of the tunnel reach the voice chat.
    pub(crate) tunnel_without_host: bool,
}

/// The environment variable of a key (`max-distance`: `HYBRID_VOICE__MAX_DISTANCE`).
fn env(key: &str) -> Option<String> {
    let name = format!(
        "HYBRID_VOICE__{}",
        key.to_ascii_uppercase().replace('-', "_")
    );
    std::env::var(name).ok().map(|v| v.trim().to_owned())
}

/// A whole number of the configuration within `min..=max`, else `default` (with a warning).
/// Priority: `HYBRID_VOICE__*` env > `server.properties` > `config.toml` > `default`.
fn int(
    config: Config,
    props: &str,
    key: &str,
    prop_key: Option<&str>,
    (min, max): (i64, i64),
    default: i64,
) -> i64 {
    let value = match env(key) {
        Some(v) => v.parse().map_err(|_| ()),
        None => match prop_key.and_then(|k| prop_value(props, k)) {
            Some(v) => v.parse().map_err(|_| ()),
            None => config.int(key).map_err(|_| ()),
        },
    };
    match value {
        Ok(v) if (min..=max).contains(&v) => v,
        Ok(v) => {
            hybrid_plugin::warn!("{key} = {v} is not within {min} to {max}, using {default}");
            default
        }
        Err(()) => default,
    }
}

/// A number of the configuration within `min..=max`, else `default` (with a warning).
/// Priority: `HYBRID_VOICE__*` env > `server.properties` > `config.toml` > `default`.
fn float(
    config: Config,
    props: &str,
    key: &str,
    prop_key: Option<&str>,
    (min, max): (f64, f64),
    default: f64,
) -> f64 {
    let value = match env(key) {
        Some(v) => v.parse().map_err(|_| ()),
        None => match prop_key.and_then(|k| prop_value(props, k)) {
            Some(v) => v.parse().map_err(|_| ()),
            None => config.float(key).map_err(|_| ()),
        },
    };
    match value {
        Ok(v) if (min..=max).contains(&v) => v,
        Ok(v) => {
            hybrid_plugin::warn!("{key} = {v} is not within {min} to {max}, using {default}");
            default
        }
        Err(()) => default,
    }
}

/// A switch of the configuration, else `default`.
/// Priority: `HYBRID_VOICE__*` env > `server.properties` > `config.toml` > `default`.
fn switch(config: Config, props: &str, key: &str, prop_key: Option<&str>, default: bool) -> bool {
    match env(key).as_deref() {
        Some("true") => true,
        Some("false") => false,
        _ => match prop_key.and_then(|k| prop_value(props, k)).as_deref() {
            Some("true") => true,
            Some("false") => false,
            _ => config.bool_or(key, default),
        },
    }
}

/// A text of the configuration, else `default`.
/// Priority: `HYBRID_VOICE__*` env > non-empty `server.properties` > `config.toml` > `default`.
fn text(config: Config, props: &str, key: &str, prop_key: Option<&str>, default: &str) -> String {
    if let Some(v) = env(key) {
        return v;
    }
    if let Some(v) = prop_key
        .and_then(|k| prop_value(props, k))
        .filter(|v| !v.is_empty())
    {
        return v;
    }
    config.string_or(key, default)
}

/// A `hybrid.toml` rule as TOML text (`""` when it cannot be read).
fn rule(name: &str) -> String {
    hybrid_plugin::server_rule(name).unwrap_or_default()
}

/// Reads `server.properties` from the server folder (empty when unreadable).
fn server_properties(server_dir: Option<&Path>) -> String {
    server_dir
        .and_then(|d| std::fs::read_to_string(d.join("server.properties")).ok())
        .unwrap_or_default()
}

/// Looks up one `key=value` entry in `server.properties` text (ignoring comments).
fn prop_value(file: &str, key: &str) -> Option<String> {
    file.lines().find_map(|l| {
        let trimmed = l.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return None;
        }
        let (k, v) = trimmed.split_once('=')?;
        (k.trim() == key).then(|| v.trim().to_owned())
    })
}

/// `server-port` and `server-ip` as the server runs with them: its environment override
/// (`HYBRID_SERVER_PORT`, `HYBRID_SERVER_IP`, set by hosting panels) or
/// `server.properties` of the server folder.
fn game_address(file: &str) -> (u16, String) {
    let property = |key: &str, env_key: &str| {
        std::env::var(env_key)
            .ok()
            .or_else(|| prop_value(file, key))
    };
    let port = property("server-port", "HYBRID_SERVER_PORT")
        .and_then(|p| p.parse().ok())
        .unwrap_or(25565);
    let ip = property("server-ip", "HYBRID_SERVER_IP").unwrap_or_default();
    (port, ip)
}

/// Resolves the configuration; `server_dir` is the server folder (`plugins/<id>/../..`).
pub(crate) fn resolve(config: Config, server_dir: Option<&Path>) -> Resolved {
    let props = server_properties(server_dir);
    let configured = int(
        config,
        &props,
        "port",
        Some("voice-chat-port"),
        (-1, 65535),
        24454,
    );
    let (game_port, server_ip) = game_address(&props);
    let port = u16::try_from(configured).unwrap_or(game_port);
    let bedrock_port = rule("bedrock.port").parse::<i64>().ok();
    if rule("bedrock.enabled") == "true" && bedrock_port == Some(i64::from(port)) {
        return Err(format!(
            "port ({configured}) and bedrock.port are both UDP port {port}, which only one of \
             them can use, so the voice chat stays off. Give the voice chat a port of its own \
             (voice-chat-port in server.properties or port in plugins/hybrid-voice/config.toml; \
             on a hosting panel the port of a second allocation) or move Bedrock (bedrock.port)"
        ));
    }
    let bind_text = text(config, &props, "bind-address", None, "");
    let Some(bind) = bind_address(&bind_text, &server_ip, port) else {
        return Err(format!("bind-address {bind_text:?} is no IP address"));
    };
    let codec_name = text(config, &props, "codec", None, "voip");
    let codec = codec_id(&codec_name).unwrap_or_else(|| {
        hybrid_plugin::warn!("codec {codec_name:?} is unknown, using voip");
        0
    });
    let host = text(config, &props, "host", Some("voice-chat-host"), "")
        .trim()
        .to_owned();
    let tunnel_without_host = rule("tunnel.enabled") == "true" && host.is_empty();
    let settings = VoiceSettings {
        bind,
        announced_port: if configured < 0 { -1 } else { 0 },
        host,
        max_distance: float(
            config,
            &props,
            "max-distance",
            Some("voice-chat-distance"),
            (1.0, 1000.0),
            48.0,
        ),
        whisper_distance: float(
            config,
            &props,
            "whisper-distance",
            Some("voice-chat-whisper-distance"),
            (1.0, 1000.0),
            24.0,
        ),
        groups: switch(config, &props, "groups", Some("voice-chat-groups"), true),
        codec,
        mtu: i32::try_from(int(config, &props, "mtu", None, (256, 10_000), 1024)).unwrap_or(1024),
        keep_alive_ms: u32::try_from(int(
            config,
            &props,
            "keep-alive",
            None,
            (1000, 10_000),
            1000,
        ))
        .unwrap_or(1000),
        allow_recording: switch(config, &props, "allow-recording", None, true),
        spectator_interaction: switch(config, &props, "spectator-interaction", None, false),
    };
    Ok(Start {
        settings,
        port: configured,
        tunnel_without_host,
    })
}
