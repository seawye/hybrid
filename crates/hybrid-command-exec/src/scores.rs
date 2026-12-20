//! Score holders, objectives and `/scoreboard` (Vanilla's `ScoreHolderArgument`,
//! `ObjectiveArgument`, `ScoreboardCommand` with its `CommandResponseTracker` feedback).

use crate::syntax::ScoreboardOp;
use hybrid_command::error::CommandError;
use hybrid_command::{Arg as ErrArg, Args, GameValue, ScoreHolderArg, ScoreOperation};
use hybrid_game::scoreboard::{CriteriaKind, NumberFormat, Objective, RenderType};
use hybrid_protocol::text::{Arg, Component, HoverEvent};

use std::borrow::Cow;

use super::Env;
use super::exec::format_list;
use super::select;
use super::source::CommandSource;
use super::tracker::Tracker;

/// A resolved score holder (`ScoreHolder`). Its names are made only when asked for, like
/// Vanilla's feedback suppliers: a silent source never pays for them.
#[derive(Clone, Debug)]
pub struct Holder<'a> {
    /// `getScoreboardName`: a plain name is borrowed from the command.
    pub name: Cow<'a, str>,
    shown: Shown,
}

/// Where a holder's display name comes from.
#[derive(Clone, Debug)]
enum Shown {
    /// A plain name: shown as it is, no `displayAutoUpdate` name.
    Name,
    /// An entity: its names as they are when asked for.
    Entity(select::Target),
    /// The entity a command runs as.
    Source(std::sync::Arc<crate::source::SourceEntity>),
}

impl<'a> Holder<'a> {
    fn name_only(name: &'a str) -> Holder<'a> {
        Holder {
            name: Cow::Borrowed(name),
            shown: Shown::Name,
        }
    }

    fn of(target: select::Target) -> Holder<'a> {
        Holder {
            name: Cow::Owned(target.score_name()),
            shown: Shown::Entity(target),
        }
    }

    /// The entity a command runs as.
    pub fn of_source(
        name: String,
        entity: std::sync::Arc<crate::source::SourceEntity>,
    ) -> Holder<'a> {
        Holder {
            name: Cow::Owned(name),
            shown: Shown::Source(entity),
        }
    }

    /// `getFeedbackDisplayName`, as it is now.
    pub fn display(&self, env: &Env<'_>) -> Component {
        let hover = || HoverEvent::ShowText(Component::text(&*self.name));
        match &self.shown {
            Shown::Name => Component::text(&*self.name),
            Shown::Entity(t) => select::with_names(t, env)
                .display(env.global)
                .hover(hover()),
            Shown::Source(e) => e.display(env.global).hover(hover()),
        }
    }

    /// `getDisplayName`: what a `displayAutoUpdate` objective shows (none for a plain name).
    pub fn score_display(&self, env: &Env<'_>) -> Option<Component> {
        match &self.shown {
            Shown::Name => None,
            Shown::Entity(t) => Some(select::with_names(t, env).display(env.global)),
            Shown::Source(e) => Some(e.display(env.global)),
        }
    }
}

/// The `getDisplayName` of each holder when `objective` updates the shown names
/// (`displayAutoUpdate`), else none: made before the scoreboard is locked.
/// `auto`: the objective's `displayAutoUpdate`.
fn auto_displays(env: &Env<'_>, auto: bool, holders: &[Holder<'_>]) -> Vec<Option<Component>> {
    if !auto {
        return Vec::new();
    }
    holders.iter().map(|h| h.score_display(env)).collect()
}

fn missing(name: &str) -> CommandError {
    CommandError::new(
        "command.exception",
        vec![ErrArg::Str(format!("missing argument {name}"))],
    )
}

