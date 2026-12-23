//! The host gate of owner-bound calls: how a `[read]` or `[write]` call reaches the world that
//! owns its subject ([plugin world access](../../../../docs/architecture/plugin-world-access.md)).
//! The owning world answers every call; the gate only finds the way to it:
//!
//! - the context's own world owns the subject: it answers, lending the subject at once (L) or
//!   queueing the write to the end of its step (W), as its view decides;
//! - the context holds every world (global, exclusive and joint input callbacks): the subject's
//!   world answers at once;
//! - another world owns it: a world lent for the input phase answers at once, a read of a
//!   player of a ticking world answers from its last tick, everything else is handed over by
//!   the owner (H, [`crate::Handover`]); a write the handed view of the owner's step cannot
//!   make waits in that world's queue (W there). Calls the owner refuses are counted by reason
//!   ([`Counts`]).

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

use hybrid_abi::{self as abi, status};
use hybrid_handover::Refused;
use hybrid_platform::time::{Duration, Instant, now};

use super::write_behind::{self, keep::CallArgs};
use super::{Error, Result, Subject, World};
use crate::Plugin;
use crate::context::CallCtx;

/// Runs the `[write]` call `f` on the world that owns `subject`, reached from `ctx`.
pub(crate) fn on_owner<R>(
    ctx: &mut CallCtx<'_, '_>,
    subject: &Subject,
    mut f: impl FnMut(&mut dyn World) -> Result<R>,
) -> Result<R> {
    if let Some(world) = ctx.world.as_deref_mut()
        && world.owns(subject)
    {
        return f(world);
    }
    let answer = Cell::new(None);
    reach(
        ctx,
        subject,
        &mut |w| f(w).map(|r| answer.set(Some(r))),
        None,
    )?;
    answer.take().ok_or_else(Error::wrong_owner)
}

/// A call on the way to another world's owner. Every call shares that way: it keeps its answer
/// itself, so the way is compiled once instead of once per host function.
type Call<'f> = dyn FnMut(&mut dyn World) -> Result<()> + 'f;

/// How a write that a view cannot make now waits for its world's next apply point (W): it
/// copies the write's arguments and keeps the answer the write will give
/// ([`on_owner_or_queue`]).
type Queue<'q> = dyn FnMut(&CallArgs, &dyn World) -> Result<write_behind::Queued> + 'q;

/// [`on_owner`] for a subject the context's own world does not own; a write `queue` can wait
/// in the queue of the other world's step view it is handed (H).
fn reach(
    ctx: &mut CallCtx<'_, '_>,
    subject: &Subject,
    f: &mut Call<'_>,
    mut queue: Option<&mut Queue<'_>>,
) -> Result<()> {
    let plugin = ctx.plugin.abi_id;
    if let Some(world) = ctx.world.as_deref_mut() {
        if world.owns(subject) {
            return f(world);
        }
        return match peer(ctx.plugin, Some(world), subject, f) {
            Ok(result) => result,
            Err(f) => handover(ctx, subject, true, |w, step| {
                try_on(w, step, subject, plugin, f, queue.as_deref_mut())
            }),
        };
    }
    if ctx.worlds.is_some() {
        return lent(ctx, subject, f);
    }
    // An event without a world, inside a use that has the other worlds (a global phase).
    let f = match peer(ctx.plugin, None, subject, f) {
        Ok(result) => return result,
        Err(f) => f,
    };
    handover(ctx, subject, true, |w, step| {
        try_on(w, step, subject, plugin, f, queue.as_deref_mut())
    })
}

/// Runs `f` on a world handed over; on the view of a step that cannot make it now but keeps
/// the world's writes, a write with a `queue` waits there (W of that world) instead of asking
/// for the whole world, which its owner may not be able to lend (it waits for this thread).
fn try_on(
    world: &mut dyn World,
    step: bool,
    subject: &Subject,
    plugin: abi::PluginId,
    f: &mut Call<'_>,
    queue: Option<&mut Queue<'_>>,
) -> Result<()> {
    match queue {
        Some(queue) if step && world.write_behind().is_some() => {
            try_or_queue(world, subject, plugin, f, queue)
        }
        _ => f(world),
    }
}

