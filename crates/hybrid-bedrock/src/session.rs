//! One Bedrock player: its RakNet peer, the Bedrock login sequence, the Java connection behind
//! it and the translation in both directions.
//!
//! Everything for one player runs on one task, so no state is shared except the read-only data,
//! the section cache, the skins of other players and the form registry.

mod boss;
mod bundle;
mod combat;
mod config;
mod container;
mod dialog;
mod heads;
mod hud;
mod inventory;
mod mining;
mod piston;
mod play;
mod predict;
mod scoreboard;
mod skins;
mod trade;
mod utility;
mod vehicle;

use hybrid_platform::time::{Duration, Instant};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use hybrid_platform::net::UdpSocket;
use hybrid_protocol::Packet;
use hybrid_protocol::frame::encode_body;
use hybrid_protocol::packets::play::clientbound::{self as pcb, GameMode, relative};
use hybrid_protocol::packets::play::serverbound as psb;
use rustc_hash::{FxHashMap, FxHashSet};
use tokio::sync::mpsc;

use crate::batch::{self, Codec};
use crate::budget::Budget;
use crate::chunk::{self, BiomeTable, ChunkCache, Layout};
use crate::dump::Recent;
use crate::login::TokenKeys;
use crate::num::{f32_of, floor_i32};
use crate::packets::{self as bp, id, move_mode, status};
use crate::raknet::RakConn;
use crate::skin::Skin;
use crate::version::Version;
use crate::{BedrockConfig, Connector, Status};

mod connect;
mod inbound;
mod java;
pub(crate) use connect::skin_budget;
#[cfg(test)]
pub(crate) use skins::tests;

/// Eye height of a standing player; Bedrock positions players at their eyes.
const EYE: f64 = 1.62;
/// Bytes queued for a client before its login is done (the server sends only a few small
/// packets then).
const PRE_LOGIN_SEND_QUEUE: usize = 256 << 10;
/// Time a client has to send its login (a real client sends it within a second or two; the
/// rest of the login keeps [`BedrockConfig::login_timeout`]).
const PRE_LOGIN_TIMEOUT: Duration = Duration::from_secs(10);
/// Time for the first datagram of a client that offered a session through LAN discovery (it
/// sends one as soon as it has the answer).
const OFFER_TIMEOUT: Duration = Duration::from_secs(3);

/// State shared by all sessions of one frontend.
pub(crate) struct Shared {
    pub config: BedrockConfig,
    pub connector: Connector,
    pub keys: Arc<TokenKeys>,
    pub cache: ChunkCache,
    /// Skins of connected Bedrock players by Java UUID.
    pub skins: Mutex<FxHashMap<u128, Arc<Skin>>>,
    pub plain: Arc<Skin>,
    pub status: Arc<Status>,
    pub guid: i64,
    pub entity_types: FxHashSet<String>,
    pub java_skins: Arc<crate::skin_cache::SkinCache>,
    pub forms: Arc<crate::forms::FormRegistry>,
    /// The server tags of the last session that set them (shared while equal).
    pub tags: Mutex<std::sync::Weak<crate::items::Tags>>,
    /// Java names of logged-in Bedrock players.
    pub names: crate::names::Names,
    /// Connections not playing yet.
    pub pending: Arc<hybrid_net::ConnectionLimiter>,
    /// Sessions offered through LAN discovery that have not heard from their client.
    pub offered: Arc<hybrid_net::ConnectionLimiter>,
    /// Recent logins per player.
    pub joins: Mutex<FxHashMap<u128, connect::Joins>>,
    /// Bytes of large skins the players may bring.
    pub skin_bytes: Mutex<Budget>,
    /// A restart keeps the players ([`crate::Frontend::hand_over`]).
    pub restarting: std::sync::atomic::AtomicBool,
}

/// Messages to a session from other tasks.
#[derive(Debug)]
pub(crate) enum Event {
    /// A form to show (id, JSON).
    Form(u32, String),
    /// A Java skin the session waits for (`None`: it cannot be loaded).
    Skin(crate::skin::Texture, Option<Arc<Skin>>),
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared").finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    NetworkSettings,
    Login,
    Handshake,
    Packs,
    Joining,
    Playing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JavaState {
    Login,
    Configuration,
    Play,
}

/// What a Java entity is on the Bedrock side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Kind {
    Player,
    /// An item entity (`add_item_actor`).
    Item,
    /// An item entity whose item has not arrived yet (not spawned on Bedrock).
    PendingItem,
    /// A painting whose variant has not arrived yet (not spawned on Bedrock).
    PendingPainting,
    /// A painting (`add_painting`).
    Painting,
    /// An item frame: a frame block on Bedrock at the entity's block.
    Frame,
    /// An entity Bedrock does not show (markers, block and item displays, cushions).
    Hidden,
    #[default]
    Actor,
}

#[derive(Debug, Clone, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent state flags of the Bedrock session"
)]
struct Entity {
    pos: [f64; 3],
    yaw: f32,
    pitch: f32,
    head_yaw: f32,
    kind: Kind,
    java_type: u16,
    flags: u8,
    name: Option<String>,
    baby: bool,
    /// A saddle in the `saddle` equipment slot.
    saddled: bool,
    /// What the look of a mob comes from.
    look: crate::looks::JavaData,
    /// Rides another entity.
    riding: bool,
    /// A tamed mount whose inventory was opened, and whether it carries a chest.
    tamed: bool,
    chested: bool,
    /// Held by a lead.
    leashed: bool,
    /// The profile id of a player entity.
    uuid: u128,
    /// Block position and Java 3D direction of hanging entities (paintings, item frames).
    block: [i32; 3],
    direction: u8,
    /// Java `Pose` id.
    pose: u8,
    /// The bed of a sleeping entity.
    bed: Option<[i32; 3]>,
    /// Java living entity flags (using an item, off hand).
    using: u8,
    /// The `max_health` attribute of a mount (its health bar while ridden).
    max_health: f32,
    /// `TamableAnimal` flags, owner and collar colour of a wolf, cat or parrot.
    tame: u8,
    owner: Option<u128>,
    collar: Option<u8>,
    /// Object data of the Java spawn packet (the owner of a fishing bobber).
    data: i32,
    /// The entity a fishing bobber hooked, id + 1 (0: none).
    hooked: i32,
    /// `FLAGS_TWO` bits an entity event set for a while.
    event_flags: i64,
    /// What the entity properties of a mob come from, and the values the client has.
    mob_data: crate::properties::JavaData,
    properties: crate::properties::Values,
    /// The gesture of an entity event that is an entity property shows.
    gesture: bool,
}