/// `ScoreHolderArgument.getNames`, with the tracked holders for `*` when `wildcard`.
pub fn holders<'a>(
    args: &'a Args,
    name: &str,
    source: &CommandSource,
    env: &Env<'_>,
    wildcard: bool,
) -> Result<Vec<Holder<'a>>, CommandError> {
    let Some(GameValue::ScoreHolder(arg)) = args.game(name) else {
        return Err(missing(name));
    };
    let found = match arg {
        // Names are made when a holder is shown ([`Holder::display`]).
        ScoreHolderArg::Selector(selector) => select::optional_unnamed(env, source, selector)?
            .into_iter()
            .map(Holder::of)
            .collect(),
        ScoreHolderArg::Wildcard => {
            let tracked: Vec<Holder> = if wildcard {
                env.global
                    .systems
                    .game
                    .scoreboard()
                    .holders()
                    .map(|h| Holder {
                        name: Cow::Owned(h.to_owned()),
                        shown: Shown::Name,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            if tracked.is_empty() {
                return Err(CommandError::new("argument.scoreHolder.empty", vec![]));
            }
            tracked
        }
        ScoreHolderArg::Name(text) => {
            vec![named(env, source, text).map_or_else(|| Holder::name_only(text), Holder::of)]
        }
    };
    if found.is_empty() {
        return Err(CommandError::new("argument.entity.notfound.entity", vec![]));
    }
    Ok(found)
}

/// A plain name: `#fake` stays a name, a UUID finds the entity, a name finds the online player.
pub(crate) fn named(env: &Env<'_>, source: &CommandSource, text: &str) -> Option<select::Target> {
    if text.starts_with('#') {
        return None;
    }
    if let Some(uuid) = hybrid_protocol::types::Uuid::parse(text) {
        return select::find_uuid(&env.level.entities, uuid.0)
            .and_then(|id| select::local(&env.level.entities, env.world, id));
    }
    select::online_player_named(&env.level.entities, env.global, source.world, text)
}

/// Reads do not need the holder's formatted name until feedback is sent.
fn read_holder<'a>(
    args: &'a Args,
    name: &str,
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<(Cow<'a, str>, Option<select::Target>), CommandError> {
    let Some(GameValue::ScoreHolder(arg)) = args.game(name) else {
        return Err(missing(name));
    };
    let target = match arg {
        ScoreHolderArg::Selector(selector) => select::first(env, source, selector)?
            .ok_or_else(|| CommandError::new("argument.entity.notfound.entity", vec![]))?,
        ScoreHolderArg::Name(text) => match named(env, source, text) {
            Some(target) => target,
            None => return Ok((Cow::Borrowed(text.as_str()), None)),
        },
        ScoreHolderArg::Wildcard => {
            return Err(CommandError::new("argument.scoreHolder.empty", vec![]));
        }
    };
    Ok((Cow::Owned(target.score_name()), Some(target)))
}

/// `ScoreHolderArgument.getName`: the first holder's name.
pub fn single_holder<'a>(
    args: &'a Args,
    name: &str,
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<Cow<'a, str>, CommandError> {
    read_holder(args, name, source, env).map(|(name, _)| name)
}

/// `ObjectiveArgument.getObjective`.
pub fn objective<'a>(
    env: &Env<'_>,
    args: &'a Args,
    name: &str,
) -> Result<&'a String, CommandError> {
    let id = args.string(name).ok_or_else(|| missing(name))?;
    if env.global.systems.game.scoreboard().objective(id).is_none() {
        return Err(not_found(id));
    }
    Ok(id)
}

fn not_found(id: &str) -> CommandError {
    CommandError::new(
        "arguments.objective.notFound",
        vec![ErrArg::Str(id.to_owned())],
    )
}

/// `ObjectiveArgument.getWritableObjective`, with the objective's `displayAutoUpdate`.
fn writable<'a>(
    env: &Env<'_>,
    args: &'a Args,
    name: &str,
) -> Result<(&'a String, bool), CommandError> {
    let id = args.string(name).ok_or_else(|| missing(name))?;
    let (read_only, auto) = match env.global.systems.game.scoreboard().objective(id) {
        Some(o) => (o.criteria.is_read_only(), o.display_auto_update),
        None => return Err(not_found(id)),
    };
    if read_only {
        return Err(CommandError::new(
            "arguments.objective.readonly",
            vec![ErrArg::Str(id.clone())],
        ));
    }
    Ok((id, auto))
}

fn t(key: &str, args: Vec<Arg>) -> Component {
    Component::translatable_args(key, args)
}

fn c(component: Component) -> Arg {
    Arg::from(component)
}

/// `Objective.getFormattedDisplayName` of an existing objective.
fn formatted(env: &Env<'_>, objective: &str) -> Component {
    env.global
        .systems
        .game
        .scoreboard()
        .objective(objective)
        .map_or_else(
            || Component::text(objective),
            Objective::formatted_display_name,
        )
}

