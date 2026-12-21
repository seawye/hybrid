//! `hybrid pregen`: chunk pregeneration ([`crate::operator::pregen`]). `start` shows the
//! area, its chunks and the disk space it may take and waits for `confirm`; `status` shows the
//! progress with buttons to pause, continue and cancel.

use hybrid_data::names;
use std::fmt::Write as _;
use std::sync::atomic::Ordering;

use hybrid_command::Parsed;
use hybrid_command::error::CommandError;
use hybrid_command_exec::syntax::{CommandId, HybridOp};
use hybrid_protocol::text::style;
use hybrid_protocol::text::{ClickEvent, Component};

use super::hybrid_cmd::{count, err, name, short, t, value, world_arg};
use super::source::{CommandSource, SourceKind};
use crate::global::Global;
use crate::operator::pregen::{self, Area, Shape, Spec};
use crate::world::WorldId;

/// Radius in blocks of `start` without one.
const DEFAULT_RADIUS: i32 = 1000;

fn reply(source: &CommandSource, line: Component) {
    source.send_system(&source.global(), line);
}

/// Runs a `hybrid pregen` subcommand.
pub(super) fn run(
    op: HybridOp,
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    global: &Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    let world = world_arg(parsed, global)?;
    let jobs = &frame.operator.pregen;
    let none = || style::text(t("pregen.none", "No pregeneration is running", vec![]));
    let n = match op {
        HybridOp::PregenStart => return start(parsed, source, global, frame, world),
        HybridOp::PregenConfirm => return confirm(source, frame),
        HybridOp::PregenPause | HybridOp::PregenResume => {
            let pause = op == HybridOp::PregenPause;
            let n = jobs.set_paused(world, pause);
            jobs.save(frame.operator.dir());
            let line = if n == 0 {
                none()
            } else if pause {
                style::success(t(
                    "pregen.paused",
                    "Paused %s pregenerations",
                    vec![value(n.to_string())],
                ))
            } else {
                style::success(t(
                    "pregen.resumed",
                    "Continued %s pregenerations",
                    vec![value(n.to_string())],
                ))
            };
            reply(source, line);
            n
        }
        HybridOp::PregenCancel => {
            let n = jobs.cancel(world);
            let line = if n == 0 {
                none()
            } else {
                style::success(t(
                    "pregen.cancelling",
                    "Cancelling %s pregenerations",
                    vec![value(n.to_string())],
                ))
            };
            reply(source, line);
            n
        }
        _ => {
            let list = jobs.list();
            reply(source, style::header(t("pregen", "Pregeneration", vec![])));
            if list.is_empty() {
                reply(source, none());
            }
            for job in &list {
                for line in status_lines(job) {
                    reply(source, line);
                }
            }
            list.len()
        }
    };
    Ok(i32::try_from(n).unwrap_or(i32::MAX))
}