/// The player's world on the Java side, after the Java `login`.
#[derive(Debug)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent state flags of the Bedrock session"
)]
struct World {
    /// Java entity id of the first join: the Bedrock runtime id of the own player.
    entity_id: i32,
    /// Current Java entity id of the own player (changes with a server switch).
    java_id: i32,
    layout: Layout,
    biomes: BiomeTable,
    biome_key: u64,
    game_mode: GameMode,
    hardcore: bool,
    started: bool,
    spawned: bool,
    /// Chunks that arrived before the spawn: the spawn waits for the one at the player, like
    /// the Java client's level loading screen.
    early_chunks: FxHashSet<(i32, i32)>,
    pos: [f64; 3],
    yaw: f32,
    pitch: f32,
    pending_teleport: Option<(i32, [f64; 3])>,
    entities: FxHashMap<i32, Entity>,
    names: FxHashMap<u128, String>,
    listed: FxHashSet<u128>,
    /// The Java skins of listed players, NPCs and mannequins (loaded or loading).
    skins: FxHashMap<u128, crate::skin::Texture>,
    batch_ack_due: bool,
    sneaking: bool,
    /// The client sprints (its last start or stop).
    sprinting: bool,
    /// The server ended the sprint (a sprint hit): one that goes on starts again with the next
    /// input, as the Java client does with the key held.
    sprint_stopped: bool,
    flying: bool,
    abilities: u8,
    walk_speed: f32,
    fly_speed: f32,
    /// Sequence of Java block interactions.
    sequence: i32,
    /// Block being broken.
    breaking: Option<[i32; 3]>,
    dead: bool,
    /// Last sent `dodaylightcycle`.
    daylight: Option<bool>,
    /// The overworld clock runs (`set_time`) and `/tick freeze` holds the level.
    day_clock: bool,
    frozen: bool,
    /// Boss bars: actor, title, health, colour.
    bosses: FxHashMap<u128, (i64, String, f32, u8)>,
    next_boss: u32,
    /// Dimension to switch to at the next position, and whether it is the same dimension
    /// (a server switch).
    pending_dimension: Option<(i32, bool)>,
    /// Passengers by vehicle (Java ids).
    passengers: FxHashMap<i32, Vec<i32>>,
    /// The vehicle the own player rides.
    vehicle: Option<i32>,
    /// The vehicle whose movement the client predicts (it controls it).
    predicted_vehicle: Option<i32>,
    /// Last movement keys sent to Java.
    input: psb::Input,
    /// The open merchant menu.
    merchant: Option<trade::Merchant>,
    /// Item frames by block (Java entity ids): uses and hits of the frame block go to them.
    frames: FxHashMap<[i32; 3], i32>,
    /// Lecterns holding a book: hitting one takes the book, as on Bedrock.
    lecterns: FxHashSet<[i32; 3]>,
    /// The entity data state of the own player (it is not in `entities`).
    me: Entity,
    /// The hand raising a shield while sneaking (Bedrock blocks by sneaking).
    blocking: Option<psb::Hand>,
    /// The own player's `max_health` attribute.
    max_health: f32,
    /// Java `reduced_debug_info` (no coordinates) and no death screen (`doImmediateRespawn`).
    reduced_debug: bool,
    immediate_respawn: bool,
    rain_level: f32,
    thunder_level: f32,
    /// The charge of a mount jump.
    ride_jump: vehicle::RideJump,
}

impl World {
    /// `Level.isThundering`.
    fn thunders(&self) -> bool {
        self.rain_level * self.thunder_level > 0.9
    }
}

/// The layout of a Java dimension (`dim_type`: its dimension type name).
fn layout_for(dimension: &str, dim_type: &str) -> Layout {
    let (min_y, height) = match dim_type {
        "minecraft:the_nether" | "minecraft:the_end" => (0, 256),
        _ => (-64, 384),
    };
    Layout::for_dimension(dimension, min_y, height)
}

/// Bedrock runtime and unique id of a Java entity id.
fn rid(java: i32) -> u64 {
    u64::from(u32::from_ne_bytes(java.to_ne_bytes())).saturating_add(1)
}

fn uid(java: i32) -> i64 {
    i64::try_from(rid(java)).unwrap_or(i64::MAX)
}

fn f3(p: [f64; 3]) -> [f32; 3] {
    p.map(f32_of)
}

fn bedrock_game_mode(m: GameMode) -> i32 {
    match m {
        GameMode::Survival => 0,
        GameMode::Creative => 1,
        GameMode::Adventure => 2,
        GameMode::Spectator => 6,
    }
}

/// The position of a lectern block actor that holds a book.
fn lectern_with_book(actor: &[u8]) -> Option<[i32; 3]> {
    let at = actor.windows(7).position(|w| w == b"hasBook")?;
    if actor.get(at.checked_add(7)?) != Some(&1) || !actor.windows(7).any(|w| w == b"Lectern") {
        return None;
    }
    let mut r = crate::io::Reader::new(actor);
    Some([r.vari32().ok()?, r.vari32().ok()?, r.vari32().ok()?])
}

