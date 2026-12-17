//! Login state.

use crate::Packet;
use crate::text::JsonComponent;
use crate::types::{GameProfile, Identifier, RawBytes, Uuid};

/// `hello` (serverbound): the name the player logs in with and their profile id.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Serverbound, name = "hello")]
pub struct Hello {
    #[field(max_len = 16)]
    pub name: String,
    pub profile_id: Uuid,
}

/// `key` (serverbound): the client's X25519 public key (X.509 DER) and its 32-byte integrity
/// digest (`SessionKeys.computeIntegrityDigest`), the rest of the packet.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Serverbound, name = "key")]
pub struct Key {
    #[field(max_len = 384)]
    pub client_key: RawBytes,
    #[field(rest, max_len = 32)]
    pub signature: RawBytes,
}

/// `options_applied`: the client turned on what `apply_options` asked for.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Serverbound, name = "options_applied")]
pub struct OptionsApplied;

/// `custom_query_answer`: answer to a login plugin request (proxy forwarding).
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Serverbound, name = "custom_query_answer")]
pub struct CustomQueryAnswer {
    #[field(varint)]
    pub transaction_id: i32,
    #[field(rest, max_len = 1_048_576)]
    pub payload: Option<RawBytes>,
}

/// `login_acknowledged`: the client switches to configuration.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Serverbound, name = "login_acknowledged")]
pub struct LoginAcknowledged;

/// `cookie_response` in login.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Serverbound, name = "cookie_response")]
pub struct CookieResponse {
    pub key: Identifier,
    #[field(max_len = 5120)]
    pub payload: Option<RawBytes>,
}

/// `login_disconnect`: reason as a JSON component.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Clientbound, name = "login_disconnect")]
pub struct LoginDisconnect {
    #[field(max_len = 262_144)]
    pub reason: JsonComponent,
}

/// `key` (clientbound): the key exchange request: the session salt, the server name, the
/// server's X25519 public key (X.509 DER) and whether the session server is asked.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Clientbound, name = "key")]
pub struct KeyRequest {
    pub salt: i64,
    #[field(max_len = 20)]
    pub server_id: String,
    #[field(max_len = 384)]
    pub server_key: RawBytes,
    pub should_authenticate: bool,
}

/// The RSA encryption request of the login before 26.4 (`hello`, clientbound), for clients of
/// older versions: sent under the id of `key`, the multi-version layer renames it.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Clientbound, name = "key")]
pub struct LegacyEncryptionRequest {
    #[field(max_len = 20)]
    pub server_id: String,
    #[field(max_len = 512)]
    pub public_key: RawBytes,
    #[field(max_len = 512)]
    pub challenge: RawBytes,
    pub should_authenticate: bool,
}

/// The RSA answer of the login before 26.4 (`key`, serverbound): the encrypted shared secret
/// and challenge.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Serverbound, name = "key")]
pub struct LegacyKey {
    #[field(max_len = 512)]
    pub shared_secret: RawBytes,
    #[field(max_len = 512)]
    pub challenge: RawBytes,
}

impl LegacyKey {
    /// Decodes a whole packet (id and fields).
    pub fn decode_packet(packet: &[u8]) -> crate::Result<Self> {
        use crate::Decode;
        let mut r = crate::codec::Reader::new(packet);
        let id = r.varint()?;
        if id != <Self as Packet>::ID {
            return Err(crate::Error::UnknownPacket { id });
        }
        let key = Self::decode(&mut r)?;
        r.finish(id)?;
        Ok(key)
    }
}

/// Connection option flags of `apply_options` and `login_finished` (`ConnectionOptionsPacket`).
pub mod options {
    /// Encryption with the negotiated session keys.
    pub const ENCRYPTION: u8 = 1;
    /// Compression with the threshold of `setup_compression`.
    pub const COMPRESSION: u8 = 2;
}

/// `apply_options`: turn on the flagged options now (encryption); the client answers with
/// `options_applied` before it encrypts.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Clientbound, name = "apply_options")]
pub struct ApplyOptions {
    pub options: u8,
}

/// `login_finished`: the authenticated profile, the server's session id and the options both
/// ends turn on after `login_acknowledged` (compression).
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Clientbound, name = "login_finished")]
pub struct LoginFinished {
    pub profile: GameProfile,
    pub session_id: Uuid,
    pub options: u8,
}

/// `setup_compression`: the threshold compression will use once `login_finished` turns it on.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Clientbound, name = "setup_compression")]
pub struct SetupCompression {
    #[field(varint)]
    pub threshold: i32,
}

/// `custom_query`: login plugin request.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Clientbound, name = "custom_query")]
pub struct CustomQuery {
    #[field(varint)]
    pub transaction_id: i32,
    pub channel: Identifier,
    #[field(rest, max_len = 1_048_576)]
    pub payload: RawBytes,
}

/// `cookie_request` in login.
#[derive(Debug, Clone, PartialEq, Eq, Packet)]
#[packet(state = Login, dir = Clientbound, name = "cookie_request")]
pub struct CookieRequest {
    pub key: Identifier,
}
