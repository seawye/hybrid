//! The source of a command (Vanilla's `CommandSourceStack`): who runs it, where, with which
//! permission level, and where its feedback goes.

use hybrid_data::names;
use std::sync::Arc;

use hybrid_base::Vec3;
use hybrid_game::player::{PacketSink, display_name};
use hybrid_game::survival::Rule;
use hybrid_protocol::packets::play::clientbound::SystemChat;
use hybrid_protocol::text::{Color, Component, NamedColor};

use hybrid_command::values::Anchor;
use hybrid_data::entity::EntityTypeId;
use hybrid_world::entity::EntityId;

use super::engine::Callback;
use crate::Parts;
use crate::WorldId;
use crate::player_list::Uuid;

/// Who gets the feedback of a command (Vanilla's `CommandSource`).
#[derive(Clone)]
pub enum SourceKind {
    /// A player.
    Player {
        uuid: u128,
        name: String,
        sink: Arc<dyn PacketSink>,
    },
    /// The server console.
    Console,
    /// A remote console (`RconConsoleSource`): the feedback is collected as the answer.
    Rcon(Arc<RconOutput>),
    /// The server itself (functions of the game loop, scheduled functions): no feedback.
    Server,
    /// A command block or command block minecart: `CloseableCommandBlockSource` while it
    /// tracks its output, else `CommandSource.NULL`.
    CommandBlock(Arc<BlockOutput>),
}

/// Takes the answer of an RCON command.
pub type RconReply = Box<dyn FnOnce(String) + Send>;

/// The answer of an RCON command (`RconConsoleSource`'s buffer). Once it went out, later
/// lines (of work that went on in the background) go to the log.
#[derive(Debug, Default)]
pub struct RconOutput {
    text: std::sync::Mutex<String>,
    answered: std::sync::atomic::AtomicBool,
    /// The client's `host:port` (`RemoteServerCommandEvent`'s address).
    address: String,
    /// The control socket (`admin.control-socket`): its messages one per line, at the
    /// [`level`](Self::level) of the console or of its `admin` source.
    control: Option<u8>,
    /// Its answer keeps the colours as `§` codes.
    colors: bool,
    /// Its connection's id in [`crate::answers::Answers`]; 0 for none.
    id: u64,
}

/// Longest answer plugins can write, in bytes.
const MAX_ANSWER: usize = 1 << 20;

/// Why a plugin's text did not get into an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerError {
    /// No command runs there, or its answer went out.
    Gone,
    /// The answer is full, or the plugin holds it too often.
    Limit,
}

impl RconOutput {
    /// The output of a command of the RCON connection `id` from `address`.
    pub fn new(address: String, id: u64) -> Self {
        Self {
            address,
            id,
            ..Self::default()
        }
    }

    /// The output of a command of the control socket ([`crate::control`]), run at `level`;
    /// `colors` keeps the colours of its answer as `§` codes.
    pub fn control(level: u8, colors: bool, id: u64) -> Self {
        Self {
            address: "control".to_owned(),
            control: Some(level),
            colors,
            id,
            ..Self::default()
        }
    }

