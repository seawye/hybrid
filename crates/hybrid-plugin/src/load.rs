//! [`Load`]: what a plugin registers while it loads, and event subscriptions.

use std::ffi::c_void;
use std::marker::PhantomData;

use hybrid_abi::{self as abi, EventHeader, Status, priority, status};

use crate::ctx::Ctx;
use crate::entry::{Handover, Mode, Serialized, drop_box, guard, report};
use crate::error::Result;
use crate::event::{Custom, Event, EventKind};
use crate::raw;

/// What a plugin registers in `load`: event handlers, commands, permissions, its config,
/// providers and services. `M` is the plugin's [`Mode`]: [`Serialized`] handlers get `&mut P`,
/// [`Concurrent`](crate::Concurrent) ones `&P`.
#[derive(Debug)]
pub struct Load<P, M = Serialized> {
    _plugin: PhantomData<fn() -> (P, M)>,
}

impl<P: Send + 'static, M: Mode<P>> Load<P, M> {
    pub(crate) fn new() -> Self {
        Load {
            _plugin: PhantomData,
        }
    }

    /// Subscribes to an event kind: `load.on::<event::PlayerJoin>().handle(..)`.
    pub fn on<E: EventKind>(&mut self) -> On<'_, P, M, E> {
        On {
            kind: E::KIND,
            priority: priority::NORMAL,
            flags: 0,
            _load: PhantomData,
        }
    }

    /// Subscribes to a plugin event by name (`myplugin:thing`), fired by any plugin with
    /// [`Ctx::fire`].
    pub fn on_custom(&mut self, name: &str) -> Result<On<'_, P, M, Custom>> {
        let kind = self.event_kind(name)?;
        Ok(On {
            kind,
            priority: priority::NORMAL,
            flags: 0,
            _load: PhantomData,
        })
    }

    /// The kind of a plugin event by name, to fire it with [`Ctx::fire`].
    pub fn event_kind(&mut self, name: &str) -> Result<u32> {
        raw::events::kind_of(name)
    }

    /// Registers a command tree.
    pub fn command(&mut self, command: crate::Command<P, M>) -> Result<()> {
        crate::command::register(command)
    }

    /// Registers a permission node with its default.
    pub fn permission(&mut self, node: &str, default: crate::PermissionDefault) -> Result<()> {
        raw::commands::register_permission(node, default.to_raw())
    }

    /// Loads the plugin's `config.toml`, written from `defaults` when it does not exist yet.
    pub fn config(&mut self, defaults: &str) -> Result<crate::Config> {
        raw::data::config_load(defaults)?;
        Ok(crate::Config::new())
    }

    /// The key of a name, resolved once: `load.key("minecraft:gold_nugget")`.
    pub fn key(&mut self, name: &str) -> Result<crate::Key> {
        crate::Key::of(name)
    }

    /// Registers a plugin message channel (`namespace:path`) players may send on.
    pub fn channel(&mut self, channel: &str) -> Result<()> {
        raw::network::register_channel(channel)
    }

    /// Registers a configuration-phase plugin message channel (`namespace:path`) advertised
    /// in `minecraft:register` during initial configuration.
    pub fn config_channel(&mut self, channel: &str) -> Result<()> {
        raw::network::register_config_channel(channel)
    }
}

/// What a subscription borrows: the load and the kind.
type LoadOf<'l, P, M, E> = (&'l mut Load<P, M>, fn() -> E);

/// An event subscription being built ([`Load::on`]).
#[derive(Debug)]
#[must_use = "a subscription does nothing until `handle` registers it"]
pub struct On<'l, P, M, E> {
    kind: u32,
    priority: i32,
    flags: u32,
    _load: PhantomData<LoadOf<'l, P, M, E>>,
}

/// Handler priorities: lower runs first, [`Priority::MONITOR`] last and must not change the
/// event.
#[derive(Debug)]
pub struct Priority;

impl Priority {
    /// Runs first.
    pub const LOWEST: i32 = priority::LOWEST;
    /// Runs early.
    pub const LOW: i32 = priority::LOW;
    /// The default.
    pub const NORMAL: i32 = priority::NORMAL;
    /// Runs late.
    pub const HIGH: i32 = priority::HIGH;
    /// Runs last among the handlers that may change the event.
    pub const HIGHEST: i32 = priority::HIGHEST;
    /// Observes the outcome; must not change it.
    pub const MONITOR: i32 = priority::MONITOR;
}

