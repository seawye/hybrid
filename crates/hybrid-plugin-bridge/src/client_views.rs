//! What only some clients see (`hybrid.client`): the boss bars and scoreboards of plugins,
//! players' own world borders, fake entities and tab list entries. The state lives here, per
//! viewer; the hooks of a join, an arrival in a world (respawn, world change), a leave and the
//! tick send it again when a client lost it. Without any of it, every hook returns after one
//! atomic load, so the server pays nothing while no plugin uses it.
//!
//! Lock order: the state, then the scoreboard's sync and board, then the player list. Nothing
//! here calls a plugin.

mod bars;
mod boards;
mod borders;
pub(crate) mod entity_views;
mod fakes;
mod tab;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use hybrid_abi::client::client_limits;
use hybrid_game::player::PacketSink;
use hybrid_plugin_host::api::{Error, Result};
use hybrid_plugin_host::lockcheck::{CheckedMutex, CheckedMutexGuard};
use hybrid_protocol::SharedPacket;

use crate::PluginFrame;
use crate::player_list::Uuid;

pub use bars::{BarState, check_progress};
pub use borders::OwnBorder;
pub use fakes::{FakeSpec, Place};
pub use tab::TabItem;

/// The client views of the server ([`Global::client_views`]).
#[derive(Debug)]
pub struct ClientViews {
    /// Anything is kept: the hooks look at the state.
    used: AtomicBool,
    /// Fake entities exist: the tick checks which viewers see them.
    fakes: AtomicBool,
    /// Players have their own border: the world's border changes skip them.
    borders: AtomicBool,
    /// The last handle given out (bars and boards).
    handles: AtomicU64,
    state: CheckedMutex<State>,
}

impl Default for ClientViews {
    fn default() -> Self {
        ClientViews {
            used: AtomicBool::new(false),
            fakes: AtomicBool::new(false),
            borders: AtomicBool::new(false),
            handles: AtomicU64::new(0),
            state: CheckedMutex::new("client_views", State::default()),
        }
    }
}

/// Everything kept, by handle and by viewer.
#[derive(Debug, Default)]
pub struct State {
    bars: HashMap<u64, bars::Bar>,
    boards: HashMap<u64, boards::Board>,
    /// The board each viewer sees instead of the main scoreboard.
    board_of: HashMap<u128, u64>,
    borders: HashMap<u128, OwnBorder>,
    fakes: fakes::Fakes,
    tab: tab::Tab,
}

impl State {
    fn is_empty(&self) -> bool {
        self.bars.is_empty()
            && self.boards.is_empty()
            && self.borders.is_empty()
            && self.fakes.is_empty()
            && self.tab.is_empty()
    }

    /// Shows `player` the bars `bars`, the board `board` and its own `border` without telling
    /// its client (the client view hooks' microbenchmark of the server); false for an
    /// unknown bar.
    pub fn show_quietly(
        &mut self,
        player: u128,
        bars: &[u64],
        board: u64,
        border: OwnBorder,
    ) -> bool {
        for bar in bars {
            let Some(bar) = self.bars.get_mut(bar) else {
                return false;
            };
            bar.viewers.insert(player);
        }
        self.board_of.insert(player, board);
        self.borders.insert(player, border);
        true
    }
}

/// The state locked; dropping it publishes what the hooks need to know.
#[allow(
    missing_debug_implementations,
    reason = "a lock guard of the views' state"
)]
pub struct Locked<'a> {
    views: &'a ClientViews,
    state: CheckedMutexGuard<'a, State>,
}

impl std::ops::Deref for Locked<'_> {
    type Target = State;
    fn deref(&self) -> &State {
        &self.state
    }
}

impl std::ops::DerefMut for Locked<'_> {
    fn deref_mut(&mut self) -> &mut State {
        &mut self.state
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        let v = self.views;
        v.used.store(!self.state.is_empty(), Ordering::Release);
        v.fakes
            .store(!self.state.fakes.is_empty(), Ordering::Release);
        v.borders
            .store(!self.state.borders.is_empty(), Ordering::Release);
    }
}

