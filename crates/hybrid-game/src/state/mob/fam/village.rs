use crate::item::ItemStack;
use hybrid_gamedata::trading::MerchantOffers;
use hybrid_world::entity::EntityId;

/// What villagers and wandering traders share (`AbstractVillager`).
#[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
pub struct Merchant {
    /// `offers`: `None` until first asked for (`getOffers` generates them).
    pub offers: crate::state::cut::Tracked<Option<MerchantOffers>>,
    /// `tradingPlayer`.
    pub trading_player: Option<EntityId>,
    /// Session of a trading player owned by another world. Its entity id is not local.
    pub remote_trade: Option<u64>,
    /// `DATA_UNHAPPY_COUNTER`.
    pub unhappy_counter: i32,
    /// The `SimpleContainer(8)` inventory.
    pub inventory: crate::state::cut::Tracked<[ItemStack; 8]>,
    /// `Villager.villagerXp` (`Xp`).
    pub villager_xp: i32,
    /// `Villager.lastRestockGameTime` (`LastRestock`).
    pub last_restock: i64,
    /// `Villager.numberOfRestocksToday` (`RestocksToday`).
    pub restocks_today: i32,
    /// `Villager.lastRestockCheckDay` (not saved).
    pub last_restock_check_day: i64,
    /// `Villager.lastTradedPlayer`: the reputation event of the last trade, taken by the
    /// villager's `customServerAiStep`.
    pub last_traded_player: Option<EntityId>,
    /// The trading player's UUID and Hero of the Village amplifier, as of the start of the
    /// trade or the last refresh (`updateSpecialPrices`).
    pub trading_uuid: u128,
    pub trading_hero: Option<i32>,
}

/// The kind state of the family's mobs (in [`super::Ext::Village`]).
#[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
pub struct State {
    pub merchant: Merchant,
    pub villager: villager::Villager,
    pub trader: trader::Trader,
}

/// The family's goals (wandering traders; villagers think with their brain).
#[derive(Clone, Copy, Debug)]
pub enum Goal {
    Trader(trader::Goal),
}
pub(crate) mod ai {
    use crate::state::mob::brain::memory::MemoryType as M;
    use hybrid_base::BlockPos;