/// A registered handler, to unsubscribe it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Subscription(pub u64);

impl Subscription {
    /// Removes the handler.
    pub fn cancel(self) -> Result<()> {
        raw::events::unsubscribe(self.0)
    }
}

impl<P: Send + 'static, M: Mode<P>, E: EventKind> On<'_, P, M, E> {
    /// Sets the priority ([`Priority`]); any `i32`.
    pub fn priority(mut self, priority: i32) -> Self {
        self.priority = priority;
        self
    }

    /// Skips events a handler before cancelled.
    pub fn ignore_cancelled(mut self) -> Self {
        self.flags |= abi::events::subscribe_flag::IGNORE_CANCELLED;
        self
    }

    /// Lets the handler run while another call of this plugin runs on the same thread (an
    /// event fired by the plugin's own action). A serialized plugin's state is in use then:
    /// such a call is refused, so nested handlers of serialized plugins should not need it.
    pub fn nested(mut self) -> Self {
        self.flags |= abi::events::subscribe_flag::NESTED;
        self
    }

    /// Registers the handler. An error it returns is logged under the plugin's name; a panic
    /// disables the plugin.
    pub fn handle<F>(self, handler: F) -> Result<Subscription>
    where
        F: Fn(M::This<'_>, &Ctx<'_>, &mut E::Event<'_>) -> Result<()> + Send + Sync + 'static,
    {
        let user = Handover::new(handler);
        let spec = abi::events::SubscribeSpec {
            size: hybrid_abi::size_of::<abi::events::SubscribeSpec>(),
            kind: self.kind,
            priority: self.priority,
            flags: self.flags,
            run: run_event::<P, M, E, F>,
            drop: Some(drop_box::<F>),
            user: user.user(),
        };
        user.settle(raw::events::subscribe(&spec)).map(Subscription)
    }
}

unsafe extern "C" fn run_event<P, M, E, F>(
    user: *mut c_void,
    ctx: abi::Ctx,
    header: *mut EventHeader,
) -> Status
where
    P: Send + 'static,
    M: Mode<P>,
    E: EventKind,
    F: Fn(M::This<'_>, &Ctx<'_>, &mut E::Event<'_>) -> Result<()> + Send + Sync + 'static,
{
    guard(|| {
        // SAFETY: the host passes the header of the record of the subscribed kind, valid and
        // exclusive for the call; `user` is the handler leaked in `handle`.
        let (handler, header) = unsafe { (&*user.cast::<F>(), header.as_mut()) };
        let Some(header) = header else {
            return status::INVALID_ARGUMENT;
        };
        let size = size_of::<<E::Event<'_> as Event<'_>>::Raw>();
        if (header.size as usize) < size {
            return status::INVALID_ARGUMENT;
        }
        // SAFETY: checked: the record is at least as large as the SDK's record of this kind;
        // the host lends it and what it points to for the call.
        let (raw, lent) = unsafe {
            (
                &mut *std::ptr::from_mut(header).cast::<<E::Event<'_> as Event<'_>>::Raw>(),
                crate::event::Lent::new(),
            )
        };
        let mut event = <E::Event<'_> as Event<'_>>::wrap(raw, lent);
        if !E::accepts(&event) {
            return status::OK;
        }
        let ctx = Ctx::new(ctx);
        report(
            "an event handler",
            M::with(|this| handler(this, &ctx, &mut event)),
        )
    })
}

/// How a permission node defaults when no provider decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionDefault {
    /// Nobody.
    False,
    /// Everybody.
    True,
    /// Operators.
    Op,
    /// Everybody but operators.
    NotOp,
}

impl PermissionDefault {
    fn to_raw(self) -> u32 {
        use abi::commands::permission_default as d;
        match self {
            PermissionDefault::False => d::FALSE,
            PermissionDefault::True => d::TRUE,
            PermissionDefault::Op => d::OP,
            PermissionDefault::NotOp => d::NOT_OP,
        }
    }
}