/// English text of Java disconnect keys a Bedrock client cannot translate.
fn reason_text(c: &hybrid_protocol::text::Component, language: &crate::text::Language) -> String {
    let text = crate::text::render(c, language);
    match text.as_str() {
        "multiplayer.disconnect.not_whitelisted" => {
            "You are not whitelisted on this server!".into()
        }
        "multiplayer.disconnect.server_full" => "The server is full!".into(),
        "multiplayer.disconnect.duplicate_login" => "You logged in from another location".into(),
        "multiplayer.disconnect.name_taken" => "That name is already taken".into(),
        "multiplayer.disconnect.kicked" => "Kicked by an operator".into(),
        "multiplayer.disconnect.server_shutdown" => "Server closed".into(),
        "multiplayer.disconnect.banned" => "You are banned from this server".into(),
        _ => text,
    }
}

/// The transport of a session.
#[derive(Debug)]
pub(crate) enum Link {
    Rak(Box<RakConn>),
    Net(Box<crate::nethernet::NetConn>),
}

/// One player.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent state flags of the Bedrock session"
)]
pub(crate) struct Session {
    shared: Arc<Shared>,
    peer: SocketAddr,
    pub(crate) link: Link,
    codec: Codec,
    /// The client's Bedrock version (known after `request_network_settings`).
    pub(super) version: &'static Version,
    phase: Phase,
    batch: Vec<u8>,
    started: Instant,
    closing: Option<Instant>,
    pub done: bool,
    window: (Instant, u32),
    /// Start of the current byte-budget window and the plain bytes received in it.
    inflated: (Instant, usize),
    /// The connection's place among those not playing yet.
    pending: Option<hybrid_net::ConnectionGuard>,
    uuid: u128,
    name: String,
    /// The name this session holds in [`Shared::names`].
    claimed_name: Option<String>,
    xuid: String,
    language: String,
    /// What plugins learn about the player (from the login).
    facts: Arc<crate::forms::BedrockPlayer>,
    skin: Arc<Skin>,
    java_tx: Option<mpsc::Sender<Vec<u8>>>,
    /// A new Java receiver for the task loop to take.
    pub java_rx: Option<hybrid_net::BodyReceiver>,
    java: JavaState,
    biome_names: Vec<String>,
    /// `minecraft:banner_pattern` entries and tags of the server (the loom's button order).
    banner_patterns: Vec<String>,
    banner_tags: FxHashMap<String, Vec<i32>>,
    dimension_types: Vec<String>,
    /// The server's raw chat type ([`hybrid_protocol::chat::RAW_CHAT_TYPE`]), if it has one.
    raw_chat_type: Option<i32>,
    /// Java enchantment ids -> Bedrock ids (`minecraft:enchantment` of the server).
    enchantments: crate::items::Enchantments,
    world: Option<World>,
    chunk_radius: i32,
    scratch: Vec<Vec<u8>>,
    inv: inventory::Inventory,
    /// The clicks and actions the player's item stack requests may still become.
    inventory_work: Budget,
    /// The block or entity the player used last (a menu opens at it).
    used: Option<(container::Used, Instant)>,
    /// The last Bedrock window id of a menu.
    next_window: u8,
    /// The Bedrock recipes of the Java recipe book.
    recipes: crate::recipes::Recipes,
    scoreboard: scoreboard::Scoreboard,
    teams: scoreboard::Teams,
    /// The sign side the server let the client edit.
    editing_sign: Option<([i32; 3], bool)>,
    /// The Java dialog shown as a form.
    dialog: Option<Box<dialog::Shown>>,
    /// The dialog registry: names and (for dialogs outside the known packs) their NBT.
    dialogs: Vec<(String, Option<hybrid_nbt::Tag>)>,
    /// `server_links`: label and URL.
    server_links: Vec<(String, String)>,
    /// Advancements that show a toast when done.
    toasts: hud::Toasts,
    border: hud::Border,
    pistons: piston::Pistons,
    /// Blocks the client predicted broken and the block actors sent.
    predictions: predict::Predictions,
    /// The Java blocks of the loaded chunks.
    blocks: mining::BlockView,
    /// The own dig and the cracks of others.
    mining: mining::Mining,
    /// Player heads shown as entities with their skins.
    heads: heads::Heads,
    next_head: u64,
    /// The player hit a lectern to take its book; its menu closes at once.
    taking_book: bool,
    /// The client swung its arm (`animate` or a missed swing) since the last tick.
    swing_pending: bool,
    combat: combat::Combat,
    /// When the flags entity events set change next: the Java entity and its new flags.
    event_flags: Vec<(Instant, i32, i64)>,
    /// A mob whose `add_entity` waits for the entity data that follows it, and whether a tick
    /// went by.
    spawning: Option<(
        Box<hybrid_protocol::packets::play::clientbound::AddEntity>,
        bool,
    )>,
    /// When the gesture of an entity ends.
    gestures: Vec<(Instant, i32)>,
    /// The burning fuses of sulfur cubes.
    fuses: Vec<play::fuse::Fuse>,
    /// Dancing parrots and their jukeboxes.
    dancers: Vec<(i32, [i32; 3])>,
    /// The client used an item, a block or an entity, or dropped an item in this tick: its
    /// swing is no punch (the Java server swings for those itself).
    interacted: bool,
    /// Soft enums of server-suggested command arguments, asked for one per tick.
    probes: Vec<crate::commands::Probe>,
    next_probe: usize,
    /// The songs jukeboxes play, by position (to stop them).
    records: FxHashMap<[i32; 3], String>,
    /// Send the whole inventory after this packet (a request was refused).
    inventory_resync: bool,
    /// When the whole inventory was last sent for a refused request.
    last_resync: Option<Instant>,
    /// The server sent the whole inventory: the client gets it with the next flush, once
    /// however often it came.
    inventory_due: bool,
    inventory_open: bool,
    /// Names of the `minecraft:world_clock` registry (ids of `set_time`).
    world_clocks: Vec<String>,
    equipment: play::Equipment,
    /// The Java maps the client was sent, by map id.
    maps: FxHashMap<i32, utility::MapCache>,
    /// The book the client edits.
    book: utility::BookEdit,
    events_tx: mpsc::Sender<Event>,
    /// The event receiver for the task loop to take.
    pub events_rx: Option<mpsc::Receiver<Event>>,
    /// Packet ids sent and received, and client warnings logged (disconnect diagnostics).
    sent_ids: Recent,
    /// The warnings the client's packets cause.
    warnings: hybrid_base::log_limit::LogLimit,
    received_ids: Recent,
    warnings_logged: u8,
    /// `GameVersion` of the client's login data.
    game_version: String,
    /// `ServerAddress` of the client's login data: where a restart sends it back to.
    server_address: Option<(String, u16)>,
    /// Packets translated before `start_game`, sent right after it (the client must get
    /// `start_game` first, as from Vanilla and Geyser; #280).
    held: Vec<(u32, Vec<u8>)>,
    held_bytes: usize,
    /// Debug dump of the session's packets (`HYBRID_BEDROCK_DUMP`).
    dump: Option<crate::dump::Dump>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("peer", &self.peer)
            .finish_non_exhaustive()
    }
}

