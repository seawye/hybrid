//! Function lines prepared once on load and `/reload`: score commands, `execute if score`
//! tests and `execute store ... score` with plain holder names read their names, numbers and
//! operation from the parse result here (the store callback is made here once), so a run goes
//! straight to the scoreboard without the argument lookups, holder lists and objective checks
//! of the general path.
//!
//! A prepared step only covers the common case: a silent source, holders that are plain names
//! (no `*`, no entity or online player of that name) or a plain `@s` of an entity in the
//! source's world, existing objectives and no `displayAutoUpdate`. Everything else returns `None` before any change, and the line runs
//! the general path ([`crate::scores::run`], [`crate::execute::test`],
//! [`crate::execute::modify`]) instead, which does the
//! same in the same order.

use hybrid_command::bounds::IntRange;
use hybrid_command::error::CommandError;
use hybrid_command::game_values::{GameValue, ScoreHolderArg, ScoreOperation};
use hybrid_command::parse::{Args, Parsed};
use hybrid_command::selector::EntitySelector;

use hybrid_game::scoreboard::{Hint, Objective, Score, Scoreboard};

use crate::Env;
use crate::engine::Callback;
use crate::source::CommandSource;
use crate::syntax::{
    CommandId, CompareOp, DataKind, ExecuteCondition, ExecuteOp, ScoreboardOp, StoreTarget,
};

/// The prepared parts of a line; `None` from [`Prepared::of`] when nothing could be prepared.
#[derive(Debug)]
pub struct Prepared {
    /// The command.
    command: Option<ScoreCommand>,
    /// The `execute if|unless score` tests and `execute store ... score` by stage.
    stages: Box<[Option<StageStep>]>,
}

#[derive(Debug)]
enum StageStep {
    Test(ScoreTest),
    /// `execute store result|success score <holder> <objective>`; the callback of a name is
    /// made here once.
    Store {
        holder: Holder,
        objective: ObjectiveName,
        result: bool,
        callback: Option<Callback>,
    },
    /// `execute store result|success storage ...`: its callback, made here once.
    StoreStorage(Callback),
}

/// A score holder argument.
#[derive(Debug)]
enum Holder {
    /// A plain name.
    Name(Box<str>),
    /// `@s` without options: the entity the source runs as.
    This,
}

/// An objective name with [`Hint`]s of where the scoreboard has the objective and the score
/// of the holder it goes with.
#[derive(Debug)]
struct ObjectiveName {
    name: Box<str>,
    at: Hint,
    score: Hint,
}

impl ObjectiveName {
    fn new(name: &str) -> ObjectiveName {
        ObjectiveName {
            name: name.into(),
            at: Hint::default(),
            score: Hint::default(),
        }
    }

    /// The objective (`getObjective`).
    fn of<'b>(&self, board: &'b Scoreboard) -> Option<&'b Objective> {
        board.objective_hinted(&self.name, &self.at)
    }

    /// The holder's score in it, if any.
    fn score_of<'b>(&self, board: &'b Scoreboard, holder: &str) -> Option<&'b Score> {
        board.score_hinted(holder, &self.name, &self.score)
    }

    /// The (holder, objective, hint) of [`Scoreboard::change_score`] and
    /// [`Scoreboard::operate`].
    fn with<'b>(&'b self, holder: &'b str) -> (&'b str, &'b str, &'b Hint) {
        (holder, &self.name, &self.score)
    }
}

/// The `getScoreboardName` of a [`Holder`] for one run.
enum HolderName<'a> {
    Str(&'a str),
    Uuid(hybrid_protocol::types::UuidText),
}

impl std::ops::Deref for HolderName<'_> {
    type Target = str;

    fn deref(&self) -> &str {
        match self {
            HolderName::Str(s) => s,
            HolderName::Uuid(u) => u.as_str(),
        }
    }
}

#[derive(Debug)]
enum ScoreCommand {
    /// `scoreboard players set|add|remove <name> <objective> <score>`.
    Change {
        op: ScoreboardOp,
        holder: Holder,
        objective: ObjectiveName,
        amount: i32,
    },
    /// `scoreboard players operation <name> <objective> <op> <name> <objective>` (not `><`).
    Operation {
        target: Holder,
        target_objective: ObjectiveName,
        op: ScoreOperation,
        source: Holder,
        source_objective: ObjectiveName,
    },
    /// `scoreboard players get <name> <objective>`.
    Get {
        holder: Holder,
        objective: ObjectiveName,
    },
}

#[derive(Debug)]
struct ScoreTest {
    holder: Holder,
    objective: ObjectiveName,
    check: Check,
}

#[derive(Debug)]
enum Check {
    Matches(IntRange),
    Compare {
        op: CompareOp,
        holder: Holder,
        objective: ObjectiveName,
    },
}

