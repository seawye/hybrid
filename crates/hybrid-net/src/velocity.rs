//! Velocity "modern" player info forwarding (architecture 8.3, SEC-14).
//!
//! The backend sends a login plugin request on [`CHANNEL`] whose payload is the highest
//! forwarding version it understands (one byte). The proxy answers with an HMAC-SHA256
//! signature (32 bytes) followed by the signed data: the forwarding version (`VarInt`), the
//! player's address (string) and the game profile (UUID, name, properties). Proxy and backend
//! share the secret; the backend compares signatures in constant time.

use std::net::IpAddr;
use std::sync::Arc;

use sha2::{Digest, Sha256};
use hybrid_protocol::codec::{Decode, DecodeLimited, Encode, Reader, write_varint};
use hybrid_protocol::types::GameProfile;

/// The login plugin channel.
pub const CHANNEL: &str = "velocity:player_info";
/// Forwarding version without a chat signing key.
pub const MODERN_DEFAULT: u8 = 1;
/// Forwarding version whose chat session arrives later in play (1.19.3 and newer clients).
pub const MODERN_LAZY_SESSION: u8 = 4;
/// Highest version this implementation requests and answers.
pub const MAX_VERSION: u8 = MODERN_LAZY_SESSION;

/// Length of the signature in front of the data.
const SIGNATURE_LEN: usize = 32;
/// Longest address string accepted (an IPv6 address with zone fits easily).
const MAX_ADDRESS: usize = 128;

/// The shared forwarding secret. Its `Debug` output hides the value.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Arc<[u8]>);

impl Secret {
    /// A secret from its bytes; `None` for an empty one.
    pub fn new(bytes: &[u8]) -> Option<Self> {
        (!bytes.is_empty()).then(|| Self(bytes.into()))
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// Player data a proxy forwarded and signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forwarded {
    /// Forwarding version the proxy used.
    pub version: u8,
    /// The player's address as the proxy saw it.
    pub address: IpAddr,
    /// The authenticated profile.
    pub profile: GameProfile,
}

/// Why forwarded data was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForwardError {
    /// The signature does not match the secret.
    Signature,
    /// The data is malformed or of an unsupported version.
    Malformed,
}

/// HMAC-SHA256 (RFC 2104).
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > block.len() {
        let digest: [u8; 32] = Sha256::digest(key).into();
        block.iter_mut().zip(digest).for_each(|(b, k)| *b = k);
    } else {
        block.iter_mut().zip(key).for_each(|(b, k)| *b = *k);
    }
    let mut inner = Sha256::new();
    inner.update(block.map(|b| b ^ 0x36));
    inner.update(data);
    let inner: [u8; 32] = inner.finalize().into();
    let mut outer = Sha256::new();
    outer.update(block.map(|b| b ^ 0x5c));
    outer.update(inner);
    outer.finalize().into()
}

/// Constant-time comparison of two equally long byte strings.
pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len()
        && std::hint::black_box(a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y))) == 0
}

/// The version a proxy answers a request payload with: the lazy-session version if the backend
/// understands it, the default version otherwise (neither carries a signing key).
pub fn answer_version(request: &[u8]) -> u8 {
    match request.first() {
        Some(&v) if v >= MODERN_LAZY_SESSION => MODERN_LAZY_SESSION,
        _ => MODERN_DEFAULT,
    }
}

/// Writes the signed answer (signature, then data) for `profile` connecting from `address`.
pub fn encode(
    secret: &Secret,
    version: u8,
    address: IpAddr,
    profile: &GameProfile,
    out: &mut Vec<u8>,
) {
    let start = out.len();
    out.extend_from_slice(&[0; SIGNATURE_LEN]);
    write_varint(out, i32::from(version));
    address.to_string().encode(out);
    profile.encode(out);
    let Some((signature, data)) = out
        .get_mut(start..)
        .and_then(|s| s.split_at_mut_checked(32))
    else {
        return;
    };
    signature.copy_from_slice(&hmac_sha256(&secret.0, data));
}

