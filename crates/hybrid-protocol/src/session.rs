//! The login key exchange of 26.4 (`SessionKeyExchange`, `SessionKeys`): X25519 between an
//! ephemeral server key (side A) and an ephemeral client key (side B), HKDF-SHA256 for the
//! two AES/CFB8 stream keys and two HMAC-SHA256 keys, an integrity digest the client proves it
//! has the same keys with, and the authentication digest both sides hand to the session server.

use ring::agreement::{self, EphemeralPrivateKey, UnparsedPublicKey, X25519};
use ring::{hkdf, hmac, rand};

/// The fixed salt Vanilla appends to the per-connection salt (`SessionKeyExchange.SALT`).
const SALT: [i64; 3] = [
    3_195_254_534_265_565_831,
    8_302_438_179_253_405_948,
    6_794_457_759_077_931_664,
];

/// X.509 `SubjectPublicKeyInfo` prefix of an X25519 key (OID 1.3.101.110).
const X25519_SPKI_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x03, 0x21, 0x00,
];

/// Separator between digest parts (`SessionKeys.DIGEST_SEPARATOR`, `'+'`).
const SEPARATOR: u8 = b'+';

/// The server's name in the exchange (`ServerLoginPacketListenerImpl.SERVER_NAME`).
pub const SERVER_NAME: &str = "server";

/// Encoded length of an X25519 public key as X.509 DER.
pub const PUBLIC_KEY_LEN: usize = 44;

/// Which end of the exchange this is: the server is A, the client B.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    A,
    B,
}

/// One end of a key exchange before the peer's key is known.
pub struct Exchange {
    private: EphemeralPrivateKey,
    public: [u8; PUBLIC_KEY_LEN],
    side: Side,
    name: String,
    protocol: i32,
    salt: i64,
    authenticate: bool,
}

impl std::fmt::Debug for Exchange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Exchange")
            .field("side", &self.side)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Key exchange failures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyError {
    /// The system random number generator failed.
    Random,
    /// The peer's key is not an X.509-encoded X25519 key.
    Malformed,
    /// The agreement failed (a low-order point).
    Agreement,
}

impl std::fmt::Display for KeyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Random => "random number generator failed",
            Self::Malformed => "malformed X25519 public key",
            Self::Agreement => "key agreement failed",
        })
    }
}

impl std::error::Error for KeyError {}

impl Exchange {
    /// The server's end: a fresh key and a random salt.
    pub fn server(protocol: i32, authenticate: bool) -> Result<Self, KeyError> {
        let mut salt = [0; 8];
        rand::SecureRandom::fill(&rand::SystemRandom::new(), &mut salt)
            .map_err(|_| KeyError::Random)?;
        Self::new(
            Side::A,
            SERVER_NAME,
            protocol,
            i64::from_be_bytes(salt),
            authenticate,
        )
    }

    /// The client's end, from the server's `key` packet.
    pub fn client(
        name: &str,
        protocol: i32,
        salt: i64,
        authenticate: bool,
    ) -> Result<Self, KeyError> {
        Self::new(Side::B, name, protocol, salt, authenticate)
    }

    fn new(
        side: Side,
        name: &str,
        protocol: i32,
        salt: i64,
        authenticate: bool,
    ) -> Result<Self, KeyError> {
        let rng = rand::SystemRandom::new();
        let private = EphemeralPrivateKey::generate(&X25519, &rng).map_err(|_| KeyError::Random)?;
        let raw = private.compute_public_key().map_err(|_| KeyError::Random)?;
        let mut public = [0; PUBLIC_KEY_LEN];
        let (prefix, key) = public.split_at_mut(X25519_SPKI_PREFIX.len());
        prefix.copy_from_slice(&X25519_SPKI_PREFIX);
        key.copy_from_slice(raw.as_ref());
        Ok(Self {
            private,
            public,
            side,
            name: name.to_owned(),
            protocol,
            salt,
            authenticate,
        })
    }

    /// The own public key as X.509 DER (what the `key` packets carry).
    pub fn public_key(&self) -> &[u8; PUBLIC_KEY_LEN] {
        &self.public
    }

    /// The per-connection salt.
    pub fn salt(&self) -> i64 {
        self.salt
    }

