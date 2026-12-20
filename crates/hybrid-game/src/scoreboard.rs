//! The scoreboard: objectives, scores, display slots and teams (Vanilla's `Scoreboard`,
//! `Objective`, `Score`, `PlayerTeam`). Pure data; every change is recorded as a
//! [`ScoreEvent`] the server turns into packets (`ServerScoreboard`) and a dirty flag for saving.

use std::collections::BTreeMap;

use hybrid_base::hash::FxHashMap;
use hybrid_protocol::text::Component;

mod save;

pub use save::{slot_by_name, slot_name};

/// How an objective is shown (`ObjectiveCriteria.RenderType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderType {
    /// `integer`.
    #[default]
    Integer,
    /// `hearts`.
    Hearts,
}

impl RenderType {
    /// The serialized name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Integer => "integer",
            Self::Hearts => "hearts",
        }
    }

    /// By serialized name.
    pub fn by_name(name: &str) -> Option<Self> {
        match name {
            "integer" => Some(Self::Integer),
            "hearts" => Some(Self::Hearts),
            _ => None,
        }
    }
}

/// How a score is shown (`NumberFormat`).
pub use hybrid_protocol::packets::play::clientbound::NumberFormat;

/// What feeds an objective (`ObjectiveCriteria`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CriteriaKind {
    /// `dummy`.
    Dummy,
    /// `trigger`.
    Trigger,
    /// `deathCount`.
    DeathCount,
    /// `playerKillCount`.
    PlayerKillCount,
    /// `totalKillCount`.
    TotalKillCount,
    /// `health`.
    Health,
    /// `food`.
    Food,
    /// `air`.
    Air,
    /// `armor`.
    Armor,
    /// `xp`.
    Experience,
    /// `level`.
    Level,
    /// `teamkill.<color>`: the `ChatFormatting` colour id.
    TeamKill(u8),
    /// `killedByTeam.<color>`.
    KilledByTeam(u8),
    /// `<stat type>:<value>` with both ids written `namespace.path`.
    Stat(String),
}

/// The colour names of `ChatFormatting` 0..=15.
pub const COLOR_NAMES: [&str; 16] = [
    "black",
    "dark_blue",
    "dark_green",
    "dark_aqua",
    "dark_red",
    "dark_purple",
    "gold",
    "gray",
    "dark_gray",
    "blue",
    "green",
    "aqua",
    "red",
    "light_purple",
    "yellow",
    "white",
];

/// The colour id of a `ChatFormatting` colour name.
pub fn color_id(name: &str) -> Option<u8> {
    COLOR_NAMES
        .iter()
        .position(|n| *n == name)
        .and_then(|i| u8::try_from(i).ok())
}

impl CriteriaKind {
    /// By name (`ObjectiveCriteria.byName`), statistics as `<type>:<value>`.
    pub fn by_name(name: &str) -> Option<Self> {
        Some(match name {
            "dummy" => Self::Dummy,
            "trigger" => Self::Trigger,
            "deathCount" => Self::DeathCount,
            "playerKillCount" => Self::PlayerKillCount,
            "totalKillCount" => Self::TotalKillCount,
            "health" => Self::Health,
            "food" => Self::Food,
            "air" => Self::Air,
            "armor" => Self::Armor,
            "xp" => Self::Experience,
            "level" => Self::Level,
            _ => {
                if let Some(c) = name.strip_prefix("teamkill.") {
                    return color_id(c).map(Self::TeamKill);
                }
                if let Some(c) = name.strip_prefix("killedByTeam.") {
                    return color_id(c).map(Self::KilledByTeam);
                }
                // A statistic of a known type and value, under its canonical name.
                return crate::stats::Stat::by_criteria_name(name).map(|s| Self::Stat(s.name()));
            }
        })
    }

    /// The name.
    pub fn name(&self) -> String {
        match self {
            Self::Dummy => "dummy".into(),
            Self::Trigger => "trigger".into(),
            Self::DeathCount => "deathCount".into(),
            Self::PlayerKillCount => "playerKillCount".into(),
            Self::TotalKillCount => "totalKillCount".into(),
            Self::Health => "health".into(),
            Self::Food => "food".into(),
            Self::Air => "air".into(),
            Self::Armor => "armor".into(),
            Self::Experience => "xp".into(),
            Self::Level => "level".into(),
            Self::TeamKill(c) => format!("teamkill.{}", color_name(*c)),
            Self::KilledByTeam(c) => format!("killedByTeam.{}", color_name(*c)),
            Self::Stat(s) => s.clone(),
        }
    }

    /// Whether commands may not change its scores.
    pub fn is_read_only(&self) -> bool {
        matches!(
            self,
            Self::Health | Self::Food | Self::Air | Self::Armor | Self::Experience | Self::Level
        )
    }

    /// The default render type.
    pub fn default_render_type(&self) -> RenderType {
        if *self == Self::Health {
            RenderType::Hearts
        } else {
            RenderType::Integer
        }
    }
}

fn color_name(id: u8) -> &'static str {
    COLOR_NAMES.get(usize::from(id)).copied().unwrap_or("white")
}

/// An objective.
#[derive(Debug, Clone, PartialEq)]
pub struct Objective {
    /// Name.
    pub name: String,
    /// Criteria.
    pub criteria: CriteriaKind,
    /// Display name.
    pub display_name: Component,
    /// Render type.
    pub render_type: RenderType,
    /// Score display names follow the holders' display names.
    pub display_auto_update: bool,
    /// Number format.
    pub number_format: Option<NumberFormat>,
}