impl ClientViews {
    pub fn lock(&self) -> Locked<'_> {
        Locked {
            views: self,
            state: self
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        }
    }

    /// A new handle (bars and boards), never 0.
    fn next_handle(&self) -> u64 {
        self.handles.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Whether any player has its own border: one atomic load, for the world's border changes
    /// before they look at each player.
    pub fn any_own_border(&self) -> bool {
        self.borders.load(Ordering::Acquire)
    }

    /// Whether `player` has its own border (the world's border changes skip it).
    pub fn has_own_border(&self, player: u128) -> bool {
        self.borders.load(Ordering::Acquire) && self.lock().borders.contains_key(&player)
    }

    fn used(&self) -> bool {
        self.used.load(Ordering::Acquire)
    }
}

/// A random version 4 UUID (boss bars, fake entities).
pub fn new_uuid() -> u128 {
    let hi = u64::from_le_bytes(hybrid_net::rand_bytes());
    let lo = u64::from_le_bytes(hybrid_net::rand_bytes());
    let v = (u128::from(hi) << 64) | u128::from(lo);
    // Version 4 in bits 76..80, variant `10` in bits 62..64.
    let v = (v & !(0xf << 76)) | (0x4 << 76);
    (v & !(0x3 << 62)) | (0x2 << 62)
}

/// Refuses a new handle of a plugin that holds [`client_limits::MAX_HANDLES`] of its kind.
fn check_limit<'a>(owners: impl Iterator<Item = &'a str>, owner: &str) -> Result<()> {
    if owners.filter(|o| *o == owner).count() >= client_limits::MAX_HANDLES as usize {
        return Err(Error::new(
            hybrid_abi::status::LIMIT,
            "the plugin holds too many of these",
        ));
    }
    Ok(())
}

/// The handle of the plugin `owner`: `NOT_FOUND` for an unknown one or one of another plugin.
fn owned<'a, T: Owned>(
    map: &'a mut HashMap<u64, T>,
    owner: &str,
    handle: u64,
) -> Result<&'a mut T> {
    map.get_mut(&handle)
        .filter(|t| t.owner() == owner)
        .ok_or_else(|| Error::not_found("no such handle of the plugin"))
}

/// Something a plugin owns.
trait Owned {
    fn owner(&self) -> &str;
}

/// An online player's connection.
fn sink_of(global: &dyn PluginFrame, player: u128) -> Option<Arc<dyn PacketSink>> {
    global
        .parts()
        .roster
        .players
        .connection(Uuid(player))
        .map(|(sink, _)| sink)
}

/// An online player's connection, `NOT_FOUND` when it is offline.
pub fn require(global: &dyn PluginFrame, player: u128) -> Result<Arc<dyn PacketSink>> {
    sink_of(global, player).ok_or_else(|| Error::not_found("the player is not online"))
}

/// Sends packets to the online players among `viewers`, each encoded once.
pub(crate) fn send_to(
    global: &dyn PluginFrame,
    viewers: &HashSet<u128>,
    packets: &[Arc<SharedPacket>],
) {
    if !viewers.is_empty() {
        global
            .parts()
            .roster
            .players
            .broadcast_all_to(packets, |p| viewers.contains(&p.0));
    }
}

/// The viewers of a call: `NOT_FOUND` when a single named viewer is offline, otherwise the
/// online ones.
pub fn viewers(global: &dyn PluginFrame, named: &[u128]) -> Result<Vec<u128>> {
    if let [one] = named {
        require(global, *one)?;
        return Ok(vec![*one]);
    }
    let online: HashSet<u128> = global
        .parts()
        .roster
        .players
        .uuids()
        .into_iter()
        .map(|u| u.0)
        .collect();
    Ok(named
        .iter()
        .copied()
        .filter(|v| online.contains(v))
        .collect())
}

/// `updateEntireScoreboard` of a joining player: its plugin's board when it sees one (after a
/// reconfiguration), else the main scoreboard.
pub fn send_scoreboard(global: &dyn PluginFrame, sink: &dyn PacketSink, player: u128) {
    let views = &global.plugin().client_views;
    if views.used() && boards::send_shown(&mut views.lock(), sink, player) {
        return;
    }
    hybrid_command_exec::scoreboard::send_all(&global.parts(), sink, player);
}