/// Runs the `[write]` call `f` on the world that owns `subject`, reached from `ctx`. The
/// context's own world tries it at once (L); when its view cannot make it now (`WRONG_OWNER`:
/// the step lends the world read-only), the write waits for the world's next apply point (W):
/// `queue` copies its arguments and answers from the view and the queued writes as the write
/// will. Writes to an entity a queued spawn adds wait for it without trying. A write to another
/// world waits the same way in the queue of that world's step view it is handed (H).
pub(crate) fn on_owner_or_queue<R>(
    ctx: &mut CallCtx<'_, '_>,
    subject: &Subject,
    mut f: impl FnMut(&mut dyn World) -> Result<R>,
    queue: impl FnOnce(&CallArgs, &dyn World) -> Result<(R, write_behind::Queued)>,
) -> Result<R> {
    let answer = Cell::new(None);
    let mut queue = Some(queue);
    let mut queue = |args: &CallArgs, world: &dyn World| match queue.take() {
        Some(queue) => queue(args, world).map(|(r, queued)| {
            answer.set(Some(r));
            queued
        }),
        None => Err(Error::wrong_owner()),
    };
    let plugin = ctx.plugin.abi_id;
    match ctx.world.as_deref_mut().filter(|w| {
        w.write_behind()
            .is_some_and(|b| b.is_draft(subject) || w.owns(subject))
    }) {
        Some(world) => {
            if !is_draft(world, subject) {
                match f(world) {
                    Err(e) if e.code == status::WRONG_OWNER => {}
                    done => return done,
                }
            }
            queue_write(world, subject, plugin, &mut queue)?;
        }
        None => reach(
            ctx,
            subject,
            &mut |w| f(w).map(|r| answer.set(Some(r))),
            Some(&mut queue),
        )?,
    }
    answer.take().ok_or_else(Error::wrong_owner)
}

/// Whether `subject` is a draft of the writes `world`'s view keeps: a write to it waits for
/// the queued spawn that adds it.
fn is_draft(world: &dyn World, subject: &Subject) -> bool {
    world.write_behind().is_some_and(|b| b.is_draft(subject))
}

/// Tries the write `f` on a view that keeps its world's writes, which owns `subject` or drafts
/// it; when the view cannot make it now (`WRONG_OWNER`), or the subject is a draft, `queue`
/// queues it to the world's next apply point and answers as it will.
fn try_or_queue(
    world: &mut dyn World,
    subject: &Subject,
    plugin: abi::PluginId,
    f: &mut Call<'_>,
    queue: &mut Queue<'_>,
) -> Result<()> {
    if !is_draft(world, subject) {
        match f(world) {
            Err(e) if e.code == status::WRONG_OWNER => {}
            done => return done,
        }
    }
    queue_write(world, subject, plugin, queue)
}

/// Queues the write `queue` copies to the next apply point of `world`, whose view keeps its
/// writes.
fn queue_write(
    world: &mut dyn World,
    subject: &Subject,
    plugin: abi::PluginId,
    queue: &mut Queue<'_>,
) -> Result<()> {
    let inner = crate::Inner::resolve(plugin)
        .map(|(inner, _)| inner)
        .ok_or_else(Error::wrong_phase)?;
    let server = std::sync::Arc::clone(inner.server().ok_or_else(Error::wrong_phase)?);
    // Inside the host function whose arguments `queue` copies.
    let args = CallArgs::new(server);
    let queued = queue(&args, &*world)?;
    let behind = world.write_behind().ok_or_else(Error::wrong_owner)?;
    behind.queue(&*world, *subject, queued)
}

/// Runs the `[read]` call `f` on the world that owns `subject`, reached from `ctx`. A read of
/// a player of a ticking world answers from that world's last tick when it can, unless this
/// callback wrote into that world: then it reads its own writes through the owner (a player
/// between worlds, which none has, always answers from there). When the owner cannot answer
/// (it refused, or neither its view nor the whole world could make the read), the player's
/// last tick answers all the same ([`last_tick`]).
pub(crate) fn read_on_owner(
    ctx: &mut CallCtx<'_, '_>,
    subject: &Subject,
    f: impl FnMut(&mut dyn World) -> Result<()>,
) -> Result<()> {
    read_on(ctx, subject, false, f)
}

