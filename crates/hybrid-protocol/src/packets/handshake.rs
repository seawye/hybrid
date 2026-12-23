//! Handshake state.

use crate::Packet;
use crate::codec::{Decode, Encode, Error, Reader, Result, write_varint};

/// What the client wants after the handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Intent {
    Status,
    Login,
    /// Login after a transfer packet from another server.
    Transfer,
}

impl Encode for Intent {
    fn encode(&self, out: &mut Vec<u8>) {
        write_varint(
            out,
            match self {
                Self::Status => 1,
                Self::Login => 2,
                Self::Transfer => 3,
            },
        );
    }
}

impl Decode for Intent {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        match r.varint()? {
            1 => Ok(Self::Status),
            2 => Ok(Self::Login),
            3 => Ok(Self::Transfer),
            _ => Err(Error::Invalid("connection intent")),
        }
    }
}

/// `intention`: protocol version, address the client used, and the intent.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Handshake, dir = Serverbound, name = "intention")]
pub struct Intention {
    #[field(varint)]
    pub protocol_version: i32,
    #[field(max_len = 1024)]
    pub host: String,
    pub port: u16,
    pub intent: Intent,
}

/// The host a client connected to, from its handshake's `host` field: without what a proxy or
/// mod loader appends after a NUL, without the query clients since 26.4 append after a `?`
/// (Vanilla's `ServerConnectionDetails`: `_o` is the address the player typed when it resolved
/// to another one, `_id` what it typed before an `@`), and without the dot that ends a fully
/// qualified name.
pub fn plain_host(host: &str) -> &str {
    let host = host.split(['\0', '?']).next().unwrap_or_default();
    host.strip_suffix('.').unwrap_or(host)
}

/// A handshake's `host` field as the client sent it, without what a proxy or mod loader appends
/// after a NUL (forwarded player data may hold a secret).
pub fn sent_host(host: &str) -> &str {
    host.split('\0').next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_host_drops_what_clients_and_proxies_append() {
        let forwarded = "\x00203.0.113.7\x000123456789abcdef0123456789abcdef\0[{\"name\":\"a?b\"}]";
        for (sent, plain) in [
            ("play.example.org", "play.example.org"),
            ("localhost?_o=127.0.0.1%3A25598", "localhost"),
            // A `SRV` record's target ends with a dot.
            ("mc.example.org.?_o=example.org%3A25565", "mc.example.org"),
            (
                "mc.example.org?_id=alex&_o=example.org%3A25565",
                "mc.example.org",
            ),
            ("play.example.org\0FML3\0", "play.example.org"),
            (
                "2001:db8:0:0:0:0:0:1?_o=mc.example.org%3A25565",
                "2001:db8:0:0:0:0:0:1",
            ),
            ("", ""),
        ] {
            assert_eq!(plain_host(sent), plain);
            assert_eq!(plain_host(&format!("{sent}{forwarded}")), plain);
        }
        let sent = "mc.example.org.?_o=example.org%3A25565";
        assert_eq!(sent_host(&format!("{sent}{forwarded}")), sent);
    }
}