/// A player joined (also after a reconfiguration), after the level info: its bars, the tab list
/// entries of plugins, its own border; its fake entities spawn again with the next tick.
pub fn joined(global: &dyn PluginFrame, sink: &dyn PacketSink, player: u128) {
    let views = &global.plugin().client_views;
    if !views.used() {
        return;
    }
    let mut state = views.lock();
    bars::joined(&state, sink, player);
    tab::joined(&state.tab, sink, player);
    borders::send(&state, global, sink, player);
    state.fakes.forget_spawned(player);
}

/// A joining player's client and the others' know its tab list entry: who is unlisted.
pub fn listed(global: &dyn PluginFrame, sink: &dyn PacketSink, player: u128) {
    let views = &global.plugin().client_views;
    if views.used() {
        tab::unlisted(&views.lock().tab, global, sink, player);
    }
}

/// A player arrived in a world after a respawn or a world change (the client dropped its
/// entities and got the world's border): its own border again, its fake entities with the next
/// tick.
pub fn arrived(global: &dyn PluginFrame, sink: &dyn PacketSink, player: u128) {
    let views = &global.plugin().client_views;
    if !views.used() {
        return;
    }
    let mut state = views.lock();
    borders::send(&state, global, sink, player);
    state.fakes.forget_spawned(player);
}

/// A player left the player list; `reconfigured`: it comes back after its configuration and
/// keeps what it sees.
pub fn left(global: &dyn PluginFrame, player: u128, reconfigured: bool) {
    if !reconfigured {
        global.plugin().plugins.forget_entity_views(player);
    }
    let views = &global.plugin().client_views;
    if !views.used() {
        return;
    }
    let mut state = views.lock();
    for board in state.boards.values_mut() {
        board.sync.receivers.remove(&player);
    }
    state.fakes.forget_spawned(player);
    if reconfigured {
        return;
    }
    for bar in state.bars.values_mut() {
        bar.viewers.remove(&player);
    }
    state.board_of.remove(&player);
    state.borders.remove(&player);
    state.fakes.forget_viewer(player);
    state.tab.forget_viewer(player);
}

/// The tick (after the worlds): fake entities spawn for viewers that came into their range and
/// go for those that left it.
pub fn tick(global: &dyn PluginFrame) {
    let views = &global.plugin().client_views;
    if !views.fakes.load(Ordering::Acquire) {
        return;
    }
    fakes::tick(&mut views.lock(), global);
}

/// A plugin was disabled: its bars, boards, fake entities, tab entries and entity views go from
/// every viewer.
pub fn plugin_disabled(global: &dyn PluginFrame, plugin: &str) {
    entity_views::plugin_disabled(global, plugin);
    let views = &global.plugin().client_views;
    if !views.used() {
        return;
    }
    let mut state = views.lock();
    let bars: Vec<u64> = state
        .bars
        .iter()
        .filter(|(_, b)| b.owner == plugin)
        .map(|(&h, _)| h)
        .collect();
    for bar in bars {
        bars::release(&mut state, global, plugin, bar).ok();
    }
    let boards: Vec<u64> = state
        .boards
        .iter()
        .filter(|(_, b)| b.owner == plugin)
        .map(|(&h, _)| h)
        .collect();
    for board in boards {
        boards::release(&mut state, global, plugin, board).ok();
    }
    fakes::plugin_disabled(&mut state, global, plugin);
    tab::plugin_disabled(&mut state.tab, global, plugin);
}

impl ClientViews {
    // --- Bars -----------------------------------------------------------------------------

    pub fn bar_create(&self, owner: &str, bar: BarState) -> Result<u64> {
        let mut state = self.lock();
        check_limit(state.bars.values().map(|b| b.owner.as_str()), owner)?;
        let handle = self.next_handle();
        state.bars.insert(handle, bars::Bar::new(owner, bar));
        Ok(handle)
    }

    pub fn bar_set(
        &self,
        global: &dyn PluginFrame,
        owner: &str,
        handle: u64,
        bar: &BarState,
    ) -> Result<()> {
        bars::set(&mut self.lock(), global, owner, handle, bar)
    }

    pub fn bar_show(
        &self,
        global: &dyn PluginFrame,
        owner: &str,
        handle: u64,
        viewers: &[u128],
        shown: bool,
    ) -> Result<()> {
        bars::show(&mut self.lock(), global, owner, handle, viewers, shown)
    }

