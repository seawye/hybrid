//! Scoreboards: [`Objective`]s and [`Team`]s of the main scoreboard (as `/scoreboard` and
//! `/team`; Bukkit's main scoreboard), and the plugin's own [`Board`]s, each shown to the
//! players the plugin chooses (Bukkit's new scoreboards with `Player.setScoreboard`). A
//! holder is a player name or an entity UUID as text. Everything here works from any thread.

use std::fmt::Write as _;

use hybrid_abi::client::{ObjectiveSpec, ScoreSpec, TeamSpec, team_flag};
use hybrid_abi::scoreboard::{
    ObjectiveInfo, ScoreInfo, TeamInfo, display_slot, number_format, render_type, team_option,
};
use hybrid_abi::{self as abi, Uuid};

use crate::error::{Error, ErrorCode, Result};
use crate::raw;
use crate::text::Text;

/// Where an objective shows.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DisplaySlot {
    /// The player list.
    List,
    /// The sidebar.
    Sidebar,
    /// Below the name.
    BelowName,
    /// The sidebar of the members of teams of a colour.
    TeamSidebar(TeamColor),
}

impl DisplaySlot {
    /// The ABI's value ([`abi::scoreboard::display_slot`]).
    pub fn to_raw(self) -> u32 {
        match self {
            DisplaySlot::List => display_slot::LIST,
            DisplaySlot::Sidebar => display_slot::SIDEBAR,
            DisplaySlot::BelowName => display_slot::BELOW_NAME,
            DisplaySlot::TeamSidebar(color) => display_slot::SIDEBAR_TEAM_BLACK + color as u32,
        }
    }

    /// The slot of an ABI value.
    pub fn from_raw(raw: u32) -> Option<DisplaySlot> {
        Some(match raw {
            display_slot::LIST => DisplaySlot::List,
            display_slot::SIDEBAR => DisplaySlot::Sidebar,
            display_slot::BELOW_NAME => DisplaySlot::BelowName,
            n => DisplaySlot::TeamSidebar(TeamColor::from_index(
                n.checked_sub(display_slot::SIDEBAR_TEAM_BLACK)?,
            )?),
        })
    }
}

/// The colour of a team (`ChatFormatting`'s colours, in their order).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(missing_docs, reason = "the colours' names")]
pub enum TeamColor {
    Black,
    DarkBlue,
    DarkGreen,
    DarkAqua,
    DarkRed,
    DarkPurple,
    Gold,
    Gray,
    DarkGray,
    Blue,
    Green,
    Aqua,
    Red,
    LightPurple,
    Yellow,
    White,
}

const COLORS: [(TeamColor, &str); 16] = [
    (TeamColor::Black, "black"),
    (TeamColor::DarkBlue, "dark_blue"),
    (TeamColor::DarkGreen, "dark_green"),
    (TeamColor::DarkAqua, "dark_aqua"),
    (TeamColor::DarkRed, "dark_red"),
    (TeamColor::DarkPurple, "dark_purple"),
    (TeamColor::Gold, "gold"),
    (TeamColor::Gray, "gray"),
    (TeamColor::DarkGray, "dark_gray"),
    (TeamColor::Blue, "blue"),
    (TeamColor::Green, "green"),
    (TeamColor::Aqua, "aqua"),
    (TeamColor::Red, "red"),
    (TeamColor::LightPurple, "light_purple"),
    (TeamColor::Yellow, "yellow"),
    (TeamColor::White, "white"),
];

impl TeamColor {
    /// Its name (`dark_blue`).
    pub fn name(self) -> &'static str {
        COLORS[self as usize].1
    }

    /// The colour of a name.
    pub fn of(name: &str) -> Option<TeamColor> {
        COLORS.iter().find(|(_, n)| *n == name).map(|(c, _)| *c)
    }

    fn from_index(index: u32) -> Option<TeamColor> {
        COLORS.get(usize::try_from(index).ok()?).map(|(c, _)| *c)
    }
}

/// How an objective shows its scores.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum RenderType {
    /// Numbers.
    #[default]
    Integer,
    /// Hearts.
    Hearts,
}

impl RenderType {
    fn to_raw(self) -> u32 {
        match self {
            RenderType::Integer => render_type::INTEGER,
            RenderType::Hearts => render_type::HEARTS,
        }
    }