/// Verifies and decodes a forwarding answer.
pub fn decode(secret: &Secret, payload: &[u8]) -> Result<Forwarded, ForwardError> {
    let (signature, data) = payload
        .split_at_checked(SIGNATURE_LEN)
        .ok_or(ForwardError::Signature)?;
    if !constant_time_eq(signature, &hmac_sha256(&secret.0, data)) {
        return Err(ForwardError::Signature);
    }
    let mut r = Reader::new(data);
    let version = r
        .varint()
        .ok()
        .and_then(|v| u8::try_from(v).ok())
        .ok_or(ForwardError::Malformed)?;
    // Versions 2 and 3 carry a chat signing key that clients of this protocol never send.
    if version != MODERN_DEFAULT && version != MODERN_LAZY_SESSION {
        return Err(ForwardError::Malformed);
    }
    let address = String::decode_limited(&mut r, MAX_ADDRESS)
        .ok()
        .and_then(|a| a.parse().ok())
        .ok_or(ForwardError::Malformed)?;
    let profile = GameProfile::decode(&mut r).map_err(|_| ForwardError::Malformed)?;
    if !r.take_rest().is_empty() {
        return Err(ForwardError::Malformed);
    }
    Ok(Forwarded {
        version,
        address,
        profile,
    })
}

/// Login plugin channel of the trusted link between a Hybrid proxy and a Hybrid backend.
///
/// After forwarding, the backend offers the link with a request of [`link_request`]; a proxy
/// that knows it answers with [`link_answer`]: the compression threshold it uses towards its
/// client, signed with the forwarding secret over the backend's fresh nonce. The backend then
/// compresses with exactly that threshold, so the proxy relays its frames unchanged. Other
/// proxies answer without payload and nothing changes.
pub const LINK_CHANNEL: &str = "hybrid:proxy_link";
/// Version of the link negotiation.
pub const LINK_VERSION: u8 = 1;
/// Length of the backend's nonce.
const LINK_NONCE: usize = 16;

/// The backend's link offer: the version, then a fresh random nonce.
pub fn link_request(nonce: [u8; LINK_NONCE]) -> Vec<u8> {
    let mut out = Vec::with_capacity(LINK_NONCE.saturating_add(1));
    out.push(LINK_VERSION);
    out.extend_from_slice(&nonce);
    out
}

fn link_mac(secret: &Secret, request: &[u8], data: &[u8]) -> [u8; 32] {
    channel_mac(secret, LINK_CHANNEL, request, data)
}

/// HMAC over `channel`, the backend's request and the answer's data.
fn channel_mac(secret: &Secret, channel: &str, request: &[u8], data: &[u8]) -> [u8; 32] {
    let mut message = Vec::with_capacity(
        channel
            .len()
            .saturating_add(request.len())
            .saturating_add(data.len()),
    );
    message.extend_from_slice(channel.as_bytes());
    message.extend_from_slice(request);
    message.extend_from_slice(data);
    hmac_sha256(&secret.0, &message)
}

/// The proxy's answer to a link request: signature, version and `threshold` (-1 = no
/// compression). `false` (nothing written) for a request of an unknown version.
pub fn link_answer(secret: &Secret, request: &[u8], threshold: i32, out: &mut Vec<u8>) -> bool {
    if request.len() != LINK_NONCE.saturating_add(1) || request.first() != Some(&LINK_VERSION) {
        return false;
    }
    let mut data = vec![LINK_VERSION];
    write_varint(&mut data, threshold);
    out.extend_from_slice(&link_mac(secret, request, &data));
    out.extend_from_slice(&data);
    true
}

/// Verifies the proxy's answer to `request`; the threshold the proxy asked for.
pub fn link_verify(secret: &Secret, request: &[u8], answer: &[u8]) -> Option<i32> {
    let (signature, data) = answer.split_at_checked(SIGNATURE_LEN)?;
    if !constant_time_eq(signature, &link_mac(secret, request, data)) {
        return None;
    }
    let mut r = Reader::new(data);
    let version = r.u8().ok()?;
    let threshold = r.varint().ok()?;
    (version == LINK_VERSION && threshold >= -1 && r.take_rest().is_empty()).then_some(threshold)
}