    /// The permission level its commands run at: the console's 4, or the control socket's.
    pub fn level(&self) -> u8 {
        self.control.unwrap_or(4)
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    /// Its connection's id in [`crate::answers::Answers`]; 0 for none.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// Appends a plugin's text (each message ends with a line break, colours are `§` codes).
    pub(crate) fn append(&self, line: &str) -> Result<(), AnswerError> {
        let mut text = self
            .text
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.answered.load(std::sync::atomic::Ordering::Acquire) {
            return Err(AnswerError::Gone);
        }
        if text.len().saturating_add(line.len()) > MAX_ANSWER {
            return Err(AnswerError::Limit);
        }
        if self.control.is_none() {
            // Paper's RCON sender: the message as it is, with its codes.
            text.push_str(line);
            return Ok(());
        }
        if !text.is_empty() {
            text.push('\n');
        }
        let line = line.strip_suffix('\n').unwrap_or(line);
        if self.colors {
            text.push_str(line);
        } else {
            let mut chars = line.chars();
            while let Some(c) = chars.next() {
                if c == '§' {
                    chars.next();
                } else {
                    text.push(c);
                }
            }
        }
        Ok(())
    }

    fn push(&self, frame: &dyn crate::CommandFrame, message: &Component) {
        use std::sync::atomic::Ordering;
        let mut text = self
            .text
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.answered.load(Ordering::Acquire) {
            drop(text);
            log::info!("RCON: {}", frame.console_text(message));
        } else {
            // `RconConsoleSource.sendSystemMessage`: appended without a separator; the control
            // socket's answer has one message per line.
            if self.control.is_some() && !text.is_empty() {
                text.push('\n');
            }
            if self.colors {
                text.push_str(&frame.console_text(message));
            } else {
                text.push_str(&frame.english(message));
            }
        }
    }

    /// The answer so far; what comes later goes to the log.
    pub fn answer(&self) -> String {
        let mut text = self
            .text
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.answered
            .store(true, std::sync::atomic::Ordering::Release);
        std::mem::take(&mut *text)
    }

    /// The answer so far.
    #[cfg(feature = "test-support")]
    pub fn text(&self) -> String {
        self.text
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

/// What a command block source keeps of its run: its name and the last message.
#[derive(Debug)]
pub struct BlockOutput {
    /// `trackOutput`.
    track: bool,
    /// The block's name (`getName`): the source's display name.
    name: Component,
    /// Its plain text (`getTextName`).
    text: String,
    last: std::sync::Mutex<Option<Component>>,
}

impl BlockOutput {
    pub fn new(track: bool, name: Component) -> Self {
        Self {
            track,
            text: name.plain(),
            name,
            last: std::sync::Mutex::new(None),
        }
    }

    /// The last message the source took.
    pub fn take(&self) -> Option<Component> {
        self.last
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }
}

/// The entity a command runs as (`CommandSourceStack.entity`).
#[derive(Clone, Debug, PartialEq)]
pub struct SourceEntity {
    /// UUID.
    pub uuid: u128,
    /// The world the entity is in.
    pub world: WorldId,
    /// The entity, when it is in the world the command runs on.
    pub id: Option<EntityId>,
    /// Its type.
    pub kind: EntityTypeId,
    /// `getScoreboardName`/`getName`: the player name, else the custom name or the type name.
    pub name: String,
    /// `getCustomName` (no players).
    pub custom: Option<Box<Component>>,
    /// The translation key of `getTypeName` when it is not the type's.
    pub type_key: Option<Box<str>>,
    /// Eye height above the feet.
    pub eye_height: f64,
}

impl SourceEntity {
    /// Whether it is a player.
    pub fn is_player(&self) -> bool {
        self.kind == hybrid_data::entity::ids::PLAYER
    }

    /// `getDisplayName`, made when asked for.
    pub fn display(&self, global: &crate::Parts<'_>) -> Component {
        crate::select::entity_display(
            global,
            self.kind,
            &self.name,
            self.uuid,
            self.custom.as_deref(),
            self.type_key.as_deref(),
        )
    }
}

/// The plugin sender kind and its player or entity for a source: the one who gets the
/// feedback, as Paper's `getBukkitSender`. `execute as` changes only the executing entity, so
/// a player's command stays the player's (its messages and errors go to the player, with its
/// permissions) whoever it runs as; the console, a function or a plugin running a command as
/// an entity (a player too) gives `ENTITY`, which the Open Bukkit Layer turns into a proxied sender
/// whose messages go to the console.
fn plugin_sender_kind(kind: &SourceKind, entity: Option<&SourceEntity>) -> (u32, Option<u128>) {
    match (kind, entity) {
        (SourceKind::CommandBlock(_), _) => (hybrid_abi::commands::sender::COMMAND_BLOCK, None),
        (SourceKind::Player { uuid, .. }, _) => (hybrid_abi::commands::sender::PLAYER, Some(*uuid)),
        (SourceKind::Console | SourceKind::Rcon(_) | SourceKind::Server, Some(e)) => {
            (hybrid_abi::commands::sender::ENTITY, Some(e.uuid))
        }
        (SourceKind::Console | SourceKind::Rcon(_) | SourceKind::Server, None) => {
            (hybrid_abi::commands::sender::CONSOLE, None)
        }
    }
}

/// A command source (`CommandSourceStack`).
#[derive(Debug, Clone)]
pub struct CommandSource {
    /// The server's handle and operator tools, for the suggestions of the operator commands.
    pub frame: Arc<dyn crate::CommandFrame>,
    pub kind: SourceKind,
    /// The sender at creation, independent of changes by execute as, at or positioned.
    sender_location: Option<(u128, hybrid_plugin_host::Location)>,
    /// Permission level 0..=4.
    pub level: u8,
    /// The world the command runs in.
    pub world: WorldId,
    /// Position.
    pub pos: Vec3,
    /// Rotation (`y_rot`, `x_rot`).
    pub rot: (f32, f32),
    /// The entity it runs as.
    pub entity: Option<Arc<SourceEntity>>,
    /// `anchored`.
    pub anchor: Anchor,
    /// No feedback at all (`withSuppressedOutput`).
    pub silent: bool,
    /// Gets the result of the command (`execute store`, function results).
    pub callback: Callback,
    /// Console sources of parity scenarios: the messages as `msg <network JSON>` and (by
    /// [`Callback::Record`]) the results, collected instead of logged.
    pub feedback: Option<Arc<std::sync::Mutex<Vec<String>>>>,
    /// The game data of the packs a reload compiles functions for (their loot tables and
    /// predicates), before the server takes it; `None`: the server's current data.
    pub game: Option<Arc<hybrid_gamedata::GameData>>,
    /// The registry tags of the packs a reload compiles functions for; `None`: the server's.
    pub tags: Option<Arc<crate::systems::RegistryTags>>,
    /// The advancements of the packs a reload compiles functions for (a reloadable registry
    /// that `advancement` arguments parse against); `None`: the server's.
    pub advancements: Option<Arc<hybrid_game::advancements::Advancements>>,
}

impl CommandSource {
    fn player_location(&self, player: u128) -> Option<hybrid_plugin_host::Location> {
        self.sender_location
            .filter(|(uuid, _)| *uuid == player)
            .map(|(_, at)| at)
    }

    /// The parts of the server state this source's commands use.
    pub fn global(&self) -> crate::Parts<'_> {
        self.frame.parts()
    }
}

impl hybrid_command::Source for CommandSource {
    fn permission_level(&self) -> u8 {
        self.level
    }

    fn check_item_component(&self, component: &str, value: &hybrid_nbt::Tag) -> Result<(), String> {
        super::items::encode_component(component, value, &self.global()).map(|_| ())
    }

    /// A player gets the names it may see, all with Paper's
    /// `paper.bypass-visibility.tab-completion`.
    fn online_player_names(&self) -> Vec<String> {
        let global = self.global();
        let players = &global.roster.players;
        let bypasses = || self.has_permission_node("paper.bypass-visibility.tab-completion");
        let shown = match self.uuid() {
            Some(viewer) if players.hides_any() && !bypasses() => players.visible_to(Uuid(viewer)),
            _ => players.snapshot(),
        };
        shown.into_iter().map(|p| p.name).collect()
    }

    fn has_permission_node(&self, node: &str) -> bool {
        match &self.kind {
            SourceKind::Player { uuid, .. } => {
                let operator = self.global().roster.access.op_level(*uuid).is_some();
                self.frame
                    .has_permission(*uuid, node, operator, self.player_location(*uuid))
            }
            SourceKind::Console
            | SourceKind::Rcon(_)
            | SourceKind::Server
            | SourceKind::CommandBlock(_) => true,
        }
    }

    fn permission_node_answer(&self, node: &str) -> Option<bool> {
        match &self.kind {
            SourceKind::Player { uuid, .. } => {
                let operator = self.global().roster.access.op_level(*uuid).is_some();
                self.frame
                    .permission_answer(*uuid, node, operator, self.player_location(*uuid))
            }
            SourceKind::Console
            | SourceKind::Rcon(_)
            | SourceKind::Server
            | SourceKind::CommandBlock(_) => None,
        }
    }

    fn suggest_custom(
        &self,
        provider: &str,
        args: &hybrid_command::Args,
        builder: &mut hybrid_command::SuggestionsBuilder<'_>,
    ) {
        use crate::syntax::suggest;
        // The plugins' providers and those of the server's own commands.
        if self.frame.suggest_server(provider, self, args, builder) {
            return;
        }
        let access = &self.global().roster.access;
        let online = self.global().roster.players.snapshot();
        let names: Vec<String> = match provider {
            suggest::OP_CANDIDATES => online
                .into_iter()
                .filter(|p| access.op_level(p.uuid.0).is_none())
                .map(|p| p.name)
                .collect(),
            suggest::OPS => access.ops().into_iter().map(|o| o.name).collect(),
            suggest::WHITELIST_CANDIDATES => {
                let listed = access.whitelisted_names();
                online
                    .into_iter()
                    .filter(|p| !listed.iter().any(|n| n.eq_ignore_ascii_case(&p.name)))
                    .map(|p| p.name)
                    .collect()
            }
            suggest::WHITELISTED => access.whitelisted_names(),
            suggest::HYBRID_SECONDS | suggest::HYBRID_RADIUS => {
                super::hybrid_help::suggestions(provider)
            }
            suggest::SCORE_HOLDERS => {
                let mut names: Vec<String> = online.into_iter().map(|p| p.name).collect();
                names.extend(
                    self.global()
                        .systems
                        .game
                        .scoreboard()
                        .holders()
                        .filter(|h| !names.iter().any(|n| n == h))
                        .map(str::to_owned)
                        .collect::<Vec<_>>(),
                );
                names
            }
            suggest::TRIGGER_OBJECTIVES => self
                .global()
                .systems
                .game
                .scoreboard()
                .objectives()
                .filter(|o| o.criteria == hybrid_game::scoreboard::CriteriaKind::Trigger)
                .map(|o| o.name.clone())
                .collect(),
            suggest::FUNCTIONS => {
                let library = self.global().systems.game.functions();
                let tags: Vec<String> = library.tag_names().map(|t| format!("#{t}")).collect();
                let names: Vec<&str> = library.names().collect();
                builder.suggest_resource_ids(names.iter().copied());
                builder.suggest_matching(tags.iter().map(String::as_str));
                return;
            }
            suggest::STORAGE => {
                let ids: Vec<String> = self
                    .global()
                    .systems
                    .game
                    .storage()
                    .keys()
                    .cloned()
                    .collect();
                builder.suggest_resource_ids(ids.iter().map(String::as_str));
                return;
            }
            _ => {
                let Some(names) = self.suggest_custom_more(provider, args, builder) else {
                    return;
                };
                names
            }
        };
        builder.suggest_matching(names.iter().map(String::as_str));
    }

    fn validates(
        &self,
        registry: &str,
        value: &hybrid_command::game_values::InlineOrId,
        context: &str,
    ) -> bool {
        use hybrid_command::game_values::InlineOrId;
        use hybrid_game::loot::{ParamSet, Validated};
        let Some(set) = ParamSet::by_name(context) else {
            return true;
        };
        let game = self
            .game
            .clone()
            .unwrap_or_else(|| self.global().world.game());
        let (id, json) = match value {
            InlineOrId::Id(id) => (Some(id.as_str()), None),
            InlineOrId::Inline(tag) => (None, Some(crate::nbt_json::nbt_to_json(tag))),
        };
        let inline = json.as_ref();
        let what = match registry {
            names::registry::LOOT_TABLE => Validated::Table(id, inline),
            names::registry::PREDICATE => Validated::Predicate(id, inline),
            names::registry::ITEM_MODIFIER => Validated::Modifier(id, inline),
            names::registry::CONTEXT_INT_PROVIDER => Validated::Int(id, inline),
            names::registry::CONTEXT_FLOAT_PROVIDER => Validated::Float(id, inline),
            _ => return true,
        };
        game.loot.validates(what, set)
    }

    fn resource_exists(&self, registry: &str, id: &str) -> bool {
        // The reloadable registries of the data packs.
        let game = self
            .game
            .clone()
            .unwrap_or_else(|| self.global().world.game());
        match registry {
            names::registry::LOOT_TABLE => return game.loot.contains(id),
            names::registry::PREDICATE => return game.loot.has_predicate(id),
            names::registry::ITEM_MODIFIER => return game.loot.has_modifier(id),
            names::registry::CONTEXT_INT_PROVIDER => return game.loot.has_int_provider(id),
            names::registry::CONTEXT_FLOAT_PROVIDER => return game.loot.has_float_provider(id),
            names::registry::SLOT_SOURCE => return game.loot.slot_source(id).is_some(),
            names::registry::ADVANCEMENT => {
                return self.advancements().index(id).is_some();
            }
            _ => {}
        }
        match self.global().world.registries.get(registry) {
            Some(entries) => entries.iter().any(|e| e == id),
            None => hybrid_data::registry::Registry::by_name(registry)
                .is_none_or(|r| r.id(id).is_some()),
        }
    }

    fn registry_tags(&self, registry: &str) -> Vec<String> {
        if registry == names::command_argument_type::FUNCTION {
            return self
                .global()
                .systems
                .game
                .functions()
                .tag_names()
                .map(str::to_owned)
                .collect();
        }
        self.tags()
            .get(registry)
            .map(|t| t.keys().cloned().collect())
            .unwrap_or_default()
    }

    fn tag_entries(&self, registry: &str, tag: &str) -> Vec<String> {
        self.tags()
            .get(registry)
            .and_then(|t| t.get(tag))
            .cloned()
            .unwrap_or_default()
    }

    fn objective_names(&self) -> Vec<String> {
        self.global()
            .systems
            .game
            .scoreboard()
            .objectives()
            .map(|o| o.name.clone())
            .collect()
    }

    fn team_names(&self) -> Vec<String> {
        self.global()
            .systems
            .game
            .scoreboard()
            .teams()
            .map(|t| t.name.clone())
            .collect()
    }

    fn registry_entries(&self, registry: &str) -> Vec<String> {
        if registry == names::registry::ADVANCEMENT {
            let set = self.advancements();
            return set.iter().map(|(_, a)| a.id.clone()).collect();
        }
        match self.global().world.registries.get(registry) {
            Some(entries) => entries.clone(),
            None => hybrid_data::registry::Registry::by_name(registry)
                .map(|r| r.entries.iter().map(|e| (*e).to_owned()).collect())
                .unwrap_or_default(),
        }
    }
}

impl CommandSource {
    /// The later providers of `suggest_custom`: their names, or `None` when the provider
    /// suggested itself.
    fn suggest_custom_more(
        &self,
        provider: &str,
        args: &hybrid_command::Args,
        builder: &mut hybrid_command::SuggestionsBuilder<'_>,
    ) -> Option<Vec<String>> {
        use crate::syntax::suggest;
        use hybrid_command::Source as _;
        let access = &self.global().roster.access;
        let names: Vec<String> = match provider {
            suggest::TRIGGERS => {
                let Some(e) = &self.entity else {
                    return None;
                };
                let holder = if e.is_player() {
                    e.name.clone()
                } else {
                    crate::player_list::Uuid(e.uuid).to_string()
                };
                let board = self.global().systems.game.scoreboard();
                board
                    .objectives()
                    .filter(|o| o.criteria == hybrid_game::scoreboard::CriteriaKind::Trigger)
                    .filter(|o| board.score(&holder, &o.name).is_some_and(|s| !s.locked))
                    .map(|o| o.name.clone())
                    .collect()
            }
            suggest::RANDOM_SEQUENCES => self
                .global()
                .systems
                .game
                .random_sequences()
                .ids()
                .map(str::to_owned)
                .collect(),
            suggest::BANNED_PLAYERS => access.bans().into_iter().map(|b| b.name).collect(),
            suggest::BANNED_IPS => access.ip_bans().into_iter().map(|b| b.ip).collect(),
            suggest::SCHEDULED | suggest::STOPWATCHES => {
                let ids: Vec<String> = if provider == suggest::SCHEDULED {
                    let queue = self.global().systems.game.scheduled();
                    queue
                        .ids()
                        .filter(|id| !id.starts_with('#'))
                        .map(str::to_owned)
                        .collect()
                } else {
                    let stopwatches = self.global().systems.game.stopwatches();
                    stopwatches.ids().map(str::to_owned).collect()
                };
                builder.suggest_resource_ids(ids.iter().map(String::as_str));
                return None;
            }
            suggest::TEST_INSTANCES => {
                builder.suggest_resource_ids(
                    self.registry_entries(names::registry::TEST_INSTANCE)
                        .iter()
                        .map(String::as_str),
                );
                return None;
            }
            suggest::SELECTED_PACKS | suggest::UNSELECTED_PACKS => {
                let packs = &self.global().systems.packs;
                let repo = packs.repository();
                if provider == suggest::SELECTED_PACKS {
                    repo.selected()
                        .iter()
                        .map(|id| super::pack_cmd::escape_if_required(id))
                        .collect()
                } else {
                    repo.available()
                        .filter(|p| {
                            hybrid_datapack::repository::features_allowed(
                                &p.features,
                                &packs.features,
                            ) && !repo.is_selected(&p.id)
                        })
                        .map(|p| super::pack_cmd::escape_if_required(&p.id))
                        .collect()
                }
            }
            suggest::ADVANCEMENT_CRITERIA => {
                let set = self.global().systems.game.advancements();
                args.identifier("advancement")
                    .and_then(|id| set.get(set.index(id)?))
                    .map(|a| a.criteria.iter().map(|c| c.name.clone()).collect())
                    .unwrap_or_default()
            }
            suggest::LEARNABLE_RECIPES => {
                // The book holds the recipes with displays: special recipes have none.
                let game = self
                    .game
                    .clone()
                    .unwrap_or_else(|| self.global().world.game());
                builder.suggest_resource_ids(game.recipes.book.recipe_ids());
                return None;
            }
            suggest::TIMELINES => {
                builder.suggest_resource_ids(
                    self.registry_entries(names::registry::TIMELINE)
                        .iter()
                        .map(String::as_str),
                );
                return None;
            }
            _ => Vec::new(),
        };
        Some(names)
    }

    /// The source as a plugin command sender.
    pub fn plugin_sender(&self) -> hybrid_plugin_host::Sender {
        let (kind, player) = plugin_sender_kind(&self.kind, self.entity.as_deref());
        hybrid_plugin_host::Sender {
            kind,
            player,
            world: Some(u32::from(self.world.0)),
            pos: [self.pos.x, self.pos.y, self.pos.z],
            answer: match &self.kind {
                SourceKind::Rcon(out) => out.id(),
                _ => 0,
            },
        }
    }

    /// A source with the defaults of `CommandSourceStack`'s constructor.
    #[allow(
        clippy::too_many_arguments,
        reason = "shared state and frame are separate parameters"
    )]
    pub fn new(
        frame: Arc<dyn crate::CommandFrame>,
        kind: SourceKind,
        level: u8,
        world: WorldId,
        pos: Vec3,
        rot: (f32, f32),
        entity: Option<SourceEntity>,
    ) -> CommandSource {
        let sender_location = match &kind {
            SourceKind::Player { uuid, .. } => Some((
                *uuid,
                hybrid_plugin_host::Location {
                    world: u32::from(world.0),
                    pos: [pos.x, pos.y, pos.z],
                    yaw: rot.0,
                    pitch: rot.1,
                },
            )),
            _ => None,
        };
        CommandSource {
            frame,
            sender_location,
            kind,
            level,
            world,
            pos,
            rot,
            entity: entity.map(Arc::new),
            anchor: Anchor::Feet,
            silent: false,
            callback: Callback::Empty,
            feedback: None,
            game: None,
            tags: None,
            advancements: None,
        }
    }