    /// Which `AcquirePoi` of the core package.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Acquire {
        /// A job site into `POTENTIAL_JOB_SITE` (adults without a job site).
        Job,
        /// A free bed into `HOME` (event 14).
        Home,
        /// A bell into `MEETING_POINT` (adults, event 14).
        Meeting,
    }

    /// The villager behaviours.
    #[derive(Clone, Copy, Debug)]
    pub enum Behavior {
        /// Never runs.
        Idle,
        /// `InteractWithDoor`.
        Door {
            last_node: Option<BlockPos>,
            cooldown: i32,
        },
        /// `VillagerPanicTrigger`.
        PanicTrigger,
        /// `WakeUp`.
        WakeUp,
        /// `ReactToBell`.
        ReactToBell,
        /// `SetRaidStatus`.
        SetRaidStatus,
        /// `ValidateNearbyPoi(predicate of the memory, memory)`.
        ValidatePoi { memory: M },
        /// `PoiCompetitorScan`.
        PoiCompetitorScan,
        /// `LookAndFollowTradingPlayerSink(speed)`.
        FollowTradingPlayer,
        /// `AcquirePoi`.
        AcquirePoi { which: Acquire, next_start: i64 },
        /// `GoToPotentialJobSite(speed)`.
        GoToPotentialJobSite,
        /// `YieldJobSite(speed)`.
        YieldJobSite,
        /// `AssignProfessionFromJobSite`.
        AssignProfession,
        /// `ResetProfession`.
        ResetProfession,
        /// `WorkAtPoi` / `WorkAtComposter`.
        WorkAtPoi { composter: bool, last_check: i64 },
        /// `StrollToPoiList(SECONDARY_JOB_SITE, speed, 1, 6, JOB_SITE)`.
        StrollToPoiList { next_ok: i64 },
        /// `HarvestFarmland`.
        HarvestFarmland {
            target: Option<BlockPos>,
            next_ok: i64,
            worked: i32,
        },
        /// `UseBonemeal`.
        UseBonemeal {
            crop: Option<BlockPos>,
            next_cycle: i64,
            last_session: i32,
            worked: i32,
        },
        /// `ShowTradesToPlayer(400, 1600)`.
        ShowTrades {
            cycle: i32,
            index: i32,
            look_time: i32,
        },
        /// `SetWalkTargetFromBlockMemory(memory, speed, closeEnough, tooFar, tooLong)`.
        WalkToMemory {
            memory: M,
            speed: f32,
            close: i32,
            too_far: i32,
            too_long: i64,
        },
        /// `GiveGiftToHero(100)`.
        GiveGift {
            until_next: i32,
            given: bool,
            since: i64,
        },
        /// `UpdateActivityFromSchedule`.
        UpdateSchedule,
        /// `PlayTagWithOtherKids`.
        PlayTag,
        /// `VillageBoundRandomStroll(speed, xz, y)`.
        VillageStroll { speed: f32, xz: i32, y: i32 },
        /// `JumpOnBed(speed)`.
        JumpOnBed {
            bed: Option<BlockPos>,
            time_to_reach: i32,
            jumps: i32,
            cooldown: i32,
        },
        /// `SleepInBed`.
        SleepInBed { next_ok: i64 },
        /// `SetClosestHomeAsWalkTarget(speed)`.
        ClosestHome,
        /// `InsideBrownianWalk(speed)`.
        InsideBrownian,
        /// `GoToClosestVillage(speed, 4)`.
        ClosestVillage,
        /// `SocializeAtBell`.
        SocializeAtBell,
        /// `TradeWithVillager`.
        TradeWithVillager,
        /// `VillagerMakeLove`.
        MakeLove { birth: i64 },
        /// `VillagerCalmDown`.
        CalmDown,
        /// `RingBell`.
        RingBell,
        /// `MoveToSkySeeingSpot(speed)`.
        SkySeeingSpot { speed: f32 },
        /// `CelebrateVillagersSurvivedRaid(600, 600)`.
        Celebrate,
        /// `LocateHidingPlace(radius, speed, closeEnough)`.
        LocateHiding { radius: i32, speed: f32, close: i32 },
        /// `ResetRaidStatus`.
        ResetRaidStatus,
        /// `SetHiddenState(seconds, closeEnough)`.
        HiddenState { stay_ticks: i32, close: i32 },
        /// `InteractWith.of(VILLAGER, 8, canBreed, canBreed, BREED_TARGET, speed, 2)`.
        InteractBreed,
    }

    /// The villager sensors.
    #[derive(Clone, Copy, Debug)]
    pub enum Sensor {
        /// Never ticks.
        Idle,
        /// `NearestBedSensor`.
        NearestBed,
        /// `VillagerHostilesSensor`.
        Hostiles,
        /// `VillagerBabiesSensor`.
        Babies,
        /// `SecondaryPoiSensor`.
        SecondaryPois,
        /// `GolemSensor`.
        Golem,
    }
}

pub(crate) mod gossip {
    /// The gossip about one entity (`EntityGossips`).
    #[derive(Clone, Debug, PartialEq)]
    pub(crate) struct Target {
        pub(crate) uuid: u128,
        pub(crate) values: [Option<i32>; 5],
        /// Insertion order in the map.
        pub(crate) seq: u64,
    }

    /// `GossipContainer`.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Gossips {
        pub(crate) targets: Vec<Target>,
        /// `HashMap` table length (0 before the first insertion; never shrinks).
        pub(crate) capacity: usize,
        pub(crate) seq: u64,
    }

    /// Gossip names entities and numbers, never stacks.
    impl crate::state::cut::CutState for Gossips {}
}

pub(crate) mod trader {
    use hybrid_base::BlockPos;
    use hybrid_world::entity::EntityId;

    /// The wandering trader state.
    #[derive(Clone, Debug, Default, hybrid_macros::CutTracked)]
    pub struct Trader {
        /// `despawnDelay`.
        pub despawn_delay: i32,
        /// `wanderTarget`.
        pub wander_target: Option<BlockPos>,
        /// `useItemRemaining` of the drink in hand (0: not drinking).
        pub use_remaining: i32,
    }