/// A running pregeneration: world, percent and chunks; rate, time left and disk space; buttons.
fn status_lines(job: &pregen::Job) -> [Component; 3] {
    let done = job.done.load(Ordering::Relaxed).min(job.total);
    let permille = done.saturating_mul(1000) / job.total.max(1);
    let paused = job.paused.load(Ordering::Relaxed);
    let world = short(&job.dimension);
    let mut line = style::item(
        style::name(world)
            .append(style::colored(": ", style::TEXT))
            .append(style::value(format!(
                "{}.{}%",
                permille / 10,
                permille % 10
            )))
            .append(style::colored(
                format!(
                    " ({}/{} chunks)",
                    style::number(done),
                    style::number(job.total)
                ),
                style::TEXT,
            )),
    );
    if let Some(reason) = pregen::throttle_label(job.throttle.load(Ordering::Relaxed)) {
        line = line.append(style::colored(format!(" ({reason})"), style::WARNING));
    }
    if job.idle {
        line = line.append(style::colored(" idle", style::TEXT));
    }
    let line = style::hover(
        line,
        Component::text(format!(
            "{} of radius {} chunks around chunk {} {}\n{} chunks existed already\n{} chunks \
             could not be loaded",
            job.area.shape.name(),
            job.area.radius,
            job.area.center.0,
            job.area.center.1,
            style::number(job.skipped.load(Ordering::Relaxed)),
            style::number(job.failed.load(Ordering::Relaxed)),
        )),
    );
    let mut details = format!(
        "   {:.1} chunks/s, in-flight {}/{}, queued {}",
        job.rate(),
        job.in_flight.load(Ordering::Relaxed),
        job.max_in_flight,
        job.queued.load(Ordering::Relaxed),
    );
    if let Some(secs) = job.seconds_left().filter(|_| !paused) {
        let _ = write!(
            details,
            ", {} left",
            crate::operator::restart::duration_text(secs)
        );
    }
    let _ = write!(
        details,
        ", {} on disk",
        crate::diagnostics::bytes(job.disk_used())
    );
    let button = |label: &str, sub: &str| {
        let command = format!("/hybrid pregen {sub} {}", job.dimension);
        style::button(
            Component::text(label),
            Component::text(command.clone()),
            ClickEvent::RunCommand(command),
        )
    };
    let toggle = if paused {
        button("Continue", "continue")
    } else {
        button("Pause", "pause")
    };
    let buttons = Component::text("   ")
        .append(toggle)
        .append(Component::text(" "))
        .append(button("Cancel", "cancel"));
    [line, style::colored(details, style::TEXT), buttons]
}

/// The words of the command line after the world (or after `start`): the literal options.
fn option_words(parsed: &Parsed<CommandId>) -> Vec<&str> {
    let input = parsed.input.as_str();
    let from = parsed
        .args
        .iter()
        .find(|a| a.name == "world")
        .map(|a| a.range.end)
        .or_else(|| {
            input
                .rfind("pregen start")
                .map(|i| i + "pregen start".len())
        })
        .unwrap_or(input.len());
    input.get(from..).unwrap_or("").split_whitespace().collect()
}

/// `hybrid pregen start ...`: the area, its chunks and the disk space it may take, kept for
/// `confirm`.
fn start(
    parsed: &Parsed<CommandId>,
    source: &CommandSource,
    global: &Global,
    frame: &std::sync::Arc<crate::frame::Frame>,
    world: Option<WorldId>,
) -> Result<i32, CommandError> {
    let world = world.unwrap_or(source.world);
    if frame.operator.pregen.of(world).is_some() {
        return Err(err(
            "pregen.running",
            "This world is being pregenerated already",
        ));
    }
    let words = option_words(parsed);
    let has = |word: &str| words.contains(&word);
    let dimension = global.world.dimensions.name_or_overworld(world).to_owned();
    let spawn = || {
        if dimension == names::dimension::OVERWORLD {
            let spawn = global.systems.game.spawn();
            (
                hybrid_base::math::floor(spawn.x),
                hybrid_base::math::floor(spawn.z),
            )
        } else {
            (0, 0)
        }
    };
    let center = match parsed.args.coordinates("center") {
        Some(c) => {
            let pos = super::exec::resolve_position(source, c);
            Some((
                hybrid_base::math::floor(pos.x),
                hybrid_base::math::floor(pos.z),
            ))
        }
        None if has("spawn") => Some(spawn()),
        None if source.world == world && matches!(source.kind, SourceKind::Player { .. }) => {
            Some((
                hybrid_base::math::floor(source.pos.x),
                hybrid_base::math::floor(source.pos.z),
            ))
        }
        None => None,
    };
    let center = center.unwrap_or_else(spawn);
    let radius = parsed.args.int("radius").copied();
    let chunks = has("chunks");
    let shape = if has("circle") {
        Shape::Circle
    } else {
        Shape::Square
    };
    let border = has("worldborder");
    let source = source.clone();
    let queued = frame.run_in_world(world, move |w| {
        let level_border = &w.level().border;
        // The border's square, or the radius in blocks (or chunks); both to whole chunks.
        let (center, blocks, shape) = if border {
            (
                (
                    hybrid_base::math::floor(level_border.center_x()),
                    hybrid_base::math::floor(level_border.center_z()),
                ),
                level_border.size() / 2.0,
                Shape::Square,
            )
        } else {
            let r = f64::from(radius.unwrap_or(DEFAULT_RADIUS));
            (center, if chunks { r * 16.0 } else { r }, shape)
        };
        #[allow(
            clippy::cast_possible_truncation,
            reason = "clamped to the largest radius first"
        )]
        let radius = (blocks / 16.0)
            .ceil()
            .clamp(1.0, f64::from(pregen::MAX_RADIUS)) as i32;
        let area = Area {
            center: (center.0 >> 4, center.1 >> 4),
            radius,
            shape,
        };
        let spec = Spec::new(world, area);
        let who = match &source.kind {
            SourceKind::Player { uuid, .. } => Some(*uuid),
            _ => None,
        };
        w.frame().operator.pregen.ask(who, spec);
        let anvil = pregen::is_anvil(&w.data.dir().join("region"));
        for line in estimate_lines(&w.frame().global, &spec, center, anvil) {
            reply(&source, line);
        }
    });
    if !queued {
        return Err(super::hybrid_cmd::not_running());
    }
    Ok(1)
}