    /// The advancements commands parse against: a reload's new ones, else the server's.
    fn advancements(&self) -> Arc<hybrid_game::advancements::Advancements> {
        self.advancements
            .clone()
            .unwrap_or_else(|| self.global().systems.game.advancements())
    }

    /// The registry tags commands parse against: a reload's new ones, else the server's.
    fn tags(&self) -> Arc<crate::systems::RegistryTags> {
        self.tags
            .clone()
            .unwrap_or_else(|| self.global().systems.game.tags())
    }

    /// `EntityAnchorArgument.Anchor.apply(source)`: the position, or the entity's eyes.
    pub fn anchor_pos(&self) -> Vec3 {
        match (self.anchor, &self.entity) {
            (Anchor::Eyes, Some(e)) => self.pos + Vec3::new(0.0, e.eye_height, 0.0),
            _ => self.pos,
        }
    }

    /// The player's UUID, if the source runs as a player (`getPlayer`).
    pub fn uuid(&self) -> Option<u128> {
        self.entity
            .as_ref()
            .filter(|e| e.is_player())
            .map(|e| e.uuid)
    }

    /// The UUID of the player that gets the feedback.
    pub fn receiver_uuid(&self) -> Option<u128> {
        match &self.kind {
            SourceKind::Player { uuid, .. } => Some(*uuid),
            SourceKind::Console
            | SourceKind::Rcon(_)
            | SourceKind::Server
            | SourceKind::CommandBlock(_) => None,
        }
    }