    pub fn bar_release(&self, global: &dyn PluginFrame, owner: &str, handle: u64) -> Result<()> {
        bars::release(&mut self.lock(), global, owner, handle)
    }

    // --- Boards ---------------------------------------------------------------------------

    pub fn board_create(&self, owner: &str) -> Result<u64> {
        let mut state = self.lock();
        check_limit(state.boards.values().map(|b| b.owner.as_str()), owner)?;
        let handle = self.next_handle();
        state.boards.insert(handle, boards::Board::new(owner));
        Ok(handle)
    }

    /// Runs `f` on a board of the plugin and sends its viewers what changed.
    pub fn with_board<R>(
        &self,
        global: &dyn PluginFrame,
        owner: &str,
        handle: u64,
        f: impl FnOnce(&mut hybrid_game::scoreboard::Scoreboard) -> Result<R>,
    ) -> Result<R> {
        boards::change(&mut self.lock(), global, owner, handle, f)
    }

    pub fn board_show(
        &self,
        global: &dyn PluginFrame,
        owner: &str,
        player: u128,
        handle: u64,
    ) -> Result<()> {
        boards::show(&mut self.lock(), global, owner, player, handle)
    }

    pub fn board_release(&self, global: &dyn PluginFrame, owner: &str, handle: u64) -> Result<()> {
        boards::release(&mut self.lock(), global, owner, handle)
    }

    // --- Borders --------------------------------------------------------------------------

    pub fn set_border(
        &self,
        global: &dyn PluginFrame,
        frame: &std::sync::Arc<dyn crate::PluginFrame>,
        player: u128,
        border: Option<OwnBorder>,
    ) -> Result<()> {
        borders::set(&mut self.lock(), global, frame, player, border)
    }

    // --- Fake entities --------------------------------------------------------------------

    pub fn fake_spawn(
        &self,
        level_seeds: &hybrid_game::seeds::Seeds,
        global: &dyn PluginFrame,
        owner: &str,
        spec: FakeSpec,
    ) -> Result<i32> {
        fakes::spawn(level_seeds, &mut self.lock(), global, owner, spec)
    }

    pub fn fake_move(
        &self,
        global: &dyn PluginFrame,
        owner: &str,
        id: i32,
        to: fakes::Place,
    ) -> Result<()> {
        fakes::move_to(&mut self.lock(), global, owner, id, to)
    }

    pub fn fake_data(
        &self,
        seeds: &hybrid_game::seeds::Seeds,
        global: &dyn PluginFrame,
        owner: &str,
        id: i32,
        nbt: &hybrid_nbt::Compound,
    ) -> Result<()> {
        fakes::merge_data(seeds, &mut self.lock(), global, owner, id, nbt)
    }

    pub fn fake_equipment(
        &self,
        global: &dyn PluginFrame,
        owner: &str,
        id: i32,
        items: Vec<(u8, hybrid_game::item::ItemStack)>,
    ) -> Result<()> {
        fakes::equipment(&mut self.lock(), global, owner, id, items)
    }

    pub fn fake_show(
        &self,
        global: &dyn PluginFrame,
        owner: &str,
        id: i32,
        viewers: &[u128],
        shown: bool,
    ) -> Result<()> {
        fakes::show(&mut self.lock(), global, owner, id, viewers, shown)
    }

    pub fn fake_remove(&self, global: &dyn PluginFrame, owner: &str, id: i32) -> Result<()> {
        fakes::remove(&mut self.lock(), global, owner, id)
    }

    // --- Tab list -------------------------------------------------------------------------

    pub fn tab_entry(
        &self,
        global: &dyn PluginFrame,
        owner: &str,
        item: TabItem,
        viewers: &[u128],
    ) -> Result<()> {
        tab::entry(&mut self.lock().tab, global, owner, item, viewers)
    }

    pub fn tab_remove(
        &self,
        global: &dyn PluginFrame,
        owner: &str,
        uuid: u128,
        viewers: &[u128],
    ) -> Result<()> {
        tab::remove(&mut self.lock().tab, global, owner, uuid, viewers)
    }

    pub fn tab_listed(
        &self,
        global: &dyn PluginFrame,
        viewer: u128,
        player: u128,
        listed: bool,
    ) -> Result<()> {
        tab::listed(&mut self.lock().tab, global, viewer, player, listed)
    }
}
