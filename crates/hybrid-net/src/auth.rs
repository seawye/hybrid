//! Login authentication: the server key pair, Minecraft's server hash and the
//! [`Authenticator`] slot with the session-server implementation (SEC-14).

use hybrid_protocol::types::{GameProfile, Property, Uuid};
use rsa::PrivateKey;
use rsa::pkcs8::EncodePublicKey;
use sha1::{Digest, Sha1};
use std::fmt::Write as _;

/// The RSA key pair of a server run (1024 bits like Vanilla).
pub struct KeyPair {
    private: PrivateKey,
    public_der: Vec<u8>,
}

impl std::fmt::Debug for KeyPair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("KeyPair(..)")
    }
}

impl KeyPair {
    /// Generates a fresh key pair.
    pub fn generate() -> Result<Self, String> {
        let private = PrivateKey::new(&mut hybrid_platform::random::SystemRng::default(), 1024)
            .map_err(|e| e.to_string())?;
        let public_der = private
            .to_public_key()
            .to_public_key_der()
            .map_err(|e| e.to_string())?
            .into_vec();
        Ok(Self {
            private,
            public_der,
        })
    }

    /// The public key as X.509 `SubjectPublicKeyInfo` DER (what the client expects).
    pub fn public_der(&self) -> &[u8] {
        &self.public_der
    }

    /// Decrypts a PKCS#1 v1.5 block from the client.
    ///
    /// Blinded and with implicit rejection (no Marvin/Bleichenbacher timing oracle): bad
    /// padding yields a deterministic synthetic message instead of an error, so callers
    /// must check the result (shared secret length, echoed challenge) like any other input.
    pub fn decrypt(&self, data: &[u8]) -> Option<Vec<u8>> {
        self.private.pkcs1v15_decrypt(data).ok()
    }

    /// The shared secret of an encryption response, after checking that the client echoed
    /// `challenge`; the error names what was wrong.
    pub fn decrypt_response(
        &self,
        shared_secret: &[u8],
        answer: &[u8],
        challenge: &[u8],
    ) -> Result<[u8; 16], &'static str> {
        let secret = self
            .decrypt(shared_secret)
            .and_then(|s| <[u8; 16]>::try_from(s.as_slice()).ok())
            .ok_or("shared secret")?;
        if self.decrypt(answer).as_deref() == Some(challenge) {
            Ok(secret)
        } else {
            Err("challenge")
        }
    }
}

/// Runs `work` (RSA decryption) on a blocking thread, at most as many at once as `permits`
/// has, so floods of encryption responses cannot hold up the I/O threads. `None` when
/// `deadline` passed first.
pub async fn off_io<T: Send + 'static>(
    permits: &tokio::sync::Semaphore,
    deadline: Option<tokio::time::Instant>,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let run = async {
        let _permit = permits.acquire().await.ok()?;
        tokio::task::spawn_blocking(work).await.ok()
    };
    match deadline {
        Some(deadline) => tokio::time::timeout_at(deadline, run).await.ok().flatten(),
        None => run.await,
    }
}

/// Minecraft's server hash: SHA-1 over server id, shared secret and public key, printed as
/// Java's signed `BigInteger` hex.
pub fn server_hash(server_id: &str, secret: &[u8], public_der: &[u8]) -> String {
    let mut sha = Sha1::new();
    sha.update(server_id.as_bytes());
    sha.update(secret);
    sha.update(public_der);
    let mut digest: [u8; 20] = sha.finalize().into();
    let negative = digest.first().is_some_and(|b| b & 0x80 != 0);
    if negative {
        // Two's complement negation of the big-endian number.
        let mut carry = true;
        for b in digest.iter_mut().rev() {
            *b = !*b;
            if carry {
                let (v, c) = b.overflowing_add(1);
                *b = v;
                carry = c;
            }
        }
    }
    let hex: String = digest.iter().fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    });
    let trimmed = hex.trim_start_matches('0');
    let body = if trimmed.is_empty() { "0" } else { trimmed };
    if negative {
        format!("-{body}")
    } else {
        body.to_owned()
    }
}