/// A `[read]` that the subject's world answers from what it publishes for every thread when it
/// can (a biome search on the world's generator, which Paper runs on the calling thread): the
/// owner lends its world only for a read that does not answer there. The context's own world
/// answers its own reads.
pub(crate) fn read_published_first(
    ctx: &mut CallCtx<'_, '_>,
    subject: &Subject,
    mut f: impl FnMut(&mut dyn World) -> Result<()>,
) -> Result<()> {
    if !ctx.world.as_deref().is_some_and(|w| w.owns(subject))
        && let Some((inner, _)) = crate::Inner::resolve(ctx.plugin.abi_id)
        && let Some(handover) = inner.server().and_then(|server| server.handover())
    {
        let mut result = None;
        handover.published(subject, &mut |world| result = Some(f(world)));
        match result {
            Some(Err(e)) if matches!(e.code, status::UNSUPPORTED | status::WRONG_OWNER) => {}
            Some(result) => return result,
            None => {}
        }
    }
    read_on(ctx, subject, false, f)
}

/// [`read_on_owner`] for a read of the inventory of `subject`, which a view that owns only
/// that inventory answers too ([`super::Owned::owns_inventory_only`]).
pub(crate) fn read_inventory_on_owner(
    ctx: &mut CallCtx<'_, '_>,
    subject: &Subject,
    f: impl FnMut(&mut dyn World) -> Result<()>,
) -> Result<()> {
    read_on(ctx, subject, true, f)
}

fn read_on(
    ctx: &mut CallCtx<'_, '_>,
    subject: &Subject,
    inventory: bool,
    mut f: impl FnMut(&mut dyn World) -> Result<()>,
) -> Result<()> {
    if let Some(world) = ctx.world.as_deref_mut()
        && world.owns(subject)
        && (inventory || !world.owns_inventory_only(subject))
    {
        // What the view cannot make, its world's owner can (a callback of another thread
        // than the owner's, such as a plugin message's on the network thread).
        match f(world) {
            Err(e) if e.code == status::UNSUPPORTED => {}
            result => return result,
        }
    }
    read_elsewhere(ctx, subject, &mut f)
}

/// [`read_on_owner`] once the context's own world did not answer.
fn read_elsewhere(ctx: &mut CallCtx<'_, '_>, subject: &Subject, f: &mut Call<'_>) -> Result<()> {
    if ctx.world.is_none() && ctx.worlds.is_some() {
        // The context holds every world: it lends the subject's at once, so nothing is asked
        // of the peers or the last tick and no read waits to be timed.
        let result = lent(ctx, subject, |w| f(w));
        return or_published(ctx, subject, f, result);
    }
    let handed = ctx.handed_worlds();
    if let Some(world) = ctx.world.as_deref_mut() {
        let mut result = None;
        crate::context::visit_peer(subject, false, &mut |other, fires| {
            if result.is_none() && other.owns(subject) {
                let own = fires.then_some(&mut *world);
                result = Some(holding_own(ctx.plugin, own, || f(other)));
            }
        });
        if result.is_none() {
            world.last_tick(subject, &mut |other| {
                if other.between_worlds() || !handed.contains(other.handle().index) {
                    result = Some(f(other));
                }
            });
        }
        match result {
            // What the view or the published values cannot answer, the owner can.
            Some(Err(e)) if matches!(e.code, status::UNSUPPORTED | status::WRONG_OWNER) => {}
            Some(result) => return result,
            None => {}
        }
    } else {
        // An event without a world, inside a use that has the other worlds (a global phase).
        let mut result = None;
        crate::context::visit_peer(subject, false, &mut |other, _| {
            if result.is_none() && other.owns(subject) {
                result = Some(f(other));
            }
        });
        if let Some(result) = result {
            return result;
        }
    }
    let since = now();
    let result = handover(ctx, subject, false, |w, _| f(w));
    waited(ctx, subject, since);
    or_published(ctx, subject, f, result)
}

