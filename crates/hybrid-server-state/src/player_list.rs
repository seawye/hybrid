//! The list of online players.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hybrid_game::player::{ChatInbox, ChatMessage, InfoEntry, PacketSink};
use hybrid_protocol::chat::ChatTypeBound;
use hybrid_protocol::packets::play::clientbound::{
    GameEvent, PlayerInfoUpdate, SetTime, SystemChat,
};

pub use hybrid_game::survival::PlayerTime;
use hybrid_protocol::text::Component;
use hybrid_protocol::{Packet, SharedPacket};

use crate::WorldId;

/// A player UUID.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Uuid(pub u128);

impl fmt::Display for Uuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = self.0;
        write!(
            f,
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            v >> 96,
            (v >> 80) & 0xffff,
            (v >> 64) & 0xffff,
            (v >> 48) & 0xffff,
            v & 0xffff_ffff_ffff
        )
    }
}

/// One online player.
#[derive(Clone)]
pub struct PlayerEntry {
    /// The player's UUID.
    pub uuid: Uuid,
    /// The player's name.
    pub name: String,
    /// The world the player is in.
    pub world: WorldId,
    /// The tab list entry (profile with skin, game mode, latency).
    pub info: InfoEntry,
    /// The player's connection, for messages to all players.
    pub sink: Arc<dyn PacketSink>,
    /// The receiver side of the player's chat.
    pub inbox: Arc<Mutex<ChatInbox>>,
    /// The remote IP address (`getIpAddress`), for IP bans.
    pub ip: String,
    /// The remote port (behind a forwarding proxy: of the proxy's connection, as on Paper).
    pub port: u16,
    /// The client allows being listed in the server list sample (`allowsListing`).
    pub allows_listing: bool,
    /// Protocol, brand and packet counts of a network connection (`/hybrid debug`).
    pub details: Option<Arc<hybrid_net::ClientDetails>>,
    /// A Bedrock player (a remote virtual connection of the Bedrock frontend).
    pub bedrock: bool,
    /// `requestedDebugSubscriptions`: bit `n` = `debug_subscription` registry id `n`.
    pub debug_subscriptions: u32,
    /// Where the player is, as its world publishes it for the others.
    pub presence: Arc<hybrid_game::presence::Presence>,
    /// A plugin's own time of the player (Bukkit's `setPlayerTime`).
    pub own_time: Option<PlayerTime>,
    /// A plugin's own weather of the player (Bukkit's `setPlayerWeather`): downfall or clear.
    pub own_weather: Option<bool>,
    /// The players plugins hide from this one (`hidePlayer`): off its tab list.
    pub hidden: Vec<u128>,
    /// The name a plugin gave the player for chat messages (Bukkit's display name).
    pub chat_name: Option<Component>,
}

/// A player's connection with its chat inbox.
pub type Receiver = (Arc<dyn PacketSink>, Arc<Mutex<ChatInbox>>);

/// A chat message to one player: `disguised_chat` when `sender_listed` is false (the sender
/// is hidden from its tab list, see [`ChatInbox::send`]); a player with too many
/// unacknowledged messages is kicked.
fn deliver_chat(
    sink: &Arc<dyn PacketSink>,
    inbox: &Mutex<ChatInbox>,
    sender_listed: bool,
    message: &ChatMessage,
    chat_type: &ChatTypeBound,
    max_pending: usize,
) {
    let sent = lock_inbox(inbox).send(
        message,
        chat_type,
        sink.as_ref(),
        max_pending,
        sender_listed,
    );
    if !sent {
        sink.kick(Component::translatable(
            "multiplayer.disconnect.too_many_pending_chats",
            vec![],
        ));
    }
}

fn lock_inbox(inbox: &Mutex<ChatInbox>) -> MutexGuard<'_, ChatInbox> {
    inbox.lock().unwrap_or_else(PoisonError::into_inner)
}

impl fmt::Debug for PlayerEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlayerEntry")
            .field("uuid", &self.uuid)
            .field("name", &self.name)
            .field("world", &self.world)
            .finish_non_exhaustive()
    }
}

