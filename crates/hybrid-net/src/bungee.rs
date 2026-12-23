//! `BungeeCord` ("legacy") player info forwarding, like Spigot's `settings.bungeecord`, with the
//! token check of the `BungeeGuard` plugin.
//!
//! The proxy writes the player's address, undashed UUID and profile properties (a JSON list)
//! after the server address in the handshake's host field, separated by NUL. The data is not
//! signed: only a firewall or a `BungeeGuard` token (a `bungeeguard-token` property the proxy
//! adds) keeps clients from forging it.

use std::net::IpAddr;
use std::sync::Arc;

use hybrid_protocol::Packet;
use hybrid_protocol::codec::{Decode, Error, Reader, Result};
use hybrid_protocol::packets::handshake::{Intent, Intention};
use hybrid_protocol::sets::ServerboundHandshake;
use hybrid_protocol::types::{Property, Uuid};

use crate::config::NetConfig;
use crate::limits::Via;

/// Longest host field with forwarding on (Spigot's limit; the properties hold the skin).
pub const MAX_HOST: usize = 32767;
/// Most profile properties accepted.
const MAX_PROPERTIES: usize = 16;
/// The property `BungeeGuard` carries its token in.
pub const TOKEN_PROPERTY: &str = "bungeeguard-token";

/// The `BungeeGuard` tokens a proxy may present. Its `Debug` output hides the values.
#[derive(Clone, PartialEq, Eq)]
pub struct Tokens(Arc<[Box<str>]>);

impl Tokens {
    /// The non-empty tokens of `list`; `None` if there are none.
    pub fn new<'a>(list: impl IntoIterator<Item = &'a str>) -> Option<Self> {
        let tokens: Arc<[Box<str>]> = list
            .into_iter()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(Box::from)
            .collect();
        (!tokens.is_empty()).then_some(Self(tokens))
    }

    fn accepts(&self, token: &str) -> bool {
        // Every token is compared, so the time does not tell which one nearly matched.
        self.0.iter().fold(false, |found, t| {
            crate::velocity::constant_time_eq(t.as_bytes(), token.as_bytes()) | found
        })
    }
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Tokens({})", self.0.len())
    }
}

/// Player data a proxy forwarded in the handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forwarded {
    /// The player's address as the proxy saw it.
    pub address: IpAddr,
    /// The player's UUID.
    pub id: Uuid,
    /// The profile properties (the skin), without a `BungeeGuard` token.
    pub properties: Vec<Property>,
}

/// Why forwarded data was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForwardError {
    /// The host field carries no forwarded data (a direct connection, or forwarding is off on
    /// the proxy).
    Missing,
    /// The data is malformed.
    Malformed,
    /// The `BungeeGuard` token is missing or not one of the accepted ones.
    Token,
}

/// Decodes the handshake with room for forwarded data in the host field.
pub fn decode_handshake(packet: &[u8]) -> Result<ServerboundHandshake> {
    let mut r = Reader::new(packet);
    let id = r.varint()?;
    if id != Intention::ID {
        return Err(Error::UnknownPacket { id });
    }
    let protocol_version = r.varint()?;
    let host = r.string(MAX_HOST)?.to_owned();
    let port = u16::decode(&mut r)?;
    let intent = Intent::decode(&mut r)?;
    r.finish(id)?;
    Ok(ServerboundHandshake::Intention(Intention {
        protocol_version,
        host,
        port,
        intent,
    }))
}

