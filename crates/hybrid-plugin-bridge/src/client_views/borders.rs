//! A player's own world border (Paper's `Player.setWorldBorder`): it only shows; the server
//! keeps the world's border for damage and movement. Kept over world changes, respawns and
//! reconfigurations; a moving border goes on from where it is.

use hybrid_game::player::PacketSink;
use hybrid_plugin_host::api::Result;
use hybrid_protocol::packets::play::clientbound::InitializeBorder;

use super::{Locked, State, require};
use crate::PluginFrame;

/// A player's own border as a plugin set it.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnBorder {
    pub center_x: f64,
    pub center_z: f64,
    pub diameter: f64,
    pub target: f64,
    pub lerp_ticks: i64,
    pub warning_blocks: i32,
    /// In seconds.
    pub warning_time: i32,
    /// `max-world-size`.
    pub max_size: i32,
    /// The game time it was set at.
    pub set_at: i64,
}

impl OwnBorder {
    /// The border as it stands at `now`: the diameter it reached and the ticks it has to go.
    fn packet(&self, now: i64) -> InitializeBorder {
        let gone = now
            .saturating_sub(self.set_at)
            .clamp(0, self.lerp_ticks.max(0));
        let left = self.lerp_ticks.max(0) - gone;
        #[allow(clippy::cast_precision_loss, reason = "tick counts of a border move")]
        let size = if self.lerp_ticks > 0 && left > 0 {
            self.diameter + (self.target - self.diameter) * gone as f64 / self.lerp_ticks as f64
        } else {
            self.target
        };
        InitializeBorder {
            center_x: self.center_x,
            center_z: self.center_z,
            old_size: size,
            new_size: self.target,
            lerp_time: left,
            absolute_max_size: self.max_size,
            warning_blocks: self.warning_blocks,
            warning_time: self.warning_time.saturating_mul(20),
        }
    }
}

/// `set_border`; null: the world's border again (sent from the player's world).
pub(super) fn set(
    state: &mut Locked<'_>,
    global: &dyn PluginFrame,
    frame: &std::sync::Arc<dyn crate::PluginFrame>,
    player: u128,
    border: Option<OwnBorder>,
) -> Result<()> {
    let sink = require(global, player)?;
    match border {
        Some(border) => {
            sink.send(&border.packet(global.parts().world.level.game_time()));
            state.borders.insert(player, border);
        }
        None => {
            if state.borders.remove(&player).is_some() {
                world_border_again(global, frame, player);
            }
        }
    }
    Ok(())
}

/// The player's own border to its client (after the world's border of a join or arrival).
pub(super) fn send(state: &State, global: &dyn PluginFrame, sink: &dyn PacketSink, player: u128) {
    if let Some(border) = state.borders.get(&player) {
        sink.send(&border.packet(global.parts().world.level.game_time()));
    }
}

/// The border of the player's world to its client, from the world between its ticks.
fn world_border_again(
    global: &dyn PluginFrame,
    frame: &std::sync::Arc<dyn crate::PluginFrame>,
    player: u128,
) {
    let Some((world, _)) = global
        .parts()
        .roster
        .players
        .presence(crate::player_list::Uuid(player))
    else {
        return;
    };
    let global_arc = global.plugin_arc();
    frame.run_in_world(world, move |w| {
        if global_arc.plugin().client_views.has_own_border(player) {
            return;
        }
        if let Some(sink) = super::sink_of(&*global_arc, player) {
            sink.send(&hybrid_game::level::initialize_packet(&w.level().border));
        }
    });
}