impl PlayerEntry {
    /// `ServerPlayer.sendChatMessage` to this player (see [`PlayerList::send_chat`]).
    pub fn send_chat(&self, message: &ChatMessage, chat_type: &ChatTypeBound, max_pending: usize) {
        let listed = PlayerList::lists(self, message.sender);
        deliver_chat(
            &self.sink,
            &self.inbox,
            listed,
            message,
            chat_type,
            max_pending,
        );
    }
}

/// Online players in join order (Vanilla's order). Cold data behind a mutex: changed on join,
/// quit and world change, read for the server list, the tab list and messages to everyone.
#[derive(Debug)]
pub struct PlayerList {
    max_players: std::sync::atomic::AtomicUsize,
    players: Mutex<Vec<PlayerEntry>>,
    /// Some player may have requested debug subscriptions (cleared by
    /// [`PlayerList::debug_subscribers`] when none has).
    debug_requested: std::sync::atomic::AtomicBool,
    /// Some player may have its own time or weather: the time and weather packets look at
    /// the players one by one.
    own_views: std::sync::atomic::AtomicBool,
}

impl PlayerList {
    /// An empty list for at most `max_players` players.
    pub fn new(max_players: usize) -> PlayerList {
        PlayerList {
            max_players: std::sync::atomic::AtomicUsize::new(max_players),
            players: Mutex::new(Vec::new()),
            debug_requested: std::sync::atomic::AtomicBool::new(false),
            own_views: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Whether `viewer` sees the player `other` in its tab list: not hidden by a plugin.
    fn lists(viewer: &PlayerEntry, other: u128) -> bool {
        viewer.uuid.0 == other || !viewer.hidden.contains(&other)
    }

    /// The tab list entries `viewer` sees, with current latencies.
    pub fn info_entries_for(&self, viewer: Uuid) -> Vec<InfoEntry> {
        let players = self.lock();
        let Some(me) = players.iter().find(|p| p.uuid == viewer) else {
            return Vec::new();
        };
        players
            .iter()
            .filter(|p| Self::lists(me, p.uuid.0))
            .map(|p| InfoEntry {
                latency: p.sink.latency_ms(),
                ..p.info.clone()
            })
            .collect()
    }

    fn has_own_views(&self) -> bool {
        self.own_views.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// A player's own time and weather.
    pub fn own_view(&self, uuid: Uuid) -> Option<(Option<PlayerTime>, Option<bool>)> {
        self.lock()
            .iter()
            .find(|p| p.uuid == uuid)
            .map(|p| (p.own_time, p.own_weather))
    }

    /// Sets a player's own time; returns its connection and world when it changed.
    pub fn set_own_time(
        &self,
        uuid: Uuid,
        time: Option<PlayerTime>,
    ) -> Option<(Arc<dyn PacketSink>, WorldId)> {
        let mut players = self.lock();
        let p = players.iter_mut().find(|p| p.uuid == uuid)?;
        if p.own_time == time {
            return None;
        }
        p.own_time = time;
        self.own_views
            .store(true, std::sync::atomic::Ordering::Relaxed);
        Some((Arc::clone(&p.sink), p.world))
    }

    /// Sets a player's own weather; returns its connection and world when it changed.
    pub fn set_own_weather(
        &self,
        uuid: Uuid,
        weather: Option<bool>,
    ) -> Option<(Arc<dyn PacketSink>, WorldId)> {
        let mut players = self.lock();
        let p = players.iter_mut().find(|p| p.uuid == uuid)?;
        if p.own_weather == weather {
            return None;
        }
        p.own_weather = weather;
        self.own_views
            .store(true, std::sync::atomic::Ordering::Relaxed);
        Some((Arc::clone(&p.sink), p.world))
    }

    /// The players with their own weather, while any may have one.
    pub fn own_weather_players(&self) -> Option<Vec<Uuid>> {
        if !self.has_own_views() {
            return None;
        }
        Some(
            self.lock()
                .iter()
                .filter(|p| p.own_weather.is_some())
                .map(|p| p.uuid)
                .collect(),
        )
    }

    /// Sends a clock packet to every player; players with their own time get it with their
    /// time on their world's default clock (`clock_of`).
    pub fn broadcast_time(&self, packet: &SetTime, clock_of: impl Fn(WorldId) -> Option<usize>) {
        if !self.has_own_views() {
            self.broadcast(packet, None);
            return;
        }
        let shared = SharedPacket::of(packet);
        let sinks: Vec<_> = self
            .lock()
            .iter()
            .map(|p| (Arc::clone(&p.sink), p.own_time.map(|t| (t, p.world))))
            .collect();
        for (sink, own) in sinks {
            match own {
                None => {
                    sink.send_shared(&shared);
                }
                Some((t, world)) => {
                    sink.send(&t.apply(packet, clock_of(world)));
                }
            }
        }
    }

    /// Sends a weather game event to every player without its own weather.
    pub fn broadcast_weather(&self, event: &GameEvent) {
        if !self.has_own_views() {
            self.broadcast(event, None);
            return;
        }
        let shared = SharedPacket::of(event);
        let sinks: Vec<_> = self
            .lock()
            .iter()
            .filter(|p| p.own_weather.is_none())
            .map(|p| Arc::clone(&p.sink))
            .collect();
        for sink in sinks {
            sink.send_shared(&shared);
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<PlayerEntry>> {
        self.players.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The configured maximum.
    pub fn max_players(&self) -> usize {
        self.max_players.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Changes the maximum (`Server.setMaxPlayers`); the server list follows with the tick.
    pub fn set_max_players(&self, max: usize) {
        self.max_players
            .store(max, std::sync::atomic::Ordering::Relaxed);
    }

    /// Number of online players.
    pub fn count(&self) -> usize {
        self.lock().len()
    }

    /// Whether a player with this UUID is online.
    pub fn contains(&self, uuid: Uuid) -> bool {
        self.lock().iter().any(|p| p.uuid == uuid)
    }

    /// Adds a player. Returns `false` if a player with that UUID is already online.
    pub fn add(&self, entry: PlayerEntry) -> bool {
        let mut players = self.lock();
        if players.iter().any(|p| p.uuid == entry.uuid) {
            return false;
        }
        players.push(entry);
        true
    }

    /// Removes a player.
    pub fn remove(&self, uuid: Uuid) -> Option<PlayerEntry> {
        let mut players = self.lock();
        let index = players.iter().position(|p| p.uuid == uuid)?;
        Some(players.remove(index))
    }

    /// The world of an online player with its published presence.
    pub fn presence(&self, uuid: Uuid) -> Option<(WorldId, Arc<hybrid_game::presence::Presence>)> {
        self.lock()
            .iter()
            .find(|p| p.uuid == uuid)
            .map(|p| (p.world, Arc::clone(&p.presence)))
    }

    /// Every online player with its world and published presence.
    pub fn presences(&self) -> Vec<(Uuid, WorldId, Arc<hybrid_game::presence::Presence>)> {
        self.lock()
            .iter()
            .map(|p| (p.uuid, p.world, Arc::clone(&p.presence)))
            .collect()
    }

    /// `f` on an online player's entry, under the list's lock (`f` must not call back into the
    /// list); `None` when the player is not online.
    pub fn with<R>(&self, uuid: Uuid, f: impl FnOnce(&PlayerEntry) -> R) -> Option<R> {
        self.lock().iter().find(|p| p.uuid == uuid).map(f)
    }

    /// The UUIDs of the online players.
    pub fn uuids(&self) -> Vec<Uuid> {
        self.lock().iter().map(|p| p.uuid).collect()
    }

    /// Online players hidden by default, before viewer-specific overrides.
    pub fn hidden_by_default(&self) -> Vec<Uuid> {
        self.lock()
            .iter()
            .filter(|p| p.presence.hidden_by_default())
            .map(|p| p.uuid)
            .collect()
    }

    /// The world an online player is in.
    pub fn world_of(&self, uuid: Uuid) -> Option<WorldId> {
        self.lock().iter().find(|p| p.uuid == uuid).map(|p| p.world)
    }

    /// `requestDebugSubscriptions`: the subscriptions a player asked for (bit mask).
    pub fn set_debug_subscriptions(&self, uuid: Uuid, mask: u32) {
        if let Some(player) = self.lock().iter_mut().find(|p| p.uuid == uuid) {
            player.debug_subscriptions = mask;
        }
        if mask != 0 {
            self.debug_requested
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// The UUIDs and connections of the players that requested debug subscription `id`
    /// (without the permission check). Cheap while nobody requested any.
    pub fn debug_subscribers(&self, id: i32) -> Vec<(Uuid, Arc<dyn PacketSink>)> {
        use std::sync::atomic::Ordering;
        if !self.debug_requested.load(Ordering::Relaxed) {
            return Vec::new();
        }
        let players = self.lock();
        if players.iter().all(|p| p.debug_subscriptions == 0) {
            self.debug_requested.store(false, Ordering::Relaxed);
            return Vec::new();
        }
        let bit = u32::try_from(id)
            .ok()
            .and_then(|i| 1u32.checked_shl(i))
            .unwrap_or(0);
        players
            .iter()
            .filter(|p| p.debug_subscriptions & bit != 0)
            .map(|p| (p.uuid, Arc::clone(&p.sink)))
            .collect()
    }

    /// Records that a player moved to another world.
    pub fn set_world(&self, uuid: Uuid, world: WorldId) {
        if let Some(player) = self.lock().iter_mut().find(|p| p.uuid == uuid) {
            player.world = world;
        }
    }

    /// The name a plugin gave an online player for chat messages.
    pub fn chat_name(&self, uuid: Uuid) -> Option<Component> {
        self.lock()
            .iter()
            .find(|p| p.uuid == uuid)
            .and_then(|p| p.chat_name.clone())
    }

    /// Sets (or with `None` clears) the name an online player shows in chat messages;
    /// `false` when the player is not online.
    pub fn set_chat_name(&self, uuid: Uuid, name: Option<Component>) -> bool {
        match self.lock().iter_mut().find(|p| p.uuid == uuid) {
            Some(player) => {
                player.chat_name = name;
                true
            }
            None => false,
        }
    }

    /// Updates a player's tab list entry.
    pub fn update_info(&self, uuid: Uuid, update: impl FnOnce(&mut InfoEntry)) {
        if let Some(player) = self.lock().iter_mut().find(|p| p.uuid == uuid) {
            update(&mut player.info);
        }
    }

    /// New client options of a player: its skin parts in the tab list and whether it may be
    /// shown in the server list sample ("Allow server listings").
    pub fn set_client_options(&self, uuid: Uuid, model_customisation: u8, allows_listing: bool) {
        if let Some(player) = self.lock().iter_mut().find(|p| p.uuid == uuid) {
            player.info.model_customisation = model_customisation;
            player.allows_listing = allows_listing;
        }
    }

    /// A copy of the list.
    pub fn snapshot(&self) -> Vec<PlayerEntry> {
        self.lock().clone()
    }

    /// A copy of the first entry whose name equals `name` ignoring ASCII case.
    pub fn named(&self, name: &str) -> Option<PlayerEntry> {
        self.lock()
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
            .cloned()
    }

    /// The tab list entries of all players, with current latencies.
    pub fn info_entries(&self) -> Vec<InfoEntry> {
        self.lock()
            .iter()
            .map(|p| InfoEntry {
                latency: p.sink.latency_ms(),
                ..p.info.clone()
            })
            .collect()
    }

    /// The connection and chat inbox of an online player.
    pub fn connection(&self, uuid: Uuid) -> Option<Receiver> {
        self.lock()
            .iter()
            .find(|p| p.uuid == uuid)
            .map(|p| (Arc::clone(&p.sink), Arc::clone(&p.inbox)))
    }

    /// `broadcastSystemMessage`: a system message to every player that accepts it, encoded
    /// once.
    pub fn broadcast_system(&self, content: Component, overlay: bool, except: Option<Uuid>) {
        let shared = SharedPacket::of(&SystemChat { content, overlay });
        for (sink, inbox) in self.receivers(except) {
            if lock_inbox(&inbox).accepts_system(overlay) {
                sink.send_shared(&shared);
            }
        }
    }

    /// A system message to the players whose name passes `to` (`broadcastSystemToTeam`,
    /// `broadcastSystemToAllExceptTeam`), encoded once.
    pub fn broadcast_system_to(&self, content: Component, to: impl Fn(&str) -> bool) {
        let shared = SharedPacket::of(&SystemChat {
            content,
            overlay: false,
        });
        let receivers: Vec<Receiver> = self
            .lock()
            .iter()
            .filter(|p| to(&p.name))
            .map(|p| (Arc::clone(&p.sink), Arc::clone(&p.inbox)))
            .collect();
        for (sink, inbox) in receivers {
            if lock_inbox(&inbox).accepts_system(false) {
                sink.send_shared(&shared);
            }
        }
    }

    /// `broadcastChatMessage`: a chat message to every player that accepts chat. Players
    /// with too many unacknowledged messages are kicked.
    pub fn broadcast_chat(
        &self,
        message: &ChatMessage,
        chat_type: &ChatTypeBound,
        max_pending: usize,
    ) {
        let receivers: Vec<(Receiver, bool)> = self
            .lock()
            .iter()
            .map(|p| {
                let listed = Self::lists(p, message.sender);
                ((Arc::clone(&p.sink), Arc::clone(&p.inbox)), listed)
            })
            .collect();
        for ((sink, inbox), listed) in receivers {
            deliver_chat(&sink, &inbox, listed, message, chat_type, max_pending);
        }
    }

    /// A system message to one online player that accepts chat; `false` when it is not
    /// online.
    pub fn send_system(&self, viewer: Uuid, content: Component) -> bool {
        let Some((sink, inbox)) = self.connection(viewer) else {
            return false;
        };
        if lock_inbox(&inbox).accepts_system(false) {
            sink.send_shared(&SharedPacket::of(&SystemChat {
                content,
                overlay: false,
            }));
        }
        true
    }

    /// `ServerPlayer.sendChatMessage` to one online player; `false` when it is not online.
    pub fn send_chat(
        &self,
        viewer: Uuid,
        message: &ChatMessage,
        chat_type: &ChatTypeBound,
        max_pending: usize,
    ) -> bool {
        let receiver = self.lock().iter().find(|p| p.uuid == viewer).map(|p| {
            let listed = Self::lists(p, message.sender);
            (Arc::clone(&p.sink), Arc::clone(&p.inbox), listed)
        });
        let Some((sink, inbox, listed)) = receiver else {
            return false;
        };
        deliver_chat(&sink, &inbox, listed, message, chat_type, max_pending);
        true
    }

    /// Connections and inboxes of all players, copied so no lock is held while sending.
    /// The connections of the players of `world` whose position, as their world published it
    /// at the end of its last tick, is within `range` blocks of `pos`; `except` gets nothing.
    pub fn near(
        &self,
        world: WorldId,
        pos: hybrid_base::Vec3,
        range: f64,
        except: Option<Uuid>,
    ) -> Vec<Arc<dyn PacketSink>> {
        let range2 = range * range;
        self.lock()
            .iter()
            .filter(|p| p.world == world && Some(p.uuid) != except)
            .filter(|p| {
                p.presence.latest_pos().is_some_and(|l| {
                    let (dx, dy, dz) = (l.x - pos.x, l.y - pos.y, l.z - pos.z);
                    dx * dx + dy * dy + dz * dz < range2
                })
            })
            .map(|p| Arc::clone(&p.sink))
            .collect()
    }

    /// The connections of the players `hits` (sorted) that are in `world`, in the order of
    /// [`PlayerList::near`]: for callers that found them in range themselves.
    pub fn sinks_of(&self, world: WorldId, hits: &[u128]) -> Vec<Arc<dyn PacketSink>> {
        self.lock()
            .iter()
            .filter(|p| p.world == world && hits.binary_search(&p.uuid.0).is_ok())
            .map(|p| Arc::clone(&p.sink))
            .collect()
    }

    /// Wake writers after commands and between-tick callbacks, outside the roster lock.
    pub fn flush(&self) {
        for (sink, _) in self.receivers(None) {
            sink.flush();
        }
    }

    fn receivers(&self, except: Option<Uuid>) -> Vec<Receiver> {
        self.lock()
            .iter()
            .filter(|p| Some(p.uuid) != except)
            .map(|p| (Arc::clone(&p.sink), Arc::clone(&p.inbox)))
            .collect()
    }

    /// Sends encoded packets, in order, to every player that passes `to`.
    pub fn broadcast_all_to(&self, packets: &[Arc<SharedPacket>], to: impl Fn(Uuid) -> bool) {
        if packets.is_empty() {
            return;
        }
        let sinks: Vec<Arc<dyn PacketSink>> = self
            .lock()
            .iter()
            .filter(|p| to(p.uuid))
            .map(|p| Arc::clone(&p.sink))
            .collect();
        for sink in sinks {
            for packet in packets {
                sink.send_shared(packet);
            }
        }
    }

    /// Sends a packet to every player except `except`. The packet is encoded once.
    pub fn broadcast<P: Packet>(&self, packet: &P, except: Option<Uuid>) {
        self.broadcast_shared(&SharedPacket::of(packet), except);
    }

    /// Sends a tab list update about some players to every player except `except`, encoded
    /// once; a player that hides some of them gets it without their entries.
    pub fn broadcast_info(&self, update: &PlayerInfoUpdate, except: Option<Uuid>) {
        let shared = SharedPacket::of(update);
        let targets: Vec<(Arc<dyn PacketSink>, Option<PlayerInfoUpdate>)> = self
            .lock()
            .iter()
            .filter(|p| Some(p.uuid) != except)
            .map(|p| {
                let hides = |id: u128| !Self::lists(p, id);
                let own = (!p.hidden.is_empty() && update.entries.iter().any(|e| hides(e.id.0)))
                    .then(|| PlayerInfoUpdate {
                        actions: update.actions,
                        entries: update
                            .entries
                            .iter()
                            .filter(|e| !hides(e.id.0))
                            .cloned()
                            .collect(),
                    });
                (Arc::clone(&p.sink), own)
            })
            .collect();
        for (sink, own) in targets {
            match own {
                None => {
                    sink.send_shared(&shared);
                }
                Some(own) if !own.entries.is_empty() => {
                    sink.send(&own);
                }
                Some(_) => {}
            }
        }
    }

    /// Records whether `viewer` hides the player `other` from its tab list; the viewer's
    /// connection and `other`'s entry when that changed.
    pub fn set_hidden(
        &self,
        viewer: Uuid,
        other: u128,
        hidden: bool,
    ) -> Option<(Arc<dyn PacketSink>, Option<InfoEntry>)> {
        let mut players = self.lock();
        let entry = players
            .iter()
            .find(|p| p.uuid.0 == other)
            .map(|p| InfoEntry {
                latency: p.sink.latency_ms(),
                ..p.info.clone()
            });
        let p = players.iter_mut().find(|p| p.uuid == viewer)?;
        let at = p.hidden.iter().position(|&h| h == other);
        match (at, hidden) {
            (None, true) => p.hidden.push(other),
            (Some(at), false) => {
                p.hidden.swap_remove(at);
            }
            _ => return None,
        }
        Some((Arc::clone(&p.sink), entry))
    }

    /// Sends an encoded packet to every player except `except`.
    pub fn broadcast_shared(&self, shared: &Arc<SharedPacket>, except: Option<Uuid>) {
        let sinks: Vec<Arc<dyn PacketSink>> = self
            .lock()
            .iter()
            .filter(|p| Some(p.uuid) != except)
            .map(|p| Arc::clone(&p.sink))
            .collect();
        for sink in sinks {
            sink.send_shared(shared);
        }
    }
}
