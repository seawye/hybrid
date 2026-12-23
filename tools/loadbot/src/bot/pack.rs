//! Server resource packs: the bot loads none, but answers each like a client.
//!
//! The pack's URL may name the answers, so a test plugin decides what the client reports:
//! `?answer=accepted,failed_download` instead of accepted, downloaded and loaded, `?answer=none`
//! for a player who has not decided yet, `?answer=quit` for one who leaves instead;
//! `&later=downloaded,successfully_loaded` follows once the bot is in the world.

use hybrid_protocol::packets::common::ResourcePackAction as Status;
use hybrid_protocol::packets::{configuration, play};
use hybrid_protocol::text::Component;
use hybrid_protocol::types::Uuid;

use super::{BotResult, Conn};

/// A `resource_pack_push` or `resource_pack_pop` of either state.
#[derive(Debug)]
pub(super) enum Pack {
    Push {
        id: Uuid,
        url: String,
        hash: String,
        required: bool,
        /// Its plain text.
        prompt: Option<String>,
    },
    Pop(Option<Uuid>),
}

/// Both states have these packets with the same fields.
macro_rules! from_state {
    ($($state:ident),*) => {$(
        impl From<$state::clientbound::ResourcePackPush> for Pack {
            fn from(p: $state::clientbound::ResourcePackPush) -> Self {
                Self::Push { id: p.id, url: p.url, hash: p.hash, required: p.required, prompt: p.prompt.map(|c| c.plain()) }
            }
        }
        impl From<$state::clientbound::ResourcePackPop> for Pack {
            fn from(p: $state::clientbound::ResourcePackPop) -> Self {
                Self::Pop(p.id)
            }
        }
    )*};
}
from_state!(configuration, play);

/// The statuses parameter `key` of `url` lists; `None` without it.
fn listed(url: &str, key: &str) -> Option<Vec<Status>> {
    let (_, query) = url.split_once('?')?;
    let list = query
        .split('&')
        .find_map(|p| p.strip_prefix(key)?.strip_prefix('='))?;
    Some(list.split(',').filter_map(status).collect())
}

fn status(name: &str) -> Option<Status> {
    Some(match name {
        "successfully_loaded" => Status::SuccessfullyLoaded,
        "declined" => Status::Declined,
        "failed_download" => Status::FailedDownload,
        "accepted" => Status::Accepted,
        "downloaded" => Status::Downloaded,
        "invalid_url" => Status::InvalidUrl,
        "failed_reload" => Status::FailedReload,
        "discarded" => Status::Discarded,
        _ => return None,
    })
}

impl Conn {
    /// Notes the packet for `--log-chat` (kind `pack`) and answers it; `playing`: in the play
    /// state.
    pub(super) fn pack(&mut self, bot: Option<&str>, pack: Pack, playing: bool) -> BotResult<()> {
        if let Some(bot) = bot {
            let text = match &pack {
                Pack::Push {
                    url,
                    hash,
                    required,
                    prompt,
                    ..
                } => format!(
                    "push {url} hash={hash} required={required} prompt={}",
                    prompt.as_deref().unwrap_or("none")
                ),
                Pack::Pop(Some(id)) => format!("pop {id}"),
                Pack::Pop(None) => "pop all".to_owned(),
            };
            let state = if playing { "play" } else { "configuration" };
            let json = Component::text(format!("{state} {text}")).to_json_string();
            crate::control::log_text(bot, "pack", &json, None);
        }
        let Pack::Push { id, url, .. } = pack else {
            return Ok(());
        };
        if url.contains("answer=quit") {
            return Err("left instead of loading a resource pack".into());
        }
        let answers = listed(&url, "answer").unwrap_or_else(|| {
            vec![
                Status::Accepted,
                Status::Downloaded,
                Status::SuccessfullyLoaded,
            ]
        });
        for action in answers {
            self.pack_status(id, action, playing)?;
        }
        for action in listed(&url, "later").unwrap_or_default() {
            if playing {
                self.pack_status(id, action, true)?;
            } else {
                self.later.push((id, action));
            }
        }
        Ok(())
    }

    /// Sends the answers kept for the play state.
    pub(super) fn later_packs(&mut self) -> BotResult<()> {
        for (id, action) in std::mem::take(&mut self.later) {
            self.pack_status(id, action, true)?;
        }
        Ok(())
    }

    fn pack_status(&mut self, id: Uuid, action: Status, playing: bool) -> BotResult<()> {
        if playing {
            self.queue(&play::serverbound::ResourcePack { id, action })
        } else {
            self.queue(&configuration::serverbound::ResourcePack { id, action })
        }
    }
}
