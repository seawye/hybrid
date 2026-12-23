//! The key of a relay connection for its player streams: the PROXY header the relay sends on a
//! stream carries an HMAC over the stream's token and the header, so nobody between the relay
//! and the server can name another player's address (`PROTOCOL.md` of the relay, Player
//! streams).

use std::sync::atomic::{AtomicBool, Ordering};

use ring::hmac;
use tokio_rustls::rustls::{self, ConnectionCommon};

/// ALPN of a relay connection whose player streams are signed. Chosen in the TLS handshake,
/// which fails when somebody removes it on the way.
pub(super) const ALPN_SIGNED: &[u8] = b"soulshale-relay/2";
const KEY_LABEL: &[u8] = b"EXPORTER-soulshale-relay-stream";
const CONTEXT: &[u8] = b"soulshale-relay stream v1\0";
/// Head of the last TLV of a signed header: its type and the length of the HMAC-SHA256.
const SIGNATURE_TLV: [u8; 3] = [0xE6, 0, 32];

/// Checks the headers of one relay connection's player streams. Both ends take it from the TLS
/// session, so every connection has its own and it is never sent.
#[derive(Debug)]
pub(super) struct StreamKey {
    key: hmac::Key,
    /// A header was refused (logged once per connection).
    refused: AtomicBool,
}

impl StreamKey {
    fn new(secret: &[u8; 32]) -> Self {
        Self {
            key: hmac::Key::new(hmac::HMAC_SHA256, secret),
            refused: AtomicBool::new(false),
        }
    }

    /// The key of a relay connection after its handshake; `None` for a relay that does not sign
    /// streams.
    pub(super) fn of<D>(tls: &ConnectionCommon<D>) -> Result<Option<Self>, rustls::Error> {
        if tls.alpn_protocol() != Some(ALPN_SIGNED) {
            return Ok(None);
        }
        let mut secret = [0u8; 32];
        tls.export_keying_material(&mut secret, KEY_LABEL, None)?;
        Ok(Some(Self::new(&secret)))
    }

    /// Whether the relay signed the complete PROXY header (`head` and `body`) for the stream of
    /// `token` (compared in constant time).
    pub(super) fn verify(&self, token: &[u8; 16], head: &[u8; 16], body: &[u8]) -> bool {
        let valid = body.split_last_chunk::<32>().is_some_and(|(signed, mac)| {
            signed.ends_with(&SIGNATURE_TLV)
                && hmac::verify(&self.key, &[CONTEXT, token, head, signed].concat(), mac).is_ok()
        });
        if !valid && !self.refused.swap(true, Ordering::Relaxed) {
            log::warn!(
                "Tunnel: refused a player connection whose address the relay did not sign; \
                 something between this server and the relay changes the connections"
            );
        }
        valid
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    /// 203.0.113.7:51000 to 198.51.100.1:25565, signed by a relay (the same bytes as in the
    /// relay's test) with the key 7, 7, ... for the token 1, 1, ...
    const HEADER: &str = "0d0a0d0a000d0a515549540a2111002fcb007107c6336401c73863dde60020\
        f1e24289cad348f537d022c268073f0b2f1d70dbda6cdf4b615aa62e958f7b87";

    fn relay_header() -> Vec<u8> {
        let digits: Vec<u32> = HEADER.chars().filter_map(|c| c.to_digit(16)).collect();
        digits
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[high, low]| u8::try_from((high << 4) | low).unwrap())
            .collect()
    }

    fn check(key: &StreamKey, token: &[u8; 16], header: &[u8]) -> bool {
        let (head, body) = header.split_first_chunk::<16>().unwrap();
        key.verify(token, head, body)
    }

    #[test]
    fn a_header_counts_for_its_key_token_and_address_only() {
        let header = relay_header();
        let key = StreamKey::new(&[7; 32]);
        assert!(check(&key, &[1; 16], &header));
        assert!(!check(&key, &[2; 16], &header), "another stream");
        assert!(!check(&StreamKey::new(&[8; 32]), &[1; 16], &header));
        for at in 0..header.len() {
            let mut changed = header.clone();
            *changed.get_mut(at).unwrap() ^= 1;
            assert!(!check(&key, &[1; 16], &changed), "byte {at}");
        }
        for len in 16..header.len() {
            let (cut, _) = header.split_at(len);
            assert!(!check(&key, &[1; 16], cut), "cut to {len}");
        }
    }

    /// Opens the stream of `token` at a relay that sends `header`.
    async fn open(
        token: [u8; 16],
        key: Option<&StreamKey>,
        header: Vec<u8>,
    ) -> std::io::Result<std::net::SocketAddr> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let relay = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut greeting = [0u8; 24];
            stream.read_exact(&mut greeting).await.unwrap();
            stream.write_all(&header).await.unwrap();
        });
        super::super::open_stream(relay, token, key)
            .await
            .map(|(_, player)| player)
    }

    #[tokio::test]
    async fn a_stream_needs_the_signature_its_connection_agreed_on() {
        let player = "203.0.113.7:51000".parse().unwrap();
        let key = StreamKey::new(&[7; 32]);
        let signed = relay_header();
        // Without the signature: 12 bytes of addresses are left.
        let mut unsigned = signed.clone();
        unsigned.truncate(28);
        *unsigned.get_mut(15).unwrap() = 12;
        // 203.0.113.8.
        let mut changed = signed.clone();
        *changed.get_mut(19).unwrap() = 8;

        let opened = open([1; 16], Some(&key), signed.clone()).await;
        assert_eq!(opened.unwrap(), player);
        assert!(open([1; 16], Some(&key), changed).await.is_err());
        assert!(open([2; 16], Some(&key), signed).await.is_err(), "replayed");
        assert!(open([1; 16], Some(&key), unsigned.clone()).await.is_err());
        // A relay from before signed streams.
        assert_eq!(open([1; 16], None, unsigned).await.unwrap(), player);
    }
}