impl Session {
    /// The client's address for a log line (`log-ips`).
    pub(crate) fn shown(&self) -> hybrid_net::LoggedAddr<SocketAddr> {
        hybrid_net::logged_addr(self.peer, self.shared.config.log_ips)
    }

    pub(crate) fn new(shared: Arc<Shared>, peer: SocketAddr, link: Link, now: Instant) -> Self {
        let c = &shared.config;
        let codec = Codec::new(
            c.compression_threshold,
            c.compression_level,
            c.max_batch_size,
            c.max_packets_per_batch,
        );
        let chunk_radius = i32::from(c.max_view_distance);
        let attack_indicator = c.attack_indicator;
        let plain = Arc::clone(&shared.plain);
        let (events_tx, events_rx) = mpsc::channel(64);
        let dump = c
            .packet_dump
            .as_deref()
            .and_then(|dir| crate::dump::Dump::open(dir, peer, now));
        Self {
            shared,
            peer,
            link,
            codec,
            version: Version::latest(),
            phase: Phase::NetworkSettings,
            batch: Vec::new(),
            started: now,
            closing: None,
            done: false,
            window: (now, 0),
            inflated: (now, 0),
            pending: None,
            uuid: 0,
            name: String::new(),
            claimed_name: None,
            xuid: String::new(),
            language: "en_us".into(),
            facts: Arc::default(),
            skin: plain,
            java_tx: None,
            java_rx: None,
            java: JavaState::Login,
            biome_names: Vec::new(),
            banner_patterns: Vec::new(),
            banner_tags: FxHashMap::default(),
            dimension_types: Vec::new(),
            raw_chat_type: None,
            enchantments: crate::items::Enchantments::default(),
            world: None,
            chunk_radius,
            scratch: Vec::new(),
            inv: inventory::Inventory::default(),
            inventory_work: Budget::new(inventory::WORK, now),
            used: None,
            next_window: 0,
            recipes: crate::recipes::Recipes::default(),
            scoreboard: scoreboard::Scoreboard::default(),
            teams: scoreboard::Teams::default(),
            editing_sign: None,
            dialog: None,
            dialogs: Vec::new(),
            server_links: Vec::new(),
            toasts: hud::Toasts::default(),
            border: hud::Border::default(),
            pistons: piston::Pistons::default(),
            predictions: predict::Predictions::default(),
            blocks: mining::BlockView::default(),
            mining: mining::Mining::default(),
            records: FxHashMap::default(),
            probes: Vec::new(),
            taking_book: false,
            swing_pending: false,
            combat: combat::Combat::new(attack_indicator),
            event_flags: Vec::new(),
            spawning: None,
            gestures: Vec::new(),
            fuses: Vec::new(),
            dancers: Vec::new(),
            interacted: false,
            heads: heads::Heads::default(),
            next_head: 0,
            next_probe: 0,
            inventory_resync: false,
            last_resync: None,
            inventory_due: false,
            inventory_open: false,
            world_clocks: Vec::new(),
            equipment: play::Equipment::default(),
            maps: FxHashMap::default(),
            book: utility::BookEdit::default(),
            events_tx,
            events_rx: Some(events_rx),
            sent_ids: Recent::default(),
            warnings: hybrid_base::log_limit::LogLimit::default(),
            received_ids: Recent::default(),
            warnings_logged: 0,
            game_version: String::new(),
            server_address: None,
            held: Vec::new(),
            held_bytes: 0,
            dump,
        }
    }

    // ---- Output ---------------------------------------------------------------------------

    fn send(&mut self, packet: u32, body: &[u8]) {
        if self.done {
            return;
        }
        if self.phase == Phase::Joining
            && packet != id::DISCONNECT
            && self.world.as_ref().is_none_or(|w| !w.started)
        {
            self.held_bytes = self.held_bytes.saturating_add(body.len());
            if self.held_bytes > self.shared.config.raknet.max_send_queue {
                self.close_silently("too much data before the start of the game");
                return;
            }
            self.held.push((packet, body.to_vec()));
            return;
        }
        self.sent_ids.push(packet);
        self.dump_packet(crate::dump::CLIENTBOUND, packet, body);
        batch::push_packet(&mut self.batch, packet, body);
        if self.batch.len() >= self.shared.config.max_batch_size {
            // One translation step must not build an unbounded batch.
            self.flush_batch();
        }
    }

    fn dump_packet(&mut self, kind: u8, packet: u32, body: &[u8]) {
        if let Some(d) = &mut self.dump
            && !d.record(kind, packet, body)
        {
            self.dump = None;
        }
    }

    /// Encodes the pending packets as one batch.
    fn flush_batch(&mut self) {
        if self.batch.is_empty() {
            return;
        }
        let payload = self.codec.encode(&self.batch);
        self.batch.clear();
        let overloaded = match &mut self.link {
            Link::Rak(rak) => {
                rak.send_game(&payload);
                rak.overloaded()
            }
            Link::Net(net) => {
                net.send_game(&payload);
                net.overloaded(self.shared.config.raknet.max_send_queue)
            }
        };
        if overloaded && self.closing.is_none() {
            self.close_silently("the client does not keep up with the data sent");
        }
    }