fn number_format(op: ScoreboardOp, args: &Args) -> Option<NumberFormat> {
    use ScoreboardOp as S;
    match op {
        S::ObjectiveFormatBlank | S::PlayerFormatBlank => Some(NumberFormat::Blank),
        S::ObjectiveFormatFixed | S::PlayerFormatFixed => match args.game("contents") {
            Some(GameValue::Component(c)) => Some(NumberFormat::Fixed(c.clone())),
            _ => None,
        },
        S::ObjectiveFormatStyled | S::PlayerFormatStyled => match args.game("style") {
            Some(GameValue::Style(s)) => Some(NumberFormat::Styled(s.clone())),
            _ => None,
        },
        _ => None,
    }
}

fn component(args: &Args, name: &str) -> Option<Component> {
    match args.game(name) {
        Some(GameValue::Component(c)) => Some((**c).clone()),
        _ => None,
    }
}

/// `DisplaySlot.getSerializedName`.
fn slot_name(slot: hybrid_command::DisplaySlot) -> String {
    use hybrid_command::DisplaySlot as D;
    match slot {
        D::List => "list".into(),
        D::Sidebar => "sidebar".into(),
        D::BelowName => "below_name".into(),
        D::SidebarTeam(color) => format!(
            "sidebar.team.{}",
            hybrid_game::scoreboard::COLOR_NAMES
                .get(usize::from(color))
                .copied()
                .unwrap_or("white")
        ),
    }
}

/// `Mth.floorDiv` and `Mth.positiveModulo` of `/=` and `%=`.
pub(crate) fn operate(op: ScoreOperation, a: i32, b: i32) -> Result<(i32, i32), CommandError> {
    let div0 = || CommandError::new("arguments.operation.div0", vec![]);
    Ok(match op {
        ScoreOperation::Assign => (b, b),
        ScoreOperation::Add => (a.wrapping_add(b), b),
        ScoreOperation::Sub => (a.wrapping_sub(b), b),
        ScoreOperation::Mul => (a.wrapping_mul(b), b),
        ScoreOperation::Div => {
            if b == 0 {
                return Err(div0());
            }
            let q = a.wrapping_div(b);
            let q = if (a.wrapping_rem(b) != 0) && ((a < 0) != (b < 0)) {
                q.wrapping_sub(1)
            } else {
                q
            };
            (q, b)
        }
        ScoreOperation::Mod => {
            if b == 0 {
                return Err(div0());
            }
            let r = a.wrapping_rem(b);
            let r = if r != 0 && ((r < 0) != (b < 0)) {
                r.wrapping_add(b)
            } else {
                r
            };
            (r, b)
        }
        ScoreOperation::Min => (a.min(b), b),
        ScoreOperation::Max => (a.max(b), b),
        ScoreOperation::Swap => (b, a),
    })
}

/// Runs a `/scoreboard` subcommand.
pub fn run(
    op: ScoreboardOp,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    use ScoreboardOp as S;
    match op {
        S::ObjectivesList => Ok(list_objectives(source, env)),
        S::ObjectivesAdd => add_objective(args, source, env),
        S::ObjectivesRemove => remove_objective(args, source, env),
        S::ObjectiveDisplayName => set_display_name(args, source, env),
        S::RenderInteger | S::RenderHearts => set_render_type(op, args, source, env),
        S::DisplayAutoUpdate => set_display_auto_update(args, source, env),
        S::ObjectiveFormatClear
        | S::ObjectiveFormatBlank
        | S::ObjectiveFormatFixed
        | S::ObjectiveFormatStyled => set_objective_format(op, args, source, env),
        S::SetDisplayClear => clear_display_slot(args, source, env),
        S::SetDisplay => set_display_slot(args, source, env),
        S::PlayersList => Ok(list_tracked_players(source, env)),
        S::PlayersListTarget => list_tracked_player_scores(args, source, env),
        S::Get => get_score(args, source, env),
        S::Set | S::Add | S::Remove => set_add_remove_score(op, args, source, env),
        S::ResetAll => reset_scores(args, source, env),
        S::Reset => reset_score(args, source, env),
        S::Enable => enable_trigger(args, source, env),
        S::DisplayNameClear | S::DisplayName => set_score_display(op, args, source, env),
        S::PlayerFormatClear
        | S::PlayerFormatBlank
        | S::PlayerFormatFixed
        | S::PlayerFormatStyled => set_score_number_format(op, args, source, env),
        S::Operation => perform_operation(args, source, env),
    }
}