/// Login plugin channel on which a Hybrid proxy tells a Hybrid backend the player's
/// standing on the proxy ([`Standing`]).
///
/// The backend asks with a request of [`standing_request`] (version and a fresh nonce, like
/// the link); the proxy answers with [`standing_answer`], signed with the forwarding secret over
/// the nonce, so only the proxy can make a player an admin. Other proxies answer
/// without payload.
pub const STANDING_CHANNEL: &str = "hybrid:proxy_player";
/// Version of the standing answer.
pub const STANDING_VERSION: u8 = 1;

/// What the proxy says about a player.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Standing {
    /// A proxy admin: operator rights on the backend while it plays there, not saved.
    pub admin: bool,
}

impl Standing {
    const ADMIN: u8 = 1;

    /// The flags as one byte.
    pub fn bits(self) -> u8 {
        if self.admin { Self::ADMIN } else { 0 }
    }

    /// The flags of [`Standing::bits`].
    pub fn from_bits(bits: u8) -> Self {
        Self {
            admin: bits & Self::ADMIN != 0,
        }
    }
}

/// The backend's standing request: the version, then a fresh random nonce.
pub fn standing_request(nonce: [u8; LINK_NONCE]) -> Vec<u8> {
    let mut out = Vec::with_capacity(LINK_NONCE.saturating_add(1));
    out.push(STANDING_VERSION);
    out.extend_from_slice(&nonce);
    out
}

/// The proxy's answer to a standing request: signature, version and flags. `false` (nothing
/// written) for a request of an unknown version.
pub fn standing_answer(
    secret: &Secret,
    request: &[u8],
    standing: Standing,
    out: &mut Vec<u8>,
) -> bool {
    if request.len() != LINK_NONCE.saturating_add(1) || request.first() != Some(&STANDING_VERSION) {
        return false;
    }
    let data = [STANDING_VERSION, standing.bits()];
    out.extend_from_slice(&channel_mac(secret, STANDING_CHANNEL, request, &data));
    out.extend_from_slice(&data);
    true
}

/// Verifies the proxy's answer to `request`; the standing it signed.
pub fn standing_verify(secret: &Secret, request: &[u8], answer: &[u8]) -> Option<Standing> {
    let (signature, data) = answer.split_at_checked(SIGNATURE_LEN)?;
    if !constant_time_eq(
        signature,
        &channel_mac(secret, STANDING_CHANNEL, request, data),
    ) {
        return None;
    }
    match data {
        [STANDING_VERSION, bits] => Some(Standing::from_bits(*bits)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_matches_rfc_4231_and_round_trips() {
        use std::fmt::Write as _;
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        let hex: String = mac.iter().fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        });
        assert_eq!(
            hex,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );

        let secret = Secret::new(b"secret").unwrap();
        let profile = GameProfile {
            name: "Alice".into(),
            ..GameProfile::default()
        };
        let mut out = Vec::new();
        encode(&secret, 4, [1, 2, 3, 4].into(), &profile, &mut out);
        let f = decode(&secret, &out).unwrap();
        assert_eq!((f.version, f.profile), (4, profile));
        assert_eq!(
            decode(&Secret::new(b"other").unwrap(), &out),
            Err(ForwardError::Signature)
        );

        let request = link_request([7; 16]);
        let mut answer = Vec::new();
        assert!(link_answer(&secret, &request, 256, &mut answer));
        assert_eq!(link_verify(&secret, &request, &answer), Some(256));
        let other = link_request([8; 16]);
        assert_eq!(link_verify(&secret, &other, &answer), None);
        assert_eq!(
            link_verify(&Secret::new(b"x").unwrap(), &request, &answer),
            None
        );

        let request = standing_request([5; 16]);
        let standing = Standing { admin: true };
        let mut answer = Vec::new();
        assert!(standing_answer(&secret, &request, standing, &mut answer));
        assert_eq!(standing_verify(&secret, &request, &answer), Some(standing));
        assert_eq!(standing_verify(&secret, &other, &answer), None);
        // The link's answer is no standing answer (another channel in the signature).
        let mut link = Vec::new();
        assert!(link_answer(&secret, &link_request([5; 16]), 3, &mut link));
        assert_eq!(standing_verify(&secret, &request, &link), None);
    }
}