    /// `createSessionKeys`: agrees with the peer's key (X.509 DER) and derives the keys.
    pub fn finish(self, peer_key: &[u8], peer_name: &str) -> Result<SessionKeys, KeyError> {
        let raw = peer_key
            .strip_prefix(&X25519_SPKI_PREFIX[..])
            .filter(|k| k.len() == 32)
            .ok_or(KeyError::Malformed)?;
        let mut peer_public = [0; PUBLIC_KEY_LEN];
        peer_public.copy_from_slice(peer_key);
        let (a, b) = match self.side {
            Side::A => (
                (self.name.clone(), self.public),
                (peer_name.to_owned(), peer_public),
            ),
            Side::B => (
                (peer_name.to_owned(), peer_public),
                (self.name.clone(), self.public),
            ),
        };
        let connection = format!("a={};b={};protocol={}", a.0, b.0, self.protocol);
        let auth = format!("a={};b={}", a.0, b.0);
        let mut salt = Vec::with_capacity(32);
        salt.extend_from_slice(&self.salt.to_be_bytes());
        for s in SALT {
            salt.extend_from_slice(&s.to_be_bytes());
        }
        let peer = UnparsedPublicKey::new(&X25519, raw);
        let (a_to_b, b_to_a, authenticate, verify) =
            agreement::agree_ephemeral(self.private, &peer, |shared| {
                let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, &salt).extract(shared);
                (
                    expand::<16>(&prk, &format!("a_to_b;{connection}")),
                    expand::<16>(&prk, &format!("b_to_a;{connection}")),
                    expand::<32>(&prk, &format!("authenticate;{auth}")),
                    expand::<32>(&prk, &format!("verify;{auth}")),
                )
            })
            .map_err(|_| KeyError::Agreement)?;
        Ok(SessionKeys {
            protocol: self.protocol,
            salt: self.salt,
            authenticate: self.authenticate,
            a,
            b,
            a_to_b: a_to_b.ok_or(KeyError::Agreement)?,
            b_to_a: b_to_a.ok_or(KeyError::Agreement)?,
            auth_key: authenticate.ok_or(KeyError::Agreement)?,
            verify_key: verify.ok_or(KeyError::Agreement)?,
        })
    }
}

/// HKDF-expand of `N` bytes.
fn expand<const N: usize>(prk: &hkdf::Prk, info: &str) -> Option<[u8; N]> {
    struct Len(usize);
    impl hkdf::KeyType for Len {
        fn len(&self) -> usize {
            self.0
        }
    }
    let info = [info.as_bytes()];
    let mut out = [0; N];
    prk.expand(&info, Len(N)).ok()?.fill(&mut out).ok()?;
    Some(out)
}

/// The keys both ends derive (`SessionKeys`).
pub struct SessionKeys {
    protocol: i32,
    salt: i64,
    authenticate: bool,
    /// Name and X.509 public key of side A (the server) and side B (the client).
    a: (String, [u8; PUBLIC_KEY_LEN]),
    b: (String, [u8; PUBLIC_KEY_LEN]),
    a_to_b: [u8; 16],
    b_to_a: [u8; 16],
    auth_key: [u8; 32],
    verify_key: [u8; 32],
}

impl std::fmt::Debug for SessionKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SessionKeys(..)")
    }
}

impl SessionKeys {
    /// The stream key from the server to the client (`streamAToB`).
    pub fn server_to_client(&self) -> &[u8; 16] {
        &self.a_to_b
    }

    /// The stream key from the client to the server (`streamBToA`).
    pub fn client_to_server(&self) -> &[u8; 16] {
        &self.b_to_a
    }

    /// `computeIntegrityDigest`: the client's proof in its `key` packet.
    pub fn integrity_digest(&self) -> [u8; 32] {
        let key = hmac::Key::new(hmac::HMAC_SHA256, &self.verify_key);
        let mut out = [0; 32];
        out.copy_from_slice(hmac::sign(&key, &self.integrity_message()).as_ref());
        out
    }

    /// Checks the client's integrity digest in constant time.
    pub fn verify_integrity(&self, signature: &[u8]) -> bool {
        let key = hmac::Key::new(hmac::HMAC_SHA256, &self.verify_key);
        hmac::verify(&key, &self.integrity_message(), signature).is_ok()
    }

    /// What the integrity digest covers: the common session info, then both peers.
    fn integrity_message(&self) -> Vec<u8> {
        let mut msg = Vec::with_capacity(160);
        msg.extend_from_slice(&self.protocol.to_be_bytes());
        msg.push(SEPARATOR);
        msg.extend_from_slice(&self.salt.to_be_bytes());
        msg.push(SEPARATOR);
        msg.push(if self.authenticate { 1 } else { 2 });
        for (name, public) in [&self.a, &self.b] {
            msg.push(SEPARATOR);
            msg.extend_from_slice(name.as_bytes());
            msg.push(SEPARATOR);
            msg.extend_from_slice(public);
        }
        msg
    }