impl Objective {
    /// `getFormattedDisplayName`: the display name with a hover of the name, in brackets.
    pub fn formatted_display_name(&self) -> Component {
        use hybrid_protocol::text::HoverEvent;
        // `ComponentUtils.wrapInSquareBrackets`.
        Component::translatable(
            "chat.square_brackets",
            vec![
                self.display_name
                    .clone()
                    .hover(HoverEvent::ShowText(Component::text(self.name.as_str()))),
            ],
        )
    }
}

/// A score.
#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    /// Value.
    pub value: i32,
    /// For `trigger` objectives: locked until `scoreboard players enable`.
    pub locked: bool,
    /// Display name override.
    pub display: Option<Component>,
    /// Number format override.
    pub number_format: Option<NumberFormat>,
}

impl Default for Score {
    fn default() -> Self {
        Score {
            value: 0,
            locked: true,
            display: None,
            number_format: None,
        }
    }
}

/// `Team.Visibility`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Visibility {
    /// `always`.
    #[default]
    Always,
    /// `never`.
    Never,
    /// `hideForOtherTeams`.
    HideForOtherTeams,
    /// `hideForOwnTeam`.
    HideForOwnTeam,
}

impl Visibility {
    /// All, in id order.
    pub const ALL: [Visibility; 4] = [
        Self::Always,
        Self::Never,
        Self::HideForOtherTeams,
        Self::HideForOwnTeam,
    ];

    /// The name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Never => "never",
            Self::HideForOtherTeams => "hideForOtherTeams",
            Self::HideForOwnTeam => "hideForOwnTeam",
        }
    }

    /// The network id.
    pub fn id(self) -> i32 {
        match self {
            Self::Always => 0,
            Self::Never => 1,
            Self::HideForOtherTeams => 2,
            Self::HideForOwnTeam => 3,
        }
    }

    /// By name.
    pub fn by_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.name() == name)
    }
}

/// `Team.CollisionRule`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CollisionRule {
    /// `always`.
    #[default]
    Always,
    /// `never`.
    Never,
    /// `pushOtherTeams`.
    PushOtherTeams,
    /// `pushOwnTeam`.
    PushOwnTeam,
}

impl CollisionRule {
    /// All, in id order.
    pub const ALL: [CollisionRule; 4] = [
        Self::Always,
        Self::Never,
        Self::PushOtherTeams,
        Self::PushOwnTeam,
    ];

    /// The name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Never => "never",
            Self::PushOtherTeams => "pushOtherTeams",
            Self::PushOwnTeam => "pushOwnTeam",
        }
    }

    /// The network id.
    pub fn id(self) -> i32 {
        match self {
            Self::Always => 0,
            Self::Never => 1,
            Self::PushOtherTeams => 2,
            Self::PushOwnTeam => 3,
        }
    }

    /// By name.
    pub fn by_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.name() == name)
    }
}

/// A team (`PlayerTeam`).
#[derive(Debug, Clone, PartialEq)]
pub struct Team {
    /// Name.
    pub name: String,
    /// Display name.
    pub display_name: Component,
    /// Prefix of member names.
    pub prefix: Component,
    /// Suffix of member names.
    pub suffix: Component,
    /// `ChatFormatting` colour id, `None` = reset.
    pub color: Option<u8>,
    /// `friendlyFire`.
    pub allow_friendly_fire: bool,
    /// `seeFriendlyInvisibles`.
    pub see_friendly_invisibles: bool,
    /// `nametagVisibility`.
    pub nametag_visibility: Visibility,
    /// `deathMessageVisibility`.
    pub death_message_visibility: Visibility,
    /// `collisionRule`.
    pub collision_rule: CollisionRule,
    /// Members in join order.
    pub players: Vec<String>,
}

impl Team {
    /// A team with Vanilla's defaults.
    pub fn new(name: &str) -> Team {
        Team {
            name: name.to_owned(),
            display_name: Component::text(name),
            prefix: Component::empty(),
            suffix: Component::empty(),
            color: None,
            allow_friendly_fire: true,
            see_friendly_invisibles: true,
            nametag_visibility: Visibility::Always,
            death_message_visibility: Visibility::Always,
            collision_rule: CollisionRule::Always,
            players: Vec::new(),
        }
    }

    /// The options byte of the team packet.
    pub fn pack_options(&self) -> u8 {
        u8::from(self.allow_friendly_fire) | (u8::from(self.see_friendly_invisibles) << 1)
    }

    /// `PlayerTeam.applyColor`.
    fn apply_color(&self, c: Component) -> Component {
        match self.color.and_then(named_color) {
            Some(color) => c.color(hybrid_protocol::text::Color::Named(color)),
            None => c,
        }
    }

    /// `getFormattedDisplayName`: the display name with the name as hover and insertion, in
    /// `chat.square_brackets`, in the team colour.
    pub fn formatted_display_name(&self) -> Component {
        use hybrid_protocol::text::HoverEvent;
        let inner = self
            .display_name
            .clone()
            .hover(HoverEvent::ShowText(Component::text(self.name.as_str())))
            .insertion(self.name.clone());
        self.apply_color(Component::translatable("chat.square_brackets", vec![inner]))
    }

    /// `PlayerTeam.getFormattedName`: prefix, name, suffix, in the team colour.
    pub fn format_name(&self, name: Component) -> Component {
        self.apply_color(
            Component::empty()
                .append(self.prefix.clone())
                .append(name)
                .append(self.suffix.clone()),
        )
    }
}

/// What the game needs of a holder's team (`Entity.getTeam`): its name (teams are the same
/// when their names are, `Team.isAlliedTo`) and `isAllowFriendlyFire`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamFacts {
    pub name: Box<str>,
    pub friendly_fire: bool,
}