/// The forwarded data of a login's handshake `host` from `peer` under `config`: `Ok(None)`
/// when legacy forwarding is off, or for a direct connection where those are allowed.
///
/// Unsigned data is only taken where it cannot be forged by anyone who reaches the port:
/// with `trusted_proxies` set, only from those; with a Velocity secret set as well, only
/// with a `BungeeGuard` token or from a trusted proxy (else modern forwarding would protect
/// nothing). A connection through the tunnel ([`Via::Tunnel`]) reaches the server past its
/// firewall and its address is the relay's word: only a token vouches for its data.
pub fn accept(
    config: &NetConfig,
    host: &str,
    peer: IpAddr,
    via: Via,
) -> std::result::Result<Option<Forwarded>, &'static str> {
    if !config.bungee_forwarding {
        return Ok(None);
    }
    let trusted = via == Via::Socket && config.trusted_proxies.iter().any(|n| n.contains(peer));
    match parse(host, config.bungeeguard_tokens.as_ref()) {
        Ok(_) if !config.trusted_proxies.is_empty() && !trusted => {
            Err("Unable to verify player details.")
        }
        Ok(_)
            if (config.forwarding_secret.is_some() || via == Via::Tunnel)
                && config.bungeeguard_tokens.is_none()
                && !trusted =>
        {
            Err("Unable to verify player details.")
        }
        Ok(f) => Ok(Some(f)),
        // A direct connection, or one with Velocity modern forwarding.
        Err(ForwardError::Missing)
            if config.allow_direct_connections || config.forwarding_secret.is_some() =>
        {
            Ok(None)
        }
        Err(ForwardError::Missing) => Err(
            "If you wish to use IP forwarding, please enable it in your proxy's configuration as well!",
        ),
        Err(ForwardError::Malformed) => Err("Unable to verify player details."),
        Err(ForwardError::Token) => Err("Unable to authenticate."),
    }
}

/// Parses the forwarded data of a handshake's host field and checks the `BungeeGuard` token
/// against `tokens` (without tokens, a token property is dropped unchecked).
pub fn parse(host: &str, tokens: Option<&Tokens>) -> std::result::Result<Forwarded, ForwardError> {
    let mut parts = host.split('\0');
    let _server = parts.next();
    let (Some(address), Some(id)) = (parts.next(), parts.next()) else {
        return Err(ForwardError::Missing);
    };
    let properties = parts.next();
    if parts.next().is_some() {
        return Err(ForwardError::Malformed);
    }
    let address: IpAddr = address.parse().map_err(|_| ForwardError::Malformed)?;
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(ForwardError::Malformed);
    }
    let id = Uuid::parse(id).ok_or(ForwardError::Malformed)?;
    let mut properties = match properties {
        Some(json) => parse_properties(json)?,
        None => Vec::new(),
    };
    let mut presented = properties.iter().filter(|p| p.name == TOKEN_PROPERTY);
    let token = presented.next().map(|p| p.value.clone());
    let second = presented.next().is_some();
    if let Some(tokens) = tokens {
        match token {
            Some(t) if !second && tokens.accepts(&t) => {}
            _ => return Err(ForwardError::Token),
        }
    }
    // The token never reaches other players with the profile.
    properties.retain(|p| p.name != TOKEN_PROPERTY);
    Ok(Forwarded {
        address,
        id,
        properties,
    })
}

