//! Where a traveller lands ([`Landing`]) and the plugins' say on it (`ENTITY_PORTAL_EXIT`, the
//! teleport event of portals, `PLAYER_RESPAWN_LOCATION`).

use std::sync::Arc;

use hybrid_base::{BlockPos, Vec3};
use hybrid_game::survival::Rule;
use hybrid_nbt::Compound;
use hybrid_plugin_host::{Location, RespawnPlace};
use hybrid_world::entity::EntityId;

use super::OVERWORLD;
use super::placement::containing;
use crate::global::Global;
use crate::world::{ServerWorld, WorldId};

/// Where a player lands and what the teleport keeps (`TeleportTransition`).
#[derive(Clone, Copy)]
pub(super) struct Landing {
    pub(super) pos: Vec3,
    pub(super) y_rot: f32,
    pub(super) x_rot: f32,
    /// [`relative`](super::relative) bits of the teleport.
    pub(super) relatives: i32,
    /// `PLAY_PORTAL_SOUND`.
    pub(super) sound: bool,
    /// `placePortalTicket` at this position.
    pub(super) ticket: Option<BlockPos>,
    /// `missingRespawnBlock`: the bed or anchor is gone (the respawn point is cleared).
    pub(super) missing: bool,
}

impl ServerWorld {
    /// `ENTITY_PORTAL_EXIT` (Bukkit's `EntityPortalExitEvent`) of the entity saved as `nbt`
    /// coming out of a portal: plugins may move the landing within this world.
    pub(super) fn portal_exit(&self, nbt: &Compound, landing: &mut Landing) {
        let slot = hybrid_game::hooks::EventKind::EntityPortalExit;
        let Some(hooks) = self.level.hooks_for(slot) else {
            return;
        };
        let mut ev = hybrid_game::hooks::Event {
            entity: hybrid_game::mob::uuid_of(nbt).unwrap_or(0),
            to: hybrid_game::hooks::Place::looking(landing.pos, landing.y_rot, landing.x_rot),
            ..hybrid_game::hooks::Event::new(slot)
        };
        hooks.event(hybrid_game::hooks::HookWorld::of(&self.level), &mut ev);
        if ev.to.world.is_none() && ev.to.vec() != landing.pos {
            landing.pos = ev.to.vec();
            landing.ticket = Some(containing(landing.pos));
        }
    }
}

impl ServerWorld {
    /// Paper's `PlayerTeleportEvent` (`NETHER_PORTAL`, `END_PORTAL`) of a player about to go
    /// through a portal once its exit in `target` is found or built (`ServerPlayer.teleport`),
    /// fired in this world, which the player has not left yet: `None` when a plugin cancelled
    /// it (the player stays where it is), else whether a handler moved the landing within
    /// `target`: the player then keeps neither its motion nor a relative rotation
    /// (`withChangedLocation`, `withVelocity(ZERO)`, no relatives). Without listeners one
    /// branch.
    pub(super) fn portal_teleport(
        &self,
        route: &super::Route,
        leaver: &super::step::Leaver,
        target: WorldId,
        landing: &mut Landing,
    ) -> Option<bool> {
        use hybrid_abi::events::teleport_cause;
        use hybrid_game::hooks::{Event, EventKind, HookWorld, Place};
        use hybrid_protocol::packets::play::clientbound::relative;
        let cause = match route {
            super::Route::NetherPortal { .. } => teleport_cause::NETHER_PORTAL,
            super::Route::EndPlatform | super::Route::Spawn => teleport_cause::END_PORTAL,
            _ => return Some(false),
        };
        let Some(hooks) = self.level.hooks_for(EventKind::PlayerTeleport) else {
            return Some(false);
        };
        // `PositionMoveRotation.calculateAbsolute`.
        let absolute = |bit: i32, old: f32, new: f32| {
            if landing.relatives & bit != 0 {
                old + new
            } else {
                new
            }
        };
        let to = Place {
            world: (target != self.id).then_some(u32::from(target.0)),
            ..Place::looking(
                landing.pos,
                absolute(relative::Y_ROT, leaver.y_rot, landing.y_rot),
                absolute(relative::X_ROT, leaver.x_rot, landing.x_rot),
            )
        };
        let mut ev = Event {
            entity: leaver.uuid,
            entity_type: hybrid_data::names::entity_type::PLAYER.to_owned(),
            cause,
            from: Place {
                world: Some(u32::from(leaver.from.0)),
                ..Place::looking(leaver.pos, leaver.y_rot, leaver.x_rot)
            },
            to,
            ..Event::new(EventKind::PlayerTeleport)
        };
        hooks.event(HookWorld::of(&self.level), &mut ev);
        if ev.cancelled {
            return None;
        }
        let to_world = ev
            .to
            .world
            .map_or(self.id, |w| WorldId(u16::try_from(w).unwrap_or(u16::MAX)));
        if ev.to != to
            && to_world == target
            && super::placement::valid_destination(ev.to.vec())
            && ev.to.yaw.is_finite()
            && ev.to.pitch.is_finite()
        {
            landing.pos = ev.to.vec();
            landing.y_rot = ev.to.yaw;
            landing.x_rot = ev.to.pitch;
            landing.relatives = 0;
            return Some(true);
        }
        Some(false)
    }
}