/// What `start` shows before `confirm`.
fn estimate_lines(global: &Global, spec: &Spec, center: (i32, i32), anvil: bool) -> Vec<Component> {
    let dimension = global.world.dimensions.name_or_overworld(spec.world);
    let total = spec.area.total();
    let bytes = total.saturating_mul(pregen::bytes_per_chunk(dimension, anvil));
    let area = format!(
        "{}, radius {} chunks around {} {}",
        spec.area.shape.name(),
        style::number(u64::from(spec.area.radius.unsigned_abs())),
        center.0,
        center.1
    );
    let confirm = "/hybrid pregen confirm";
    vec![
        style::header(t("pregen", "Pregeneration", vec![])),
        style::field(
            t("pregen.world", "World", vec![]),
            style::name(short(dimension)),
        ),
        style::field(t("pregen.area", "Area", vec![]), style::value(area)),
        style::field(
            t("pregen.chunks", "Chunks", vec![]),
            style::value(style::number(total)),
        ),
        style::hover(
            style::field(
                t("pregen.disk", "Disk space", vec![]),
                style::value(format!("about {}", crate::diagnostics::bytes(bytes))),
            ),
            Component::text(
                "An estimate for new chunks: chunks that exist already are skipped and take no \
                 new space",
            ),
        ),
        style::button(
            t("pregen.start", "Start", vec![]),
            Component::text(confirm),
            ClickEvent::RunCommand(confirm.to_owned()),
        )
        .append(style::colored(
            format!(" or {confirm} within 60 seconds"),
            style::TEXT,
        )),
    ]
}

/// `hybrid pregen confirm`: starts what `start` showed this source.
fn confirm(
    source: &CommandSource,
    frame: &std::sync::Arc<crate::frame::Frame>,
) -> Result<i32, CommandError> {
    let who = match &source.kind {
        SourceKind::Player { uuid, .. } => Some(*uuid),
        _ => None,
    };
    let spec = frame.operator.pregen.confirm(who).ok_or_else(|| {
        err(
            "pregen.unconfirmed",
            "Nothing to confirm: run /hybrid pregen start first",
        )
    })?;
    let source = source.clone();
    let handle = frame
        .handle
        .get()
        .ok_or_else(super::hybrid_cmd::not_running)?;
    handle.run_global(move |server| {
        let line = match pregen::start(server, spec, Some(source.clone())) {
            Ok(job) => style::hover(
                style::success(t(
                    "pregen.started",
                    "Pregenerating %s chunks of %s",
                    vec![count(job.total), name(short(&job.dimension))],
                )),
                Component::text(
                    "Progress every 30 seconds; /hybrid pregen status shows it at any time",
                ),
            ),
            Err(pregen::StartError::Running) => style::error(t(
                "pregen.running",
                "This world is being pregenerated already",
                vec![],
            )),
            Err(pregen::StartError::Cancelled) => style::error(t(
                "pregen.prevented",
                "A plugin prevented the pregeneration",
                vec![],
            )),
        };
        reply(&source, line);
    });
    Ok(1)
}
