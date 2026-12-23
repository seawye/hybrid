//! `hybrid.fakeplayers`: the host side of [`hybrid_abi::fakeplayers`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::fakeplayers::*;
#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::{
    Aabb, BlockBox, BlockPos, BlockState, Bool, Bytes, Ctx, DataValue, Each, In, InOut, ItemStack,
    Items, ItemsMut, Key, Location, Opt, Owner, PluginId, Ptr, Str, Text, Uuid, Value, Vec3,
    WorldHandle,
};

use crate::api::Subject;
use crate::api::write_behind::{QueuedWrite, keep::CallArgs};

hybrid_abi::hybrid_fakeplayers!(crate::api::generate::host_interface {
    global FakePlayersGlobal, read FakePlayersRead, write FakePlayersWrite, host FakePlayersHost;
});

/// The longest properties JSON `place` takes (a few signed textures).
const MAX_PROPERTIES_JSON: usize = 32 * 1024;

/// The worlds of a callback that holds them all: in the global events that may move players
/// between worlds, else only as the exclusive owner (as `players.move_now`).
fn all_worlds<'c, 'w>(
    ctx: &'c mut crate::context::CallCtx<'w, '_>,
) -> crate::api::Result<&'c mut (dyn crate::GlobalWorlds + 'w)> {
    if ctx.allow_transfer {
        ctx.worlds
            .as_deref_mut()
            .ok_or_else(crate::api::Error::wrong_owner)
    } else {
        ctx.exclusive()
    }
}

/// What places and removes players without a client in one world: only the whole world, its
/// owner's between its steps; a view of a step answers `WRONG_OWNER`.
pub trait FakePlayersWorld {
    /// Places `player` in this world now, as [`crate::GlobalWorlds::place_fake`]. When its
    /// saved data puts it into another loaded world and not `here`, nothing changes and the
    /// answer is that world.
    fn place_fake(
        &mut self,
        _player: &FakePlayer,
        _here: bool,
    ) -> Result<Option<WorldHandle>, hybrid_abi::Status> {
        Err(hybrid_abi::status::WRONG_OWNER)
    }

    /// Lets the player `player` of this world quit now, as [`crate::GlobalWorlds::remove_fake`].
    fn remove_fake(&mut self, _player: u128) -> Result<(), hybrid_abi::Status> {
        Err(hybrid_abi::status::WRONG_OWNER)
    }
}

impl crate::api::HostCall<'_> {
    /// Runs `f` on the world that owns `subject`, reached from `ctx` as a `[write]` call. A
    /// callback in a step, which cannot have the whole world before it returns, queues it with
    /// the step's other writes (W, [`crate::api::write_behind`]): `queue` gives the write, the
    /// world makes it at its next phase boundary with the whole world, in call order, and the
    /// call answers `None` at once. A view of its own world that keeps no writes leaves it to
    /// `later`, which the world's owner runs between its ticks.
    fn on_whole_world<R>(
        &self,
        ctx: &mut crate::context::CallCtx<'_, '_>,
        subject: &Subject,
        f: impl FnMut(&mut dyn crate::api::World) -> crate::api::Result<R>,
        queue: impl FnOnce(&dyn crate::api::World) -> crate::api::Result<QueuedWrite>,
        later: impl FnOnce(u32) -> crate::WorldTask,
    ) -> crate::api::Result<Option<R>> {
        let own = ctx
            .world
            .as_deref()
            .filter(|w| w.owns(subject))
            .map(|w| w.handle().index);
        let mut f = f;
        let queue = |_: &CallArgs, w: &dyn crate::api::World| {
            queue(w).map(|write| (None, (None, Vec::new(), write)))
        };
        match crate::api::on_owner_or_queue(ctx, subject, |w| f(w).map(Some), queue) {
            Err(e) if e.code == hybrid_abi::status::WRONG_OWNER && own.is_some() => {
                let index = own.unwrap_or_default();
                let server = self
                    .inner
                    .server()
                    .ok_or_else(crate::api::Error::wrong_owner)?;
                if server.run_on_world(index, later(index)) {
                    Ok(None)
                } else {
                    Err(crate::api::Error::not_found("the world is not loaded"))
                }
            }
            result => result,
        }
    }
}

/// Places `player` on the world it is handed between that world's ticks ([`FakePlayersWorld`]),
/// for a call that already answered; a player whose saved data is in another world goes there
/// the same way.
fn place_later(plugin: u32, player: FakePlayer, here: bool) -> crate::WorldTask {
    Box::new(move |world| match world.place_fake(&player, here) {
        Ok(None) => {}
        Ok(Some(other)) => place_in(plugin, &player, other),
        Err(code) => log::warn!(
            "The player {} a plugin placed could not join (status {code})",
            player.name
        ),
    })
}

/// Places `player`, whose saved data is in the world `other`, there between its ticks.
fn place_in(plugin: u32, player: &FakePlayer, other: WorldHandle) {
    let queued = crate::Inner::resolve(plugin)
        .and_then(|(inner, _)| inner.server().cloned())
        .is_some_and(|server| {
            server.run_on_world(other.index, place_later(plugin, player.clone(), true))
        });
    if !queued {
        log::warn!("The player {} a plugin placed found no world", player.name);
    }
}