/// `listObjectives`: lists every objective.
fn list_objectives(source: &CommandSource, env: &mut Env<'_>) -> i32 {
    let systems = &env.global.systems;
    let board = systems.game.scoreboard();
    let list: Vec<Component> = board
        .objectives_by_name()
        .map(Objective::formatted_display_name)
        .collect();
    drop(board);
    let n = i32::try_from(list.len()).unwrap_or(i32::MAX);
    let message = if list.is_empty() {
        t("commands.scoreboard.objectives.list.empty", vec![])
    } else {
        t(
            "commands.scoreboard.objectives.list.success",
            vec![Arg::Int(n), c(format_list(list))],
        )
    };
    source.send_success(env.global, message, false);
    n
}

/// `addObjective`: adds an objective.
fn add_objective(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let systems = &env.global.systems;
    let name = args
        .string("objective")
        .ok_or_else(|| missing("objective"))?;
    let criteria_name = args.string("criteria").ok_or_else(|| missing("criteria"))?;
    let criteria = CriteriaKind::by_name(criteria_name).ok_or_else(|| {
        CommandError::new(
            "argument.criteria.invalid",
            vec![ErrArg::Str(criteria_name.clone())],
        )
    })?;
    let display = component(args, "displayName").unwrap_or_else(|| Component::text(name.as_str()));
    let mut board = systems.game.scoreboard();
    if board.objective(name).is_some() {
        return Err(CommandError::new(
            "commands.scoreboard.objectives.add.duplicate",
            vec![],
        ));
    }
    let objective = Objective {
        name: name.clone(),
        render_type: criteria.default_render_type(),
        criteria,
        display_name: display,
        display_auto_update: false,
        number_format: None,
    };
    let formatted = objective.formatted_display_name();
    board.add_objective(objective);
    let n = i32::try_from(board.objectives().count()).unwrap_or(i32::MAX);
    drop(board);
    source.send_success(
        env.global,
        t(
            "commands.scoreboard.objectives.add.success",
            vec![c(formatted)],
        ),
        true,
    );
    Ok(n)
}

/// `removeObjective`: removes an objective.
fn remove_objective(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let systems = &env.global.systems;
    let name = objective(env, args, "objective")?;
    let formatted = formatted(env, name);
    let mut board = systems.game.scoreboard();
    board.remove_objective(name);
    let n = i32::try_from(board.objectives().count()).unwrap_or(i32::MAX);
    drop(board);
    source.send_success(
        env.global,
        t(
            "commands.scoreboard.objectives.remove.success",
            vec![c(formatted)],
        ),
        true,
    );
    Ok(n)
}

/// `setDisplayName`: renames an objective.
fn set_display_name(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let systems = &env.global.systems;
    let name = objective(env, args, "objective")?;
    let display = component(args, "displayName").ok_or_else(|| missing("displayName"))?;
    let changed = {
        let mut board = systems.game.scoreboard();
        let same = board
            .objective(name)
            .is_some_and(|o| o.display_name == display);
        !same && board.modify_objective(name, |o| o.display_name = display)
    };
    if changed {
        source.send_success(
            env.global,
            t(
                "commands.scoreboard.objectives.modify.displayname",
                vec![Arg::String(name.clone()), c(formatted(env, name))],
            ),
            true,
        );
    }
    Ok(0)
}

/// `setRenderType`: shows an objective as integers or hearts.
fn set_render_type(
    op: ScoreboardOp,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    use ScoreboardOp as S;
    let systems = &env.global.systems;
    let name = objective(env, args, "objective")?;
    let render = if op == S::RenderHearts {
        RenderType::Hearts
    } else {
        RenderType::Integer
    };
    let changed = {
        let mut board = systems.game.scoreboard();
        let same = board
            .objective(name)
            .is_some_and(|o| o.render_type == render);
        !same && board.modify_objective(name, |o| o.render_type = render)
    };
    if changed {
        source.send_success(
            env.global,
            t(
                "commands.scoreboard.objectives.modify.rendertype",
                vec![c(formatted(env, name))],
            ),
            true,
        );
    }
    Ok(0)
}

