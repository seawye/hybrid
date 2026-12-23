//! `hybrid.server` for plugins: tick statistics, the server list's message, messages
//! to everyone and the access lists, as `/op`, `/whitelist`, `/ban` and `/ban-ip` change them.

use hybrid_abi::server::{
    AccessEntry, ServerResources, ServerStats, ServerVersion, TickWindowStats, access_list,
    tick_flag,
};
use hybrid_abi::{Str, Uuid as AbiUuid, WorldHandle, status};
use hybrid_plugin_host::Text;
use hybrid_plugin_host::api::{Caller, Error, Result, ServerGlobal};
use hybrid_protocol::text::Component;

use super::{Services, component};
use crate::PluginFrame;
use crate::access::{Ban, IpBan, UserBan};
use crate::player_list::Uuid;

/// Whether a player (or address) is on an access list.
pub(super) fn access_get(
    global: &dyn PluginFrame,
    list: u32,
    player: u128,
    name: &str,
) -> Result<bool> {
    let access = &global.parts().roster.access;
    match list {
        access_list::OPERATOR => Ok(access.op_level(player).is_some()),
        access_list::WHITELIST => Ok(access.is_whitelisted(player)),
        access_list::BAN => Ok(access.is_banned(player)),
        access_list::IP_BAN => Ok(access.is_ip_banned(name)),
        access_list::WHITELIST_ON => Ok(access.whitelist_enabled()),
        _ => Err(Error::invalid("unknown access list")),
    }
}

/// Adds an entry to an access list or removes it; whether the list changed.
pub(super) fn access_set(
    global: &dyn PluginFrame,
    frame: &std::sync::Arc<dyn crate::PluginFrame>,
    list: u32,
    player: u128,
    name: &str,
    add: bool,
    reason: &str,
) -> Result<bool> {
    let access = &global.parts().roster.access;
    let reason = (!reason.is_empty()).then(|| reason.to_owned());
    let changed = match (list, add) {
        (access_list::OPERATOR, op) => {
            let changed = if op {
                access.op(player, name)
            } else {
                access.deop(player)
            };
            if changed {
                hybrid_command_exec::permissions_changed(&global.parts(), &**frame, player);
            }
            changed
        }
        (access_list::WHITELIST, true) => access.whitelist_add(player, name),
        (access_list::WHITELIST, false) => access.whitelist_remove(player),
        (access_list::BAN, true) => {
            access.ban(UserBan {
                uuid: Uuid(player),
                name: name.to_owned(),
                ban: Ban::now("Server", reason),
            });
            if let Some((sink, _)) = global.parts().roster.players.connection(Uuid(player)) {
                sink.kick(Component::translatable(
                    "multiplayer.disconnect.banned",
                    vec![],
                ));
            }
            true
        }
        (access_list::BAN, false) => access.pardon(player),
        (access_list::IP_BAN, true) => {
            if name.parse::<std::net::IpAddr>().is_err() {
                return Err(Error::invalid("not an IP address"));
            }
            access.ban_ip(IpBan {
                ip: name.to_owned(),
                ban: Ban::now("Server", reason),
            });
            for p in global
                .parts()
                .roster
                .players
                .snapshot()
                .iter()
                .filter(|p| p.ip == name)
            {
                p.sink.kick(Component::translatable(
                    "multiplayer.disconnect.ip_banned",
                    vec![],
                ));
            }
            true
        }
        (access_list::IP_BAN, false) => access.pardon_ip(name),
        (access_list::WHITELIST_ON, on) => {
            let changed = access.whitelist_enabled() != on;
            access.set_whitelist_enabled(on);
            changed
        }
        _ => return Err(Error::invalid("unknown access list")),
    };
    if list == access_list::OPERATOR && changed {
        hybrid_command_exec::permissions_changed(&global.parts(), &**frame, player);
    }
    let unlisted = if add {
        access_list::WHITELIST_ON
    } else {
        access_list::WHITELIST
    };
    if list == unlisted {
        hybrid_command_exec::exec::kick_unlisted(&global.parts());
    }
    Ok(changed)
}

