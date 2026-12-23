//! The resource packs of the configuration phase: the server's own by the client's version,
//! those plugins offer this player ([`crate::ConfigureHook`]), and the client's answers.

use hybrid_protocol::packets::common::ResourcePackAction;
use hybrid_protocol::packets::{configuration as cfg, login};
use hybrid_protocol::text::Component;
use hybrid_protocol::types::{GameProfile, Identifier, RawBytes, Uuid};
use std::time::Duration;
use tokio::sync::oneshot;
use tokio::time::Instant;

use super::{Conn, End, Error, Result, ServerboundLogin, kick, rand_bytes, unexpected_login};
use crate::ResourcePackInfo;
use crate::resource_packs::CLIENT_VERSION_CHANNEL;

/// The longest a joining player waits for the plugins to offer their packs.
const OFFER_LIMIT: Duration = if cfg!(test) {
    Duration::from_millis(500)
} else {
    Duration::from_secs(10)
};
/// What is left to finish the configuration after a wait.
const FINISH_GRACE: Duration = Duration::from_secs(10);
/// The first protocol whose clients load packs in configuration (1.20.2); the multi-version
/// layer hands older ones theirs after the login packet and answers in their place before.
const LOADS_IN_CONFIGURATION: i32 = 764;
/// The first protocol whose clients hold several packs (1.20.3).
const HOLDS_SEVERAL: i32 = 765;

/// The packs of one connection.
#[derive(Debug, Default)]
pub(super) struct Packs {
    sent: Vec<Sent>,
    /// The client's answers for the plugins' packs, reported once the player is in the world.
    answers: Vec<(Uuid, ResourcePackAction)>,
    wait: Wait,
    /// What the read loop's wait ended with ([`Self::due`]).
    pub(super) ready: Option<Ready>,
}

/// A pack the client was sent.
#[derive(Debug)]
struct Sent {
    id: Uuid,
    required: bool,
    /// Offered by a plugin.
    offered: bool,
    /// The client loaded it, or will not.
    done: bool,
}

/// What the configuration waits for with a time limit.
#[derive(Debug, Default)]
enum Wait {
    #[default]
    Nothing,
    /// The plugins' packs.
    Offers(oneshot::Receiver<Vec<ResourcePackInfo>>, Instant),
    /// The client's answers.
    Answers(Instant),
}

/// See [`Packs::ready`].
#[derive(Debug)]
pub(super) enum Ready {
    /// The plugins offered these packs; `None` when they took too long.
    Offers(Option<Vec<ResourcePackInfo>>),
    /// The time for the client's answers is over.
    Overdue,
}

impl Packs {
    /// Resolves once a wait ended, with [`Self::ready`] set; never without one.
    pub(super) async fn due(&mut self) {
        let ready = match &mut self.wait {
            Wait::Nothing => std::future::pending().await,
            Wait::Offers(offers, until) => Ready::Offers(
                tokio::time::timeout_at(*until, offers)
                    .await
                    .ok()
                    .map(std::result::Result::unwrap_or_default),
            ),
            Wait::Answers(until) => {
                tokio::time::sleep_until(*until).await;
                Ready::Overdue
            }
        };
        self.wait = Wait::Nothing;
        self.ready = Some(ready);
    }

    /// The answers for the plugins' packs.
    pub(super) fn take_answers(&mut self) -> Vec<(Uuid, ResourcePackAction)> {
        std::mem::take(&mut self.answers)
    }

    /// Notes an answer; whether the client has answered for every pack.
    fn answered(&mut self, id: Uuid, action: ResourcePackAction) -> bool {
        let known = self.sent.iter().position(|p| p.id == id).or_else(|| {
            // A proxy that translates clients without pack ids may make one up.
            let mut open = self.sent.iter().enumerate().filter(|(_, p)| !p.done);
            let only = open.next();
            only.filter(|_| open.next().is_none()).map(|(i, _)| i)
        });
        let most = self.sent.len().saturating_mul(4);
        if let Some(pack) = known.and_then(|i| self.sent.get_mut(i)) {
            pack.done |= is_terminal(action);
            if pack.offered && self.answers.len() < most {
                self.answers.push((pack.id, action));
            }
        }
        self.sent.iter().all(|p| p.done)
    }