    fn from_raw(raw: u32) -> RenderType {
        if raw == render_type::HEARTS {
            RenderType::Hearts
        } else {
            RenderType::Integer
        }
    }
}

/// How a score's number shows.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub enum NumberFormat {
    /// The objective's, or plain numbers.
    #[default]
    Default,
    /// No number.
    Blank,
    /// The number in the style of a text.
    Styled(Text),
    /// A text instead of the number.
    Fixed(Text),
}

impl NumberFormat {
    fn kind(&self) -> u32 {
        match self {
            NumberFormat::Default => number_format::NONE,
            NumberFormat::Blank => number_format::BLANK,
            NumberFormat::Styled(_) => number_format::STYLED,
            NumberFormat::Fixed(_) => number_format::FIXED,
        }
    }

    fn value(&self) -> Text {
        match self {
            NumberFormat::Styled(t) | NumberFormat::Fixed(t) => t.clone(),
            NumberFormat::Default | NumberFormat::Blank => Text::plain(""),
        }
    }

    fn from_raw(kind: u32, value: &str) -> NumberFormat {
        match kind {
            number_format::BLANK => NumberFormat::Blank,
            number_format::STYLED => NumberFormat::Styled(Text::json(value)),
            number_format::FIXED => NumberFormat::Fixed(Text::json(value)),
            _ => NumberFormat::Default,
        }
    }
}

/// When members' name tags or death messages show.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Visibility {
    /// Always.
    #[default]
    Always,
    /// Never.
    Never,
    /// Not to other teams.
    HideForOtherTeams,
    /// Not to the own team.
    HideForOwnTeam,
}

impl Visibility {
    /// Its `/team modify` name.
    pub fn name(self) -> &'static str {
        match self {
            Visibility::Always => "always",
            Visibility::Never => "never",
            Visibility::HideForOtherTeams => "hideForOtherTeams",
            Visibility::HideForOwnTeam => "hideForOwnTeam",
        }
    }

    fn of(name: &str) -> Visibility {
        match name {
            "never" => Visibility::Never,
            "hideForOtherTeams" => Visibility::HideForOtherTeams,
            "hideForOwnTeam" => Visibility::HideForOwnTeam,
            _ => Visibility::Always,
        }
    }
}

/// Whom members push.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum CollisionRule {
    /// Everyone.
    #[default]
    Always,
    /// No one.
    Never,
    /// Members of other teams.
    PushOtherTeams,
    /// Members of the own team.
    PushOwnTeam,
}

impl CollisionRule {
    /// Its `/team modify` name.
    pub fn name(self) -> &'static str {
        match self {
            CollisionRule::Always => "always",
            CollisionRule::Never => "never",
            CollisionRule::PushOtherTeams => "pushOtherTeams",
            CollisionRule::PushOwnTeam => "pushOwnTeam",
        }
    }

    fn of(name: &str) -> CollisionRule {
        match name {
            "never" => CollisionRule::Never,
            "pushOtherTeams" => CollisionRule::PushOtherTeams,
            "pushOwnTeam" => CollisionRule::PushOwnTeam,
            _ => CollisionRule::Always,
        }
    }
}

/// A JSON text of a text: a plain one as a JSON string.
fn json(text: &Text) -> String {
    if text.is_json() {
        return text.as_str().to_owned();
    }
    let mut out = String::from("\"");
    for c in text.as_str().chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A borrowed host string, copied.
fn string(s: abi::Str) -> String {
    // SAFETY: the host's strings are valid during the push that hands them over.
    unsafe { crate::text::str(s) }.to_owned()
}

fn not_found(what: &str) -> Error {
    Error::new(ErrorCode::NotFound, format!("no such {what}"))
}

/// An objective of the main scoreboard with what it shows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ObjectiveState {
    /// Its criterion, e.g. `dummy`.
    pub criterion: String,
    /// Its display name.
    pub display: Text,
    /// How it shows its scores.
    pub render_type: RenderType,
    /// How its numbers show.
    pub number_format: NumberFormat,
    /// The slots that show it.
    pub slots: Vec<DisplaySlot>,
}