    /// `getDisplayName`: the entity's display name, the player's, or `Server`.
    pub fn display_name(&self, global: &crate::Parts<'_>) -> Component {
        if let Some(e) = &self.entity {
            return e.display(global);
        }
        match &self.kind {
            SourceKind::Player { uuid, name, .. } => display_name(name, *uuid),
            SourceKind::Console | SourceKind::Server => Component::text("Server"),
            SourceKind::Rcon(_) => Component::text("Rcon"),
            SourceKind::CommandBlock(out) => out.name.clone(),
        }
    }

    /// The name chat messages of the source bind (`/me`, `/say`, `/msg`, `/teammsg`): a
    /// player's name a plugin gave it for chat ([`crate::chat::chat_name`]), else
    /// [`Self::display_name`].
    pub fn chat_name(&self, global: &crate::Parts<'_>) -> Component {
        let player = match (&self.entity, &self.kind) {
            (Some(e), _) => e.is_player().then_some(e.uuid),
            (None, SourceKind::Player { uuid, .. }) => Some(*uuid),
            (None, _) => None,
        };
        player
            .and_then(|uuid| {
                global
                    .roster
                    .players
                    .chat_name(crate::player_list::Uuid(uuid))
            })
            .unwrap_or_else(|| self.display_name(global))
    }

