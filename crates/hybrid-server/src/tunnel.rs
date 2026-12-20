//! Keeps the tunnel (#673) in line with `tunnel.*`: started when it is turned on, restarted
//! when the relay, the name, the fingerprint or the pinned relay change, stopped when it is turned off. Off,
//! nothing runs.

use std::path::Path;

use hybrid_config::Config;
use hybrid_net::tunnel::{Tunnel, TunnelSettings};

use crate::net::NetState;

/// Starts, restarts or stops the tunnel to match the configuration.
pub(crate) fn apply(net: &mut NetState, config: &Config, dir: &Path) {
    let rules = &config.server.tunnel;
    if !rules.enabled {
        if net.tunnel.take().is_some() {
            log::info!("Tunnel off");
            net.events.emit(|| crate::ServerEvent::Tunnel {
                state: crate::TunnelStatus::Offline,
                address: String::new(),
                message: String::new(),
            });
        }
        return;
    }
    let settings = TunnelSettings {
        relay: rules.relay.trim().to_owned(),
        name: rules.name.trim().to_ascii_lowercase(),
        fingerprint: rules.relay_fingerprint.trim().to_owned(),
        pin: rules.relay_pin.trim().to_ascii_lowercase(),
        dir: dir.to_owned(),
        software: format!("Hybrid {}", env!("CARGO_PKG_VERSION")),
    };
    if net
        .tunnel
        .as_ref()
        .is_some_and(|t| t.settings() == &settings)
    {
        return;
    }
    // The old connection closes before the new one starts.
    net.tunnel = None;
    if !config.properties.online_mode {
        log::warn!(
            "Tunnel with online-mode=false: anyone on the internet can join under any name, also \
             as an operator, and the connections are not encrypted"
        );
    }
    log::info!("Tunnel: connecting to {}", settings.relay);
    // Told before the tunnel's own states, which its task sends from now on.
    net.events.emit(|| crate::ServerEvent::Tunnel {
        state: crate::TunnelStatus::Connecting,
        address: String::new(),
        message: String::new(),
    });
    let observer = net.events.tunnel_observer();
    match Tunnel::start_observed(&net.network.stream_acceptor(), settings, observer) {
        Ok(tunnel) => net.tunnel = Some(tunnel),
        Err(e) => {
            log::error!("Tunnel: {e}");
            net.events.emit(|| crate::ServerEvent::Tunnel {
                state: crate::TunnelStatus::Offline,
                address: String::new(),
                message: e,
            });
        }
    }
}

/// While the tunnel moves to another relay (every second): transfers the players of the old
/// relay connection, each once, to the address they joined, so they come back through the new
/// one, and tells the tunnel how many are left. Their quit saves them like any other.
pub(crate) fn hand_off(tunnel: &Tunnel, players: &hybrid_server_state::player_list::PlayerList) {
    use hybrid_protocol::packets::play::clientbound::Transfer;
    let Some(from) = tunnel.handoff() else {
        return;
    };
    let mut left = 0;
    for player in players.snapshot() {
        let Some(details) = player.details.as_ref().filter(|d| d.tunnel() == from) else {
            continue;
        };
        left += 1;
        let Some((host, port)) = details
            .virtual_host()
            .and_then(|h| h.rsplit_once(':'))
            .and_then(|(host, port)| Some((host.to_owned(), port.parse::<u16>().ok()?)))
        else {
            continue;
        };
        if tunnel.transfer(from, player.uuid.0, player.ip.parse().ok()) {
            log::info!(
                "Tunnel: transferring {} to the new relay connection",
                player.name
            );
            player.sink.send(&Transfer {
                host,
                port: i32::from(port),
                properties: Vec::new(),
            });
        }
    }
    tunnel.players_left(from, left);
}