    /// `computeKeysAuthenticationDigest`: the server id both ends send to the session server
    /// (base32hex of the first 25 bytes of an HMAC over both public keys).
    pub fn auth_digest(&self) -> String {
        let key = hmac::Key::new(hmac::HMAC_SHA256, &self.auth_key);
        let mut ctx = hmac::Context::with_key(&key);
        ctx.update(&self.a.1);
        ctx.update(&[SEPARATOR]);
        ctx.update(&self.b.1);
        let tag = ctx.sign();
        base32_hex(tag.as_ref().get(..25).unwrap_or_default())
    }

    /// The stream IVs (`IVGenerator.generatePair`): server to client, then client to server.
    pub fn ivs(&self) -> ([u8; 16], [u8; 16]) {
        let digest = self.integrity_digest();
        // `Arrays.hashCode(byte[])` seeds `java.util.Random`.
        let seed = digest.iter().fold(1_i32, |h, &b| {
            h.wrapping_mul(31)
                .wrapping_add(i32::from(i8::from_le_bytes([b])))
        });
        let mut random = JavaRandom::new(i64::from(seed));
        let mut s2c = [0; 16];
        let mut c2s = [0; 16];
        random.next_bytes(&mut s2c);
        random.next_bytes(&mut c2s);
        (s2c, c2s)
    }
}

/// Upper-case RFC 4648 base32hex without padding (the input is a multiple of 5 bytes).
fn base32_hex(data: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHIJKLMNOPQRSTUV";
    let digit = |v: u32| {
        let i = usize::try_from(v & 31).unwrap_or(0);
        char::from(ALPHABET.get(i).copied().unwrap_or(b'0'))
    };
    let mut out = String::with_capacity(data.len().saturating_mul(2));
    let (mut buffer, mut bits) = (0_u32, 0_u32);
    for &b in data {
        buffer = buffer.wrapping_shl(8) | u32::from(b);
        bits = bits.saturating_add(8);
        while bits >= 5 {
            bits = bits.saturating_sub(5);
            out.push(digit(buffer.wrapping_shr(bits)));
        }
    }
    if bits > 0 {
        out.push(digit(buffer.wrapping_shl(5_u32.saturating_sub(bits))));
        // Commons Codec pads to a multiple of 8 characters.
        while !out.len().is_multiple_of(8) {
            out.push('=');
        }
    }
    out
}

/// `java.util.Random`, as far as the IV generator needs it.
struct JavaRandom(i64);

impl JavaRandom {
    const MULTIPLIER: i64 = 0x5_DEEC_E66D;
    const MASK: i64 = (1 << 48) - 1;

    fn new(seed: i64) -> Self {
        Self((seed ^ Self::MULTIPLIER) & Self::MASK)
    }

    fn next_int(&mut self) -> i32 {
        self.0 = (self.0.wrapping_mul(Self::MULTIPLIER).wrapping_add(0xB)) & Self::MASK;
        // The top 32 of the 48 bits, as Java's `(int) (seed >>> 16)`.
        let [a, b, c, d, ..] = self.0.wrapping_shr(16).to_le_bytes();
        i32::from_le_bytes([a, b, c, d])
    }

    fn next_bytes(&mut self, out: &mut [u8]) {
        for chunk in out.chunks_mut(4) {
            let mut bytes = self.next_int().to_le_bytes().into_iter();
            for b in chunk {
                *b = bytes.next().unwrap_or(0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ends_derive_the_same_keys() {
        let server = Exchange::server(1_073_742_176, true).expect("server");
        let client = Exchange::client("Steve", 1_073_742_176, server.salt(), true).expect("client");
        let (server_public, client_public) = (*server.public_key(), *client.public_key());
        let s = server.finish(&client_public, "Steve").expect("server keys");
        let c = client
            .finish(&server_public, SERVER_NAME)
            .expect("client keys");
        assert_eq!(s.server_to_client(), c.server_to_client());
        assert_eq!(s.client_to_server(), c.client_to_server());
        assert!(s.verify_integrity(&c.integrity_digest()));
        assert_eq!(s.auth_digest(), c.auth_digest());
        assert_eq!(s.auth_digest().len(), 40);
        assert_eq!(s.ivs(), c.ivs());
    }

    #[test]
    fn java_random_matches_java() {
        // new Random(42).nextInt() == -1170105035
        assert_eq!(JavaRandom::new(42).next_int(), -1_170_105_035);
    }

    #[test]
    fn rejects_other_keys() {
        let server = Exchange::server(1, false).expect("server");
        assert_eq!(
            server.finish(&[0; 44], "x").err(),
            Some(KeyError::Malformed)
        );
    }
}