    /// `getTextName`.
    pub fn text_name(&self) -> &str {
        if let Some(e) = &self.entity {
            return &e.name;
        }
        match &self.kind {
            SourceKind::Player { name, .. } => name,
            SourceKind::Console | SourceKind::Server => "Server",
            SourceKind::Rcon(_) => "Rcon",
            SourceKind::CommandBlock(out) => &out.text,
        }
    }

    /// `withCallback`.
    #[must_use]
    pub fn with_callback(&self, callback: Callback) -> CommandSource {
        CommandSource {
            callback,
            ..self.clone()
        }
    }

    /// `sendSystemMessage`: to the player (if it accepts system messages) or the log.
    pub fn send_system(&self, global: &Parts<'_>, message: Component) {
        if self.silent {
            return;
        }
        match &self.kind {
            SourceKind::Player { uuid, sink, .. } => {
                let accepts =
                    global
                        .roster
                        .players
                        .connection(Uuid(*uuid))
                        .is_none_or(|(_, inbox)| {
                            inbox
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                                .accepts_system(false)
                        });
                if accepts {
                    sink.send(&SystemChat {
                        content: message,
                        overlay: false,
                    });
                }
            }
            // `MinecraftServer.sendSystemMessage`.
            SourceKind::Console => match &self.feedback {
                Some(feedback) => feedback
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(format!("msg {}", message.to_json_string())),
                None => log::info!("System chat: {}", self.frame.console_text(&message)),
            },
            SourceKind::Rcon(out) => out.push(&*self.frame, &message),
            SourceKind::Server => {}
            // `CloseableCommandBlockSource.sendSystemMessage`: the block's last output.
            SourceKind::CommandBlock(out) => {
                if out.track {
                    *out.last
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(message);
                }
            }
        }
    }

