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
fn int(config: Config, key: &str, (min, max): (i64, i64), default: i64) -> i64 {
    let value = match env(key) {
        Some(v) => v.parse().map_err(|_| ()),
        None => config.int(key).map_err(|_| ()),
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
fn float(config: Config, key: &str, (min, max): (f64, f64), default: f64) -> f64 {
    let value = match env(key) {
        Some(v) => v.parse().map_err(|_| ()),
        None => config.float(key).map_err(|_| ()),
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
fn switch(config: Config, key: &str, default: bool) -> bool {
    match env(key).as_deref() {
        Some("true") => true,
        Some("false") => false,
        _ => config.bool_or(key, default),
    }
}

/// A text of the configuration, else `default`.
fn text(config: Config, key: &str, default: &str) -> String {
    env(key).unwrap_or_else(|| config.string_or(key, default))
}

/// A `hybrid.toml` rule as TOML text (`""` when it cannot be read).
fn rule(name: &str) -> String {
    hybrid_plugin::server_rule(name).unwrap_or_default()
}

/// `server-port` and `server-ip` as the server runs with them: its environment override
/// (`HYBRID_SERVER_PORT`, `HYBRID_SERVER_IP`, set by hosting panels) or
/// `server.properties` of the server folder.
fn game_address(server_dir: Option<&Path>) -> (u16, String) {
    let file = server_dir
        .and_then(|d| std::fs::read_to_string(d.join("server.properties")).ok())
        .unwrap_or_default();
    let property = |key: &str, env: &str| {
        std::env::var(env).ok().or_else(|| {
            file.lines().find_map(|l| {
                let (k, v) = l.split_once('=')?;
                (k.trim() == key).then(|| v.trim().to_owned())
            })
        })
    };
    let port = property("server-port", "HYBRID_SERVER_PORT")
        .and_then(|p| p.parse().ok())
        .unwrap_or(25565);
    let ip = property("server-ip", "HYBRID_SERVER_IP").unwrap_or_default();
    (port, ip)
}

/// Resolves the configuration; `server_dir` is the server folder (`plugins/<id>/../..`).
pub(crate) fn resolve(config: Config, server_dir: Option<&Path>) -> Resolved {
    let configured = int(config, "port", (-1, 65535), 24454);
    let (game_port, server_ip) = game_address(server_dir);
    let port = u16::try_from(configured).unwrap_or(game_port);
    let bedrock_port = rule("bedrock.port").parse::<i64>().ok();
    if rule("bedrock.enabled") == "true" && bedrock_port == Some(i64::from(port)) {
        return Err(format!(
            "port ({configured}) and bedrock.port are both UDP port {port}, which only one of \
             them can use, so the voice chat stays off. Give the voice chat a port of its own \
             (port in plugins/hybrid-voice/config.toml; on a hosting panel the port of a \
             second allocation) or move Bedrock (bedrock.port)"
        ));
    }
    let bind_text = text(config, "bind-address", "");
    let Some(bind) = bind_address(&bind_text, &server_ip, port) else {
        return Err(format!("bind-address {bind_text:?} is no IP address"));
    };
    let codec_name = text(config, "codec", "voip");
    let codec = codec_id(&codec_name).unwrap_or_else(|| {
        hybrid_plugin::warn!("codec {codec_name:?} is unknown, using voip");
        0
    });
    let host = text(config, "host", "").trim().to_owned();
    let tunnel_without_host = rule("tunnel.enabled") == "true" && host.is_empty();
    let settings = VoiceSettings {
        bind,
        announced_port: if configured < 0 { -1 } else { 0 },
        host,
        max_distance: float(config, "max-distance", (1.0, 1000.0), 48.0),
        whisper_distance: float(config, "whisper-distance", (1.0, 1000.0), 24.0),
        groups: switch(config, "groups", true),
        codec,
        mtu: i32::try_from(int(config, "mtu", (256, 10_000), 1024)).unwrap_or(1024),
        keep_alive_ms: u32::try_from(int(config, "keep-alive", (1000, 10_000), 1000))
            .unwrap_or(1000),
        allow_recording: switch(config, "allow-recording", true),
        spectator_interaction: switch(config, "spectator-interaction", false),
    };
    Ok(Start {
        settings,
        port: configured,
        tunnel_without_host,
    })
}