/// A score of the main scoreboard with what it shows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Score {
    /// The holder.
    pub holder: String,
    /// The value.
    pub value: i32,
    /// Locked (`trigger` objectives).
    pub locked: bool,
    /// The name shown instead of the holder.
    pub display: Option<Text>,
    /// How its number shows.
    pub number_format: NumberFormat,
}

/// An objective of the main scoreboard by name.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Objective {
    name: String,
}

impl Objective {
    /// Adds an objective (criterion e.g. `dummy`); `InvalidArgument` when it exists.
    pub fn add(name: &str, criterion: &str, display: impl Into<Text>) -> Result<Objective> {
        raw::scoreboard::objective_add(name, criterion, &display.into())?;
        Ok(Objective::of(name))
    }

    /// The objective of a name (whether it exists or not).
    pub fn of(name: &str) -> Objective {
        Objective {
            name: name.to_owned(),
        }
    }

    /// Every objective.
    pub fn all() -> Result<Vec<Objective>> {
        let mut out = Vec::new();
        raw::scoreboard::objectives(&mut |o: &ObjectiveInfo| {
            out.push(Objective::of(&string(o.name)));
        })?;
        Ok(out)
    }

    /// The objective a slot shows.
    pub fn in_slot(slot: DisplaySlot) -> Result<Option<Objective>> {
        let mut found = None;
        let slot = slot.to_raw();
        raw::scoreboard::objectives(&mut |o: &ObjectiveInfo| {
            // SAFETY: the host's list is valid during the push.
            if unsafe { o.slots.as_slice() }.contains(&slot) {
                found = Some(Objective::of(&string(o.name)));
            }
        })?;
        Ok(found)
    }

    /// Clears a display slot.
    pub fn clear_slot(slot: DisplaySlot) -> Result<()> {
        raw::scoreboard::objective_display(slot.to_raw(), "")
    }

    /// Its name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Removes it with its scores.
    pub fn remove(&self) -> Result<()> {
        raw::scoreboard::objective_remove(&self.name)
    }

    /// What it is and shows.
    pub fn state(&self) -> Result<ObjectiveState> {
        let mut found = None;
        raw::scoreboard::objectives(&mut |o: &ObjectiveInfo| {
            if found.is_none() && string(o.name) == self.name {
                // SAFETY: the host's list is valid during the push.
                let slots = unsafe { o.slots.as_slice() };
                found = Some(ObjectiveState {
                    criterion: string(o.criterion),
                    display: Text::json(string(o.display)),
                    render_type: RenderType::from_raw(o.render_type),
                    number_format: NumberFormat::from_raw(o.number_format, &string(o.format_value)),
                    slots: slots
                        .iter()
                        .filter_map(|s| DisplaySlot::from_raw(*s))
                        .collect(),
                });
            }
        })?;
        found.ok_or_else(|| not_found("objective"))
    }

    /// Shows it in a display slot.
    pub fn display_in(&self, slot: DisplaySlot) -> Result<()> {
        raw::scoreboard::objective_display(slot.to_raw(), &self.name)
    }

    /// Changes its display name and how it shows its scores.
    pub fn set_display(&self, display: impl Into<Text>, render: RenderType) -> Result<()> {
        raw::scoreboard::objective_set(&self.name, &display.into(), render.to_raw())
    }

    /// Changes how its numbers show.
    pub fn set_number_format(&self, format: &NumberFormat) -> Result<()> {
        raw::scoreboard::objective_set_format(&self.name, format.kind(), &format.value())
    }