/// `setDisplayAutoUpdate`: whether the shown holder names follow their entities.
fn set_display_auto_update(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let systems = &env.global.systems;
    let name = objective(env, args, "objective")?;
    let value = args.bool("value").copied().unwrap_or(false);
    let changed = {
        let mut board = systems.game.scoreboard();
        let same = board
            .objective(name)
            .is_some_and(|o| o.display_auto_update == value);
        !same && board.modify_objective(name, |o| o.display_auto_update = value)
    };
    if changed {
        let key = if value {
            "commands.scoreboard.objectives.modify.displayAutoUpdate.enable"
        } else {
            "commands.scoreboard.objectives.modify.displayAutoUpdate.disable"
        };
        source.send_success(
            env.global,
            t(
                key,
                vec![Arg::String(name.clone()), c(formatted(env, name))],
            ),
            true,
        );
    }
    Ok(0)
}

/// `setObjectiveFormat`: the number format of an objective.
fn set_objective_format(
    op: ScoreboardOp,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let systems = &env.global.systems;
    let name = objective(env, args, "objective")?;
    let format = number_format(op, args);
    let set = format.is_some();
    systems
        .game
        .scoreboard()
        .modify_objective(name, |o| o.number_format = format);
    let key = if set {
        "commands.scoreboard.objectives.modify.objectiveFormat.set"
    } else {
        "commands.scoreboard.objectives.modify.objectiveFormat.clear"
    };
    source.send_success(env.global, t(key, vec![Arg::String(name.clone())]), true);
    Ok(0)
}

/// The `slot` argument with its id.
fn display_slot(args: &Args) -> Result<(hybrid_command::DisplaySlot, u8), CommandError> {
    let Some(GameValue::DisplaySlot(slot)) = args.game("slot") else {
        return Err(missing("slot"));
    };
    Ok((*slot, u8::try_from(slot.id()).unwrap_or(0)))
}

/// `clearDisplaySlot`: empties a display slot.
fn clear_display_slot(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let (slot, slot_id) = display_slot(args)?;
    let mut board = env.global.systems.game.scoreboard();
    if board.display(slot_id).is_none() {
        return Err(CommandError::new(
            "commands.scoreboard.objectives.display.alreadyEmpty",
            vec![],
        ));
    }
    board.set_display(slot_id, None);
    drop(board);
    source.send_success(
        env.global,
        t(
            "commands.scoreboard.objectives.display.cleared",
            vec![Arg::String(slot_name(slot))],
        ),
        true,
    );
    Ok(0)
}

/// `setDisplaySlot`: shows an objective in a display slot.
fn set_display_slot(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let (slot, slot_id) = display_slot(args)?;
    let name = objective(env, args, "objective")?;
    let mut board = env.global.systems.game.scoreboard();
    if board.display(slot_id) == Some(name.as_str()) {
        return Err(CommandError::new(
            "commands.scoreboard.objectives.display.alreadySet",
            vec![],
        ));
    }
    board.set_display(slot_id, Some(name));
    let display = board
        .objective(name)
        .map_or_else(Component::empty, |o| o.display_name.clone());
    drop(board);
    source.send_success(
        env.global,
        t(
            "commands.scoreboard.objectives.display.set",
            vec![Arg::String(slot_name(slot)), c(display)],
        ),
        true,
    );
    Ok(0)
}

/// `listTrackedPlayers`: lists every score holder.
fn list_tracked_players(source: &CommandSource, env: &mut Env<'_>) -> i32 {
    let systems = &env.global.systems;
    let holders: Vec<String> = systems
        .game
        .scoreboard()
        .holders()
        .map(str::to_owned)
        .collect();
    let n = i32::try_from(holders.len()).unwrap_or(i32::MAX);
    let message = if holders.is_empty() {
        t("commands.scoreboard.players.list.empty", vec![])
    } else {
        t(
            "commands.scoreboard.players.list.success",
            vec![
                Arg::Int(n),
                c(format_list(
                    holders
                        .iter()
                        .map(|h| Component::text(h.as_str()))
                        .collect(),
                )),
            ],
        )
    };
    source.send_success(env.global, message, false);
    n
}