    /// Whether so much waits for the client that large updates wait as well.
    fn backlogged(&self) -> bool {
        let backlog = match &self.link {
            Link::Rak(rak) => rak.backlog(),
            Link::Net(net) => net.backlog(),
        };
        backlog >= self.shared.config.chunk_backlog
    }

    /// The client proved who it is: from now on the limits of a player hold.
    fn logged_in(&mut self) {
        match &mut self.link {
            Link::Rak(rak) => rak.logged_in(),
            Link::Net(net) => net.logged_in(),
        }
    }

    /// Sends everything due on the socket.
    pub(crate) fn flush(&mut self, socket: &UdpSocket, now: Instant) {
        if self.inventory_due && self.closing.is_none() && !self.backlogged() {
            self.inventory_due = false;
            self.send_inventory();
        }
        self.flush_batch();
        let peer = self.peer;
        // A full socket buffer drops the datagram; RakNet and SCTP resend it.
        match &mut self.link {
            Link::Rak(rak) => rak.flush(now, |d| {
                let _ = socket.try_send_to(d, peer);
            }),
            Link::Net(net) => net.flush(now, |to, d| {
                let _ = socket.try_send_to(d, to);
            }),
        }
    }

    /// Disconnects with a message (shown by the client), then closes after a short delay.
    pub(crate) fn kick(&mut self, message: &str) {
        if self.closing.is_some() {
            return;
        }
        if self.name.is_empty() {
            log::info!(
                "Bedrock connection {} closed during {:?}: {message}",
                self.shown(),
                self.phase
            );
        } else {
            log::info!("Bedrock player {} disconnected: {message}", self.name);
        }
        self.send(id::DISCONNECT, &bp::disconnect(message));
        self.flush_batch();
        if let Link::Rak(rak) = &mut self.link {
            rak.disconnect();
        }
        self.java_tx = None;
        self.closing = Some(hybrid_platform::time::now());
    }

    /// A restart that keeps the players: sends the client back to the address it joined
    /// (`transfer`), where the next server process takes its new connection; `false` if it
    /// is not playing or that address is unknown.
    pub(crate) fn transfer_back(&mut self) -> bool {
        let Some((host, port)) = self.server_address.clone() else {
            return false;
        };
        if self.closing.is_some() || self.phase != Phase::Playing {
            return false;
        }
        log::info!("Bedrock player {} reconnects for the restart", self.name);
        self.send(id::TRANSFER, &bp::transfer(&host, port, self.version));
        self.flush_batch();
        self.java_tx = None;
        self.closing = Some(hybrid_platform::time::now());
        true
    }

    /// Closes without telling the client (it left, timed out or broke the protocol).
    pub(crate) fn close_silently(&mut self, why: &str) {
        if self.phase == Phase::Playing {
            log::info!("Bedrock player {} lost connection: {why}", self.name);
        } else {
            log::info!(
                "Bedrock connection {} lost during {:?}: {why}",
                self.shown(),
                self.phase
            );
        }
        let transport = match &mut self.link {
            Link::Rak(rak) => format!("RakNet: {} bytes waiting", rak.backlog()),
            Link::Net(net) => net.describe(hybrid_platform::time::now()),
        };
        log::info!(
            "Bedrock connection {} after {:.1}s: sent {}, received {}; {transport}",
            self.shown(),
            self.started.elapsed().as_secs_f32(),
            self.sent_ids,
            self.received_ids
        );
        self.java_tx = None;
        self.done = true;
    }

    fn java_send<P: Packet>(&mut self, packet: &P) {
        self.java_send_raw(encode_body(packet));
    }

    /// Sends a Java packet body (id and payload).
    fn java_send_raw(&mut self, body: Vec<u8>) {
        let Some(tx) = &self.java_tx else {
            return;
        };
        if tx.try_send(body).is_err() {
            // The server does not keep up with this player's input (SEC-17).
            self.kick("Connection to the server lost");
        }
    }

    // ---- Timers -----------------------------------------------------------------------------

    pub(crate) fn tick(&mut self, now: Instant) {
        self.warnings.flush();
        if let Some(t) = self.closing {
            if now.saturating_duration_since(t) > Duration::from_millis(500) {
                self.done = true;
            }
            return;
        }
        let c = &self.shared.config;
        let last_receive = match &self.link {
            Link::Rak(rak) => rak.last_receive,
            Link::Net(net) => net.last_receive,
        };
        if now.saturating_duration_since(last_receive) > c.idle_timeout {
            self.close_silently("timed out");
            return;
        }
        if let Link::Net(net) = &self.link
            && let Some(why) = net.closed()
        {
            let why = why.to_owned();
            self.close_silently(&why);
            return;
        }
        if let Link::Net(net) = &self.link
            && net.unheard()
            && now.saturating_duration_since(self.started) > OFFER_TIMEOUT
        {
            self.close_silently("the client never came");
            return;
        }
        if self.phase != Phase::Playing
            && now.saturating_duration_since(self.started) > c.login_timeout
        {
            self.kick("Login timed out");
            return;
        }
        let (overloaded, backlog) = match &self.link {
            Link::Rak(rak) => (rak.overloaded() || rak.stalled(now), rak.backlog()),
            Link::Net(net) => (net.overloaded(c.raknet.max_send_queue), net.backlog()),
        };
        if matches!(&self.link, Link::Rak(rak) if rak.given_up()) {
            self.kick("Connection loses too much data");
            return;
        }
        let pre_login = matches!(
            self.phase,
            Phase::NetworkSettings | Phase::Login | Phase::Handshake
        );
        if overloaded || (pre_login && backlog > PRE_LOGIN_SEND_QUEUE) {
            self.kick("Connection too slow");
            return;
        }
        if pre_login
            && self.phase != Phase::Handshake
            && now.saturating_duration_since(self.started) > PRE_LOGIN_TIMEOUT
        {
            self.kick("Login timed out");
            return;
        }
        self.inventory_work.refill(now);
        self.resync_inventory(now);
        self.flush_book(now);
        self.expire_event_flags(now);
        self.expire_spawn();
        self.expire_gestures(now);
        self.tick_fuses(now);
        self.expire_dances();
        // Chunk flow control: acknowledge a batch once RakNet has sent most of it. The rate is
        // the most Java grants (a fast Java client's): the backlog check paces slow links.
        let backlog_ok = backlog < self.shared.config.chunk_backlog;
        if let Some(w) = &mut self.world
            && w.batch_ack_due
            && backlog_ok
        {
            w.batch_ack_due = false;
            self.java_send(&psb::ChunkBatchReceived {
                desired_chunks_per_tick: 64.0,
            });
        }
    }