    /// A holder's score; `None` without one.
    pub fn score(&self, holder: &str) -> Result<Option<i32>> {
        match raw::scoreboard::score(&self.name, holder) {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Sets a holder's score.
    pub fn set_score(&self, holder: &str, value: i32) -> Result<()> {
        raw::scoreboard::score_set(&self.name, holder, value)
    }

    /// Resets a holder's score.
    pub fn reset_score(&self, holder: &str) -> Result<()> {
        raw::scoreboard::score_reset(&self.name, holder)
    }

    /// Every score.
    pub fn scores(&self) -> Result<Vec<Score>> {
        let mut out = Vec::new();
        raw::scoreboard::scores(&self.name, &mut |s: &ScoreInfo| {
            let display = string(s.display);
            out.push(Score {
                holder: string(s.holder),
                value: s.value,
                locked: s.locked != 0,
                display: (!display.is_empty()).then(|| Text::json(display)),
                number_format: NumberFormat::from_raw(s.number_format, &string(s.format_value)),
            });
        })?;
        Ok(out)
    }

    /// Locks or unlocks a holder's score (creating it), as `/scoreboard players enable`.
    pub fn set_score_locked(&self, holder: &str, locked: bool) -> Result<()> {
        raw::scoreboard::score_set_locked(&self.name, holder, locked)
    }

    /// Sets the name shown instead of a holder (`None`: its own), creating its score.
    pub fn set_score_display(&self, holder: &str, display: Option<&Text>) -> Result<()> {
        let none = Text::plain("");
        raw::scoreboard::score_set_display(&self.name, holder, display.unwrap_or(&none))
    }

    /// Sets how a holder's number shows.
    pub fn set_score_format(&self, holder: &str, format: &NumberFormat) -> Result<()> {
        raw::scoreboard::score_set_format(&self.name, holder, format.kind(), &format.value())
    }
}

/// Every holder with a score on the main scoreboard.
pub fn holders() -> Result<Vec<String>> {
    raw::strings(raw::scoreboard::holders)
}

/// The options of a team.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TeamOptions {
    /// Its display name; `None`: its name.
    pub display: Option<Text>,
    /// The prefix of members' names.
    pub prefix: Option<Text>,
    /// The suffix of members' names.
    pub suffix: Option<Text>,
    /// Its colour; `None`: none.
    pub color: Option<TeamColor>,
    /// Members may hurt each other.
    pub friendly_fire: bool,
    /// Members see invisible members.
    pub see_friendly_invisibles: bool,
    /// When members' name tags show.
    pub nametag_visibility: Visibility,
    /// When members' death messages show.
    pub death_message_visibility: Visibility,
    /// Whom members push.
    pub collision_rule: CollisionRule,
}

/// A team of the main scoreboard by name.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Team {
    name: String,
}

impl Team {
    /// Adds a team.
    pub fn add(name: &str) -> Result<Team> {
        raw::scoreboard::team_add(name)?;
        Ok(Team::of(name))
    }

    /// The team of a name (whether it exists or not).
    pub fn of(name: &str) -> Team {
        Team {
            name: name.to_owned(),
        }
    }

    /// Every team in creation order.
    pub fn all() -> Result<Vec<Team>> {
        Ok(raw::strings(raw::scoreboard::teams)?
            .into_iter()
            .map(|name| Team { name })
            .collect())
    }