    /// Whether the client must not decline pack `id`: its own rule, and for packs sent later
    /// `require-resource-pack` (Vanilla's `handleResourcePackResponse`).
    fn required(&self, id: Uuid) -> bool {
        match self.sent.iter().find(|p| p.id == id) {
            Some(pack) => pack.required,
            None => self.sent.iter().any(|p| p.required && !p.offered),
        }
    }
}

/// The packs to send, and whether a plugin offered each: the server's own, then the plugins'.
/// A pack replaces an earlier one with its id or its file. `single`: only the last one.
fn merge(
    own: Option<ResourcePackInfo>,
    offers: Vec<ResourcePackInfo>,
    single: bool,
) -> Vec<(ResourcePackInfo, bool)> {
    let mut packs: Vec<_> = own.map(|p| (p, false)).into_iter().collect();
    for mut offer in offers {
        packs.retain(|(p, _)| {
            let same = p.id == offer.id
                || (p.url == offer.url && p.hash.eq_ignore_ascii_case(&offer.hash));
            offer.required |= same && p.required;
            !same
        });
        packs.push((offer, true));
    }
    if single {
        packs.drain(..packs.len().saturating_sub(1));
    }
    packs
}

/// `ServerboundResourcePackPacket.Action.isTerminal`.
fn is_terminal(action: ResourcePackAction) -> bool {
    !matches!(
        action,
        ResourcePackAction::Accepted | ResourcePackAction::Downloaded
    )
}

/// The plugins' packs for `player`, none when they took too long.
pub(super) fn in_time(
    offers: Option<Vec<ResourcePackInfo>>,
    player: &GameProfile,
) -> Vec<ResourcePackInfo> {
    offers.unwrap_or_else(|| {
        log::warn!(
            "Plugins took more than {} s to offer {} resource packs; the player joins without them",
            OFFER_LIMIT.as_secs(),
            player.name
        );
        Vec::new()
    })
}

impl Conn {
    /// Asks a Hybrid proxy for the client's own version, if a pack depends on it. Only a
    /// connection in the server's version can come from one: `proxied`, or any that logs in
    /// without encryption (a proxy without forwarding).
    pub(super) async fn ask_client_version(&mut self, proxied: bool) -> Result<()> {
        let config = &self.shared.config;
        let asks_plugins = config.configure_hook.as_ref().is_some_and(|h| h.wants());
        if (config.resource_packs.is_empty() && !asks_plugins)
            || self.adapter.is_some()
            || self.vouched.is_some()
            || !(proxied || self.shared.keys.is_none())
        {
            return Ok(());
        }
        let transaction_id = i32::from_be_bytes(rand_bytes()) & i32::MAX;
        self.out.send(&login::CustomQuery {
            transaction_id,
            channel: Identifier::new(CLIENT_VERSION_CHANNEL)?,
            payload: RawBytes(Vec::new()),
        });
        let answer = match self.recv(ServerboundLogin::decode).await? {
            ServerboundLogin::CustomQueryAnswer(answer) => answer,
            other => return Err(unexpected_login(&other, "expected client version answer")),
        };
        if answer.transaction_id != transaction_id {
            return Err(Error::Invalid("client version transaction").into());
        }
        self.client_version = answer
            .payload
            .and_then(|p| hybrid_protocol::codec::Reader::new(&p.0).varint().ok());
        Ok(())
    }