    // ---- Bedrock input ------------------------------------------------------------------

    fn block_update(&mut self, pos: [i32; 3], java_state: u32) {
        self.predictions.block_sent(pos);
        self.blocks.set(pos, java_state);
        if self.piston_block_update(pos, java_state) {
            return;
        }
        if self
            .heads
            .get(&pos)
            .is_some_and(|h| h.state() != java_state)
        {
            self.head_gone(pos);
        }
        let with_book = u16::try_from(java_state).is_ok_and(|s| {
            let s = hybrid_data::block::BlockState(s);
            s.is_valid()
                && s.block().name() == "minecraft:lectern"
                && s.flag(hybrid_data::block::property::HAS_BOOK)
        });
        if let Some(w) = &mut self.world {
            if with_book {
                w.lecterns.insert(pos);
            } else {
                w.lecterns.remove(&pos);
            }
        }
        let blocks = self.version.palette.blocks();
        let e = blocks.entry(java_state);
        let water = if e & crate::data::WATERLOGGED != 0 {
            blocks.water
        } else {
            blocks.air
        };
        self.send(
            id::UPDATE_BLOCK,
            &bp::update_block(pos, u32::from(e & !crate::data::WATERLOGGED), 0),
        );
        self.send(id::UPDATE_BLOCK, &bp::update_block(pos, water, 1));
        if self.piston_animating(pos) {
            return;
        }
        // The block actor last sent keeps what only its block entity data had (a sign's text).
        if let Some(body) = self.predictions.actor(pos, java_state) {
            let body = body.to_vec();
            self.send(id::BLOCK_ACTOR_DATA, &body);
        } else if crate::blockentity::from_state(java_state)
            && let Some(nbt) =
                crate::blockentity::translate(pos, java_state, None, self.version.palette)
        {
            let body = bp::block_actor_data(pos, &nbt);
            self.send(id::BLOCK_ACTOR_DATA, &body);
            self.predictions.remember_actor(chunk::Actor {
                pos,
                state: java_state,
                body,
            });
        }
    }

    fn java_join(&mut self, l: &pcb::Login) {
        self.combat.server_radius = Some(l.chunk_radius);
        let dim_type = usize::try_from(l.spawn.dimension_type)
            .ok()
            .and_then(|i| self.dimension_types.get(i))
            .cloned()
            .unwrap_or_else(|| l.spawn.dimension.as_str().to_owned());
        let layout = layout_for(l.spawn.dimension.as_str(), &dim_type);
        let biomes = BiomeTable::new(&self.biome_names);
        let biome_key = {
            use std::hash::{Hash, Hasher};
            let mut h = rustc_hash::FxHasher::default();
            biomes.hash(&mut h);
            h.finish()
        };
        if let Some(w) = &mut self.world
            && w.started
        {
            // A second login: a server switch through a proxy.
            w.java_id = l.entity_id;
            w.biomes = biomes;
            w.biome_key = biome_key;
            w.hardcore = l.hardcore;
            w.reduced_debug = l.reduced_debug_info;
            w.immediate_respawn = !l.show_death_screen;
            self.send(
                id::GAME_RULES_CHANGED,
                &bp::game_rule_changed("showcoordinates", !l.reduced_debug_info),
            );
            self.send(
                id::GAME_RULES_CHANGED,
                &bp::game_rule_changed("doimmediaterespawn", !l.show_death_screen),
            );
            let Some(w) = &mut self.world else {
                return;
            };
            let listed: Vec<u128> = w
                .listed
                .iter()
                .copied()
                .filter(|&u| u != self.uuid)
                .collect();
            w.listed.retain(|&u| u == self.uuid);
            w.skins.retain(|&u, _| u == self.uuid);
            w.names.clear();
            self.send(id::PLAYER_LIST, &bp::player_list_remove(&listed));
            self.reset_world(layout, l.spawn.game_mode, true);
            return;
        }
        self.world = Some(World {
            entity_id: l.entity_id,
            java_id: l.entity_id,
            layout,
            biomes,
            biome_key,
            game_mode: l.spawn.game_mode,
            hardcore: l.hardcore,
            started: false,
            spawned: false,
            early_chunks: FxHashSet::default(),
            pos: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            pending_teleport: None,
            entities: FxHashMap::default(),
            names: FxHashMap::default(),
            listed: FxHashSet::default(),
            skins: FxHashMap::default(),
            batch_ack_due: false,
            sneaking: false,
            sprinting: false,
            sprint_stopped: false,
            flying: false,
            abilities: 0,
            walk_speed: 0.1,
            fly_speed: 0.05,
            sequence: 0,
            breaking: None,
            dead: false,
            daylight: None,
            day_clock: true,
            frozen: false,
            bosses: FxHashMap::default(),
            next_boss: 0,
            pending_dimension: None,
            passengers: FxHashMap::default(),
            vehicle: None,
            predicted_vehicle: None,
            input: psb::Input::default(),
            merchant: None,
            frames: FxHashMap::default(),
            lecterns: FxHashSet::default(),
            me: Entity {
                kind: Kind::Player,
                ..Entity::default()
            },
            blocking: None,
            max_health: 20.0,
            reduced_debug: l.reduced_debug_info,
            immediate_respawn: !l.show_death_screen,
            rain_level: 0.0,
            thunder_level: 0.0,
            ride_jump: vehicle::RideJump::default(),
        });
    }

