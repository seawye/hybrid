//! `hybrid.network` for plugins: packets and plugin messages of players.

use hybrid_abi::{Uuid, network::packet_send, status};
use hybrid_plugin_host::api::{Caller, Error, NetworkGlobal, Result};

use super::Services;

/// The longest plugin message in bytes.
const MAX_PLUGIN_MESSAGE: usize = 1 << 20;

/// Whether `flags` are [`packet_send`] flags; whether to skip the packet listeners.
fn skip_listeners(flags: u32) -> Result<bool> {
    if flags & !packet_send::SKIP_LISTENERS != 0 {
        return Err(Error::unsupported());
    }
    Ok(flags & packet_send::SKIP_LISTENERS != 0)
}

/// Whether `channel` is a resource location with a namespace, as plugin channels are.
fn valid_channel(channel: &str) -> bool {
    let part = |s: &str, slash: bool| {
        !s.is_empty()
            && s.bytes().all(|b| {
                b.is_ascii_lowercase()
                    || b.is_ascii_digit()
                    || matches!(b, b'_' | b'-' | b'.')
                    || (slash && b == b'/')
            })
    };
    channel.len() <= 256
        && channel
            .split_once(':')
            .is_some_and(|(ns, path)| part(ns, false) && part(path, true))
}

/// A connection call's error as the status of `hybrid.network`.
fn connection_error(e: hybrid_net::ConnectionError) -> Error {
    use hybrid_net::ConnectionError as E;
    match e {
        E::NotFound => Error::not_found("no open connection has this number"),
        E::Invalid => Error::invalid("the body is empty or too long"),
        E::Limit => Error::new(status::LIMIT, "too many fed packets wait"),
        E::WrongPhase => Error::new(status::WRONG_PHASE, "the connection has left configuration"),
    }
}

/// A profile name of `set_login_profile`: 1 to 16 characters.
fn login_name(name: &str) -> Result<String> {
    let count = name.chars().count();
    if count == 0 || count > 16 {
        return Err(Error::invalid("a profile name has 1 to 16 characters"));
    }
    Ok(name.to_owned())
}

/// The properties of `set_login_profile`: a JSON array of `{name, value, signature?}`; empty
/// for none.
fn login_properties(json: &str) -> Result<Vec<hybrid_protocol::types::Property>> {
    if json.trim().is_empty() {
        return Ok(Vec::new());
    }
    let bad = || Error::invalid("properties are a JSON array of {name, value, signature}");
    let list: Vec<serde_json::Value> = serde_json::from_str(json).map_err(|_| bad())?;
    list.iter()
        .map(|p| {
            let text = |key: &str| p.get(key).and_then(serde_json::Value::as_str);
            Ok(hybrid_protocol::types::Property {
                name: text("name").ok_or_else(bad)?.to_owned(),
                value: text("value").ok_or_else(bad)?.to_owned(),
                signature: match p.get("signature") {
                    None | Some(serde_json::Value::Null) => None,
                    Some(v) => Some(v.as_str().ok_or_else(bad)?.to_owned()),
                },
            })
        })
        .collect()
}

impl Services {
    /// The open connections, once the network runs.
    fn connections(&self) -> Result<hybrid_net::Connections> {
        self.frame
            .upgrade()
            .and_then(|g| g.connections().cloned())
            .ok_or_else(Error::wrong_phase)
    }
}

impl NetworkGlobal for Services {
    fn send_connection(
        &self,
        _caller: &Caller<'_>,
        connection: u64,
        body: &[u8],
        flags: u32,
    ) -> Result<()> {
        skip_listeners(flags)?;
        self.connections()?
            .send(connection, body.to_vec())
            .map_err(connection_error)
    }

    fn receive_connection(
        &self,
        _caller: &Caller<'_>,
        connection: u64,
        body: &[u8],
        flags: u32,
    ) -> Result<()> {
        skip_listeners(flags)?;
        self.connections()?
            .receive(connection, body.to_vec())
            .map_err(connection_error)
    }

    fn hold_configuration(&self, caller: &Caller<'_>, connection: u64) -> Result<()> {
        self.connections()?
            .hold_configuration(caller.number(), connection)
            .map_err(connection_error)
    }

    fn release_configuration(&self, caller: &Caller<'_>, connection: u64) -> Result<()> {
        self.connections()?
            .release_configuration(caller.number(), connection)
            .map_err(connection_error)
    }

    fn send_config_plugin_message(
        &self,
        _caller: &Caller<'_>,
        connection: u64,
        channel: &str,
        data: &[u8],
    ) -> Result<()> {
        if !valid_channel(channel) {
            return Err(Error::invalid("the channel is no resource location"));
        }
        let channel = hybrid_protocol::types::Identifier::new(channel)
            .map_err(|_| Error::invalid("the channel is no resource location"))?;
        if data.len() > MAX_PLUGIN_MESSAGE {
            return Err(Error::invalid("plugin messages have at most 1 MiB"));
        }
        self.connections()?
            .send_config_plugin_message(connection, channel, data.to_vec())
            .map_err(connection_error)
    }

    fn disconnect_connection(
        &self,
        _caller: &Caller<'_>,
        connection: u64,
        reason: hybrid_plugin_host::Text<'_>,
    ) -> Result<()> {
        self.connections()?
            .disconnect(connection, super::component(reason))
            .map_err(connection_error)
    }

