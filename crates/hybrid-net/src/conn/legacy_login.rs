//! The login parts for clients the multi-version layer translates: the online-mode login
//! before 26.4 (RSA) and compression switched on before `login_finished`.

use super::{Conn, End, Result, Source, rand_bytes};
use crate::auth::server_hash;
use crate::outbound::Out;
use hybrid_protocol::Error;
use hybrid_protocol::packets::login;
use hybrid_protocol::types::{GameProfile, RawBytes};
use std::sync::Arc;

impl Conn {
    /// Whether the client is a translated one of a version before 26.4: it gets the RSA login
    /// and compression as soon as the threshold arrives.
    pub(super) fn before_key_exchange(&self) -> bool {
        self.adapter
            .as_ref()
            .is_some_and(|a| !a.version().has_key_exchange())
    }

    /// The client's protocol number: a translated client's own, else the server's.
    pub(super) fn client_protocol(&self) -> i32 {
        self.adapter
            .as_ref()
            .map_or(hybrid_protocol::PROTOCOL_VERSION, |a| {
                a.version().protocol
            })
    }

    /// Compression from here on, both ways.
    pub(super) fn compress(&mut self, threshold: i32) {
        self.out.control(Out::Compression(threshold));
        if let Source::Tcp { decoder, .. } = &mut self.source {
            decoder.set_compression(threshold);
        }
    }

    /// The online-mode login before 26.4, for clients of older versions: RSA key exchange,
    /// the session server join with the server hash, encryption at once.
    pub(super) async fn legacy_encrypted_login(&mut self, name: String) -> Result<GameProfile> {
        let shared = Arc::clone(&self.shared);
        let keys = shared.keys.as_ref().ok_or(Error::Invalid("key pair"))?;
        let challenge: [u8; 4] = rand_bytes();
        self.out.send(&login::LegacyEncryptionRequest {
            server_id: String::new(),
            public_key: RawBytes(keys.public_der().to_vec()),
            challenge: RawBytes(challenge.to_vec()),
            should_authenticate: true,
        });
        // The client asks the session server now; open our connection to it meanwhile.
        let auth = Arc::clone(&self.shared.authenticator);
        drop(tokio::task::spawn_blocking(move || auth.prepare()));
        let key = self.recv(login::LegacyKey::decode_packet).await?;
        // RSA off the I/O threads, bounded in number and by the login deadline.
        let rsa = Arc::clone(&shared);
        let secret = crate::auth::off_io(&shared.rsa_permits, self.deadline, move || {
            let keys = rsa.keys.as_ref().ok_or("key pair")?;
            keys.decrypt_response(&key.shared_secret.0, &key.challenge.0, &challenge)
        })
        .await
        .ok_or(End::Timeout)?
        .map_err(Error::Invalid)?;
        if let Source::Tcp { decoder, .. } = &mut self.source {
            decoder.enable_encryption(&secret);
        }
        self.out.control(Out::LegacyEncryption(secret));
        let hash = server_hash("", &secret, keys.public_der());
        self.authenticate(name, hash).await
    }
}
