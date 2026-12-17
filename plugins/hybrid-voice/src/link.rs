//! What the voice thread needs of the server, through the plugin API: a player's place, plugin
//! messages and chat lines to it, and the voice events for other plugins.
//!
//! Servers whose sessions are replayed run this plugin, so it only reads and sends what only
//! clients see: no call here may count as a plugin intervention
//! (`hybrid-plugin-host` `api::effects`, checked by its test
//! `the_voice_plugin_changes_nothing_a_replay_compares`). Keep that test's list in step with the
//! calls of this crate.

use hybrid_plugin::abi::events::event;
use hybrid_plugin::abi::players::position_flag;
use hybrid_plugin::{Player, Text, Uuid, raw};

use crate::voice::{VoiceBody, VoiceHooks, VoiceLink};

/// The voice events for other plugins (`VOICE_CONNECTED`, `VOICE_DISCONNECTED`, `VOICE_SPEAK`),
/// fired on the voice thread; one mask check in the host each while no plugin listens.
#[derive(Debug)]
pub(crate) struct Hooks;

fn fire(kind: u32, player: u128, whispering: bool) -> bool {
    raw::events::fire_voice(kind, Uuid::from_u128(player), whispering).unwrap_or(false)
}

impl VoiceHooks for Hooks {
    fn connected(&self, player: u128) {
        fire(event::VOICE_CONNECTED, player, false);
    }

    fn disconnected(&self, player: u128) {
        fire(event::VOICE_DISCONNECTED, player, false);
    }

    fn speak(&self, player: u128, whispering: bool) -> bool {
        !fire(event::VOICE_SPEAK, player, whispering)
    }
}

/// A player as the voice thread sees it.
#[derive(Debug)]
pub(crate) struct Link(pub(crate) Player);

/// The world of a position as one number (players of other worlds never hear each other).
fn world_key(index: u32, generation: u32) -> u64 {
    u64::from(index) | (u64::from(generation) << 32)
}

impl VoiceLink for Link {
    fn body(&self) -> Option<VoiceBody> {
        let p = self.0.position().ok()?;
        Some(VoiceBody {
            world: world_key(p.world.index, p.world.generation),
            pos: [p.eye.x, p.eye.y, p.eye.z],
            spectator: p.flags & position_flag::SPECTATOR != 0,
        })
    }

    fn send(&self, channel: &'static str, data: Vec<u8>) {
        let _ = self.0.plugin_message(channel, &data);
    }

    fn message(&self, text: &str) {
        let _ = self.0.send(Text::plain(text));
    }
}