impl ServerGlobal for Services {
    fn stats(&self, _caller: &Caller<'_>) -> Result<ServerStats> {
        let global = self.live()?;
        let (tick, nanos) = {
            let times = global
                .parts()
                .ticking
                .tick_times
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            (times.ticks(), times.average_nanos())
        };
        let tick_rate = f64::from(global.parts().ticking.tick_rate().tick_rate());
        #[allow(
            clippy::cast_precision_loss,
            reason = "nanoseconds per tick fit a double"
        )]
        let mspt = nanos as f64 / 1e6;
        let tps = if mspt > 0.0 {
            (1000.0 / mspt).min(tick_rate)
        } else {
            tick_rate
        };
        Ok(ServerStats {
            size: hybrid_abi::size_of::<ServerStats>(),
            tick,
            mspt,
            tps,
            tick_rate,
            online: u32::try_from(global.parts().roster.players.count()).unwrap_or(u32::MAX),
            max_players: u32::try_from(global.parts().roster.players.max_players())
                .unwrap_or(u32::MAX),
        })
    }

    fn version(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&ServerVersion)) -> Result<()> {
        out(&ServerVersion {
            size: hybrid_abi::size_of::<ServerVersion>(),
            protocol: hybrid_data::version::PROTOCOL_VERSION,
            game: Str::new(hybrid_data::version::VERSION_ID),
            software: Str::new("Hybrid"),
            software_version: Str::new(env!("CARGO_PKG_VERSION")),
        });
        Ok(())
    }

    fn motd(&self, _caller: &Caller<'_>) -> Result<String> {
        Ok(self.live()?.motd().as_ref().clone())
    }

    fn set_motd(&self, _caller: &Caller<'_>, motd: Text<'_>) -> Result<()> {
        self.live()?.set_motd(component(motd));
        Ok(())
    }

    fn broadcast(&self, _caller: &Caller<'_>, message: Text<'_>) -> Result<()> {
        let global = self.live()?;
        let content = component(message);
        log::info!("{}", global.console_text(&content));
        global
            .parts()
            .roster
            .players
            .broadcast_system(content, false, None);
        Ok(())
    }

    fn access_set(&self, _caller: &Caller<'_>, entry: &AccessEntry, add: bool) -> Result<()> {
        let (name, reason) = (
            super::field_str(entry, entry.name)?,
            super::field_str(entry, entry.reason)?,
        );
        access_set(
            &*self.live()?,
            &self.live()?,
            entry.list,
            entry.player.to_u128(),
            name,
            add,
            reason,
        )
        .map(drop)
    }

    fn access_get(
        &self,
        _caller: &Caller<'_>,
        list: u32,
        player: AbiUuid,
        name: &str,
    ) -> Result<bool> {
        access_get(&*self.live()?, list, player.to_u128(), name)
    }

    fn access_list(
        &self,
        _caller: &Caller<'_>,
        list: u32,
        out: &mut dyn FnMut(&AbiUuid),
    ) -> Result<()> {
        let global = self.live()?;
        let access = &global.parts().roster.access;
        let players: Vec<u128> = match list {
            access_list::OPERATOR => access.ops().iter().map(|o| o.uuid.0).collect(),
            access_list::WHITELIST => access.whitelisted(),
            access_list::BAN => access.bans().iter().map(|b| b.uuid.0).collect(),
            _ => {
                return Err(Error::new(
                    status::INVALID_ARGUMENT,
                    "the list has no players",
                ));
            }
        };
        for player in players {
            out(&AbiUuid::from_u128(player));
        }
        Ok(())
    }

    fn ban_entries(
        &self,
        _caller: &Caller<'_>,
        list: u32,
        out: &mut dyn FnMut(&Str),
    ) -> Result<()> {
        let ip = match list {
            access_list::BAN => false,
            access_list::IP_BAN => true,
            _ => return Err(Error::invalid("not a ban list")),
        };
        let entries = self.live()?.parts().roster.access.ban_entries(ip);
        for entry in entries {
            out(&Str::new(&entry.to_string()));
        }
        Ok(())
    }

    fn idle_timeout(&self, _caller: &Caller<'_>) -> Result<i32> {
        Ok(self.live()?.parts().roster.access.idle_timeout())
    }

    fn default_game_mode(&self, _caller: &Caller<'_>) -> Result<i32> {
        Ok(self.live()?.parts().world.level.default_game_type())
    }

    fn request_sprint(&self, _caller: &Caller<'_>, ticks: i32) -> Result<bool> {
        let ticks = u64::try_from(ticks)
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| Error::invalid("sprint duration must be positive"))?;
        let global = self.live()?;
        let parts = global.parts();
        let interrupted = parts.ticking.tick_rate().request_sprint(ticks);
        let (state, _) = parts.ticking.packets();
        parts.roster.players.broadcast(&state, None);
        Ok(interrupted)
    }

    fn tick_state(&self, _caller: &Caller<'_>) -> Result<u32> {
        let global = self.live()?;
        let rate = global.parts().ticking.tick_rate();
        let flag = |on: bool, bit: u32| if on { bit } else { 0 };
        Ok(flag(rate.is_frozen(), tick_flag::FROZEN)
            | flag(rate.is_sprinting(), tick_flag::SPRINTING)
            | flag(rate.is_stepping(), tick_flag::STEPPING)
            | flag(
                global
                    .plugin()
                    .paused
                    .load(std::sync::atomic::Ordering::Relaxed),
                tick_flag::PAUSED,
            )
            | flag(global.plugin().proxy_enabled, tick_flag::PROXY_ENABLED))
    }

    fn set_pause_allowed(&self, caller: &Caller<'_>, allowed: bool) -> Result<()> {
        self.live()?
            .parts()
            .ticking
            .tick_rate()
            .set_pause_allowed(caller.id(), allowed);
        Ok(())
    }

    fn save_players(&self, _caller: &Caller<'_>) -> Result<()> {
        let global = self.live()?;
        for index in global.parts().world.dimensions.worlds().map(|w| w.0) {
            self.live()?
                .run_in_world(hybrid_server_state::WorldId(index), |w| {
                    w.save_players();
                });
        }
        Ok(())
    }

    fn whitelist_enforced(&self, _caller: &Caller<'_>) -> Result<bool> {
        Ok(self.live()?.parts().roster.access.enforce_whitelist())
    }

    fn set_whitelist_enforced(&self, _caller: &Caller<'_>, enforced: bool) -> Result<()> {
        let global = self.live()?;
        global.parts().roster.access.set_enforce_whitelist(enforced);
        hybrid_command_exec::exec::kick_unlisted(&global.parts());
        Ok(())
    }

    fn spawn_protection(&self, _caller: &Caller<'_>) -> Result<i32> {
        Ok(self
            .live()?
            .parts()
            .world
            .spawn_protection
            .load(std::sync::atomic::Ordering::Relaxed))
    }

    fn set_spawn_protection(&self, _caller: &Caller<'_>, radius: i32) -> Result<()> {
        if radius < 0 {
            return Err(Error::invalid("the radius is negative"));
        }
        self.live()?
            .parts()
            .world
            .spawn_protection
            .store(radius, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    fn respawn_world(&self, _caller: &Caller<'_>) -> Result<WorldHandle> {
        let global = self.live()?;
        // `MinecraftServer.findRespawnDimension`: the respawn data's world when it is loaded.
        let world = global
            .parts()
            .world
            .level
            .spawn()
            .and_then(|s| global.parts().world.dimensions.world(&s.dimension))
            .unwrap_or(hybrid_server_state::WorldId(0));
        super::owners::handle_of(&*global, u32::from(world.0))
            .ok_or_else(|| Error::not_found("the world is not loaded"))
    }

    fn maintenance(&self, _caller: &Caller<'_>) -> Result<bool> {
        Ok(false)
    }

    fn set_maintenance(&self, _caller: &Caller<'_>, _on: bool, _reason: &str) -> Result<()> {
        Err(Error::unsupported())
    }

    fn schedule_restart(&self, _caller: &Caller<'_>, seconds: u32, reason: &str) -> Result<()> {
        running(
            self.live()?
                .schedule_restart(u64::from(seconds), reason.to_owned()),
        )
    }

    fn cancel_restart(&self, _caller: &Caller<'_>) -> Result<bool> {
        let frame = self.live()?;
        let scheduled = frame.restart_scheduled();
        running(frame.cancel_restart())?;
        Ok(scheduled)
    }

    fn start_backup(&self, _caller: &Caller<'_>) -> Result<()> {
        running(self.live()?.start_backup())
    }

    fn start_pregen(
        &self,
        _caller: &Caller<'_>,
        world: WorldHandle,
        center_x: i32,
        center_z: i32,
        radius: i32,
    ) -> Result<()> {
        let global = self.live()?;
        let world = super::owners::world_of(&*global, world)
            .ok_or_else(|| Error::not_found("the world is not loaded"))?;
        global.start_pregen(world, (center_x, center_z), radius)
    }

    fn cancel_pregen(&self, _caller: &Caller<'_>, world: WorldHandle) -> Result<bool> {
        let global = self.live()?;
        let world = super::owners::world_of(&*global, world)
            .ok_or_else(|| Error::not_found("the world is not loaded"))?;
        Ok(self.live()?.cancel_pregen(world))
    }

    fn tick_window(
        &self,
        _caller: &Caller<'_>,
        ticks: u32,
        percentile: f64,
    ) -> Result<TickWindowStats> {
        if !(0.0..=1.0).contains(&percentile) {
            return Err(Error::invalid("percentile outside 0 to 1"));
        }
        let ticks = usize::try_from(ticks).unwrap_or(usize::MAX);
        let window = self
            .live()?
            .parts()
            .ticking
            .tick_times
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .window_at(ticks, percentile);
        let (w, at) = window.unwrap_or_default();
        let stats = TickWindowStats {
            size: hybrid_abi::size_of::<TickWindowStats>(),
            ticks: u32::try_from(w.ticks).unwrap_or(u32::MAX),
            tps: w.tps,
            mean: w.mean,
            median: w.p50,
            p95: w.p95,
            min: w.min,
            max: w.max,
            percentile: at,
        };
        Ok(stats)
    }

    fn resources(&self, _caller: &Caller<'_>) -> Result<ServerResources> {
        Ok(self.live()?.plugin().resources.latest().record())
    }

    fn tick_times(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&i64)) -> Result<()> {
        let samples = *self
            .live()?
            .parts()
            .ticking
            .tick_times
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .samples();
        for nanos in samples {
            out(&i64::try_from(nanos).unwrap_or(i64::MAX));
        }
        Ok(())
    }

    fn set_max_players(&self, _caller: &Caller<'_>, max: i32) -> Result<()> {
        let max = usize::try_from(max).map_err(|_| Error::invalid("the maximum is negative"))?;
        self.live()?.parts().roster.players.set_max_players(max);
        Ok(())
    }

    fn set_pause_when_empty(&self, _caller: &Caller<'_>, seconds: i32) -> Result<()> {
        running(self.live()?.set_pause_when_empty(seconds))
    }

    fn set_respawn_world(&self, _caller: &Caller<'_>, world: WorldHandle) -> Result<()> {
        let global = self.live()?;
        let id = super::owners::world_of(&*global, world)
            .ok_or_else(|| Error::not_found("the world is not loaded"))?;
        let dimension = global
            .parts()
            .world
            .dimensions
            .name_or_overworld(id)
            .to_owned();
        let shared = std::sync::Arc::clone(&global);
        // The respawn data moves to the world's own spawn (`setRespawnData` with its position).
        self.live()?.run_in_world(id, move |w| {
            let Some(spawn) = super::block_spawn::spawn(
                w.level(),
                Some(shared.parts().world.level.spawn_reader()),
            ) else {
                return;
            };
            let [x, y, z] = spawn.pos;
            #[allow(
                clippy::cast_possible_truncation,
                reason = "spawn positions are floored block coordinates"
            )]
            let pos = hybrid_base::BlockPos::new(x as i32, y as i32, z as i32);
            hybrid_command_exec::world_cmd::set_respawn(
                &shared.parts(),
                (w.frame(), Some(w.level())),
                &dimension,
                pos,
                spawn.yaw,
                spawn.pitch,
            );
        });
        Ok(())
    }

    fn update_resources(&self, _caller: &Caller<'_>) -> Result<()> {
        let global = self.live()?;
        let ids = global
            .parts()
            .systems
            .packs
            .repository()
            .selected()
            .to_vec();
        let mut source = hybrid_command_exec::CommandSource::new(
            self.live()?,
            hybrid_command_exec::SourceKind::Server,
            4,
            hybrid_server_state::WorldId(0),
            hybrid_base::Vec3::new(0.0, 0.0, 0.0),
            (0.0, 0.0),
            None,
        );
        source.silent = true;
        global.reload_packs(&ids, &source, hybrid_abi::events::reload_cause::PLUGIN);
        Ok(())
    }

    fn next_entity_id(&self, _caller: &Caller<'_>) -> Result<i32> {
        Ok(self.live()?.parts().roster.network_ids.next().0)
    }

    fn frozen_ticks_to_run(&self, _caller: &Caller<'_>) -> Result<i32> {
        let steps = self
            .live()?
            .parts()
            .ticking
            .tick_rate()
            .frozen_ticks_to_run();
        Ok(i32::try_from(steps).unwrap_or(i32::MAX))
    }
}

/// `WRONG_PHASE` when the server did not take the work (it is not running).
fn running(taken: bool) -> Result<()> {
    if taken {
        Ok(())
    } else {
        Err(Error::new(status::WRONG_PHASE, "the server is not running"))
    }
}