/// Outcome of an authentication attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthResult {
    /// The profile the session server confirmed.
    Verified(GameProfile),
    /// The session server does not know this join (`multiplayer.disconnect.unverified_username`).
    Unverified,
    /// The session server could not be reached (`multiplayer.disconnect.authservers_down`).
    Unavailable,
}

/// Verifies that a player joined through their client (the `Authenticator` slot). Called on a
/// blocking thread.
pub trait Authenticator: Send + Sync + 'static {
    /// Checks `name` against `server_hash`; `ip` is set when proxy connections are prevented.
    fn authenticate(
        &self,
        name: &str,
        server_hash: &str,
        ip: Option<std::net::IpAddr>,
    ) -> AuthResult;

    /// A login is about to be authenticated (the client got the encryption request and asks
    /// the session server itself now): a chance to open the connection to the session server
    /// in the meantime. Called on a blocking thread; must not affect the result of
    /// [`Authenticator::authenticate`].
    fn prepare(&self) {}
}

/// How long an opened session server connection counts as warm: within this time after the
/// last request [`SessionServer::prepare`] sends nothing (the pooled connection is still
/// open, the native HTTP client's idle limit is 15 s).
const WARM_FOR: std::time::Duration = std::time::Duration::from_secs(10);

/// Mojang's session server.
#[derive(Debug)]
pub struct SessionServer {
    base: String,
    client: hybrid_platform::http::Client,
    /// When the last request to the session server ended.
    last_used: std::sync::Mutex<Option<hybrid_platform::time::Instant>>,
}

impl SessionServer {
    /// The official session server with a request timeout.
    pub fn new(timeout: std::time::Duration) -> Self {
        let client = hybrid_platform::http::Client::new(&hybrid_platform::http::Config {
            timeout: Some(timeout),
            any_status: true,
            ..hybrid_platform::http::Config::default()
        });
        Self {
            base: "https://sessionserver.mojang.com/session/minecraft/hasJoined".into(),
            client,
            last_used: std::sync::Mutex::new(None),
        }
    }

    /// Notes a finished request; returns whether the connection was warm before.
    fn touch(&self) -> bool {
        let mut last = self
            .last_used
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = hybrid_platform::time::now();
        let warm = last.is_some_and(|t| now.duration_since(t) < WARM_FOR);
        *last = Some(now);
        warm
    }
}

impl Authenticator for SessionServer {
    fn authenticate(
        &self,
        name: &str,
        server_hash: &str,
        ip: Option<std::net::IpAddr>,
    ) -> AuthResult {
        let mut req = self
            .client
            .get(&self.base)
            .query("username", name)
            .query("serverId", server_hash);
        if let Some(ip) = ip {
            req = req.query("ip", ip.to_string());
        }
        let result = req.call();
        self.touch();
        let Ok(resp) = result else {
            return AuthResult::Unavailable;
        };
        match resp.status() {
            200 => {}
            204 | 404 => return AuthResult::Unverified,
            _ => return AuthResult::Unavailable,
        }
        let Ok(body) = resp.read_to_string(64 * 1024) else {
            return AuthResult::Unavailable;
        };
        parse_profile(&body).map_or(AuthResult::Unavailable, AuthResult::Verified)
    }

    /// Opens (and pools) the TLS connection while the client talks to Mojang, so
    /// `hasJoined` does not pay for the handshake: a `HEAD` without parameters, at most once
    /// per [`WARM_FOR`]. Its answer is ignored.
    fn prepare(&self) {
        if self.touch() {
            return;
        }
        let _ = self.client.head(&self.base).call();
        self.touch();
    }
}

