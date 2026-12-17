use crate::boss_bar::BossBar;
use hybrid_base::BlockPos;
use hybrid_base::random::LegacyRandom;
use hybrid_world::entity::EntityId;

/// `Raid.RaidStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RaidStatus {
    #[default]
    Ongoing,
    Victory,
    Loss,
    Stopped,
}

/// A raider of a raid: the live entity and its UUID (`addWaveMob` replaces a copy with the same
/// UUID).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    pub id: EntityId,
    pub uuid: u128,
}

/// `Raid`.
#[derive(Clone, Debug)]
pub struct Raid {
    pub center: BlockPos,
    pub started: bool,
    pub active: bool,
    pub ticks_active: i64,
    pub raid_omen_level: i32,
    /// `groupsSpawned`.
    pub groups_spawned: i32,
    /// `raidCooldownTicks`.
    pub raid_cooldown_ticks: i32,
    pub post_raid_ticks: i32,
    pub total_health: f32,
    /// `numGroups`.
    pub num_groups: i32,
    pub status: RaidStatus,
    pub celebration_ticks: i32,
    /// `heroesOfTheVillage`.
    pub heroes: Vec<u128>,
    /// `waveSpawnPos`.
    pub wave_spawn_pos: Option<BlockPos>,
    /// `groupRaiderMap`: wave → raiders.
    pub groups: Vec<(i32, Vec<Member>)>,
    /// `groupToLeaderMap`: wave → leader.
    pub leaders: Vec<(i32, EntityId)>,
    /// Raiders alive (`getTotalRaidersAlive`), kept in step with [`Raid::groups`].
    pub raiders_alive: i32,
    /// `raidEvent`.
    pub bar: BossBar,
    pub(crate) random: LegacyRandom,
}

/// `Raids`: the raids of a dimension by id.
#[derive(Clone, Debug)]
pub struct Raids {
    /// `(id, raid)` in `raidMap` order.
    pub raids: Vec<(i32, Raid)>,
    /// `nextId`.
    pub next_id: i32,
    /// `tick`.
    pub tick: i32,
    /// Changed since the last save (`setDirty`).
    pub dirty: bool,
}

// --- Omens -------------------------------------------------------------------------------

/// What the omen effects of a player know of the village and raids at its position, set by
/// the world before the player ticks (the effects tick without the level).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OmenView {
    /// `level.isVillage(player.blockPosition())`.
    pub in_village: bool,
    /// A raid at the position already has the maximum raid omen level.
    pub raid_full: bool,
}

/// The raid omen state of a player (`ServerPlayer.raidOmenPosition`) and the raid it starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerOmen {
    /// `raidOmenPosition` (stored as `raid_omen_position`).
    pub position: Option<BlockPos>,
    /// This tick's view of the village (see [`OmenView`]).
    pub view: OmenView,
    /// A Raid Omen ran out at this position: the world starts or extends the raid.
    pub start_raid: Option<BlockPos>,
    /// The Raid Omen amplifier the raid absorbs (the effect is gone by then).
    pub start_amplifier: i32,
}

/// `Raid.VALID_RAID_RADIUS_SQR`.
pub const VALID_RAID_RADIUS_SQR: i32 = 9216;