impl Prepared {
    /// The prepared steps of a parsed line, if any.
    pub fn of(parsed: &Parsed<CommandId>) -> Option<Prepared> {
        let command = command(parsed.command, &parsed.args);
        let stages: Box<[Option<StageStep>]> = parsed
            .stages
            .iter()
            .map(|st| match st.modifier {
                Some(CommandId::Execute(ExecuteOp::Test { condition, .. })) => {
                    test(condition, &st.args).map(StageStep::Test)
                }
                Some(CommandId::Execute(ExecuteOp::Store {
                    target: StoreTarget::Score,
                    result,
                })) => {
                    let holder = name(&st.args, "targets")?;
                    let objective = st.args.string("objective")?;
                    let callback = match &holder {
                        Holder::Name(name) => {
                            Some(crate::execute::score_store(name, objective, result))
                        }
                        Holder::This => None,
                    };
                    Some(StageStep::Store {
                        holder,
                        objective: ObjectiveName::new(objective),
                        result,
                        callback,
                    })
                }
                Some(CommandId::Execute(ExecuteOp::Store {
                    target: StoreTarget::Data(DataKind::Storage, ty),
                    result,
                })) => {
                    crate::execute::storage_store(&st.args, ty, result).map(StageStep::StoreStorage)
                }
                _ => None,
            })
            .collect();
        (command.is_some() || stages.iter().any(Option::is_some))
            .then_some(Prepared { command, stages })
    }

    /// Runs the command if its prepared step covers this run.
    pub fn run(&self, source: &CommandSource, env: &Env<'_>) -> Option<Result<i32, CommandError>> {
        let command = self.command.as_ref()?;
        if !source.silent {
            return None;
        }
        match command {
            ScoreCommand::Change {
                op,
                holder,
                objective,
                amount,
            } => {
                let holder = resolve(holder, source, env)?;
                let mut board = env.global.systems.game.scoreboard();
                let o = objective.of(&board)?;
                if o.criteria.is_read_only() || o.display_auto_update {
                    return None;
                }
                Some(Ok(board.change_score(
                    objective.with(&holder),
                    |before| match op {
                        ScoreboardOp::Set => *amount,
                        ScoreboardOp::Add => before.wrapping_add(*amount),
                        _ => before.wrapping_sub(*amount),
                    },
                )))
            }
            ScoreCommand::Operation {
                target,
                target_objective,
                op,
                source: from,
                source_objective,
            } => {
                let target = resolve(target, source, env)?;
                let from = resolve(from, source, env)?;
                let mut board = env.global.systems.game.scoreboard();
                let o = target_objective.of(&board)?;
                if o.criteria.is_read_only() || o.display_auto_update {
                    return None;
                }
                source_objective.of(&board)?;
                Some(board.operate(
                    target_objective.with(&target),
                    source_objective.with(&from),
                    |a, b| crate::scores::operate(*op, a, b).map(|(a, _)| a),
                ))
            }
            ScoreCommand::Get { holder, objective } => {
                let holder = resolve(holder, source, env)?;
                let board = env.global.systems.game.scoreboard();
                objective.of(&board)?;
                objective.score_of(&board, &holder).map(|s| Ok(s.value))
            }
        }
    }

    /// Tests the condition of the stage if its prepared step covers this run (the count of
    /// [`crate::execute::test`]).
    pub fn test(
        &self,
        stage: usize,
        source: &CommandSource,
        env: &Env<'_>,
    ) -> Option<Result<i32, CommandError>> {
        let Some(StageStep::Test(test)) = self.stages.get(stage)? else {
            return None;
        };
        let this = resolve(&test.holder, source, env)?;
        let other = match &test.check {
            Check::Compare { holder, .. } => Some(resolve(holder, source, env)?),
            Check::Matches(_) => None,
        };
        let board = env.global.systems.game.scoreboard();
        test.objective.of(&board)?;
        let value = test.objective.score_of(&board, &this).map(|s| s.value);
        let passes = match &test.check {
            Check::Matches(range) => value.is_some_and(|v| range.matches(v)),
            Check::Compare { op, objective, .. } => {
                objective.of(&board)?;
                let other = other
                    .and_then(|h| objective.score_of(&board, &h))
                    .map(|s| s.value);
                match (value, other) {
                    (Some(a), Some(b)) => match op {
                        CompareOp::Eq => a == b,
                        CompareOp::Lt => a < b,
                        CompareOp::Le => a <= b,
                        CompareOp::Gt => a > b,
                        CompareOp::Ge => a >= b,
                    },
                    _ => false,
                }
            }
        };
        Some(Ok(i32::from(passes)))
    }