    fn send(&self, _caller: &Caller<'_>, player: Uuid, body: &[u8], flags: u32) -> Result<()> {
        let skip = skip_listeners(flags)?;
        if !super::packet_bridge::sendable(body) {
            return Err(Error::invalid("no clientbound play packet"));
        }
        let (sink, _) = self
            .connection(player.to_u128())
            .ok_or_else(|| Error::not_found("the player is offline"))?;
        let sent = if skip {
            sink.send_untapped(body.to_vec())
        } else {
            sink.send_body(body.to_vec())
        };
        if sent {
            Ok(())
        } else {
            Err(Error::not_found("the player is offline"))
        }
    }

    fn receive(&self, _caller: &Caller<'_>, player: Uuid, body: &[u8], flags: u32) -> Result<()> {
        let skip = skip_listeners(flags)?;
        if !super::packet_bridge::receivable(body) {
            return Err(Error::invalid("no serverbound play packet that decodes"));
        }
        let (sink, _) = self
            .connection(player.to_u128())
            .ok_or_else(|| Error::not_found("the player is offline"))?;
        if sink.is_closed() {
            return Err(Error::not_found("the player is offline"));
        }
        if sink.inject(body.to_vec(), skip) {
            Ok(())
        } else {
            Err(Error::new(
                status::ERROR,
                "the connection takes no more packets",
            ))
        }
    }

    fn send_plugin_message(
        &self,
        _caller: &Caller<'_>,
        player: Uuid,
        channel: &str,
        data: &[u8],
    ) -> Result<()> {
        if !valid_channel(channel) {
            return Err(Error::invalid("the channel is no resource location"));
        }
        let channel = hybrid_protocol::types::Identifier::new(channel)
            .map_err(|_| Error::invalid("the channel is no resource location"))?;
        if data.len() > MAX_PLUGIN_MESSAGE {
            return Err(Error::invalid("plugin messages have at most 1 MiB"));
        }
        let (sink, _) = self
            .connection(player.to_u128())
            .ok_or_else(|| Error::not_found("the player is offline"))?;
        sink.send(
            &hybrid_protocol::packets::play::clientbound::CustomPayload {
                channel,
                data: hybrid_protocol::types::RawBytes(data.to_vec()),
            },
        );
        Ok(())
    }

    fn set_login_profile(
        &self,
        _caller: &Caller<'_>,
        connection: u64,
        uuid: Uuid,
        name: &str,
        properties: &str,
    ) -> Result<()> {
        let profile = hybrid_protocol::types::GameProfile {
            id: hybrid_protocol::types::Uuid(uuid.to_u128()),
            name: login_name(name)?,
            properties: login_properties(properties)?,
        };
        self.connections()?
            .set_login_profile(connection, profile)
            .map_err(|e| match e {
                hybrid_net::ConnectionError::WrongPhase => Error::new(
                    status::WRONG_PHASE,
                    "the login hello is handled, or proxy forwarding gives the identities",
                ),
                other => connection_error(other),
            })
    }

    /// The player's world takes it out like Vanilla's `switchToConfig` when it next handles
    /// its packets; the plugin holds the connection in configuration until it releases it.
    fn reconfigure(&self, caller: &Caller<'_>, player: Uuid) -> Result<()> {
        let (sink, _) = self
            .connection(player.to_u128())
            .ok_or_else(|| Error::not_found("the player is offline"))?;
        if sink.request_reconfigure(caller.number()) {
            Ok(())
        } else {
            Err(Error::new(status::WRONG_PHASE, "the player is not in play"))
        }
    }
}

#[derive(Debug)]
struct HostConfigHook(std::sync::Weak<dyn super::PluginFrame>);

/// The plugins' configuration hook of the server's network.
pub fn config_hook(
    global: &std::sync::Arc<dyn super::PluginFrame>,
) -> std::sync::Arc<dyn hybrid_net::ConfigHook> {
    std::sync::Arc::new(HostConfigHook(std::sync::Arc::downgrade(global)))
}

impl hybrid_net::ConfigHook for HostConfigHook {
    fn channels(&self) -> Vec<String> {
        self.0
            .upgrade()
            .map_or_else(Vec::new, |g| g.plugin().plugins.config_channels())
    }

    fn initial_holds(&self) -> Vec<u32> {
        self.0
            .upgrade()
            .map_or_else(Vec::new, |g| g.plugin().plugins.config_hold_plugins())
    }

    fn wants_start(&self) -> bool {
        self.0
            .upgrade()
            .is_some_and(|g| g.plugin().plugins.wants_config_start())
    }

    fn wants_channel(&self, channel: &str) -> bool {
        self.0
            .upgrade()
            .is_some_and(|g| g.plugin().plugins.wants_config_channel(channel))
    }

    fn on_start(&self, info: hybrid_net::ConfigStart<'_>) {
        let Some(global) = self.0.upgrade() else {
            return;
        };
        let address = info.address.to_string();
        global.plugin().plugins.config_start(
            info.connection,
            info.player,
            info.name,
            &address,
            info.protocol,
            info.reconfiguring,
        );
    }

    fn on_plugin_message(&self, connection: u64, player: u128, channel: &str, data: &[u8]) {
        let Some(global) = self.0.upgrade() else {
            return;
        };
        global
            .plugin()
            .plugins
            .config_plugin_message(connection, player, channel, data);
    }
}