/// The `result` of a read its owner could not make (`WRONG_OWNER`), answered from the player's
/// last tick or what the subject's world publishes when they can.
fn or_published(
    ctx: &mut CallCtx<'_, '_>,
    subject: &Subject,
    f: &mut Call<'_>,
    result: Result<()>,
) -> Result<()> {
    match result {
        Err(e) if e.code == status::WRONG_OWNER => {
            // The owner is this thread, in a use it cannot lend (a permission check while it
            // sends a command tree, which Paper builds off its main thread), or waits for the
            // chunk this generator code makes: the player as its world published it last.
            let why = refusal_of(&e);
            let own = matches!(why, Some(Refused::Reentrant | Refused::Generator));
            last_tick(ctx, subject, f)
                .or_else(|| published(ctx, subject, f, own))
                .unwrap_or_else(|| {
                    if let Some(why) = why {
                        report_refused(ctx.plugin, subject, why);
                    }
                    Err(e)
                })
        }
        // A world that is built and cannot be lent yet: its spawn as its level data gives it;
        // every other read stays not found.
        // A player whose step waits for a chunk is out of the world it lends generator code.
        Err(e) if e.code == status::NOT_FOUND => building(ctx, subject, f)
            .or_else(|| {
                hybrid_handover::generating()
                    .then(|| published(ctx, subject, f, true))
                    .flatten()
            })
            .unwrap_or(Err(e)),
        result => result,
    }
}

/// What the world of `subject` gives while it is built ([`crate::Handover::building`]): only
/// its spawn. `None` when it gives nothing that answers the read.
fn building(ctx: &CallCtx<'_, '_>, subject: &Subject, f: &mut Call<'_>) -> Option<Result<()>> {
    let (inner, _) = crate::Inner::resolve(ctx.plugin.abi_id)?;
    let handover = inner.server()?.handover()?;
    let mut result = None;
    handover.building(subject, &mut |world| result = Some(f(world)));
    result.filter(Result::is_ok)
}

/// What the subject's world publishes for every thread ([`crate::Handover::published`]): the
/// answer of a read its owner could not lend the world for. `None` when it publishes nothing
/// that answers the read. A write into the world updates what it publishes as it applies (the
/// spawn's shared cells), so the answer also holds after this callback wrote into the world.
/// `own`: the owner is this thread ([`REENTRANT`]) or waits for its chunk; a player is then
/// also read as its world published it at the end of its last tick
/// ([`crate::Handover::published_player`]).
fn published(
    ctx: &CallCtx<'_, '_>,
    subject: &Subject,
    f: &mut Call<'_>,
    own: bool,
) -> Option<Result<()>> {
    let (inner, _) = crate::Inner::resolve(ctx.plugin.abi_id)?;
    let server = inner.server()?;
    let handover = server.handover()?;
    let mut result = None;
    handover.published(subject, &mut |world| result = Some(f(world)));
    if own && result.is_none() {
        handover.published_player(subject, &mut |world| result = Some(f(world)));
    }
    result.filter(Result::is_ok)
}

/// A player of another world as its world ended its last tick, published to the context's own
/// world: the answer of a read its owner could not make now. `None` when the own world does
/// not have the player or the read is not one of those values. A player of the context's own
/// world is never published there, so it never answers from an earlier tick.
fn last_tick(ctx: &mut CallCtx<'_, '_>, subject: &Subject, f: &mut Call<'_>) -> Option<Result<()>> {
    let mut result = None;
    ctx.world
        .as_deref_mut()?
        .last_tick(subject, &mut |other| result = Some(f(other)));
    result.filter(Result::is_ok)
}

/// What the gate counts of one plugin's calls ([`crate::Plugin::gate`]); each count is
/// reported at every power of two.
#[derive(Debug, Default)]
pub(crate) struct Counts {
    /// Reads of its callbacks that waited [`SLOW_READ`] or longer for another world's owner.
    pub(crate) waited_reads: AtomicU64,
    /// Calls another world's owner refused because it waits for this plugin's lock.
    lock_holder: AtomicU64,
    /// Calls of its generators a world refused because it waits for the chunk they make.
    generator: AtomicU64,
    /// Calls on a world this thread holds in a use it cannot lend.
    reentrant: AtomicU64,
    /// Calls another world's owner refused because it waits for this thread through others.
    cycle: AtomicU64,
}