/// Places `player` as a write queued in a step ([`FakePlayersHost::place`]): at the phase
/// boundary that has the whole world; a view of a step's level answers `WRONG_OWNER`, so it
/// waits for that boundary there.
fn place_queued(plugin: u32, player: FakePlayer, here: bool) -> QueuedWrite {
    Box::new(move |world| match world.place_fake(&player, here) {
        Ok(None) => Ok(()),
        Ok(Some(other)) => {
            place_in(plugin, &player, other);
            Ok(())
        }
        Err(code) => Err(crate::api::Error::from(code)),
    })
}

impl FakePlayersHost for crate::api::HostCall<'_> {
    fn place(
        &self,
        ctx: &mut crate::context::CallCtx<'_, '_>,
        spec: &FakePlayerSpec,
    ) -> crate::api::Result<()> {
        use crate::api::Error;
        if spec.size < hybrid_abi::size_of::<FakePlayerSpec>() {
            return Err(Error::invalid("the fake player spec is too small"));
        }
        let (name, properties) = (spec.name, spec.properties);
        let name = crate::api::generate::conv!(Str, name)?;
        let properties = crate::api::generate::conv!(Str, properties)?;
        let length = name.chars().count();
        if !(1..=16).contains(&length) || name.chars().any(|c| c.is_control() || c == ' ') {
            return Err(Error::invalid("the name is no profile name"));
        }
        if properties.len() > MAX_PROPERTIES_JSON {
            return Err(Error::invalid("the profile properties are too long"));
        }
        let id = spec.id.to_u128();
        if id == 0 {
            return Err(Error::invalid("the player needs a UUID"));
        }
        let view_distance = u8::try_from(spec.view_distance.clamp(0, 32)).unwrap_or(0);
        let player = crate::FakePlayer {
            id,
            name: name.to_owned(),
            properties: properties.to_owned(),
            at: spec.at,
            view_distance,
        };
        if let Ok(worlds) = all_worlds(ctx) {
            return worlds.place_fake(&player).map_err(Error::from);
        }
        // A world's own callbacks and other threads: the world it goes to places it, handed
        // over, or at the next phase boundary of the step this callback runs in. Until then it
        // is a draft there: writes to it wait behind its placement.
        let plugin = self.plugin.abi_id;
        let mut subject = Subject::World(spec.at.world);
        for here in [false, true] {
            let placed = self.on_whole_world(
                ctx,
                &subject,
                |w| w.place_fake(&player, here).map_err(Error::from),
                |w| {
                    let behind = w.write_behind().ok_or_else(Error::wrong_owner)?;
                    behind.add_draft(spec.id);
                    Ok(place_queued(plugin, player.clone(), here))
                },
                |_| place_later(plugin, player.clone(), here),
            )?;
            match placed {
                Some(Some(other)) if !here => subject = Subject::World(other),
                _ => return Ok(()),
            }
        }
        Ok(())
    }

    fn remove(
        &self,
        ctx: &mut crate::context::CallCtx<'_, '_>,
        player: Uuid,
    ) -> crate::api::Result<()> {
        if let Ok(worlds) = all_worlds(ctx) {
            return worlds
                .remove_fake(player.to_u128())
                .map_err(crate::api::Error::from);
        }
        let id = player.to_u128();
        self.on_whole_world(
            ctx,
            &Subject::Entity(player),
            |w| w.remove_fake(id).map_err(crate::api::Error::from),
            |_| {
                Ok(Box::new(move |w: &mut dyn crate::api::World| {
                    match w.remove_fake(id) {
                        // It left or never joined meanwhile, as Paper's remove of a player
                        // that is not online.
                        Err(hybrid_abi::status::NOT_FOUND) => Ok(()),
                        result => result.map_err(crate::api::Error::from),
                    }
                }) as QueuedWrite)
            },
            |_| {
                Box::new(move |w| {
                    if let Err(code) = w.remove_fake(id) {
                        log::debug!("A player a plugin placed did not quit (status {code})");
                    }
                })
            },
        )
        .map(drop)
    }

    fn take_packet(
        &self,
        ctx: &mut crate::context::CallCtx<'_, '_>,
        player: Uuid,
    ) -> crate::api::Result<Vec<u8>> {
        if let Ok(worlds) = all_worlds(ctx) {
            return worlds
                .take_fake_packet(player.to_u128())
                .map(Option::unwrap_or_default)
                .map_err(crate::api::Error::from);
        }
        // The kept packets belong to the player's connection, not to its world.
        self.inner
            .server()
            .ok_or_else(crate::api::Error::wrong_phase)?
            .take_fake_packet(player.to_u128())
            .map(Option::unwrap_or_default)
            .map_err(crate::api::Error::from)
    }
}

/// A player a plugin places without a client ([`crate::GlobalWorlds::place_fake`]), checked.
#[derive(Clone, Debug)]
pub struct FakePlayer {
    /// Its UUID (not 0).
    pub id: u128,
    /// Its profile name.
    pub name: String,
    /// Its profile properties as JSON, empty for none.
    pub properties: String,
    /// Where it stands without saved data.
    pub at: hybrid_abi::Location,
    /// The client's view distance, 0 for the server's.
    pub view_distance: u8,
}