    /// The source of `execute store ... score` of the stage if its prepared step covers this
    /// run (the source of [`crate::execute::modify`]).
    pub fn store(
        &self,
        stage: usize,
        source: &CommandSource,
        env: &Env<'_>,
    ) -> Option<CommandSource> {
        let (holder, objective, result, callback) = match self.stages.get(stage)? {
            Some(StageStep::Store {
                holder,
                objective,
                result,
                callback,
            }) => (holder, objective, result, callback),
            Some(StageStep::StoreStorage(callback)) => {
                return Some(source.with_callback(Callback::chain(&source.callback, callback)));
            }
            _ => return None,
        };
        let name = resolve(holder, source, env)?;
        objective.of(&env.global.systems.game.scoreboard())?;
        let callback = match callback {
            Some(c) => c.clone(),
            None => crate::execute::score_store(&name, &objective.name, *result),
        };
        Some(source.with_callback(Callback::chain(&source.callback, &callback)))
    }
}

/// The holder's name for this run, `None` when the general path must resolve it: a name that
/// does not stand for itself (an entity of that UUID, an online player of that name:
/// [`crate::scores::named`]), or an `@s` without an entity of the source's world
/// ([`crate::select`]'s `current`).
fn resolve<'a>(
    holder: &'a Holder,
    source: &CommandSource,
    env: &'a Env<'_>,
) -> Option<HolderName<'a>> {
    match holder {
        Holder::Name(name) => crate::scores::named(env, source, name)
            .is_none()
            .then_some(HolderName::Str(name)),
        Holder::This => {
            use hybrid_command::Source as _;
            if !source.allows_selectors() {
                return None;
            }
            let own = source.entity.as_ref()?;
            let id = own.id.filter(|_| own.world == source.world)?;
            let entities = &env.level.entities;
            let e = entities.store.get(id)?;
            // `getScoreboardName`: a player's name, else the UUID.
            Some(match entities.player(id) {
                Some(p) => HolderName::Str(&p.profile.name),
                None => HolderName::Uuid(hybrid_protocol::types::Uuid(e.uuid()).text()),
            })
        }
    }
}

fn name(args: &Args, arg: &str) -> Option<Holder> {
    match args.game(arg)? {
        GameValue::ScoreHolder(ScoreHolderArg::Name(name)) => {
            Some(Holder::Name(name.as_str().into()))
        }
        GameValue::ScoreHolder(ScoreHolderArg::Selector(s)) if plain_this(s) => Some(Holder::This),
        _ => None,
    }
}

/// `@s` without options.
fn plain_this(s: &EntitySelector) -> bool {
    s.current_entity
        && s.includes_entities
        && s.filters.is_empty()
        && s.distance.is_none()
        && s.level.is_none()
        && s.x_rotation.is_none()
        && s.y_rotation.is_none()
        && s.delta.iter().all(Option::is_none)
        && s.player_name.is_none()
        && s.uuid.is_none()
}

fn objective(args: &Args, arg: &str) -> Option<ObjectiveName> {
    args.string(arg).map(|s| ObjectiveName::new(s))
}

fn command(command: CommandId, args: &Args) -> Option<ScoreCommand> {
    let CommandId::Scoreboard(op) = command else {
        return None;
    };
    match op {
        ScoreboardOp::Set | ScoreboardOp::Add | ScoreboardOp::Remove => {
            Some(ScoreCommand::Change {
                op,
                holder: name(args, "targets")?,
                objective: objective(args, "objective")?,
                amount: *args.int("score")?,
            })
        }
        ScoreboardOp::Operation => {
            let Some(GameValue::Operation(op)) = args.game("operation") else {
                return None;
            };
            if *op == ScoreOperation::Swap {
                return None;
            }
            Some(ScoreCommand::Operation {
                target: name(args, "targets")?,
                target_objective: objective(args, "targetObjective")?,
                op: *op,
                source: name(args, "source")?,
                source_objective: objective(args, "sourceObjective")?,
            })
        }
        ScoreboardOp::Get => Some(ScoreCommand::Get {
            holder: name(args, "target")?,
            objective: objective(args, "objective")?,
        }),
        _ => None,
    }
}

fn test(condition: ExecuteCondition, args: &Args) -> Option<ScoreTest> {
    let check = match condition {
        ExecuteCondition::ScoreMatches => Check::Matches(*args.int_range("range")?),
        ExecuteCondition::Score(op) => Check::Compare {
            op,
            holder: name(args, "source")?,
            objective: objective(args, "sourceObjective")?,
        },
        _ => return None,
    };
    Some(ScoreTest {
        holder: name(args, "target")?,
        objective: objective(args, "targetObjective")?,
        check,
    })
}