/// `listTrackedPlayerScores`: lists the scores of one holder.
fn list_tracked_player_scores(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let systems = &env.global.systems;
    let holder = holders(args, "target", source, env, false)?
        .into_iter()
        .next()
        .ok_or_else(|| CommandError::new("argument.entity.notfound.entity", vec![]))?;
    let board = systems.game.scoreboard();
    let entries: Vec<(Component, i32)> = board
        .scores_of(&holder.name)
        .into_iter()
        .flat_map(hybrid_game::scoreboard::HolderScores::iter)
        .filter_map(|(o, s)| Some((board.objective(o)?.formatted_display_name(), s.value)))
        .collect();
    drop(board);
    let n = i32::try_from(entries.len()).unwrap_or(i32::MAX);
    if entries.is_empty() {
        source.send_success(
            env.global,
            t(
                "commands.scoreboard.players.list.entity.empty",
                vec![c(holder.display(env))],
            ),
            false,
        );
    } else {
        source.send_success(
            env.global,
            t(
                "commands.scoreboard.players.list.entity.success",
                vec![c(holder.display(env)), Arg::Int(n)],
            ),
            false,
        );
        for (objective, value) in entries {
            source.send_success(
                env.global,
                t(
                    "commands.scoreboard.players.list.entity.entry",
                    vec![c(objective), Arg::Int(value)],
                ),
                false,
            );
        }
    }
    Ok(n)
}

/// `getScore`: one holder's score.
fn get_score(args: &Args, source: &CommandSource, env: &mut Env<'_>) -> Result<i32, CommandError> {
    let systems = &env.global.systems;
    let (holder, target) = read_holder(args, "target", source, env)?;
    let name = objective(env, args, "objective")?;
    let value = systems
        .game
        .scoreboard()
        .score(&holder, name)
        .map(|s| s.value);
    if source.silent
        && let Some(value) = value
    {
        return Ok(value);
    }
    let display = target.map_or_else(|| Component::text(&*holder), |t| Holder::of(t).display(env));
    let Some(value) = value else {
        return Err(CommandError::new(
            "commands.scoreboard.players.get.null",
            vec![
                ErrArg::Str(name.clone()),
                ErrArg::Component(Box::new(display)),
            ],
        ));
    };
    source.send_success(
        env.global,
        t(
            "commands.scoreboard.players.get.success",
            vec![c(display), Arg::Int(value), c(formatted(env, name))],
        ),
        false,
    );
    Ok(value)
}

/// `setScore`, `addScore` and `removeScore`.
fn set_add_remove_score(
    op: ScoreboardOp,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    use ScoreboardOp as S;
    let systems = &env.global.systems;
    let targets = holders(args, "targets", source, env, true)?;
    let (name, auto) = writable(env, args, "objective")?;
    let amount = args.int("score").copied().unwrap_or(0);
    let mut tracker = Tracker::<&Holder>::default();
    let displays = auto_displays(env, auto, &targets);
    {
        let mut board = systems.game.scoreboard();
        for (i, holder) in targets.iter().enumerate() {
            let before = board.score(&holder.name, name).map_or(0, |s| s.value);
            let value = match op {
                S::Set => amount,
                S::Add => before.wrapping_add(amount),
                _ => before.wrapping_sub(amount),
            };
            board.set_score(
                &holder.name,
                name,
                value,
                displays.get(i).and_then(Option::as_ref),
            );
            tracker.track(&holder, value);
        }
    }
    if source.silent {
        return Ok(tracker.total());
    }
    let objective = formatted(env, name);
    if op == S::Set {
        tracker.feedback(source, env, true, false, None, |one, n, _| match one {
            Some(h) => t(
                "commands.scoreboard.players.set.success.single",
                vec![c(objective), c(h.display(env)), Arg::Int(amount)],
            ),
            None => t(
                "commands.scoreboard.players.set.success.multiple",
                vec![c(objective), Arg::Int(n), Arg::Int(amount)],
            ),
        })
    } else {
        let key = if op == S::Add { "add" } else { "remove" };
        tracker.feedback(source, env, true, true, None, |one, n, total| match one {
            Some(h) => t(
                &format!("commands.scoreboard.players.{key}.success.single"),
                vec![
                    Arg::Int(amount),
                    c(objective),
                    c(h.display(env)),
                    Arg::Int(total),
                ],
            ),
            None => t(
                &format!("commands.scoreboard.players.{key}.success.multiple"),
                vec![Arg::Int(amount), c(objective), Arg::Int(n)],
            ),
        })
    }
}