impl Team {
    /// The facts the game reads of this team.
    pub fn facts(&self) -> TeamFacts {
        TeamFacts {
            name: self.name.as_str().into(),
            friendly_fire: self.allow_friendly_fire,
        }
    }
}

/// The teams and collision rules of the score holders in a team, for `pushEntities`
/// (`EntitySelector.pushableBy`); a snapshot taken once per tick ([`Scoreboard::team_push`]).
#[derive(Debug, Default, Clone)]
pub struct TeamPush {
    /// Team (index) and rule of the players, by name.
    names: FxHashMap<Box<str>, (u32, CollisionRule)>,
    /// Team (index) and rule of the other entities, by UUID.
    uuids: FxHashMap<u128, (u32, CollisionRule)>,
}

impl TeamPush {
    /// The team of a player (by name) or another entity (by UUID).
    pub fn team(&self, player_name: Option<&str>, uuid: u128) -> Option<(u32, CollisionRule)> {
        match player_name {
            Some(name) => self.names.get(name).copied(),
            None => self.uuids.get(&uuid).copied(),
        }
    }

    /// `EntitySelector.pushableBy(own)` of `their`, the team part.
    pub fn may_push(
        own: Option<(u32, CollisionRule)>,
        their: Option<(u32, CollisionRule)>,
    ) -> bool {
        let own_rule = own.map_or(CollisionRule::Always, |t| t.1);
        let their_rule = their.map_or(CollisionRule::Always, |t| t.1);
        if own_rule == CollisionRule::Never || their_rule == CollisionRule::Never {
            return false;
        }
        let same_team = own.is_some_and(|o| their.is_some_and(|t| t.0 == o.0));
        if (own_rule == CollisionRule::PushOwnTeam || their_rule == CollisionRule::PushOwnTeam)
            && same_team
        {
            return false;
        }
        (own_rule != CollisionRule::PushOtherTeams && their_rule != CollisionRule::PushOtherTeams)
            || same_team
    }
}

/// A holder in the dashed UUID form entities join teams with.
fn uuid_holder(holder: &str) -> Option<u128> {
    let b = holder.as_bytes();
    if b.len() != 36 || [8, 13, 18, 23].iter().any(|&i| b[i] != b'-') {
        return None;
    }
    let hex: String = holder.chars().filter(|&c| c != '-').collect();
    u128::from_str_radix(&hex, 16).ok()
}

/// The named text colour of a `ChatFormatting` colour id.
pub fn named_color(id: u8) -> Option<hybrid_protocol::text::NamedColor> {
    hybrid_protocol::text::NamedColor::from_name(color_name(id))
}

/// A change of the scoreboard the server sends to players.
#[derive(Debug, Clone, PartialEq)]
pub enum ScoreEvent {
    /// `onObjectiveAdded`.
    ObjectiveAdded(String),
    /// `onObjectiveChanged`.
    ObjectiveChanged(Box<Objective>),
    /// `onObjectiveRemoved` (with its objective as it was).
    ObjectiveRemoved(Box<Objective>),
    /// `onScoreChanged`, with the score as it was then (the packet carries that). Only for
    /// objectives in a display slot: no client tracks the others.
    ScoreChanged {
        holder: String,
        objective: String,
        score: Box<Score>,
    },
    /// `onPlayerScoreRemoved`.
    ScoreRemoved { holder: String, objective: String },
    /// `onPlayerRemoved`: all scores of the holder.
    HolderRemoved(String),
    /// `setDisplayObjective`: the slot id and its new objective.
    DisplaySlot { slot: u8, objective: Option<String> },
    /// `onTeamAdded`.
    TeamAdded(Box<Team>),
    /// `onTeamChanged`.
    TeamChanged(Box<Team>),
    /// `onTeamRemoved`.
    TeamRemoved(String),
    /// `addPlayerToTeam`.
    TeamJoined { team: String, holder: String },
    /// `removePlayerFromTeam`.
    TeamLeft { team: String, holder: String },
}

/// Display slots: list, sidebar, below name and the 16 team sidebars.
pub const DISPLAY_SLOTS: usize = 19;

/// The keys of a fastutil `Object2ObjectOpenHashMap<String, _>(16, f)` as it lays them
/// out (linear probing over `HashCommon.mix(hashCode)`, growing and shrinking like fastutil),
/// so iteration (from the last slot down) gives Vanilla's order of `playerScores` and
/// `objectivesByName` (`f` = 0.5) and `teamsByName` (the default 0.75).
#[derive(Debug, Clone)]
struct HolderTable {
    slots: Vec<Option<String>>,
    size: usize,
    /// The load factor 0.75 instead of 0.5.
    three_quarters: bool,
}

impl Default for HolderTable {
    fn default() -> Self {
        HolderTable {
            slots: vec![None; Self::MIN_SLOTS],
            size: 0,
            three_quarters: false,
        }
    }
}

impl HolderTable {
    /// `arraySize(16, f)` for both load factors.
    const MIN_SLOTS: usize = 32;

    /// A table with the default load factor 0.75 (`new Object2ObjectOpenHashMap()`).
    fn default_load() -> Self {
        HolderTable {
            three_quarters: true,
            ..HolderTable::default()
        }
    }

    /// `arraySize(expected, f)`.
    fn array_size(&self, expected: usize) -> usize {
        let n = if self.three_quarters {
            (expected * 4).div_ceil(3)
        } else {
            expected * 2
        };
        n.next_power_of_two().max(2)
    }

    /// `HashCommon.mix(String.hashCode())`.
    fn mix(key: &str) -> u32 {
        let h = key
            .encode_utf16()
            .fold(0u32, |h, c| h.wrapping_mul(31).wrapping_add(u32::from(c)));
        let h = h.wrapping_mul(0x9E37_79B9);
        h ^ (h >> 16)
    }

