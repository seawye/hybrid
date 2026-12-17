//! Scoreboards of plugins (Bukkit's `getNewScoreboard`): a Vanilla scoreboard with the main
//! scoreboard's sync (objectives reach the clients while they are in a display slot, teams
//! always), shown to the players that see it instead of the main one.

use hybrid_game::player::PacketSink;
use hybrid_game::scoreboard::Scoreboard;
use hybrid_plugin_host::api::Result;

use super::{Locked, Owned, owned, require};
use crate::PluginFrame;
use hybrid_command_exec::scoreboard::{Packets, ScoreboardSync};

/// A board of a plugin; its sync's receivers are the players that see it now.
#[derive(Debug)]
pub(super) struct Board {
    pub(super) owner: String,
    scores: Scoreboard,
    pub(super) sync: ScoreboardSync,
}

impl Owned for Board {
    fn owner(&self) -> &str {
        &self.owner
    }
}

impl Board {
    pub(super) fn new(owner: &str) -> Board {
        Board {
            owner: owner.to_owned(),
            scores: Scoreboard::new(),
            sync: ScoreboardSync::default(),
        }
    }

    /// The packets of the changes since the last call.
    fn take_changes(&mut self) -> Packets {
        let events = self.scores.take_events();
        if events.is_empty() {
            return Vec::new();
        }
        self.sync.packets(&self.scores, events)
    }

    fn send_changes(&mut self, global: &dyn PluginFrame) {
        let packets = self.take_changes();
        if !packets.is_empty() && !self.sync.receivers.is_empty() {
            let receivers = &self.sync.receivers;
            global
                .parts()
                .roster
                .players
                .broadcast_all_to(&packets, |p| receivers.contains(&p.0));
        }
    }

    /// Shows the board to a player: all of it.
    fn give(&mut self, sink: &dyn PacketSink, player: u128) {
        for packet in self.sync.entire(&self.scores) {
            sink.send_shared(&packet);
        }
        self.sync.receivers.insert(player);
    }

    /// Takes the board from a player's client.
    fn take(&mut self, sink: &dyn PacketSink, player: u128) {
        if self.sync.receivers.remove(&player) {
            for packet in self.sync.removal(&self.scores) {
                sink.send_shared(&packet);
            }
        }
    }
}

/// Runs `f` on a board of the plugin and sends its viewers what changed (also when `f` fails
/// after a change).
pub(super) fn change<R>(
    state: &mut Locked<'_>,
    global: &dyn PluginFrame,
    owner: &str,
    handle: u64,
    f: impl FnOnce(&mut Scoreboard) -> Result<R>,
) -> Result<R> {
    let board = owned(&mut state.boards, owner, handle)?;
    let result = f(&mut board.scores);
    board.send_changes(global);
    result
}

/// `board_show`: the player's client forgets the scoreboard it sees and gets the other one.
pub(super) fn show(
    state: &mut Locked<'_>,
    global: &dyn PluginFrame,
    owner: &str,
    player: u128,
    handle: u64,
) -> Result<()> {
    let sink = require(global, player)?;
    if handle != 0 {
        owned(&mut state.boards, owner, handle)?;
    }
    let old = state.board_of.get(&player).copied();
    if old == (handle != 0).then_some(handle) {
        return Ok(());
    }
    match old {
        Some(old) => {
            if let Some(board) = state.boards.get_mut(&old) {
                board.take(sink.as_ref(), player);
            }
        }
        None => {
            hybrid_command_exec::scoreboard::take_from(&global.parts(), sink.as_ref(), player);
        }
    }
    if handle == 0 {
        state.board_of.remove(&player);
        hybrid_command_exec::scoreboard::send_all(&global.parts(), sink.as_ref(), player);
    } else if let Some(board) = state.boards.get_mut(&handle) {
        board.give(sink.as_ref(), player);
        state.board_of.insert(player, handle);
    }
    Ok(())
}

/// A joining player that sees a board (after a reconfiguration) gets it; `false` when it sees
/// the main scoreboard.
pub(super) fn send_shown(state: &mut Locked<'_>, sink: &dyn PacketSink, player: u128) -> bool {
    let Some(&handle) = state.board_of.get(&player) else {
        return false;
    };
    match state.boards.get_mut(&handle) {
        Some(board) => {
            board.give(sink, player);
            true
        }
        None => false,
    }
}

/// `board_release`, also of a disabled plugin's boards: its viewers see the main scoreboard
/// again.
pub(super) fn release(
    state: &mut Locked<'_>,
    global: &dyn PluginFrame,
    owner: &str,
    handle: u64,
) -> Result<()> {
    owned(&mut state.boards, owner, handle)?;
    let Some(mut board) = state.boards.remove(&handle) else {
        return Ok(());
    };
    state.board_of.retain(|_, h| *h != handle);
    for player in std::mem::take(&mut board.sync.receivers) {
        if let Some(sink) = super::sink_of(global, player) {
            board.sync.receivers.insert(player);
            board.take(sink.as_ref(), player);
            hybrid_command_exec::scoreboard::send_all(&global.parts(), sink.as_ref(), player);
        }
    }
    Ok(())
}