/// `resetScores`: removes every score of the holders.
fn reset_scores(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let systems = &env.global.systems;
    let targets = holders(args, "targets", source, env, true)?;
    let mut tracker = Tracker::<Holder>::default();
    {
        let mut board = systems.game.scoreboard();
        for holder in &targets {
            board.reset_all(&holder.name);
            tracker.track(holder, 1);
        }
    }
    tracker.feedback(source, env, true, false, None, |one, n, _| match one {
        Some(h) => t(
            "commands.scoreboard.players.reset.all.single",
            vec![c(h.display(env))],
        ),
        None => t(
            "commands.scoreboard.players.reset.all.multiple",
            vec![Arg::Int(n)],
        ),
    })
}

/// `resetScore`: removes one objective's score of the holders.
fn reset_score(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let systems = &env.global.systems;
    let targets = holders(args, "targets", source, env, true)?;
    let name = objective(env, args, "objective")?;
    let mut tracker = Tracker::<Holder>::default();
    {
        let mut board = systems.game.scoreboard();
        for holder in &targets {
            board.reset_score(&holder.name, name);
            tracker.track(holder, 1);
        }
    }
    let objective = formatted(env, name);
    tracker.feedback(source, env, true, false, None, |one, n, _| match one {
        Some(h) => t(
            "commands.scoreboard.players.reset.specific.single",
            vec![c(objective), c(h.display(env))],
        ),
        None => t(
            "commands.scoreboard.players.reset.specific.multiple",
            vec![c(objective), Arg::Int(n)],
        ),
    })
}

/// `enableTrigger`: unlocks a trigger objective for the holders.
fn enable_trigger(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let systems = &env.global.systems;
    let targets = holders(args, "targets", source, env, true)?;
    let name = objective(env, args, "objective")?;
    let is_trigger = systems
        .game
        .scoreboard()
        .objective(name)
        .is_some_and(|o| o.criteria == CriteriaKind::Trigger);
    if !is_trigger {
        return Err(CommandError::new(
            "commands.scoreboard.players.enable.invalid",
            vec![],
        ));
    }
    let mut tracker = Tracker::<Holder>::default();
    {
        let mut board = systems.game.scoreboard();
        for holder in &targets {
            let locked = board.score(&holder.name, name).is_none_or(|s| s.locked);
            if locked {
                board.set_locked(&holder.name, name, false);
                tracker.track(holder, 1);
            }
        }
    }
    let objective = formatted(env, name);
    tracker.feedback(
        source,
        env,
        true,
        false,
        Some(CommandError::new(
            "commands.scoreboard.players.enable.failed",
            vec![],
        )),
        |one, n, _| match one {
            Some(h) => t(
                "commands.scoreboard.players.enable.success.single",
                vec![c(objective), c(h.display(env))],
            ),
            None => t(
                "commands.scoreboard.players.enable.success.multiple",
                vec![c(objective), Arg::Int(n)],
            ),
        },
    )
}

/// `setScoreDisplay`: the display name of the holders' scores.
fn set_score_display(
    op: ScoreboardOp,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    use ScoreboardOp as S;
    let systems = &env.global.systems;
    let targets = holders(args, "targets", source, env, true)?;
    let name = objective(env, args, "objective")?;
    let display = if op == S::DisplayName {
        component(args, "name")
    } else {
        None
    };
    let mut tracker = Tracker::<Holder>::default();
    {
        let mut board = systems.game.scoreboard();
        for holder in &targets {
            board.set_score_display(&holder.name, name, display.clone());
            tracker.track(holder, 1);
        }
    }
    let objective = formatted(env, name);
    match display {
        None => tracker.feedback(source, env, true, false, None, |one, n, _| match one {
            Some(h) => t(
                "commands.scoreboard.players.display.name.clear.success.single",
                vec![c(h.display(env)), c(objective)],
            ),
            None => t(
                "commands.scoreboard.players.display.name.clear.success.multiple",
                vec![Arg::Int(n), c(objective)],
            ),
        }),
        Some(d) => tracker.feedback(source, env, true, false, None, |one, n, _| match one {
            Some(h) => t(
                "commands.scoreboard.players.display.name.set.success.single",
                vec![c(d), c(h.display(env)), c(objective)],
            ),
            None => t(
                "commands.scoreboard.players.display.name.set.success.multiple",
                vec![c(d), Arg::Int(n), c(objective)],
            ),
        }),
    }
}