    fn teleport(&mut self, p: &pcb::PlayerPosition) {
        let Some(w) = &mut self.world else {
            return;
        };
        let c = &p.change;
        let rel = |bit: i32| p.relatives & bit != 0;
        let target = [
            if rel(relative::X) {
                w.pos[0] + c.position.x
            } else {
                c.position.x
            },
            if rel(relative::Y) {
                w.pos[1] + c.position.y
            } else {
                c.position.y
            },
            if rel(relative::Z) {
                w.pos[2] + c.position.z
            } else {
                c.position.z
            },
        ];
        w.yaw = if rel(relative::Y_ROT) {
            w.yaw + c.y_rot
        } else {
            c.y_rot
        };
        w.pitch = if rel(relative::X_ROT) {
            w.pitch + c.x_rot
        } else {
            c.x_rot
        };
        if !w.started {
            w.pos = target;
            w.started = true;
            self.start_game();
            let (yaw, pitch) = self.world.as_ref().map_or((0.0, 0.0), |w| (w.yaw, w.pitch));
            self.java_send(&psb::AcceptTeleportation {
                id: p.teleport_id,
                x: target[0],
                y: target[1],
                z: target[2],
                y_rot: yaw,
                x_rot: pitch,
            });
            return;
        }
        w.pending_teleport = Some((p.teleport_id, target));
        let switching = w.pending_dimension.is_some();
        if switching {
            w.pos = target;
            self.finish_dimension_change(target);
            self.publish_chunks();
        }
        self.send_own_position(target);
    }

    fn start_game(&mut self) {
        let Some(w) = &self.world else {
            return;
        };
        let eye = [w.pos[0], w.pos[1] + EYE, w.pos[2]];
        let spawn = [
            floor_i32(w.pos[0]),
            floor_i32(w.pos[1]),
            floor_i32(w.pos[2]),
        ];
        let body = bp::start_game(
            &bp::StartGame {
                entity_id: uid(w.entity_id),
                game_mode: bedrock_game_mode(w.game_mode),
                position: f3(eye),
                yaw: w.yaw,
                pitch: w.pitch,
                dimension: w.layout.dimension,
                difficulty: 2,
                spawn,
                hardcore: w.hardcore,
                world_name: &self.shared.config.world_name,
                permission: 1,
                show_coordinates: !w.reduced_debug,
                immediate_respawn: w.immediate_respawn,
            },
            self.version,
        );
        let runtime = rid(w.entity_id);
        self.send(id::JIGSAW_STRUCTURE_DATA, &bp::jigsaw_structure_data());
        self.send(id::VOXEL_SHAPES, &bp::voxel_shapes());
        self.send(id::START_GAME, &body);
        for definition in crate::properties::sync_packets(self.version) {
            self.send(id::SYNC_ACTOR_PROPERTY, &definition);
        }
        self.send(id::ITEM_REGISTRY, self.version.palette.item_registry);
        self.send(id::BIOME_DEFINITION_LIST, crate::data::BIOME_DEFINITIONS);
        self.send(
            id::AVAILABLE_ACTOR_IDENTIFIERS,
            crate::data::ENTITY_IDENTIFIERS,
        );
        self.send(id::CREATIVE_CONTENT, self.version.palette.creative);
        self.send(id::SET_COMMANDS_ENABLED, &bp::set_commands_enabled(true));
        self.send(
            id::UPDATE_ATTRIBUTES,
            &bp::update_movement_speed(runtime, 0.1, 0),
        );
        let radius = self.effective_radius();
        self.send(id::CHUNK_RADIUS_UPDATED, &bp::chunk_radius_updated(radius));
        self.send_abilities();
        self.publish_chunks();
        let skin = Arc::clone(&self.skin);
        self.list_own(&skin);
        if let Some(w) = &mut self.world {
            w.listed.insert(self.uuid);
        }
        self.phase = Phase::Playing;
        self.pending = None;
        for (packet, body) in std::mem::take(&mut self.held) {
            self.send(packet, &body);
        }
    }

    fn spawn_if_ready(&mut self) {
        let Some(w) = &mut self.world else {
            return;
        };
        let own = (floor_i32(w.pos[0]) >> 4, floor_i32(w.pos[2]) >> 4);
        if w.started && !w.spawned && w.early_chunks.contains(&own) {
            w.spawned = true;
            w.early_chunks = FxHashSet::default();
            self.send(id::PLAY_STATUS, &bp::play_status(status::PLAYER_SPAWN));
            self.send_own_box();
        }
    }

    fn publish_chunks(&mut self) {
        let Some(w) = &self.world else {
            return;
        };
        if !w.started {
            return;
        }
        let pos = [
            floor_i32(w.pos[0]),
            floor_i32(w.pos[1]),
            floor_i32(w.pos[2]),
        ];
        let radius = u32::try_from(self.effective_radius().saturating_mul(16)).unwrap_or(0);
        self.send(
            id::NETWORK_CHUNK_PUBLISHER_UPDATE,
            &bp::chunk_publisher_update(pos, radius),
        );
    }

    fn send_abilities(&mut self) {
        use bp::ability::{
            ATTACK_MOBS, ATTACK_PLAYERS, BUILD, CONTAINERS, DOORS, FLYING, INSTABUILD,
            INVULNERABLE, MAY_FLY, MINE, NO_CLIP,
        };
        let Some(w) = &self.world else {
            return;
        };
        let mut values = BUILD | MINE | DOORS | CONTAINERS | ATTACK_PLAYERS | ATTACK_MOBS;
        let flags = w.abilities;
        if flags & 1 != 0 {
            values |= INVULNERABLE;
        }
        if flags & 2 != 0 || w.flying {
            values |= FLYING;
        }
        if flags & 4 != 0 {
            values |= MAY_FLY;
        }
        if flags & 8 != 0 {
            values |= INSTABUILD;
        }
        if w.game_mode == GameMode::Spectator {
            values = (values | NO_CLIP | FLYING | MAY_FLY)
                & !(BUILD | MINE | ATTACK_MOBS | ATTACK_PLAYERS);
        }
        let body = bp::update_abilities(uid(w.entity_id), false, values, w.fly_speed, w.walk_speed);
        self.send(id::UPDATE_ABILITIES, &body);
    }