/// How long a read of a callback may wait for another thread before it is reported.
pub(crate) const SLOW_READ: Duration = Duration::from_millis(1);

/// The level a read of a callback that waited [`SLOW_READ`] or longer is logged at. Debug, not
/// a warning: a read handed over by another world's owner takes a few milliseconds whenever
/// that owner is busy (every plugin start), and the layers make no such read as a critical call
/// (only global calls that never wait), so it reported no stall, only ordinary handovers.
pub(crate) const WAITED_READ_LEVEL: log::Level = log::Level::Debug;

/// Counts and logs a read of a callback that waited [`SLOW_READ`] or longer for another world's
/// owner. A plugin may make reads that never call back as calls the JVM's safepoints do not
/// wait for (FFM `critical` downcalls): such a read must not wait for a thread that may itself
/// wait for a safepoint (a Java provider, or a world owner waiting for one), or both stop; the
/// count shows such waits in tests. Calls through a thread's context are not counted: no
/// callback is running there.
fn waited(ctx: &CallCtx<'_, '_>, subject: &Subject, since: Instant) {
    let waited = now().saturating_duration_since(since);
    if ctx.thread || waited < SLOW_READ {
        return;
    }
    let count = ctx.plugin.gate.waited_reads.fetch_add(1, Ordering::Relaxed) + 1;
    if count.is_power_of_two() {
        log::log!(
            WAITED_READ_LEVEL,
            "plugin {}: a read of a callback waited {waited:?} for the owner of {subject:?} \
             ({count} such reads so far); a read made as a critical call must not wait",
            ctx.plugin.id()
        );
    }
}