    /// The team of a holder; `None` for none.
    pub fn of_holder(holder: &str) -> Result<Option<Team>> {
        match raw::scoreboard::team_of(holder) {
            Ok(name) => Ok(Some(Team { name })),
            Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Takes a holder out of its team.
    pub fn leave(holder: &str) -> Result<()> {
        raw::scoreboard::team_leave(holder)
    }

    /// Its name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Removes it.
    pub fn remove(&self) -> Result<()> {
        raw::scoreboard::team_remove(&self.name)
    }

    /// Puts a holder into it (leaving its old team).
    pub fn join(&self, holder: &str) -> Result<()> {
        raw::scoreboard::team_join(&self.name, holder)
    }

    fn info<R>(&self, f: impl FnOnce(&TeamInfo) -> R) -> Result<R> {
        let mut f = Some(f);
        let mut out = None;
        raw::scoreboard::team(&self.name, &mut |t| {
            if let Some(f) = f.take() {
                out = Some(f(t));
            }
        })?;
        out.ok_or_else(|| not_found("team"))
    }

    /// Its members in join order.
    pub fn members(&self) -> Result<Vec<String>> {
        self.info(|t| {
            // SAFETY: the host's list is valid during the push.
            unsafe { t.members.as_slice() }
                .iter()
                .map(|s| string(*s))
                .collect()
        })
    }

    /// Its options.
    pub fn options(&self) -> Result<TeamOptions> {
        self.info(|t| {
            let text = |s: abi::Str| {
                let s = string(s);
                (!s.is_empty() && s != "\"\"").then(|| Text::json(s))
            };
            TeamOptions {
                display: text(t.display_name),
                prefix: text(t.prefix),
                suffix: text(t.suffix),
                color: TeamColor::of(&string(t.color)),
                friendly_fire: t.friendly_fire != 0,
                see_friendly_invisibles: t.see_friendly_invisibles != 0,
                nametag_visibility: Visibility::of(&string(t.nametag_visibility)),
                death_message_visibility: Visibility::of(&string(t.death_message_visibility)),
                collision_rule: CollisionRule::of(&string(t.collision_rule)),
            }
        })
    }

    fn set(&self, option: u32, value: &str) -> Result<()> {
        raw::scoreboard::team_set(&self.name, option, value)
    }

    /// Sets its display name.
    pub fn set_display(&self, display: &Text) -> Result<()> {
        self.set(team_option::DISPLAY_NAME, &json(display))
    }

    /// Sets the prefix of members' names.
    pub fn set_prefix(&self, prefix: &Text) -> Result<()> {
        self.set(team_option::PREFIX, &json(prefix))
    }

    /// Sets the suffix of members' names.
    pub fn set_suffix(&self, suffix: &Text) -> Result<()> {
        self.set(team_option::SUFFIX, &json(suffix))
    }

    /// Sets its colour (`None`: none).
    pub fn set_color(&self, color: Option<TeamColor>) -> Result<()> {
        self.set(team_option::COLOR, color.map_or("reset", TeamColor::name))
    }

    /// Lets members hurt each other or not.
    pub fn set_friendly_fire(&self, on: bool) -> Result<()> {
        self.set(
            team_option::FRIENDLY_FIRE,
            if on { "true" } else { "false" },
        )
    }

    /// Lets members see invisible members or not.
    pub fn set_see_friendly_invisibles(&self, on: bool) -> Result<()> {
        let value = if on { "true" } else { "false" };
        self.set(team_option::SEE_FRIENDLY_INVISIBLES, value)
    }

    /// Sets when members' name tags show.
    pub fn set_nametag_visibility(&self, visibility: Visibility) -> Result<()> {
        self.set(team_option::NAMETAG_VISIBILITY, visibility.name())
    }

    /// Sets when members' death messages show.
    pub fn set_death_message_visibility(&self, visibility: Visibility) -> Result<()> {
        self.set(team_option::DEATH_MESSAGE_VISIBILITY, visibility.name())
    }

    /// Sets whom members push.
    pub fn set_collision_rule(&self, rule: CollisionRule) -> Result<()> {
        self.set(team_option::COLLISION_RULE, rule.name())
    }
}

/// A scoreboard of the plugin, shown to the players it chooses (`hybrid.client`): like the
/// main one it sends its viewers the objectives in a display slot and every team. Not saved;
/// freed when dropped, and its viewers see the main scoreboard again.
///
/// ```no_run
/// # use hybrid_plugin::prelude::*;
/// # use hybrid_plugin::scoreboard::{Board, DisplaySlot};
/// # fn f(player: Uuid) -> Result<()> {
/// let board = Board::new()?;
/// board.objective("info", text!("<gold>My server"))?;
/// board.display("info", DisplaySlot::Sidebar)?;
/// board.set_score("info", "Coins", 42)?;
/// board.show(player)?;
/// # Ok(()) }
/// ```
#[derive(Debug)]
pub struct Board {
    handle: u64,
}

impl Board {
    /// A board without objectives and teams.
    pub fn new() -> Result<Board> {
        Ok(Board {
            handle: raw::client::board_create()?,
        })
    }

    /// Shows a player the main scoreboard again.
    pub fn show_main(player: Uuid) -> Result<()> {
        raw::client::board_show(player, 0)
    }

    /// The handle the host knows it by.
    pub fn handle(&self) -> u64 {
        self.handle
    }

    /// Shows it to a player instead of the main scoreboard.
    pub fn show(&self, player: Uuid) -> Result<()> {
        raw::client::board_show(player, self.handle)
    }

    /// Adds an objective with numbers, or renames the one of that name.
    pub fn objective(&self, name: &str, display: impl Into<Text>) -> Result<()> {
        self.objective_with(name, display, RenderType::Integer, &NumberFormat::Default)
    }

    /// Adds an objective, or changes the one of that name.
    pub fn objective_with(
        &self,
        name: &str,
        display: impl Into<Text>,
        render: RenderType,
        format: &NumberFormat,
    ) -> Result<()> {
        let display = display.into();
        let value = format.value();
        let spec = ObjectiveSpec {
            size: abi::size_of::<ObjectiveSpec>(),
            name: abi::Str::new(name),
            display: display.raw(),
            render_type: render.to_raw(),
            number_format: format.kind(),
            format_value: value.raw(),
        };
        raw::client::board_objective(self.handle, &spec)
    }

    /// Removes an objective with its scores.
    pub fn remove_objective(&self, name: &str) -> Result<()> {
        raw::client::board_objective_remove(self.handle, name)
    }

    /// Shows an objective in a display slot.
    pub fn display(&self, objective: &str, slot: DisplaySlot) -> Result<()> {
        raw::client::board_display(self.handle, slot.to_raw(), objective)
    }

    /// Clears a display slot.
    pub fn clear_slot(&self, slot: DisplaySlot) -> Result<()> {
        raw::client::board_display(self.handle, slot.to_raw(), "")
    }

    /// Sets a holder's score.
    pub fn set_score(&self, objective: &str, holder: &str, value: i32) -> Result<()> {
        self.set_score_with(objective, holder, value, None, &NumberFormat::Default)
    }

    /// Sets a holder's score with the name shown instead of the holder and how its number
    /// shows.
    pub fn set_score_with(
        &self,
        objective: &str,
        holder: &str,
        value: i32,
        display: Option<&Text>,
        format: &NumberFormat,
    ) -> Result<()> {
        let none = Text::plain("");
        let format_value = format.value();
        let spec = ScoreSpec {
            size: abi::size_of::<ScoreSpec>(),
            value,
            display: display.unwrap_or(&none).raw(),
            number_format: format.kind(),
            format_value: format_value.raw(),
        };
        raw::client::board_score(self.handle, objective, holder, &spec)
    }

    /// Resets a holder's score in an objective (`None`: in all).
    pub fn reset_score(&self, objective: Option<&str>, holder: &str) -> Result<()> {
        raw::client::board_score_reset(self.handle, objective.unwrap_or(""), holder)
    }

    /// Adds a team, or changes the one of that name.
    pub fn team(&self, name: &str, options: &TeamOptions) -> Result<()> {
        let empty = Text::plain("");
        let flags = (u32::from(options.friendly_fire) * team_flag::FRIENDLY_FIRE)
            | (u32::from(options.see_friendly_invisibles) * team_flag::SEE_FRIENDLY_INVISIBLES);
        let spec = TeamSpec {
            size: abi::size_of::<TeamSpec>(),
            name: abi::Str::new(name),
            display: options.display.as_ref().unwrap_or(&empty).raw(),
            prefix: options.prefix.as_ref().unwrap_or(&empty).raw(),
            suffix: options.suffix.as_ref().unwrap_or(&empty).raw(),
            color: abi::Str::new(options.color.map_or("", TeamColor::name)),
            flags,
            nametag_visibility: abi::Str::new(options.nametag_visibility.name()),
            death_message_visibility: abi::Str::new(options.death_message_visibility.name()),
            collision_rule: abi::Str::new(options.collision_rule.name()),
        };
        raw::client::board_team(self.handle, &spec)
    }

    /// Removes a team.
    pub fn remove_team(&self, name: &str) -> Result<()> {
        raw::client::board_team_remove(self.handle, name)
    }

    /// Puts holders into a team (leaving their team of this board).
    pub fn join_team(&self, team: &str, holders: &[&str]) -> Result<()> {
        let holders: Vec<abi::Str> = holders.iter().map(|h| abi::Str::new(h)).collect();
        raw::client::board_team_members(self.handle, team, &holders, true)
    }

    /// Takes holders out of a team.
    pub fn leave_team(&self, team: &str, holders: &[&str]) -> Result<()> {
        let holders: Vec<abi::Str> = holders.iter().map(|h| abi::Str::new(h)).collect();
        raw::client::board_team_members(self.handle, team, &holders, false)
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        let _ = raw::client::board_release(self.handle);
    }
}