    fn mask(&self) -> usize {
        self.slots.len() - 1
    }

    /// `maxFill(n, f)`.
    fn max_fill(&self) -> usize {
        let n = self.slots.len();
        let fill = if self.three_quarters {
            (n * 3).div_ceil(4)
        } else {
            n / 2
        };
        fill.min(n - 1)
    }

    fn find(&self, key: &str) -> Result<usize, usize> {
        let mask = self.mask();
        let mut pos = Self::mix(key) as usize & mask;
        loop {
            match &self.slots[pos] {
                None => return Err(pos),
                Some(k) if k == key => return Ok(pos),
                Some(_) => pos = (pos + 1) & mask,
            }
        }
    }

    fn insert(&mut self, key: &str) {
        let Err(pos) = self.find(key) else {
            return;
        };
        self.slots[pos] = Some(key.to_owned());
        let was = self.size;
        self.size += 1;
        if was >= self.max_fill() {
            self.rehash(self.array_size(self.size + 1));
        }
    }

    fn remove(&mut self, key: &str) {
        let Ok(mut pos) = self.find(key) else {
            return;
        };
        self.size -= 1;
        // `shiftKeys`.
        let mask = self.mask();
        loop {
            let last = pos;
            pos = (last + 1) & mask;
            loop {
                let Some(curr) = &self.slots[pos] else {
                    self.slots[last] = None;
                    if self.slots.len() > Self::MIN_SLOTS && self.size < self.max_fill() / 4 {
                        self.rehash(self.slots.len() / 2);
                    }
                    return;
                };
                let slot = Self::mix(curr) as usize & mask;
                let stop = if last <= pos {
                    last >= slot || slot > pos
                } else {
                    last >= slot && slot > pos
                };
                if stop {
                    break;
                }
                pos = (pos + 1) & mask;
            }
            self.slots[last] = self.slots[pos].take();
        }
    }

    /// `rehash(newN)`: the old slots from the last down into the new table.
    fn rehash(&mut self, n: usize) {
        let old = std::mem::replace(&mut self.slots, vec![None; n]);
        let mask = n - 1;
        for key in old.into_iter().rev().flatten() {
            let mut pos = Self::mix(&key) as usize & mask;
            while self.slots[pos].is_some() {
                pos = (pos + 1) & mask;
            }
            self.slots[pos] = Some(key);
        }
    }

    /// The keys in iterator and `forEach` order: from the last slot down.
    fn iter(&self) -> impl Iterator<Item = &str> {
        self.slots.iter().rev().flatten().map(String::as_str)
    }

    /// The keys in stream (spliterator) order: from the first slot up.
    fn iter_ascending(&self) -> impl Iterator<Item = &str> {
        self.slots.iter().flatten().map(String::as_str)
    }
}

/// The [`HolderTable`] of `teamsByName` (load factor 0.75).
#[derive(Debug, Clone)]
struct TeamTable(HolderTable);

impl Default for TeamTable {
    fn default() -> Self {
        TeamTable(HolderTable::default_load())
    }
}

/// The scores of a holder, sorted by objective name.
#[derive(Debug, Default)]
pub struct HolderScores(Vec<(String, Score)>);

/// Where a [`Scoreboard`] last had something of fixed names: an objective, or a holder's
/// scores and the score of an objective in them. Every use checks the names there first and
/// looks up by name when they differ, so a stale hint only costs that lookup. Shared hints
/// (function lines run by several worlds) are relaxed atomics.
#[derive(Debug)]
pub struct Hint(std::sync::atomic::AtomicU64);

impl Default for Hint {
    fn default() -> Self {
        Hint(std::sync::atomic::AtomicU64::new(u64::MAX))
    }
}

impl Hint {
    fn get(&self) -> (usize, usize) {
        let v = self.0.load(std::sync::atomic::Ordering::Relaxed);
        ((v >> 32) as usize, (v & 0xffff_ffff) as usize)
    }

