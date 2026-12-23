//! Velocity modern forwarding on the backend side, with the trusted link and the player's
//! standing on a Hybrid proxy.

use std::net::SocketAddr;

use hybrid_protocol::packets::login;
use hybrid_protocol::text::Component;
use hybrid_protocol::types::{GameProfile, Identifier, RawBytes};

use super::{Conn, Error, Result, ServerboundLogin, kick, rand_bytes, unexpected_login};
use crate::auth::is_valid_player_name;
use crate::limits::Via;
use crate::velocity;

/// What a proxy forwarded and signed.
pub(super) struct Forwarding {
    pub(super) profile: GameProfile,
    /// The trusted link's compression threshold, if the proxy accepted the link.
    pub(super) link: Option<i32>,
    /// The player's standing on a Hybrid proxy.
    pub(super) standing: Option<velocity::Standing>,
}

impl Conn {
    /// The connection proved to be a proxy: its players share its address, so that is exempt
    /// from the per-address limits from now on. An address the tunnel's relay named is not.
    pub(super) fn trust_proxy(&self) {
        if self.details.via() == Via::Socket {
            self.shared.limiter.trust(self.addr.ip());
        }
    }

    /// Velocity modern forwarding: asks the proxy for the player's identity, and offers the
    /// trusted link in the same round trip. `None` when forwarding is off, or for a direct
    /// connection where those are allowed; otherwise the profile and, if the proxy accepted
    /// the link, its compression threshold.
    pub(super) async fn forwarded(&mut self, name: &str) -> Result<Option<Forwarding>> {
        let Some(secret) = self.shared.config.forwarding_secret.clone() else {
            return Ok(None);
        };
        let transaction_id = i32::from_be_bytes(rand_bytes()) & (i32::MAX >> 1);
        let link_id = transaction_id.wrapping_add(1);
        let standing_id = transaction_id.wrapping_add(2);
        let link_request = velocity::link_request(rand_bytes());
        let standing_request = velocity::standing_request(rand_bytes());
        self.out.send(&login::CustomQuery {
            transaction_id,
            channel: Identifier::new(velocity::CHANNEL)?,
            payload: RawBytes(vec![velocity::MAX_VERSION]),
        });
        self.out.send(&login::CustomQuery {
            transaction_id: link_id,
            channel: Identifier::new(velocity::LINK_CHANNEL)?,
            payload: RawBytes(link_request.clone()),
        });
        self.out.send(&login::CustomQuery {
            transaction_id: standing_id,
            channel: Identifier::new(velocity::STANDING_CHANNEL)?,
            payload: RawBytes(standing_request.clone()),
        });
        let mut answers = [None, None, None];
        for (slot, id) in answers
            .iter_mut()
            .zip([transaction_id, link_id, standing_id])
        {
            let answer = match self.recv(ServerboundLogin::decode).await? {
                ServerboundLogin::CustomQueryAnswer(answer) => answer,
                other => return Err(unexpected_login(&other, "expected forwarding answer")),
            };
            if answer.transaction_id != id {
                return Err(Error::Invalid("forwarding transaction").into());
            }
            *slot = answer.payload;
        }
        let [forwarding, link, standing] = answers;
        let Some(payload) = forwarding else {
            // A Vanilla client does not understand the request.
            return if self.shared.config.allow_direct_connections {
                Ok(None)
            } else {
                Err(kick(Component::text(
                    "This server only accepts connections through its proxy.",
                )))
            };
        };
        match velocity::decode(&secret, &payload.0) {
            Ok(f) if f.profile.name == name && is_valid_player_name(&f.profile.name) => {
                // A proxy: its players share its address, so it is exempt from the per-IP
                // limits from now on.
                self.trust_proxy();
                self.addr = SocketAddr::new(f.address, self.addr.port());
                let link = link.and_then(|a| velocity::link_verify(&secret, &link_request, &a.0));
                let standing = standing
                    .and_then(|a| velocity::standing_verify(&secret, &standing_request, &a.0));
                Ok(Some(Forwarding {
                    profile: f.profile,
                    link,
                    standing,
                }))
            }
            Ok(_) | Err(_) => {
                log::warn!("{}: invalid forwarding data", self.shown());
                Err(kick(Component::text("Unable to verify player details.")))
            }
        }
    }
}
