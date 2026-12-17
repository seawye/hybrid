//! The voice chat plugin: proximity voice chat for players with the Simple Voice Chat mod (2.6
//! versions), reimplemented. The server never decodes audio: one thread owns the UDP socket and
//! relays each player's voice to the players who hear it ([`voice`]).
//!
//! The plugin only reads the server (the players' positions, `hybrid.toml` rules) and sends
//! what only clients see (plugin messages, chat lines), so it changes nothing a session replay
//! compares ([`link`]). Without players that have the mod it handles only joins and leaves.

mod link;
mod settings;
mod status;
mod voice;

use std::sync::{Mutex, MutexGuard, PoisonError};

use hybrid_plugin::prelude::*;
use hybrid_plugin::{Concurrent, ConcurrentPlugin};

use crate::voice::{Voice, wire};

/// Where the voice chat stands.
#[derive(Debug)]
pub(crate) enum State {
    /// Not started (before `enable`, after `disable`).
    Stopped,
    Running(Voice),
    /// Configured but not running: why.
    Off(String),
}

struct VoicePlugin {
    /// The configuration, resolved in `load`; kept for every `enable` (a sleeping server
    /// disables and enables its plugins).
    start: Mutex<Option<settings::Resolved>>,
    state: Mutex<State>,
}

impl VoicePlugin {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn running(&self, f: impl FnOnce(&Voice)) {
        if let State::Running(voice) = &*self.state() {
            f(voice);
        }
    }

    fn join(&self, player: Uuid, name: String) {
        self.running(|voice| {
            voice.join(
                player.to_u128(),
                name,
                std::sync::Arc::new(link::Link(Player::new(player))),
            );
        });
    }

    fn start(&self) {
        let resolved = self
            .start
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let state = match resolved {
            None => return,
            Some(Err(why)) => {
                hybrid_plugin::warn!("{why}");
                State::Off(why)
            }
            Some(Ok(start)) => {
                let bind = start.settings.bind;
                match Voice::start(start.settings, std::sync::Arc::new(link::Hooks)) {
                    Ok(voice) => {
                        hybrid_plugin::info!(
                            "Voice chat (Simple Voice Chat 2.6 clients) on UDP {}:{}",
                            bind.ip(),
                            voice.port()
                        );
                        if start.tunnel_without_host {
                            hybrid_plugin::warn!(
                                "The tunnel carries only the game connection, not the voice \
                                 (UDP). Players who join through the tunnel need UDP port {} of \
                                 this machine reachable and host set to its public address",
                                voice.port()
                            );
                        }
                        State::Running(voice)
                    }
                    Err(e) => {
                        let why = format!("cannot bind UDP {bind} (port {}): {e}", start.port);
                        hybrid_plugin::warn!("{why}");
                        State::Off(why)
                    }
                }
            }
        };
        *self.state() = state;
        // Players already online (a reload of the plugin) are voice players too.
        for p in Player::positions().unwrap_or_default() {
            if let Ok(name) = Player::new(p.player).name() {
                self.join(p.player, name);
            }
        }
    }
}

/// Shows the voice chat's status to the sender.
fn show_status(this: &VoicePlugin, inv: &hybrid_plugin::Invocation<'_>) -> Result<i32> {
    let lines = status::lines(&this.state());
    for line in &lines {
        inv.reply(&Text::mini(line))?;
    }
    Ok(i32::try_from(lines.len()).unwrap_or(i32::MAX))
}

impl ConcurrentPlugin for VoicePlugin {
    fn load(load: &mut Load<Self, Concurrent>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let server_dir = hybrid_plugin::data_dir()
            .ok()
            .and_then(|d| d.parent()?.parent().map(std::path::Path::to_path_buf));
        let start = settings::resolve(config, server_dir.as_deref());
        for channel in wire::channel::SERVERBOUND {
            load.channel(channel)?;
        }
        load.on::<event::PlayerJoin>().handle(|this, _ctx, e| {
            this.join(e.player(), e.name().to_owned());
            Ok(())
        })?;
        load.on::<event::PlayerLeave>().handle(|this, _ctx, e| {
            let player = e.player().to_u128();
            this.running(|voice| voice.leave(player));
            Ok(())
        })?;
        load.on::<event::PlayerPluginMessage>()
            .handle(|this, _ctx, e| {
                let (player, channel, data) = (e.player().to_u128(), e.channel(), e.data());
                if Voice::is_channel(channel) {
                    this.running(|voice| voice.message(player, channel, data));
                }
                Ok(())
            })?;
        load.command(
            Command::literal("voice")
                .requires_level(3)
                .executes(|this, _ctx, inv| show_status(this, inv))
                .then(
                    Command::literal("status")
                        .requires_level(3)
                        .executes(|this, _ctx, inv| show_status(this, inv)),
                ),
        )?;
        Ok(VoicePlugin {
            start: Mutex::new(Some(start)),
            state: Mutex::new(State::Stopped),
        })
    }

    fn enable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        self.start();
        Ok(())
    }

    fn disable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        // Dropping the voice chat stops its thread.
        let state = std::mem::replace(&mut *self.state(), State::Stopped);
        drop(state);
        Ok(())
    }
}

hybrid_plugin::export_plugin!(concurrent VoicePlugin);