    fn chunk(&mut self, x: i32, z: i32, data: &[u8]) {
        let Some(w) = &mut self.world else {
            return;
        };
        if !w.spawned {
            w.early_chunks.insert((x, z));
        }
        match chunk::translate(
            self.version,
            x,
            z,
            data,
            w.layout,
            &w.biomes,
            w.biome_key,
            &self.shared.cache,
        ) {
            Ok(chunk::ChunkOut {
                body,
                actors,
                heads,
                near_pistons,
                sections,
            }) => {
                let min_section = w.layout.java_min_section;
                self.blocks.insert(x, z, min_section, sections);
                self.send(id::LEVEL_CHUNK, &body);
                self.pistons.remember_chunk(&near_pistons);
                for h in &heads {
                    self.head_found(h.pos, h.state, &h.textures);
                }
                for actor in actors {
                    if let Some(pos) = lectern_with_book(&actor.body)
                        && let Some(w) = &mut self.world
                    {
                        w.lecterns.insert(pos);
                    }
                    self.send(id::BLOCK_ACTOR_DATA, &actor.body);
                    self.predictions.remember_actor(actor);
                }
            }
            Err(e) => log::debug!("Cannot translate chunk {x} {z} for {}: {e}", self.name),
        }
    }

    fn move_entity(
        &mut self,
        eid: i32,
        delta: Option<&pcb::VecDelta>,
        rot: Option<(f32, f32)>,
        on_ground: bool,
    ) {
        let Some(e) = self
            .world
            .as_mut()
            .and_then(|w| w.entities.get_mut(&eid))
            .filter(|e| e.kind != Kind::PendingItem)
        else {
            return;
        };
        if let Some(d) = delta {
            let steps: Vec<[i16; 3]> = match d {
                pcb::VecDelta::Linear(d) => vec![*d],
                pcb::VecDelta::Stepped(s, _) => s.iter().map(|(_, d)| *d).collect(),
                pcb::VecDelta::OneStep(_, d, _) => vec![*d],
            };
            for d in steps {
                for (p, v) in e.pos.iter_mut().zip(d) {
                    *p += f64::from(v) / 4096.0;
                }
            }
        }
        if let Some((yaw, pitch)) = rot {
            e.yaw = yaw;
            e.pitch = pitch;
        }
        self.send_entity_move(eid, on_ground, false);
    }

    fn send_entity_move(&mut self, eid: i32, on_ground: bool, teleport: bool) {
        if self.client_moves(eid) {
            return;
        }
        let Some(e) = self
            .world
            .as_ref()
            .and_then(|w| w.entities.get(&eid))
            .cloned()
        else {
            return;
        };
        if e.kind == Kind::Player {
            let eye = [e.pos[0], e.pos[1] + EYE, e.pos[2]];
            let mode = if teleport {
                move_mode::TELEPORT
            } else {
                move_mode::NORMAL
            };
            let body = bp::move_player(
                rid(eid),
                f3(eye),
                e.pitch,
                e.yaw,
                e.head_yaw,
                mode,
                on_ground,
                0,
            );
            self.send(id::MOVE_PLAYER, &body);
        } else {
            let body = bp::move_actor_absolute(
                rid(eid),
                on_ground,
                teleport,
                f3(e.pos),
                [e.pitch, e.yaw, e.head_yaw],
            );
            self.send(id::MOVE_ACTOR_ABSOLUTE, &body);
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // A newer session of the same player (a second login) owns the entries by now.
        if self.uuid != 0
            && self.shared.forms.leave(self.uuid, &self.events_tx)
            && let Ok(mut skins) = self.shared.skins.lock()
        {
            skins.remove(&self.uuid);
        }
        if let Some(key) = &self.claimed_name {
            self.shared.names.release(key, self.uuid);
        }
    }
}

/// Runs one peer until it disconnects. `datagrams` carries its UDP payloads.
pub(crate) async fn run(
    shared: Arc<Shared>,
    socket: Arc<UdpSocket>,
    peer: SocketAddr,
    link: Link,
    mut datagrams: mpsc::Receiver<(SocketAddr, Vec<u8>)>,
    pending: hybrid_net::ConnectionGuard,
) {
    let shown = hybrid_net::logged_addr(peer, shared.config.log_ips);
    match &link {
        Link::Rak(rak) => log::info!("Bedrock connection from {shown} (MTU {})", rak.mtu()),
        Link::Net(_) => log::info!("Bedrock connection from {shown} (NetherNet)"),
    }
    let mut s = Session::new(shared, peer, link, hybrid_platform::time::now());
    s.pending = Some(pending);
    let mut java: Option<hybrid_net::BodyReceiver> = None;
    let mut events = s.events_rx.take();
    let mut tick = tokio::time::interval(Duration::from_millis(10));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            d = datagrams.recv() => {
                let Some((from, d)) = d else { break };
                let now = hybrid_platform::time::now();
                s.datagram(from, &d, now);
                for _ in 0..64 {
                    match datagrams.try_recv() {
                        Ok((from, d)) => s.datagram(from, &d, now),
                        Err(_) => break,
                    }
                }
            }
            j = async {
                match &mut java {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                if let Some(body) = j {
                    s.java_packet(&body);
                    if let Some(rx) = &mut java {
                        for _ in 0..256 {
                            match rx.try_recv() {
                                Ok(body) => s.java_packet(&body),
                                Err(_) => break,
                            }
                        }
                    }
                } else {
                    java = None;
                    s.java_closed();
                }
            }
            e = async {
                match &mut events {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            } => match e {
                Some(e) => s.event(e),
                None => events = None,
            },
            () = async {
                match &s.pending {
                    Some(place) => place.evicted().await,
                    None => std::future::pending().await,
                }
            } => s.close_silently("another client gets its place among the logins"),
            _ = tick.tick() => s.tick(hybrid_platform::time::now()),
        }
        if let Some(rx) = s.java_rx.take() {
            java = Some(rx);
        }
        s.flush(&socket, hybrid_platform::time::now());
        if s.done {
            break;
        }
    }
}