    /// The game rules of the world the command runs in.
    fn rules<'g>(&self, global: &Parts<'g>) -> &'g hybrid_game::survival::GameRules {
        &global.world.values(self.world).rules
    }

    /// `CommandSource.acceptsSuccess`: players by `send_command_feedback`, command blocks
    /// that track their output by it too.
    fn accepts_success(&self, global: &Parts<'_>) -> bool {
        let feedback = || self.rules(global).bool(Rule::SEND_COMMAND_FEEDBACK);
        match &self.kind {
            SourceKind::Player { .. } => feedback(),
            SourceKind::Console | SourceKind::Rcon(_) => true,
            SourceKind::Server => false,
            SourceKind::CommandBlock(out) => out.track && feedback(),
        }
    }

    /// `CommandSource.shouldInformAdmins`.
    fn informs_admins(&self, global: &Parts<'_>) -> bool {
        match &self.kind {
            SourceKind::Console | SourceKind::Rcon(_) => self.frame.broadcasts_to_ops(&self.kind),
            SourceKind::Player { .. } => true,
            SourceKind::Server => false,
            SourceKind::CommandBlock(out) => {
                out.track && self.rules(global).bool(Rule::COMMAND_BLOCK_OUTPUT)
            }
        }
    }

    /// `sendSuccess`: feedback to the source if it accepts it and, when `inform_admins` and
    /// the source informs admins, `broadcastToAdmins`: a gray italic note to the other
    /// operators (by `send_command_feedback`) and the log (by `log_admin_commands`, not for
    /// the console itself).
    pub fn send_success(&self, global: &Parts<'_>, message: Component, inform_admins: bool) {
        if self.silent {
            return;
        }
        let broadcast = inform_admins && self.informs_admins(global);
        if self.accepts_success(global) {
            self.send_system(global, message.clone());
        }
        if !broadcast {
            return;
        }
        let broadcast =
            Component::translatable("chat.type.admin", vec![self.display_name(global), message])
                .color(Color::Named(NamedColor::Gray))
                .italic(true);
        let (feedback, log_admin) = {
            let rules = self.rules(global);
            (
                rules.bool(Rule::SEND_COMMAND_FEEDBACK),
                rules.bool(Rule::LOG_ADMIN_COMMANDS),
            )
        };
        let own = self.receiver_uuid();
        if feedback {
            for entry in global.roster.players.snapshot() {
                if Some(entry.uuid.0) != own
                    && global.roster.access.op_level(entry.uuid.0).is_some()
                {
                    let accepts = entry
                        .inbox
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .accepts_system(false);
                    if accepts {
                        entry.sink.send(&SystemChat {
                            content: broadcast.clone(),
                            overlay: false,
                        });
                    }
                }
            }
        }
        if log_admin && !matches!(self.kind, SourceKind::Console) {
            log::info!("System chat: {}", self.frame.console_text(&broadcast));
        }
    }

    /// `sendFailure`: the message in red, if the source accepts failures (command blocks only
    /// while they track their output).
    pub fn send_failure(&self, global: &Parts<'_>, message: Component) {
        if let SourceKind::CommandBlock(out) = &self.kind
            && !out.track
        {
            return;
        }
        self.send_system(
            global,
            Component::empty()
                .append(message)
                .color(Color::Named(NamedColor::Red)),
        );
    }
}

