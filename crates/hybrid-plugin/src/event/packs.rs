//! Resource packs offered by a `PLAYER_CONFIGURE` handler.

use hybrid_abi::events as ev;
use hybrid_abi::{self as abi, Uuid};

use super::PlayerConfigureEvent;
use crate::error::{Result, check};
use crate::text::Text;

/// A resource pack for a player who joins ([`PlayerConfigureEvent::add_resource_pack`]).
#[derive(Clone, Copy, Debug)]
pub struct ResourcePack<'a> {
    /// The pack's id: `pop_resource_pack` takes it, a pack with the same id replaces it.
    pub id: Uuid,
    /// Where the client downloads it.
    pub url: &'a str,
    /// Its SHA-1 as 40 hexadecimal digits; empty for none.
    pub hash: &'a str,
    /// The text of the prompt; `None` for the client's own.
    pub prompt: Option<&'a Text>,
    /// The player must accept it (declining disconnects).
    pub required: bool,
}

impl PlayerConfigureEvent<'_> {
    /// Offers the player a resource pack: its client loads it before it sees the world, on top
    /// of the server's own and of those offered before.
    pub fn add_resource_pack(&mut self, pack: &ResourcePack<'_>) -> Result<()> {
        let prompt = pack.prompt.map_or(
            abi::Text {
                text: abi::Str::new(""),
                format: abi::text_format::PLAIN,
            },
            Text::raw,
        );
        let out: *const ev::ResourcePacksOut = self.raw().packs_out;
        // SAFETY: the record is lent to the handler: `packs_out` is null or the host's record,
        // valid for the call; its function takes its own state and copies the texts.
        check(unsafe {
            out.as_ref().map_or(abi::status::UNSUPPORTED, |out| {
                (out.add)(
                    out.state,
                    pack.id,
                    abi::Str::new(pack.url),
                    abi::Str::new(pack.hash),
                    prompt,
                    u32::from(pack.required),
                )
            })
        })
    }
}