/// Parses the session server's profile JSON with the protocol's limits.
pub(crate) fn parse_profile(body: &str) -> Option<GameProfile> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let id = Uuid::parse(v.get("id")?.as_str()?)?;
    let name = v.get("name")?.as_str()?;
    if name.is_empty() || name.chars().count() > 16 {
        return None;
    }
    let properties = v
        .get("properties")
        .and_then(|p| p.as_array())
        .map(|arr| {
            arr.iter()
                .take(16)
                .filter_map(|p| {
                    Some(Property {
                        name: p.get("name")?.as_str()?.chars().take(64).collect(),
                        value: p.get("value")?.as_str()?.to_owned(),
                        signature: p
                            .get("signature")
                            .and_then(|s| s.as_str())
                            .map(str::to_owned),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(GameProfile {
        id,
        name: name.to_owned(),
        properties,
    })
}

/// `properties` as the session server's JSON array (`[{"name":…,"value":…,"signature":…}]`,
/// no signature when unsigned), as plugins read a profile's properties.
pub fn properties_json(properties: &[Property]) -> String {
    let list: Vec<serde_json::Value> = properties
        .iter()
        .map(|p| {
            let mut o = serde_json::Map::new();
            o.insert("name".into(), p.name.clone().into());
            o.insert("value".into(), p.value.clone().into());
            if let Some(s) = &p.signature {
                o.insert("signature".into(), s.clone().into());
            }
            serde_json::Value::Object(o)
        })
        .collect();
    serde_json::Value::Array(list).to_string()
}

/// The profile a plugin puts in place of `current` (the session server's JSON object): a
/// missing `id` or `name` keeps `current`'s, missing `properties` leave none. `None` when it is
/// no such object or breaks what Vanilla's client accepts (a valid player name, at most 16
/// properties with names of at most 64 and signatures of at most 1024 characters).
pub fn changed_profile(json: &str, current: &GameProfile) -> Option<GameProfile> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let v = v.as_object()?;
    let id = match v.get("id") {
        None | Some(serde_json::Value::Null) => current.id,
        Some(id) => Uuid::parse(id.as_str()?)?,
    };
    let name = match v.get("name") {
        None | Some(serde_json::Value::Null) => current.name.clone(),
        Some(name) => name.as_str()?.to_owned(),
    };
    if !is_valid_player_name(&name) {
        return None;
    }
    let list = match v.get("properties") {
        None | Some(serde_json::Value::Null) => &Vec::new(),
        Some(list) => list.as_array()?,
    };
    if list.len() > 16 {
        return None;
    }
    let properties = list
        .iter()
        .map(|p| {
            let name = p.get("name")?.as_str()?;
            let value = p.get("value")?.as_str()?;
            let signature = match p.get("signature") {
                None | Some(serde_json::Value::Null) => None,
                Some(s) => Some(s.as_str()?.to_owned()),
            };
            let fits = name.chars().count() <= 64
                && value.chars().count() <= hybrid_protocol::types::MAX_STRING
                && signature.as_ref().is_none_or(|s| s.chars().count() <= 1024);
            fits.then(|| Property {
                name: name.to_owned(),
                value: value.to_owned(),
                signature,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(GameProfile {
        id,
        name,
        properties,
    })
}

/// Vanilla's `StringUtil.isValidPlayerName`: at most 16 characters, none of them control,
/// space or non-ASCII.
pub fn is_valid_player_name(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= 16 && name.chars().all(|c| ('!'..='~').contains(&c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_profile_replaces_the_login_profile_within_the_protocol_limits() {
        let current = GameProfile {
            id: Uuid(7),
            name: "Steve".into(),
            properties: vec![Property {
                name: "textures".into(),
                value: "old".into(),
                signature: None,
            }],
        };
        let json = properties_json(&current.properties);
        assert_eq!(json, r#"[{"name":"textures","value":"old"}]"#);
        let skin = r#"{"properties":[{"name":"textures","value":"new","signature":"sig"}]}"#;
        let changed = changed_profile(skin, &current).expect("a valid profile");
        assert_eq!((changed.id, changed.name.as_str()), (current.id, "Steve"));
        assert_eq!(
            changed.properties,
            vec![Property {
                name: "textures".into(),
                value: "new".into(),
                signature: Some("sig".into()),
            }]
        );
        let renamed = r#"{"id":"00000000-0000-0000-0000-000000000009","name":"Alex"}"#;
        let renamed = changed_profile(renamed, &current).expect("a valid profile");
        assert_eq!((renamed.id, renamed.name.as_str()), (Uuid(9), "Alex"));
        assert_eq!(renamed.properties, Vec::<Property>::new());
        assert!(changed_profile(r#"{"name":"no spaces"}"#, &current).is_none());
        let long = format!(
            r#"{{"properties":[{{"name":"t","value":"v","signature":"{}"}}]}}"#,
            "s".repeat(1025)
        );
        assert!(changed_profile(&long, &current).is_none());
        assert!(changed_profile("not json", &current).is_none());
    }
}