impl std::fmt::Debug for SourceKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Player { uuid, name, .. } => f
                .debug_struct("Player")
                .field("uuid", uuid)
                .field("name", name)
                .finish_non_exhaustive(),
            Self::Console => f.write_str("Console"),
            Self::Rcon(out) => f.debug_tuple("Rcon").field(out).finish(),
            Self::Server => f.write_str("Server"),
            Self::CommandBlock(out) => f.debug_tuple("CommandBlock").field(out).finish(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_abi::commands::sender;

    struct NullSink;

    impl PacketSink for NullSink {
        fn send_body(&self, _: Vec<u8>) -> bool {
            false
        }
        fn send_shared(&self, _: &Arc<hybrid_protocol::SharedPacket>) -> bool {
            false
        }
        fn close(&self) {}
        fn is_closed(&self) -> bool {
            true
        }
        fn latency_ms(&self) -> u32 {
            0
        }
    }

    fn entity(uuid: u128, kind: EntityTypeId) -> SourceEntity {
        SourceEntity {
            uuid,
            world: WorldId(0),
            id: None,
            kind,
            name: String::new(),
            custom: None,
            type_key: None,
            eye_height: 1.62,
        }
    }

    fn player(uuid: u128) -> SourceKind {
        SourceKind::Player {
            uuid,
            name: "Caller".to_owned(),
            sink: Arc::new(NullSink),
        }
    }

    /// `execute as` another player or a mob keeps a player's plugin command (its messages,
    /// errors and permissions) with that player (#628).
    #[test]
    fn plugin_commands_of_a_player_stay_with_the_player() {
        use hybrid_data::entity::ids::{ENDERMITE, PLAYER};
        let (caller, other) = (1, 2);
        let own = entity(caller, PLAYER);
        assert_eq!(
            plugin_sender_kind(&player(caller), Some(&own)),
            (sender::PLAYER, Some(caller))
        );
        let as_other = entity(other, PLAYER);
        assert_eq!(
            plugin_sender_kind(&player(caller), Some(&as_other)),
            (sender::PLAYER, Some(caller))
        );
        let as_mob = entity(other, ENDERMITE);
        assert_eq!(
            plugin_sender_kind(&player(caller), Some(&as_mob)),
            (sender::PLAYER, Some(caller))
        );
        // The console's `execute as <player>`: proxied, feedback to the console.
        assert_eq!(
            plugin_sender_kind(&SourceKind::Console, Some(&as_other)),
            (sender::ENTITY, Some(other))
        );
        assert_eq!(
            plugin_sender_kind(&SourceKind::Server, None),
            (sender::CONSOLE, None)
        );
    }
}