    /// The protocol the client loads Java packs with; 0 for a Bedrock player.
    fn pack_protocol(&self) -> i32 {
        match self.client_version {
            Some(protocol) => protocol,
            // A Bedrock player's connection speaks the server's version, but is no Java client.
            None if !self.java && self.adapter.is_none() => 0,
            None => self.client_protocol(),
        }
    }

    /// Asks the plugins which packs they offer this player; `false` if nobody wants to know.
    /// The answer ends the read loop's wait ([`Ready::Offers`]).
    pub(super) fn ask_plugins(&mut self, profile: &GameProfile, locale: Option<&str>) -> bool {
        let Some(hook) = &self.shared.config.configure_hook else {
            return false;
        };
        let protocol = self.pack_protocol();
        if !hook.wants() || protocol == 0 {
            return false;
        }
        let (answer, offers) = oneshot::channel();
        hook.ask(crate::ConfigureRequest {
            player: profile.id,
            name: profile.name.clone(),
            address: self.addr,
            host: self.details.virtual_host().unwrap_or_default().to_owned(),
            locale: locale.unwrap_or_default().to_owned(),
            protocol,
            connection: self.peer.connection,
            answer,
        });
        self.packs.wait = Wait::Offers(offers, self.allow(OFFER_LIMIT));
        true
    }

    /// `limit` from now, with the configuration's deadline moved behind it if need be.
    fn allow(&mut self, limit: Duration) -> Instant {
        let now = Instant::now();
        let until = now.checked_add(limit).unwrap_or(now);
        self.deadline = self.deadline.max(until.checked_add(FINISH_GRACE));
        until
    }

    /// Sends the server's pack for the client's version and the plugins' `offers`; `false` if
    /// there is none to wait for.
    pub(super) fn send_resource_packs(&mut self, offers: Vec<ResourcePackInfo>) -> bool {
        let config = &self.shared.config;
        let protocol = self.pack_protocol();
        let own = config
            .resource_packs
            .pack(protocol, config.resource_pack.as_ref());
        let limited = !offers.is_empty();
        let single = protocol != 0 && protocol < HOLDS_SEVERAL;
        self.packs.sent.clear();
        self.packs.answers.clear();
        for (pack, offered) in merge(own, offers, single) {
            self.packs.sent.push(Sent {
                id: pack.id,
                required: pack.required,
                offered,
                done: false,
            });
            self.out.send(&cfg::clientbound::ResourcePackPush {
                id: pack.id,
                url: pack.url,
                hash: pack.hash,
                required: pack.required,
                prompt: pack.prompt,
            });
        }
        if limited {
            self.packs.wait = Wait::Answers(self.allow(self.shared.config.configuration_timeout));
        }
        !self.packs.sent.is_empty()
    }

    /// The client did not answer for every pack in time: it joins without the optional ones.
    pub(super) fn packs_overdue(&self) -> Result<()> {
        if self.packs.sent.iter().any(|p| p.required && !p.done) {
            return Err(End::Timeout);
        }
        log::debug!(
            "{}: joins before its client answered for every resource pack",
            self.shown()
        );
        Ok(())
    }

    /// A pack status in configuration; whether the client has answered for every pack.
    pub(super) fn configuration_pack_answer(
        &mut self,
        id: Uuid,
        action: ResourcePackAction,
    ) -> Result<bool> {
        self.resource_pack_answer(id, action)?;
        // For an older client the multi-version layer answered; its own answer comes in play.
        let done = (1..LOADS_IN_CONFIGURATION).contains(&self.pack_protocol())
            || self.packs.answered(id, action);
        if done {
            self.packs.wait = Wait::Nothing;
        }
        Ok(done)
    }

    /// A pack status in any state: declining a required pack disconnects.
    pub(super) fn resource_pack_answer(&self, id: Uuid, action: ResourcePackAction) -> Result<()> {
        if action == ResourcePackAction::Declined && self.packs.required(id) {
            return Err(kick(Component::translatable(
                "multiplayer.requiredTexturePrompt.disconnect",
                vec![],
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
