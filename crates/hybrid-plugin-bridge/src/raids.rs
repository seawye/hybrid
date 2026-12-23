//! `hybrid.raids` for plugins: the raids of a world, as Paper's `Raid`.

use hybrid_abi::raids::{RaidInfo, raid_status};
use hybrid_abi::{BlockPos, Bool, Uuid, WorldHandle};
use hybrid_game::raid::{MAX_RAID_OMEN_LEVEL, Raid, RaidStatus};
use hybrid_plugin_host::api::{Error, RaidsRead, RaidsWrite, Result};

use super::{LevelView, PluginWorld, ReadWorld};

fn status(s: RaidStatus) -> u32 {
    match s {
        RaidStatus::Ongoing => raid_status::ONGOING,
        RaidStatus::Victory => raid_status::VICTORY,
        RaidStatus::Loss => raid_status::LOSS,
        RaidStatus::Stopped => raid_status::STOPPED,
    }
}

fn raid(w: &impl ReadWorld, id: u32) -> Result<&Raid> {
    let id = i32::try_from(id).map_err(|_| Error::not_found("no such raid"))?;
    w.entities()?
        .raids
        .get(id)
        .ok_or_else(|| Error::not_found("no such raid"))
}

fn list(w: &impl ReadWorld, out: &mut dyn FnMut(&RaidInfo)) -> Result<()> {
    let entities = w.entities()?;
    for (id, raid) in &entities.raids.raids {
        let Ok(id) = u32::try_from(*id) else {
            continue;
        };
        out(&RaidInfo {
            size: hybrid_abi::size_of::<RaidInfo>(),
            id,
            center: BlockPos {
                x: raid.center.x,
                y: raid.center.y,
                z: raid.center.z,
            },
            status: status(raid.status),
            bad_omen_level: u32::try_from(raid.raid_omen_level).unwrap_or(0),
            groups_spawned: u32::try_from(raid.groups_spawned).unwrap_or(0),
            total_groups: u32::try_from(raid.num_groups).unwrap_or(0),
            started: Bool::from(raid.is_started()),
            active_ticks: raid.ticks_active,
            total_health: raid.health_of_living_raiders(entities),
        });
    }
    Ok(())
}

macro_rules! raids_read {
    ($ty:ty) => {
        impl RaidsRead for $ty {
            fn list(&self, _world: WorldHandle, out: &mut dyn FnMut(&RaidInfo)) -> Result<()> {
                list(self, out)
            }

            fn raiders(
                &self,
                _world: WorldHandle,
                id: u32,
                out: &mut dyn FnMut(&Uuid),
            ) -> Result<()> {
                for group in &raid(self, id)?.groups {
                    for member in &group.1 {
                        out(&Uuid::from_u128(member.uuid));
                    }
                }
                Ok(())
            }

            fn heroes(
                &self,
                _world: WorldHandle,
                id: u32,
                out: &mut dyn FnMut(&Uuid),
            ) -> Result<()> {
                for hero in &raid(self, id)?.heroes {
                    out(&Uuid::from_u128(*hero));
                }
                Ok(())
            }
        }
    };
}

raids_read!(PluginWorld<'_>);
raids_read!(LevelView<'_>);

impl RaidsWrite for PluginWorld<'_> {
    /// Paper's `Raid.setBadOmenLevel`: 0 to the maximum raid omen level.
    fn set_bad_omen(&mut self, _world: WorldHandle, id: u32, level: u32) -> Result<bool> {
        let level = i32::try_from(level)
            .ok()
            .filter(|l| *l <= MAX_RAID_OMEN_LEVEL)
            .ok_or_else(|| Error::invalid("the bad omen level is above the maximum"))?;
        let Ok(id) = i32::try_from(id) else {
            return Ok(false);
        };
        let raids = &mut self.0.entities_mut().raids;
        let Some(raid) = raids.get_mut(id) else {
            return Ok(false);
        };
        raid.raid_omen_level = level;
        raids.dirty = true;
        Ok(true)
    }
}

impl RaidsWrite for LevelView<'_> {}

/// The whole world places and removes players without a client; its owner's
/// ([`crate::PluginPorts`]).
impl hybrid_plugin_host::api::FakePlayersWorld for PluginWorld<'_> {
    fn place_fake(
        &mut self,
        player: &hybrid_plugin_host::FakePlayer,
        here: bool,
    ) -> std::result::Result<Option<WorldHandle>, hybrid_abi::Status> {
        self.0.place_fake(player, here)
    }

    fn remove_fake(&mut self, player: u128) -> std::result::Result<(), hybrid_abi::Status> {
        self.0.remove_fake(player)
    }
}

/// A step's view cannot place or remove players: the call waits for the world's owner.
impl hybrid_plugin_host::api::FakePlayersWorld for LevelView<'_> {}