/// `setScoreNumberFormat`: the number format of the holders' scores.
fn set_score_number_format(
    op: ScoreboardOp,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let systems = &env.global.systems;
    let targets = holders(args, "targets", source, env, true)?;
    let name = objective(env, args, "objective")?;
    let format = number_format(op, args);
    let set = format.is_some();
    let mut tracker = Tracker::<Holder>::default();
    {
        let mut board = systems.game.scoreboard();
        for holder in &targets {
            board.set_score_format(&holder.name, name, format.clone());
            tracker.track(holder, 1);
        }
    }
    let objective = formatted(env, name);
    let kind = if set { "set" } else { "clear" };
    tracker.feedback(source, env, true, false, None, |one, n, _| match one {
        Some(h) => t(
            &format!("commands.scoreboard.players.display.numberFormat.{kind}.success.single"),
            vec![c(h.display(env)), c(objective)],
        ),
        None => t(
            &format!("commands.scoreboard.players.display.numberFormat.{kind}.success.multiple"),
            vec![Arg::Int(n), c(objective)],
        ),
    })
}

/// `performOperation`: an operation between two holders' scores.
fn perform_operation(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let systems = &env.global.systems;
    let targets = holders(args, "targets", source, env, true)?;
    let (target_objective, target_auto) = writable(env, args, "targetObjective")?;
    let Some(GameValue::Operation(operation)) = args.game("operation") else {
        return Err(missing("operation"));
    };
    let sources = holders(args, "source", source, env, true)?;
    let source_objective = objective(env, args, "sourceObjective")?;
    let mut tracker = Tracker::<&Holder>::default();
    let target_displays = auto_displays(env, target_auto, &targets);
    let source_displays = if *operation == ScoreOperation::Swap {
        let auto = env
            .global
            .systems
            .game
            .scoreboard()
            .objective(source_objective)
            .is_some_and(|o| o.display_auto_update);
        auto_displays(env, auto, &sources)
    } else {
        Vec::new()
    };
    {
        let mut board = systems.game.scoreboard();
        let swap = *operation == ScoreOperation::Swap;
        for (i, target) in targets.iter().enumerate() {
            // The target's value as set last: only a swap with the same score changes it
            // through the source.
            let mut a = board
                .touch_value(&target.name, target_objective)
                .unwrap_or(0);
            for (j, from) in sources.iter().enumerate() {
                let b = board.touch_value(&from.name, source_objective).unwrap_or(0);
                if swap && j > 0 {
                    a = board
                        .score(&target.name, target_objective)
                        .map_or(0, |s| s.value);
                }
                let (new_a, new_b) = operate(*operation, a, b)?;
                a = new_a;
                board.set_score(
                    &target.name,
                    target_objective,
                    new_a,
                    target_displays.get(i).and_then(Option::as_ref),
                );
                if swap {
                    board.set_score(
                        &from.name,
                        source_objective,
                        new_b,
                        source_displays.get(j).and_then(Option::as_ref),
                    );
                }
            }
            if swap {
                a = board
                    .score(&target.name, target_objective)
                    .map_or(0, |s| s.value);
            }
            tracker.track(&target, a);
        }
    }
    if source.silent {
        return Ok(tracker.total());
    }
    let objective = formatted(env, target_objective);
    tracker.feedback(source, env, true, true, None, |one, n, total| match one {
        Some(h) => t(
            "commands.scoreboard.players.operation.success.single",
            vec![c(objective), c(h.display(env)), Arg::Int(total)],
        ),
        None => t(
            "commands.scoreboard.players.operation.success.multiple",
            vec![c(objective), Arg::Int(n)],
        ),
    })
}