    fn set(&self, i: usize, j: usize) {
        if let (Ok(i), Ok(j)) = (u32::try_from(i), u32::try_from(j)) {
            let v = (u64::from(i) << 32) | u64::from(j);
            self.0.store(v, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

impl HolderScores {
    fn find(&self, objective: &str) -> Result<usize, usize> {
        self.0.binary_search_by(|(o, _)| o.as_str().cmp(objective))
    }

    /// The score in an objective.
    pub fn get(&self, objective: &str) -> Option<&Score> {
        let i = self.find(objective).ok()?;
        self.0.get(i).map(|(_, s)| s)
    }

    /// The scores by objective name, in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&String, &Score)> {
        self.0.iter().map(|(o, s)| (o, s))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn remove(&mut self, objective: &str) -> Option<Score> {
        let i = self.find(objective).ok()?;
        Some(self.0.remove(i).1)
    }

    /// Where the score in an objective is, made when missing, and whether it is new.
    fn slot(&mut self, objective: &str) -> (usize, bool) {
        match self.find(objective) {
            Ok(i) => (i, false),
            Err(i) => {
                self.0.insert(i, (objective.to_owned(), Score::default()));
                (i, true)
            }
        }
    }
}

/// The scoreboard of the server.
#[derive(Debug, Default)]
pub struct Scoreboard {
    /// The objectives in creation order (the save order).
    objectives: Vec<Objective>,
    /// Where each objective is in `objectives`.
    objective_index: FxHashMap<String, usize>,
    /// The objective names as `objectivesByName` (a fastutil open hash map) orders them.
    objective_table: HolderTable,
    /// Where each holder's scores are in `holder_scores`.
    holder_index: FxHashMap<String, usize>,
    /// The holders with their scores, in no particular order ([`Scoreboard::holder_order`]
    /// orders them).
    holder_scores: Vec<(String, HolderScores)>,
    /// The holders as `playerScores` (a fastutil open hash map) orders them.
    holder_order: HolderTable,
    display: [Option<String>; DISPLAY_SLOTS],
    teams: BTreeMap<String, Team>,
    team_order: Vec<String>,
    /// The team names as `teamsByName` (a fastutil open hash map) orders them.
    team_table: TeamTable,
    team_of: FxHashMap<String, String>,
    /// How often each holder's team membership or team changed (`ServerScoreboard`'s
    /// `updatePlayerWaypoint` / `updateTeamWaypoints`): the locator bar remakes a player's
    /// connections when its count moves.
    team_changes: FxHashMap<String, u32>,
    events: Vec<ScoreEvent>,
    dirty: bool,
}

impl Scoreboard {
    /// An empty scoreboard.
    pub fn new() -> Scoreboard {
        Scoreboard::default()
    }

    fn changed(&mut self, event: ScoreEvent) {
        self.events.push(event);
        self.dirty = true;
    }

    fn score_changed(&mut self, holder: &str, objective: &str) {
        // Clients only see objectives in a display slot (`trackedObjectives` is a subset of
        // them): a change of any other score sends nothing and needs no event.
        if !self.display.iter().any(|d| d.as_deref() == Some(objective)) {
            self.dirty = true;
            return;
        }
        if let Some(score) = self.score(holder, objective) {
            let score = Box::new(score.clone());
            self.changed(ScoreEvent::ScoreChanged {
                holder: holder.to_owned(),
                objective: objective.to_owned(),
                score,
            });
        }
    }

    /// Takes the changes since the last call.
    pub fn take_events(&mut self) -> Vec<ScoreEvent> {
        std::mem::take(&mut self.events)
    }

    /// Whether it changed since the last save; clears the flag.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// An objective.
    pub fn objective(&self, name: &str) -> Option<&Objective> {
        self.objectives.get(*self.objective_index.get(name)?)
    }

    /// [`Scoreboard::objective`] through a hint of where it was.
    pub fn objective_hinted(&self, name: &str, hint: &Hint) -> Option<&Objective> {
        if let Some(o) = self.objectives.get(hint.get().1)
            && o.name == name
        {
            return Some(o);
        }
        let i = *self.objective_index.get(name)?;
        hint.set(0, i);
        self.objectives.get(i)
    }

    fn has_objective(&self, name: &str) -> bool {
        self.objective_index.contains_key(name)
    }

    /// The objectives in creation order.
    pub fn objectives(&self) -> impl Iterator<Item = &Objective> {
        self.objectives.iter()
    }

    /// The objectives in `getObjectives()` order (the iteration of `objectivesByName`).
    pub fn objectives_by_name(&self) -> impl Iterator<Item = &Objective> {
        self.objective_table
            .iter()
            .filter_map(|n| self.objective(n))
    }

    /// `addObjective`; `false` if the name is taken.
    pub fn add_objective(&mut self, objective: Objective) -> bool {
        if self.has_objective(&objective.name) {
            return false;
        }
        let name = objective.name.clone();
        self.objective_table.insert(&name);
        self.objective_index
            .insert(name.clone(), self.objectives.len());
        self.objectives.push(objective);
        self.changed(ScoreEvent::ObjectiveAdded(name));
        true
    }

    /// Changes an objective (`onObjectiveChanged`).
    pub fn modify_objective(&mut self, name: &str, f: impl FnOnce(&mut Objective)) -> bool {
        let Some(o) = self
            .objective_index
            .get(name)
            .and_then(|&i| self.objectives.get_mut(i))
        else {
            return false;
        };
        f(o);
        let o = Box::new(o.clone());
        self.changed(ScoreEvent::ObjectiveChanged(o));
        true
    }

    /// `removeObjective`: clears its display slots and scores.
    pub fn remove_objective(&mut self, name: &str) -> bool {
        let Some(at) = self.objective_index.remove(name) else {
            return false;
        };
        let objective = self.objectives.remove(at);
        for i in self.objective_index.values_mut() {
            if *i > at {
                *i = i.saturating_sub(1);
            }
        }
        self.objective_table.remove(name);
        for slot in 0..DISPLAY_SLOTS {
            if self.display.get(slot).and_then(Option::as_deref) == Some(name)
                && let Ok(slot) = u8::try_from(slot)
            {
                self.set_display(slot, None);
            }
        }
        for (_, scores) in &mut self.holder_scores {
            scores.remove(name);
        }
        self.changed(ScoreEvent::ObjectiveRemoved(Box::new(objective)));
        true
    }

    /// The objective in a display slot.
    pub fn display(&self, slot: u8) -> Option<&str> {
        self.display
            .get(usize::from(slot))
            .and_then(Option::as_deref)
    }

    /// `setDisplayObjective`.
    pub fn set_display(&mut self, slot: u8, objective: Option<&str>) {
        let Some(entry) = self.display.get_mut(usize::from(slot)) else {
            return;
        };
        let objective = objective.map(str::to_owned);
        entry.clone_from(&objective);
        self.changed(ScoreEvent::DisplaySlot { slot, objective });
    }

    /// The display slots an objective is in.
    pub fn slots_of(&self, objective: &str) -> Vec<u8> {
        (0..DISPLAY_SLOTS)
            .filter_map(|i| {
                (self.display.get(i).and_then(Option::as_deref) == Some(objective))
                    .then(|| u8::try_from(i).ok())
                    .flatten()
            })
            .collect()
    }

    /// A score, if it exists (`getPlayerScoreInfo`).
    pub fn score(&self, holder: &str, objective: &str) -> Option<&Score> {
        self.holder(holder)?.get(objective)
    }

    /// The scores of a holder by objective name.
    pub fn scores_of(&self, holder: &str) -> Option<&HolderScores> {
        self.holder(holder)
    }

    /// Holders with any score (`getTrackedPlayers`: a stream of `playerScores.keySet()`).
    pub fn holders(&self) -> impl Iterator<Item = &str> {
        self.holder_order
            .iter_ascending()
            .filter(|h| self.holder(h).is_some_and(|s| !s.is_empty()))
    }

    /// The scores of an objective as (holder, score) (`listPlayerScores`: `playerScores.forEach`).
    pub fn scores_in(&self, objective: &str) -> Vec<(&str, &Score)> {
        self.holder_order
            .iter()
            .filter_map(|h| Some((h, self.holder(h)?.get(objective)?)))
            .collect()
    }

    /// `getOrCreatePlayerScore(...).set(value)`. `display` is the holder's display name for
    /// objectives with `displayAutoUpdate`. Returns `false` when the objective is unknown.
    pub fn set_score(
        &mut self,
        holder: &str,
        objective: &str,
        value: i32,
        display: Option<&Component>,
    ) -> bool {
        let Some(auto) = self.objective(objective).map(|o| o.display_auto_update) else {
            return false;
        };
        let (score, new) = self.score_entry(holder, objective);
        let mut changed = new;
        if auto
            && let Some(d) = display
            && score.display.as_ref() != Some(d)
        {
            score.display = Some(d.clone());
            changed = true;
        }
        if score.value != value {
            score.value = value;
            changed = true;
        }
        if changed {
            self.score_changed(holder, objective);
        }
        true
    }

    /// [`Scoreboard::score`] then [`Scoreboard::set_score`] without a display name, in one
    /// lookup: `f` gets the value (0 when missing) and gives the new one. The objective must
    /// exist.
    pub fn change_score(
        &mut self,
        (holder, objective, hint): (&str, &str, &Hint),
        f: impl FnOnce(i32) -> i32,
    ) -> i32 {
        let (at, new) = self.score_slot_hinted(holder, objective, hint);
        let score = self.score_at(at);
        let value = f(score.value);
        if new || score.value != value {
            score.value = value;
            self.score_changed(holder, objective);
        }
        value
    }

    /// [`Scoreboard::touch_value`] of the target and the source, then
    /// [`Scoreboard::set_score`] of the target without a display name to what `f` gives for
    /// both values. Both objectives must exist.
    pub fn operate<E>(
        &mut self,
        (target, target_objective, target_hint): (&str, &str, &Hint),
        (source, source_objective, source_hint): (&str, &str, &Hint),
        f: impl FnOnce(i32, i32) -> Result<i32, E>,
    ) -> Result<i32, E> {
        let (mut at, _) = self.score_slot_hinted(target, target_objective, target_hint);
        let a = self.score_at(at).value;
        let (from, new) = self.score_slot_hinted(source, source_objective, source_hint);
        let b = self.score_at(from).value;
        if new && from.0 == at.0 {
            // The new score moved the target's within the same holder.
            at = self
                .score_slot_hinted(target, target_objective, target_hint)
                .0;
        }
        let value = f(a, b)?;
        let score = self.score_at(at);
        if score.value != value {
            score.value = value;
            self.score_changed(target, target_objective);
        }
        Ok(value)
    }

    /// Creates the score if missing (unsynced like Vanilla's `getOrCreate`) and returns it.
    fn score_entry(&mut self, holder: &str, objective: &str) -> (&mut Score, bool) {
        let (at, new) = self.score_slot(holder, objective);
        (self.score_at(at), new)
    }

    /// The score at a place of [`Scoreboard::score_slot`].
    #[allow(
        clippy::expect_used,
        reason = "places come from score_slot just before"
    )]
    fn score_at(&mut self, (i, j): (usize, usize)) -> &mut Score {
        self.holder_scores
            .get_mut(i)
            .and_then(|(_, scores)| scores.0.get_mut(j))
            .map(|(_, score)| score)
            .expect("the place of a score")
    }

    /// Where a score is (holder, objective position), created if missing (unsynced like
    /// Vanilla's `getOrCreate`), and whether it is new.
    #[allow(clippy::expect_used, reason = "inserted just above when missing")]
    fn score_slot(&mut self, holder: &str, objective: &str) -> ((usize, usize), bool) {
        let i = if let Some(&i) = self.holder_index.get(holder) {
            i
        } else {
            self.holder_order.insert(holder);
            let i = self.holder_scores.len();
            self.holder_scores
                .push((holder.to_owned(), HolderScores::default()));
            self.holder_index.insert(holder.to_owned(), i);
            i
        };
        let (_, scores) = self
            .holder_scores
            .get_mut(i)
            .expect("the holder's scores are at its index");
        let (j, new) = scores.slot(objective);
        ((i, j), new)
    }

    /// The place of an existing score at the hint, if the names there match.
    fn hinted(&self, holder: &str, objective: &str, hint: &Hint) -> Option<(usize, usize)> {
        let (i, j) = hint.get();
        let (name, scores) = self.holder_scores.get(i)?;
        let (o, _) = scores.0.get(j)?;
        (name == holder && o == objective).then_some((i, j))
    }

    /// [`Scoreboard::score_slot`] through a hint, which it updates.
    fn score_slot_hinted(
        &mut self,
        holder: &str,
        objective: &str,
        hint: &Hint,
    ) -> ((usize, usize), bool) {
        if let Some(at) = self.hinted(holder, objective, hint) {
            return (at, false);
        }
        let (at, new) = self.score_slot(holder, objective);
        hint.set(at.0, at.1);
        (at, new)
    }

    /// [`Scoreboard::score`] through a hint, which it updates.
    pub fn score_hinted(&self, holder: &str, objective: &str, hint: &Hint) -> Option<&Score> {
        let (i, j) = self.hinted(holder, objective, hint).or_else(|| {
            let i = *self.holder_index.get(holder)?;
            let j = self.holder_scores.get(i)?.1.find(objective).ok()?;
            hint.set(i, j);
            Some((i, j))
        })?;
        self.holder_scores
            .get(i)
            .and_then(|(_, scores)| scores.0.get(j))
            .map(|(_, s)| s)
    }

    /// A holder's scores.
    fn holder(&self, holder: &str) -> Option<&HolderScores> {
        let &i = self.holder_index.get(holder)?;
        self.holder_scores.get(i).map(|(_, s)| s)
    }

    /// Removes a holder's scores; `false` if it had none.
    fn remove_holder(&mut self, holder: &str) -> bool {
        let Some(i) = self.holder_index.remove(holder) else {
            return false;
        };
        self.holder_scores.swap_remove(i);
        if let Some((moved, _)) = self.holder_scores.get(i)
            && let Some(at) = self.holder_index.get_mut(moved)
        {
            *at = i;
        }
        true
    }

    /// Ensures the score exists (`getOrCreatePlayerScore` without a change).
    pub fn touch_score(&mut self, holder: &str, objective: &str) {
        if self.has_objective(objective) {
            self.score_entry(holder, objective);
        }
    }

    /// `getOrCreatePlayerScore(holder, objective).get()`: [`Scoreboard::touch_score`] that
    /// returns the value; `None` when the objective is unknown.
    pub fn touch_value(&mut self, holder: &str, objective: &str) -> Option<i32> {
        if self.has_objective(objective) {
            Some(self.score_entry(holder, objective).0.value)
        } else {
            None
        }
    }

    /// Sets or clears the lock of a score (`lock`/`unlock`), creating it.
    pub fn set_locked(&mut self, holder: &str, objective: &str, locked: bool) {
        if !self.has_objective(objective) {
            return;
        }
        let (score, new) = self.score_entry(holder, objective);
        score.locked = locked;
        if new {
            self.score_changed(holder, objective);
        } else {
            self.dirty = true;
        }
    }

    /// Changes the display name override of a score (`display`).
    pub fn set_score_display(&mut self, holder: &str, objective: &str, display: Option<Component>) {
        if !self.has_objective(objective) {
            return;
        }
        let (score, new) = self.score_entry(holder, objective);
        if new || score.display != display {
            score.display = display;
            self.score_changed(holder, objective);
        }
    }

    /// Changes the number format override of a score.
    pub fn set_score_format(
        &mut self,
        holder: &str,
        objective: &str,
        format: Option<NumberFormat>,
    ) {
        if !self.has_objective(objective) {
            return;
        }
        let (score, _) = self.score_entry(holder, objective);
        score.number_format = format;
        self.score_changed(holder, objective);
    }

    /// `resetSinglePlayerScore`.
    pub fn reset_score(&mut self, holder: &str, objective: &str) -> bool {
        let Some(scores) = self
            .holder_index
            .get(holder)
            .and_then(|&i| self.holder_scores.get_mut(i))
            .map(|(_, s)| s)
        else {
            return false;
        };
        if scores.remove(objective).is_none() {
            return false;
        }
        if scores.is_empty() {
            self.remove_holder(holder);
            self.holder_order.remove(holder);
            self.changed(ScoreEvent::HolderRemoved(holder.to_owned()));
        } else {
            self.changed(ScoreEvent::ScoreRemoved {
                holder: holder.to_owned(),
                objective: objective.to_owned(),
            });
        }
        true
    }

    /// `resetAllPlayerScores`.
    pub fn reset_all(&mut self, holder: &str) -> bool {
        if !self.remove_holder(holder) {
            return false;
        }
        self.holder_order.remove(holder);
        self.changed(ScoreEvent::HolderRemoved(holder.to_owned()));
        true
    }

    /// The objectives of a criteria.
    pub fn objectives_of(&self, criteria: &CriteriaKind) -> Vec<String> {
        self.objectives()
            .filter(|o| o.criteria == *criteria)
            .map(|o| o.name.clone())
            .collect()
    }

    /// `forAllObjectives(criteria, holder, op)`: applies `f` to the score of every objective of
    /// the criteria (writable regardless of read-only).
    pub fn for_criteria(
        &mut self,
        criteria: &CriteriaKind,
        holder: &str,
        display: Option<&Component>,
        mut f: impl FnMut(i32) -> i32,
    ) {
        for objective in self.objectives_of(criteria) {
            let current = self.score(holder, &objective).map_or(0, |s| s.value);
            self.set_score(holder, &objective, f(current), display);
        }
    }

    /// A team.
    pub fn team(&self, name: &str) -> Option<&Team> {
        self.teams.get(name)
    }

    /// The teams in creation order.
    pub fn teams(&self) -> impl Iterator<Item = &Team> {
        self.team_order.iter().filter_map(|n| self.teams.get(n))
    }

    /// The teams in `getPlayerTeams()` order (the iteration of `teamsByName`).
    pub fn teams_by_name(&self) -> impl Iterator<Item = &Team> {
        self.team_table.0.iter().filter_map(|n| self.teams.get(n))
    }

    /// `addPlayerTeam`; `false` if the name is taken.
    pub fn add_team(&mut self, name: &str) -> bool {
        if self.teams.contains_key(name) {
            return false;
        }
        let team = Team::new(name);
        let added = Box::new(team.clone());
        self.teams.insert(name.to_owned(), team);
        self.team_order.push(name.to_owned());
        self.team_table.0.insert(name);
        self.changed(ScoreEvent::TeamAdded(added));
        true
    }

    /// Changes a team (`onTeamChanged`).
    pub fn modify_team(&mut self, name: &str, f: impl FnOnce(&mut Team)) -> bool {
        let Some(t) = self.teams.get_mut(name) else {
            return false;
        };
        f(t);
        let t = Box::new(t.clone());
        for p in &t.players {
            self.team_changed(p);
        }
        self.changed(ScoreEvent::TeamChanged(t));
        true
    }

    /// `removePlayerTeam`.
    pub fn remove_team(&mut self, name: &str) -> bool {
        let Some(team) = self.teams.remove(name) else {
            return false;
        };
        self.team_order.retain(|n| n != name);
        self.team_table.0.remove(name);
        for p in &team.players {
            self.team_of.remove(p);
            self.team_changed(p);
        }
        self.changed(ScoreEvent::TeamRemoved(name.to_owned()));
        true
    }

    /// Whether any holder is in a team.
    pub fn has_team_members(&self) -> bool {
        !self.team_of.is_empty()
    }

    /// The team collision rules for this tick's `pushEntities` ([`TeamPush`]); `None` while
    /// no team with members has a rule other than `always` (nothing to filter).
    pub fn team_push(&self) -> Option<TeamPush> {
        let active = self
            .teams
            .values()
            .any(|t| t.collision_rule != CollisionRule::Always && !t.players.is_empty());
        if !active {
            return None;
        }
        let mut push = TeamPush::default();
        for (index, name) in self.team_order.iter().enumerate() {
            let Some(team) = self.teams.get(name) else {
                continue;
            };
            let entry = (
                u32::try_from(index).unwrap_or(u32::MAX),
                team.collision_rule,
            );
            for holder in &team.players {
                match uuid_holder(holder) {
                    Some(uuid) => push.uuids.insert(uuid, entry),
                    None => push.names.insert(holder.as_str().into(), entry),
                };
            }
        }
        Some(push)
    }

    /// How often the team of `holder` or its membership changed so far (see
    /// [`Scoreboard::team_changes`]).
    pub fn team_changes(&self, holder: &str) -> u32 {
        self.team_changes.get(holder).copied().unwrap_or(0)
    }

    fn team_changed(&mut self, holder: &str) {
        let count = self.team_changes.entry(holder.to_owned()).or_insert(0);
        *count = count.wrapping_add(1);
    }

    /// The team of a holder (`getPlayersTeam`).
    pub fn team_of(&self, holder: &str) -> Option<&Team> {
        self.teams.get(self.team_of.get(holder)?)
    }

    /// `addPlayerToTeam`: leaves the current team first (also when it is this team, as in
    /// Vanilla). `false` if the team is unknown.
    pub fn join_team(&mut self, holder: &str, team: &str) -> bool {
        if !self.teams.contains_key(team) {
            return false;
        }
        if self.team_of.contains_key(holder) {
            self.leave_team(holder);
        }
        self.team_of.insert(holder.to_owned(), team.to_owned());
        if let Some(t) = self.teams.get_mut(team) {
            t.players.push(holder.to_owned());
        }
        self.team_changed(holder);
        self.changed(ScoreEvent::TeamJoined {
            team: team.to_owned(),
            holder: holder.to_owned(),
        });
        true
    }

    /// `removePlayerFromTeam`; `false` if the holder is in no team.
    pub fn leave_team(&mut self, holder: &str) -> bool {
        let Some(team) = self.team_of.remove(holder) else {
            return false;
        };
        if let Some(t) = self.teams.get_mut(&team) {
            t.players.retain(|p| p != holder);
        }
        self.team_changed(holder);
        self.changed(ScoreEvent::TeamLeft {
            team,
            holder: holder.to_owned(),
        });
        true
    }
}

#[cfg(test)]
mod holder_order_tests {
    use super::HolderTable;

    #[test]
    fn iterates_like_a_fastutil_open_hash_map() {
        // The orders `Object2ObjectOpenHashMap<String, _>(16, 0.5f).keySet()` gives.
        let mut t = HolderTable::default();
        let keys = [
            "a", "b", "steve", "c", "z", "x", "y", "Alpha", "#fake", "p1", "p2", "p3", "p4", "p5",
            "p6", "p7", "p8", "p9", "q1", "q2", "q3",
        ];
        for k in &keys {
            t.insert(k);
        }
        let order: Vec<&str> = t.iter().collect();
        assert_eq!(
            order.join(","),
            "c,p9,steve,x,p1,q3,b,q2,a,p3,z,#fake,q1,p8,p2,y,Alpha,p4,p5,p7,p6"
        );
        for k in [
            "b", "p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8", "p9", "q1", "q2",
        ] {
            t.remove(k);
        }
        let order: Vec<&str> = t.iter().collect();
        assert_eq!(order.join(","), "c,steve,x,q3,a,z,#fake,y,Alpha");
        let mut t = HolderTable::default();
        for k in &["steve", "a", "b", "z", "c"] {
            t.insert(k);
        }
        let order: Vec<&str> = t.iter_ascending().collect();
        assert_eq!(order.join(","), "b,z,a,steve,c");
    }
}

#[cfg(test)]
mod hint_tests;