/// Runs the write `f` on a world lent to the input phase that owns `subject`, while this thread
/// holds the context's `own` world ([`holding_own`]); `f` back when none does.
fn peer<R, F: FnOnce(&mut dyn World) -> Result<R>>(
    plugin: &Plugin,
    mut own: Option<&mut (dyn World + '_)>,
    subject: &Subject,
    f: F,
) -> std::result::Result<Result<R>, F> {
    let mut call = Some(f);
    let mut result = None;
    crate::context::visit_peer(subject, true, &mut |other, _| {
        if other.owns(subject)
            && let Some(call) = call.take()
        {
            let own = own.as_deref_mut();
            result = Some(holding_own(plugin, own, || call(other)));
        }
    });
    match call {
        Some(f) => Err(f),
        None => Ok(result.unwrap_or_else(|| Err(Error::wrong_owner()))),
    }
}

/// Runs `call`, a call on another world that may fire events there, while this thread holds the
/// context's `own` world: the plugin calls of those events reach it, as Paper's listeners reach
/// every world.
fn holding_own<R>(
    plugin: &Plugin,
    own: Option<&mut (dyn World + '_)>,
    call: impl FnOnce() -> R,
) -> R {
    let Some(own) = own else {
        return call();
    };
    let inner = crate::Inner::resolve(plugin.abi_id).map(|(inner, _)| inner);
    let Some(handover) = inner.as_ref().and_then(|i| i.server()?.handover()) else {
        return call();
    };
    let mut call = Some(call);
    let mut result = None;
    handover.hold(own, &mut || result = call.take().map(|call| call()));
    match (result, call) {
        (Some(result), _) => result,
        (None, Some(call)) => call(),
        (None, None) => unreachable!("hold ran the call without a result"),
    }
}

/// A subject reached through the worlds a global, exclusive or joint input context holds.
fn lent<R>(
    ctx: &mut CallCtx<'_, '_>,
    subject: &Subject,
    f: impl FnOnce(&mut dyn World) -> Result<R>,
) -> Result<R> {
    let worlds = ctx.worlds.as_deref_mut().ok_or_else(Error::wrong_owner)?;
    let index = match *subject {
        Subject::World(world) | Subject::Block(world, _) => world.index,
        Subject::Any => 0,
        Subject::Entity(entity) => worlds
            .entity_world(entity.to_u128())
            .ok_or_else(|| Error::not_found("no loaded world holds the entity"))?,
    };
    let mut f = Some(f);
    let mut result = Err(Error::not_found("the world is not loaded"));
    worlds.with_world(index, &mut |world| {
        if let Some(f) = f.take() {
            result = if world.owns(subject) {
                f(world)
            } else {
                Err(Error::not_found("the world does not hold the subject"))
            };
        }
        status::OK
    });
    result
}

/// A subject whose world this thread does not hold: its owner hands the world over (H). A
/// call the view of a step cannot make runs once more on the whole world ([`on_world`]); an
/// entity's world is found by the worlds handed over ([`on_entity_world`]). `WRONG_OWNER`
/// while the server offers no handover.
fn handover<R>(
    ctx: &mut CallCtx<'_, '_>,
    subject: &Subject,
    write: bool,
    mut f: impl FnMut(&mut dyn World, bool) -> Result<R>,
) -> Result<R> {
    let plugin = ctx.plugin;
    let inner = crate::Inner::resolve(ctx.plugin.abi_id)
        .map(|(inner, _)| inner)
        .ok_or_else(Error::wrong_phase)?;
    // No server yet (plugins load) or any more (stop): no world exists, as on Paper.
    let server = inner
        .server()
        .ok_or_else(|| Error::not_found("no world is loaded"))?;
    let handover = server.handover().ok_or_else(Error::wrong_owner)?;
    // The context's own world does not hold the subject (the gate asked it first).
    let own = ctx.world.as_deref().map(|w| w.handle().index);
    // Finding an entity's world asks the worlds too, so it waits inside the hold below.
    let mut call = || -> Result<(u32, Result<R>)> {
        if let Subject::Entity(entity) = *subject {
            let entity = (entity.to_u128(), own);
            return on_entity_world(handover, plugin, subject, entity, write, &mut f);
        }
        let index = index_of(subject).unwrap_or(0);
        match on_world(handover, index, subject, write, &mut f) {
            Ok(Some(result)) => Ok((index, result)),
            Ok(None) => Err(Error::not_found("the world does not hold the subject")),
            Err(why) => Err(refused(plugin, subject, why, write)),
        }
    };
    // While it waits, this thread lends its own world to whoever waits for it: the other
    // world's owner may be one of them.
    let called = match ctx.world.as_deref_mut() {
        Some(own) => {
            let mut called = None;
            handover.hold(own, &mut || called = Some(call()));
            called.unwrap_or_else(|| Err(Error::wrong_owner()))
        }
        None => call(),
    };
    let (index, result) = called?;
    if write {
        ctx.hand_into(index);
    }
    result
}

/// Runs `f` on world `index`, handed over by its owner, when the world holds `subject`; `None`
/// when it does not. A call the view of a step cannot make runs once more on the whole world:
/// one that answers `WRONG_OWNER` (it needs the world's ports, and the view wrote nothing),
/// and a read the view does not have (`UNSUPPORTED`).
fn on_world<R>(
    handover: &dyn crate::Handover,
    index: u32,
    subject: &Subject,
    write: bool,
    f: &mut impl FnMut(&mut dyn World, bool) -> Result<R>,
) -> std::result::Result<Option<Result<R>>, Refused> {
    let mut whole = false;
    loop {
        let mut step = false;
        let mut result = None;
        handover.with_world(index, whole, &mut |world, lent_whole| {
            step = !lent_whole;
            if world.owns(subject) {
                result = Some(f(world, step));
            }
        })?;
        match &result {
            Some(Err(e))
                if step
                    && (e.code == status::WRONG_OWNER
                        || (!write && e.code == status::UNSUPPORTED)) =>
            {
                whole = true;
            }
            _ => return Ok(result),
        }
    }
}

/// Runs `f` on the loaded world that holds `entity`, found in the same handover that makes the
/// call: first the world the server knows (an online player's) and the one this thread last
/// found the entity in, then the others except the context's own (`entity.1`), which the gate
/// asked first. A world that refused is reported when no other world holds the entity; the
/// answer comes with the index of its world.
fn on_entity_world<R>(
    handover: &dyn crate::Handover,
    plugin: &Plugin,
    subject: &Subject,
    (entity, own): (u128, Option<u32>),
    write: bool,
    f: &mut impl FnMut(&mut dyn World, bool) -> Result<R>,
) -> Result<(u32, Result<R>)> {
    let mut order: Vec<u32> = Vec::new();
    // The worlds lent to this thread's input phase answered already: they do not hold it.
    let mut add = |index: u32| {
        if Some(index) != own && !order.contains(&index) && !crate::context::peer_has(index) {
            order.push(index);
        }
    };
    if let Some(index) = handover.entity_world(entity) {
        add(index);
    }
    if let Some(index) = ENTITY_WORLD
        .get()
        .filter(|&(e, _)| e == entity)
        .map(|(_, i)| i)
    {
        add(index);
    }
    handover.worlds(&mut add);
    let mut refusal = None;
    for index in order {
        match on_world(handover, index, subject, write, f) {
            Ok(Some(result)) => {
                ENTITY_WORLD.set(Some((entity, index)));
                return Ok((index, result));
            }
            Ok(None) | Err(Refused::Closed) => {}
            Err(why) => {
                refusal.get_or_insert(why);
            }
        }
    }
    Err(match refusal {
        Some(why) => refused(plugin, subject, why, write),
        None => Error::not_found("no loaded world holds the entity"),
    })
}

thread_local! {
    /// The entity this thread last found in another world, with that world's index: the next
    /// call on it asks that world first.
    static ENTITY_WORLD: std::cell::Cell<Option<(u128, u32)>> = const { std::cell::Cell::new(None) };
}

/// Why a read this thread's own world could not serve failed ([`refused`]).
const REENTRANT: &str = "this thread holds the world in a use it cannot lend";

/// The reasons an owner refuses a call: (reason, what it means), by [`Refused`].
const REASONS: [(Refused, &str, &str); 4] = [
    (
        Refused::LockHolder,
        "lock_holder",
        "its owner waits for this plugin's lock and has no view that can make the call",
    ),
    (
        Refused::Generator,
        "generator",
        "its owner waits for a chunk this generator makes",
    ),
    (Refused::Reentrant, "reentrant", REENTRANT),
    (
        Refused::Cycle,
        "cycle",
        "its owner waits for this thread through other worlds and has no view that can \
         make the call",
    ),
];

/// The error of a call another world's owner did not serve (the plugin gets `WRONG_OWNER`,
/// which Paper never answers there). A write is reported at once ([`report_refused`]); a read
/// only when the player's last tick and what its world publishes cannot answer it either
/// ([`or_published`]), as Paper answers it.
fn refused(plugin: &Plugin, subject: &Subject, why: Refused, write: bool) -> Error {
    let Some(&(_, _, what)) = REASONS.iter().find(|r| r.0 == why) else {
        return Error::code(status::NOT_FOUND);
    };
    if write {
        report_refused(plugin, subject, why);
    }
    Error::new(status::WRONG_OWNER, what)
}

/// The refusal a [`refused`] error names.
fn refusal_of(error: &Error) -> Option<Refused> {
    (error.code == status::WRONG_OWNER)
        .then(|| REASONS.iter().find(|r| r.2 == error.message))
        .flatten()
        .map(|r| r.0)
}

/// Counts a refused call by reason and reports it at every power of two.
fn report_refused(plugin: &Plugin, subject: &Subject, why: Refused) {
    let Some(&(_, reason, what)) = REASONS.iter().find(|r| r.0 == why) else {
        return;
    };
    let counts = &plugin.gate;
    let count = match why {
        Refused::LockHolder => &counts.lock_holder,
        Refused::Generator => &counts.generator,
        Refused::Cycle => &counts.cycle,
        Refused::Reentrant | Refused::Closed => &counts.reentrant,
    };
    let count = count.fetch_add(1, Ordering::Relaxed) + 1;
    if count.is_power_of_two() {
        super::generate::report_refusal(format!(
            "plugin {}: a call on {subject:?} was refused (reason={reason}, {count} so far for \
             this plugin and reason): {what}",
            plugin.id()
        ));
    }
}

/// The world index a subject names; `None` for entities (they move) and [`Subject::Any`].
fn index_of(subject: &Subject) -> Option<u32> {
    match *subject {
        Subject::World(world) | Subject::Block(world, _) => Some(world.index),
        Subject::Entity(_) | Subject::Any => None,
    }
}

#[cfg(test)]
#[path = "route_tests.rs"]
pub(crate) mod tests;