    /// What a `UseItemGoal` of the trader drinks.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Drink {
        /// A potion of invisibility when it gets dark.
        Invisibility,
        /// Milk when it gets bright.
        Milk,
    }

    /// The wandering trader goals.
    #[derive(Clone, Copy, Debug)]
    pub enum Goal {
        /// `UseItemGoal(mob, item, finishSound, predicate)`.
        UseItem(Drink),
        /// `TradeWithPlayerGoal`.
        TradeWithPlayer,
        /// `LookAtTradingPlayerGoal`.
        LookAtTradingPlayer {
            look_at: Option<EntityId>,
            time: i32,
        },
        /// `WanderToPositionGoal(trader, 2.0, 0.35)`.
        WanderToPosition,
        /// `InteractGoal(mob, Player.class, 3, 1)` and `LookAtPlayerGoal(mob, Mob.class, 8)`.
        LookAt {
            players: bool,
            distance: f32,
            probability: f32,
            move_flag: bool,
            look_at: Option<EntityId>,
            time: i32,
        },
    }
}

pub(crate) mod villager {
    use crate::item::ItemStack;
    use crate::state::mob::fam::village::gossip::Gossips;
    use hybrid_base::BlockPos;

    // --- State -------------------------------------------------------------------------------

    /// `AcquirePoi.JitteredLinearRetry`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Retry {
        pub previous: i64,
        pub next: i64,
        pub delay: i32,
    }

    /// The villager state (`Villager` fields besides the merchant ones), with what its
    /// behaviours keep between ticks that does not fit their `Copy` values.
    #[derive(Clone, Debug, hybrid_macros::CutTracked)]
    pub struct Villager {
        /// `VillagerData`: type and profession registry ids, level (1 to 5).
        pub villager_type: u16,
        pub profession: u16,
        pub level: i32,
        /// `DATA_VILLAGER_DATA_FINALIZED`.
        pub data_finalized: bool,
        /// `foodLevel`.
        pub food_level: i32,
        pub gossips: Gossips,
        /// `lastGossipTime` and `lastGossipDecayTime`.
        pub last_gossip_time: i64,
        pub last_gossip_decay: i64,
        /// `SLEEPING_POS`.
        pub sleeping_pos: Option<BlockPos>,
        /// Was a baby when the brain was built (`ageBoundaryReached` rebuilds it).
        pub brain_baby: bool,
        /// `AcquirePoi` batch caches of the job site, bed and meeting point behaviours.
        pub acquire_cache: [Vec<(BlockPos, Retry)>; 3],
        /// `NearestBedSensor` and `SetClosestHomeAsWalkTarget` caches (position, expiry).
        pub bed_cache: Vec<(BlockPos, i64)>,
        pub bed_tried: i32,
        pub bed_last_update: i64,
        pub home_cache: Vec<(BlockPos, i64)>,
        pub home_last_update: i64,
        /// `HarvestFarmland.validFarmlandAroundVillager`.
        pub farmland: Vec<BlockPos>,
        /// `ShowTradesToPlayer`: the player's stack and the offers shown.
        pub shown_player_stack: Option<ItemStack>,
        pub display_items: Vec<ItemStack>,
        /// `TradeWithVillager.trades`.
        pub willing_trades: Vec<u16>,
        /// `SetHiddenState.ticksHidden`.
        pub ticks_hidden: i32,
        /// A player used the bed this villager sleeps in (`kickVillagerOutOfBed`): it wakes at
        /// its next tick.
        pub kicked_out: bool,
        /// `performance.mobs.villager-lobotomy`: whether the villager is trapped and skips its
        /// brain.
        pub lobotomy: Lobotomy,
    }

    /// The state of `performance.mobs.villager-lobotomy` (not saved: checked again after a load).
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Lobotomy {
        /// The villager could not walk away at the last check.
        pub trapped: bool,
        /// Game time of the next check.
        pub next_check: i64,
        /// Game time a trapped villager last tried to work at its job site.
        pub last_work: i64,
    }
}