/// The JSON list of profile properties, within the limits of the game's profile codec.
fn parse_properties(json: &str) -> std::result::Result<Vec<Property>, ForwardError> {
    let serde_json::Value::Array(list) =
        serde_json::from_str(json).map_err(|_| ForwardError::Malformed)?
    else {
        return Err(ForwardError::Malformed);
    };
    if list.len() > MAX_PROPERTIES {
        return Err(ForwardError::Malformed);
    }
    let text = |p: &serde_json::Value, key: &str, max: usize| match p.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(s)) if s.chars().count() <= max => Ok(Some(s.clone())),
        Some(_) => Err(ForwardError::Malformed),
    };
    list.iter()
        .map(|p| {
            Ok(Property {
                name: text(p, "name", 64)?.ok_or(ForwardError::Malformed)?,
                value: text(p, "value", 32767)?.ok_or(ForwardError::Malformed)?,
                signature: text(p, "signature", 1024)?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn parses_forwarded_data() {
        let host = format!(
            "play.example\0203.0.113.7\0{UUID}\0[{{\"name\":\"textures\",\"value\":\"v\",\"signature\":\"s\"}}]"
        );
        let f = parse(&host, None).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(f.address.to_string(), "203.0.113.7");
        assert_eq!(f.id, Uuid(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef));
        assert_eq!(f.properties.len(), 1);
        assert_eq!(
            f.properties.first().and_then(|p| p.signature.as_deref()),
            Some("s")
        );
        // Clients since 26.4 append a query to the host; the proxy's data follows it.
        let queried = host.replacen('\0', "?_o=example.org%3A25565\0", 1);
        assert_eq!(parse(&queried, None), Ok(f));
        // Without properties (BungeeCord with online mode off on old versions).
        assert!(parse(&format!("h\0::1\0{UUID}"), None).is_ok());
        assert_eq!(parse("play.example", None), Err(ForwardError::Missing));
        assert_eq!(
            parse(&format!("h\0x\0{UUID}"), None),
            Err(ForwardError::Malformed)
        );
        assert_eq!(
            parse("h\x001.2.3.4\0+123", None),
            Err(ForwardError::Malformed)
        );
    }

    /// Unsigned data is refused from untrusted sources when trusted proxies are set, and
    /// without a token when a Velocity secret is set as well.
    #[test]
    fn accepts_only_unforgeable_sources() {
        let host = format!("h\x001.2.3.4\0{UUID}");
        let proxy: IpAddr = [10, 0, 0, 5].into();
        let other: IpAddr = [192, 0, 2, 9].into();
        let mut config = NetConfig {
            bungee_forwarding: true,
            ..NetConfig::default()
        };
        let accept = |config: &NetConfig, host: &str, peer| accept(config, host, peer, Via::Socket);
        assert!(matches!(accept(&config, &host, other), Ok(Some(_))));
        config.forwarding_secret = crate::velocity::Secret::new(b"secret");
        assert!(
            accept(&config, &host, other).is_err(),
            "secret without token"
        );
        config.trusted_proxies = crate::limits::IpNet::parse("10.0.0.0/8")
            .into_iter()
            .collect();
        assert!(matches!(accept(&config, &host, proxy), Ok(Some(_))));
        config.forwarding_secret = None;
        assert!(
            accept(&config, &host, other).is_err(),
            "not a trusted proxy"
        );
    }

    /// Through the tunnel only a token vouches for forwarded data, whatever address the relay
    /// names; players without forwarded data are taken as before.
    #[test]
    fn the_tunnel_takes_no_unsigned_data() {
        let host = format!("h\x001.2.3.4\0{UUID}");
        let proxy: IpAddr = [10, 0, 0, 5].into();
        let mut config = NetConfig {
            bungee_forwarding: true,
            allow_direct_connections: true,
            ..NetConfig::default()
        };
        assert!(accept(&config, &host, proxy, Via::Tunnel).is_err());
        assert_eq!(accept(&config, "h", proxy, Via::Tunnel), Ok(None));
        config.trusted_proxies = crate::limits::IpNet::parse("10.0.0.0/8")
            .into_iter()
            .collect();
        assert!(matches!(
            accept(&config, &host, proxy, Via::Socket),
            Ok(Some(_))
        ));
        assert!(accept(&config, &host, proxy, Via::Tunnel).is_err());
        config.trusted_proxies.clear();
        config.bungeeguard_tokens = Tokens::new(["secret"]);
        let signed = format!("{host}\0[{{\"name\":\"bungeeguard-token\",\"value\":\"secret\"}}]");
        assert!(matches!(
            accept(&config, &signed, proxy, Via::Tunnel),
            Ok(Some(_))
        ));
    }

    #[test]
    fn checks_and_strips_the_token() {
        let with = |props: &str| format!("h\x001.2.3.4\0{UUID}\0[{props}]");
        let token = |t: &str| format!("{{\"name\":\"bungeeguard-token\",\"value\":\"{t}\"}}");
        let tokens = Tokens::new(["other", "secret"]);
        let ok =
            parse(&with(&token("secret")), tokens.as_ref()).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(ok.properties.len(), 0);
        assert_eq!(
            parse(&with(&token("wrong")), tokens.as_ref()),
            Err(ForwardError::Token)
        );
        assert_eq!(parse(&with(""), tokens.as_ref()), Err(ForwardError::Token));
        let twice = format!("{},{}", token("secret"), token("secret"));
        assert_eq!(
            parse(&with(&twice), tokens.as_ref()),
            Err(ForwardError::Token)
        );
        // Without configured tokens a token is dropped, never shown to other players.
        let dropped = parse(&with(&token("x")), None).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(dropped.properties.len(), 0);
        assert!(Tokens::new(["", " "]).is_none());
    }
}