impl super::Route {
    /// Why a player on this route respawns (`respawn_reason`), `None` when it does not
    /// (`findRespawnPositionAndUseSpawnBlock`'s `RespawnReason` on Paper).
    pub(super) fn respawn_reason(&self) -> Option<u32> {
        use hybrid_abi::events::respawn_reason;
        match self {
            super::Route::Spawn | super::Route::Respawn { keep_all: true, .. } => {
                Some(respawn_reason::END_PORTAL)
            }
            super::Route::Respawn {
                by_plugin: true, ..
            } => Some(respawn_reason::PLUGIN),
            super::Route::Respawn { .. } => Some(respawn_reason::DEATH),
            _ => None,
        }
    }
}

/// A place a plugin chose for a respawn: the world, the position, the yaw and pitch.
type ChosenPlace = (WorldId, Vec3, [f32; 2]);

impl ServerWorld {
    /// What the plugins are told of a respawn at `landing` in this world.
    pub(super) fn respawn_place(
        &self,
        route: &super::Route,
        leaver: &super::step::Leaver,
        landing: &Landing,
    ) -> RespawnPlace {
        let (bed, anchor) = leaver
            .respawn
            .as_ref()
            .filter(|r| r.dimension == self.dimension && !landing.missing)
            .map_or((false, false), |r| {
                hybrid_game::survival::respawn_block(&self.level, r)
            });
        RespawnPlace {
            reason: route.respawn_reason().unwrap_or_default(),
            bed,
            anchor,
            missing: landing.missing,
            location: Location {
                world: u32::from(self.id.0),
                pos: [landing.pos.x, landing.pos.y, landing.pos.z],
                yaw: landing.y_rot,
                pitch: landing.x_rot,
            },
        }
    }

    /// `PLAYER_RESPAWN_LOCATION` (Paper's `PlayerRespawnEvent`) of the player `id` of this
    /// world: `None` when it is not here any more, `Some(None)` when it respawns at `place`,
    /// else where a handler sends it. One that a handler kicked respawns before it leaves. An
    /// unusable choice (not finite, outside the limits, a world that is not loaded) counts as
    /// none. What a death does not leave the player goes before the handlers, so it keeps the
    /// items they give it.
    #[allow(clippy::option_option, reason = "gone, unchanged or moved")]
    pub(super) fn ask_respawn_place(
        &mut self,
        global: &Global,
        id: EntityId,
        route: &super::Route,
        place: &RespawnPlace,
    ) -> Option<Option<ChosenPlace>> {
        let uuid = self.level.entities.store.get(id)?.uuid();
        let player = self.level.entities.player_mut(id)?;
        if matches!(
            route,
            super::Route::Respawn {
                keep_all: false,
                ..
            }
        ) {
            let keep = self.level.values.rules.bool(Rule::KEEP_INVENTORY);
            player.clear_unkept_inventory(keep);
        }
        let plugins = global.plugin.plugins.clone();
        let frame = Arc::clone(&self.frame);
        let chosen = plugins.respawn_location(
            Some(&mut crate::plugins::PluginWorld(self, &*frame)),
            uuid,
            place,
        );
        let player = self.level.entities.player(id)?;
        let Some(to) = chosen else {
            return Some(None);
        };
        let [x, y, z] = to.pos;
        let pos = Vec3::new(x, y, z);
        let world = crate::commands::exec::plugin_world(&global.parts(), to.world);
        match world {
            Some(world)
                if super::placement::valid_destination(pos)
                    && to.yaw.is_finite()
                    && to.pitch.is_finite() =>
            {
                let yaw = hybrid_base::math::wrap_degrees_f(to.yaw);
                Some(Some((world, pos, [yaw, to.pitch.clamp(-90.0, 90.0)])))
            }
            _ => {
                log::warn!(
                    "A plugin sent the respawn of {} to a place that does not exist ({pos:?} in \
                     world {}): it respawns at its usual place",
                    player.profile.name,
                    to.world
                );
                Some(None)
            }
        }
    }
}

/// `MinecraftServer.findRespawnDimension` and the pitch of the world's respawn data: the
/// dimension of `/setworldspawn` if it is loaded, else the overworld.
pub(super) fn respawn_dimension(global: &Global) -> (WorldId, f32) {
    global.world.level.spawn().map_or((OVERWORLD, 0.0), |s| {
        (
            global
                .world
                .dimensions
                .world(&s.dimension)
                .unwrap_or(OVERWORLD),
            s.pitch,
        )
    })
}
