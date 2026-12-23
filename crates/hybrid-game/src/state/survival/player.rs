use crate::state::survival::blocks::FluidContact;
use crate::state::survival::combat::{CombatTracker, FallLocation};
use crate::state::survival::food::FoodData;
use hybrid_base::random::LegacyRandom;
use hybrid_base::{BlockPos, Vec3};
use hybrid_protocol::text::Component;
use hybrid_world::entity::EntityId;

/// A player's `Abilities`: the flags its game mode sets (`GameType.updatePlayerAbilities`)
/// and the speeds only plugins change. `flying` lives in [`Survival::flying`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Abilities {
    pub invulnerable: bool,
    pub mayfly: bool,
    pub instabuild: bool,
    /// `mayBuild`.
    pub may_build: bool,
    /// `flyingSpeed`.
    pub flying_speed: f32,
    /// `walkingSpeed`.
    pub walking_speed: f32,
}

/// A player's own time (CraftBukkit's `timeOffset` and `relativeTime`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerTime {
    /// Added to the world's time, or to the start of its day when not relative.
    pub offset: i64,
    /// Runs on with the world's time.
    pub relative: bool,
}

/// Experience (`experienceLevel`, `experienceProgress`, `totalExperience`, `enchantmentSeed`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Experience {
    pub level: i32,
    pub progress: f32,
    pub total: i32,
    pub seed: i32,
    /// `lastSentExp = -1`: the client must get `set_experience` on the next sync even when
    /// the total did not change (level costs keep the total). Not saved.
    pub resend: bool,
}

/// The values last sent to the client (`lastSentHealth`, …).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sent {
    pub(crate) health: f32,
    pub(crate) food: i32,
    pub(crate) saturation_zero: bool,
    pub(crate) exp: i32,
    /// The active effects were sent (after joining or respawning).
    pub(crate) effects: bool,
}

/// The survival state of a player.
#[derive(Clone, Debug, PartialEq)]
pub struct Survival {
    /// `DATA_HEALTH_ID`.
    pub health: f32,
    /// `DATA_PLAYER_ABSORPTION_ID`.
    pub absorption: f32,
    pub food: FoodData,
    /// `DATA_AIR_SUPPLY_ID`.
    pub air: i32,
    /// Paper's `maxAirTicks` a plugin set (`Bukkit.MaxAirSupply`), `None`: [`MAX_AIR`].
    pub max_air: Option<i32>,
    /// `remainingFireTicks`.
    pub fire_ticks: i32,
    pub(crate) extinguish_sound_cooldown: u8,
    pub fall_distance: f64,
    pub hurt_time: i32,
    /// `DATA_ARROW_COUNT_ID`, `removeArrowTime`.
    pub arrows: crate::state::mob::projectile::StuckArrows,
    /// `damageCooldownTime`.
    pub damage_cooldown: i32,
    /// `lastHurt`.
    pub last_hurt: f32,
    /// `invulnerableDuration` (20; plugins may change it, not saved).
    pub max_damage_cooldown: i32,
    pub death_time: i32,
    /// `isRemoved()`: `tickDeath` removed the dead player (once, until it respawns).
    pub removed: bool,
    /// The block boxes of the pose fit test (`updatePlayerPose`), kept between ticks.
    pub pose_scratch: Vec<hybrid_base::Aabb>,
    /// `skipDropExperience` (`wasExperienceConsumed`): a sculk catalyst took the experience
    /// reward (an armor stand the player broke next to one); the player drops no orbs and
    /// feeds no catalyst until it respawns.
    pub experience_consumed: bool,
    pub xp: Experience,
    /// `DATA_SCORE_ID`.
    pub score: i32,
    /// Paper's origin (`Paper.Origin`): where the player first joined while plugins were
    /// loaded; kept through respawns.
    pub origin: Option<Vec3>,
    /// `LastDeathLocation`: dimension and block position.
    pub last_death: Option<(String, BlockPos)>,
    /// `respawn` (`ServerPlayer.RespawnConfig`): where the player respawns.
    pub respawn: Option<RespawnConfig>,
    /// `SLEEPING_POS_ID`: the bed the player sleeps in.
    pub sleeping_pos: Option<BlockPos>,
    /// `sleepCounter` (`SleepTimer`): ticks asleep up to 100, then 100..110 after waking.
    pub sleep_timer: i32,
    /// A plugin's `Player.setSleepingIgnored` (Bukkit's `fauxSleeping`): counts as sleeping
    /// for the night skip while someone really sleeps. Not saved.
    pub sleeping_ignored: bool,
    /// Something woke the player (`stopSleeping` from damage or death); the sleep pass of the
    /// world tick gets it out of bed.
    pub wake: bool,
    pub combat: CombatTracker,
    /// `tickCount`.
    pub tick_count: i32,
    /// The entities on the player's shoulders.
    pub shoulders: crate::state::survival::shoulder::Shoulders,
    /// `lastClimbablePos`'s fall location.
    pub last_climbable: Option<FallLocation>,
    /// The fluids around the player after the last update.
    pub fluids: FluidContact,
    /// `touchedWhileMoving` of the water tracker: a move since the last fluid update passed
    /// water (`visitedFluidDuringMovement`), so the fall distance multiplier is zero.
    pub water_touched_while_moving: bool,
    /// Portal cooldown, the portal the player stands in and the end credits.
    pub portal: crate::state::portal::PortalState,
    /// The player's box at the end of the last tick, for portals touched on the way.
    pub(crate) last_box: Option<hybrid_base::Aabb>,
    /// A player's attack fired this hit player's `PlayerVelocityEvent` already
    /// (`velocity::hurt_marked`): the tracker's does not fire again.
    pub(crate) velocity_fired: bool,
    /// `attackStrengthTicker`.
    pub attack_ticker: i32,
    /// `takeXpDelay`: ticks until the next experience orb can be taken.
    pub take_xp_delay: i32,
    /// `lastLevelUpTime`: the tick of the last level-up sound.
    pub last_level_up_time: i32,
    /// Bukkit's `oldLevel`: the level its `PlayerLevelChangeEvent` last saw (-1: none yet).
    pub old_level: i32,
    /// `activeEffects` with their attribute modifiers.
    pub effects: crate::state::effect::active::ActiveEffects,
    /// `wardenSpawnTracker`.
    pub warden_spawn_tracker: crate::state::block::sculk_shrieker::WardenSpawnTracker,
    /// The positions of the distance triggers.
    pub tracking: crate::state::advancements::tracking::Tracking,
    /// `moveDist` and `nextStep`: when the next step makes a sound and a vibration.
    pub move_dist: f32,
    pub next_step: f32,
    /// `crystalSoundIntensity` and `lastCrystalSoundPlayTick` (the amethyst chime of steps).
    pub crystal_intensity: f32,
    pub last_crystal_tick: i32,
    /// Game events of the player's moves (`STEP`, `SWIM`, `HIT_GROUND`) for the world to
    /// post: event, position and the affected block.
    pub game_events: Vec<(u16, Vec3, Option<hybrid_data::block::BlockState>)>,
    /// World changes of the player's contact with blocks (trampled farmland, redstone ore
    /// stepped on) for the world to apply.
    pub world_actions: Vec<crate::state::mob::world_action::WorldAction>,
    /// Frost Walker and Soul Speed (`lastPos`, active location-based effects).
    pub location: crate::state::enchant::location::LocationState,
    /// Equipment and location modifiers from `collectEquipmentChanges`, minus broken items.
    pub equipment_modifiers: hybrid_item::effect::attribute::Modifiers,
    /// The attribute instances a command or plugin changed (`AttributeMap`): their base
    /// values and permanent modifiers, saved as `attributes`; the values live in the effects'
    /// modifiers.
    pub attributes: crate::state::mob::entity_nbt::NbtAttributes,
    /// Equipment or location modifiers changed before the next attribute sync.
    pub equipment_dirty: bool,
    /// Whether the interaction ranges carry the creative mode modifiers as last sent; `None`
    /// before the player's first tick created their instances.
    pub creative_ranges: Option<bool>,
    /// The movement speed instance exists (created in the player's first `aiStep`).
    pub speed_instance: bool,
    /// The sprinting speed modifier as last sent, and the client's sprint toggles counted
    /// then (`setSprinting` removes and adds it, which syncs the movement speed).
    pub sprint_modifier: (bool, u32),
    /// The attribute changes of the player's effects this tick, for the tracking to send with
    /// its other dirty attributes (`sendDirtyEntityData`).
    pub attribute_updates: Vec<hybrid_protocol::packets::play::clientbound::UpdateAttributes>,
    /// `teleport_randomly` effects (diameter, directional particles) of a death protection
    /// used in a hurt, applied with the entities next ([`crate::player::chorus::
    /// apply_pending_teleports`]).
    pub pending_teleports: Vec<(f32, bool)>,
    /// `getTicksFrozen` and `isInPowderSnow`.
    pub ticks_frozen: i32,
    pub in_powder_snow: bool,
    /// The `ticks_frozen` clients last saw (`DATA_TICKS_FROZEN`).
    pub synced_ticks_frozen: i32,
    /// `lastHurtMob` with the tick it was hit (`lastHurtMobTimestamp`).
    pub last_hurt_mob: Option<(hybrid_world::entity::EntityId, i32)>,
    /// `swingState`: the ticks of the running swing and its duration.
    pub swing: Option<(i32, i32)>,
    /// `spawnExtraParticlesOnFall`: the next landing bursts block particles (mace smash).
    pub spawn_extra_particles_on_fall: bool,
    /// `lastDamageSource`'s type and its game time (`lastDamageStamp`).
    pub last_damage: Option<(crate::state::damage::DamageKind, i64)>,
    /// `lastHurtByMob` with the tick it hit (`lastHurtByMobTimestamp`): its id in the player's
    /// world, `None` while it is not found there (ids of the world the player left may belong
    /// to other entities here, see [`crate::survival::player::left_world`]).
    pub last_hurt_by_mob: Option<(Option<EntityId>, i32)>,
    /// The UUID of `lastHurtByMob` (its `EntityReference`): saved also while the mob is gone.
    pub last_hurt_by_mob_uuid: u128,
    /// `lastHurtByPlayer` with the ticks it is still remembered (`lastHurtByPlayerMemoryTime`),
    /// its id like `last_hurt_by_mob`'s.
    pub last_hurt_by_player: Option<(Option<EntityId>, i32)>,
    /// The UUID of `lastHurtByPlayer` (its `EntityReference`).
    pub last_hurt_by_player_uuid: u128,
    /// Which player objects `lastHurtByMob` and `lastHurtByPlayer` are
    /// ([`crate::state::presence::life`]; 0: not a player, or only known by UUID): an
    /// `EntityReference` keeps the player itself, also in another world.
    pub last_hurt_by_lives: (u64, u64),
    /// The worlds `lastHurtByMob` and `lastHurtByPlayer` are in while they are not in the
    /// player's ([`crate::survival::player::forget_last_hurt_by_mob`] finds them there).
    pub last_hurt_by_elsewhere: (Option<u16>, Option<u16>),
    /// The display names of `lastHurtByMob` and `lastHurtByPlayer` (`getKillCredit` of the
    /// death message).
    pub last_hurt_by_names: (Option<Component>, Option<Component>),
    /// The item in use (`useItem`): its hand and the ticks it has been used.
    pub using_item: Option<crate::state::using::UsingItem>,
    /// `recentKineticEnemies`: the entities the spear in use hit, with the game time.
    pub stabbed: Vec<(hybrid_world::entity::EntityId, i64)>,
    /// A hit blocked by the item in use whose attacker reacts itself
    /// ([`DamageSource::own_blocked_by_item`]): whether it was fully blocked.
    pub blocked_by_item: Option<bool>,
    /// The player's own random (`Entity.random`).
    pub random: LegacyRandom,
    /// `cooldowns`.
    pub cooldowns: crate::cooldowns::ItemCooldowns,
    /// The map ids in the inventory at the last inventory tick.
    pub carried_maps: Vec<i32>,
    /// The item in the main hand at the last tick (`lastItemInMainHand`).
    pub last_main_hand_item: u16,
    /// `Abilities.flying`: the player flies (creative or spectator flight).
    pub flying: bool,
    /// The other `Abilities`.
    pub abilities: Abilities,
    /// A plugin's own time of the player (Bukkit's `setPlayerTime`; the server's player list
    /// sends it).
    pub own_time: Option<PlayerTime>,
    /// A plugin's own weather of the player (Bukkit's `setPlayerWeather`): downfall or clear.
    pub own_weather: Option<bool>,
    /// `raidOmenPosition` and what the omen effects see of villages and raids.
    pub raid_omen: crate::state::raid::PlayerOmen,
    /// The server moves the player itself (`canSimulateMovement` for a player no client
    /// moves: the parity scenarios' mock players), see [`simulate_travel`].
    pub simulate_movement: bool,
    /// `yBodyRot`: turned every tick towards the walk direction and the head (`tickHeadTurn`).
    pub y_body_rot: f32,
    /// `hurtDir`: where the camera last tilted from a hit ([`body::indicate_damage`]).
    pub hurt_dir: f32,
    /// `horizontalCollision` of the last server-side move.
    pub(crate) horizontal_collision: bool,
    /// `fallFlyTicks`: ticks gliding.
    pub fall_fly_ticks: i32,
    /// `Player.fishing`: the player's bobber.
    pub fishing: Option<EntityId>,
    /// `currentImpulseImpactPos`: the fall damage of the current impulse (a mace smash)
    /// counts from here.
    pub impulse_impact: Option<Vec3>,
    /// `currentImpulseContextResetGraceTime`.
    pub impulse_grace: i32,
    /// `autoSpinAttackTicks`, `autoSpinAttackDmg` and `autoSpinAttackItemStack` of a riptide.
    pub spin_attack: Option<crate::state::trident::SpinAttack>,
    /// How far `Player.travel` moves a player its client moves in this tick's `aiStep`
    /// ([`do_tick_ai`]): Vanilla pushes and touches the entities from there, then
    /// `tickPlayer` puts the player back where its client has it.
    pub server_step: Vec3,
    /// Height at Player.aiStep, before Player.tick updates the pose.
    pub(crate) touch_height: f32,
    /// The player stands where [`Self::server_step`] took it: from its travel in `aiStep` to
    /// the end of `ServerPlayer.doTick` (`tickPlayer` puts it back only then), so what happens
    /// to it meanwhile (a death and its drops) happens there.
    pub at_server_step: bool,
    /// `mainSupportingBlockPos` and `onGroundNoBlocks`: checked by every move that sets the
    /// ground state (the client's moves, the server's own vertical moves), read by
    /// `getOnPos` (step sounds, sprint particles, fall damage, friction).
    pub supporting: crate::state::motion::SupportingBlock,
    /// Decided at the last death whether the inventory stays: by a plugin, or by the world's
    /// rule where each world has its own (else the game rule at the respawn decides, as in
    /// Vanilla).
    pub keep_inventory_override: Option<bool>,
    /// Decided at the last death by a plugin: what becomes of the level and experience.
    pub death_levels: crate::event::LevelFate,
    /// `Entity.invulnerable` (the `Invulnerable` tag a plugin or command set); a new player
    /// after a death starts without it.
    pub invulnerable: bool,
    /// `Entity.DATA_SILENT` (the `Silent` tag).
    pub silent: bool,
    /// `Entity.lastKnownPosition`: where `computeSpeed` saw the player last.
    pub last_known_pos: Option<Vec3>,
    /// `Entity.lastKnownSpeed`: the movement between the starts of the last two base ticks
    /// (`hasMovedHorizontallyRecently`).
    pub known_speed: Vec3,
    pub(crate) first_tick: bool,
    pub(crate) sent: Sent,
    pub(crate) recorded: Recorded,
}

/// `ServerPlayer.lastRecorded*`: the values the built-in score criteria got last.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Recorded {
    pub(crate) health: f32,
    pub(crate) food: i32,
    pub(crate) air: i32,
    pub(crate) armor: i32,
    pub(crate) experience: i32,
    pub(crate) level: i32,
}

/// `ServerPlayer.RespawnConfig`: a respawn position (`LevelData.RespawnData`) and whether it
/// is kept without a bed or anchor there.
#[derive(Clone, Debug, PartialEq)]
pub struct RespawnConfig {
    /// `dimension`.
    pub dimension: String,
    /// `pos`.
    pub pos: BlockPos,
    /// `yaw`, wrapped to -180..180.
    pub yaw: f32,
    /// `pitch`, -90..90.
    pub pitch: f32,
    /// `forced`.
    pub forced: bool,
}

/// One accepted client move (`handlePlayerPositionChange`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveRecord {
    /// Position before the move.
    pub from: Vec3,
    /// Position after the move.
    pub to: Vec3,
    /// On ground before the move.
    pub was_on_ground: bool,
    /// On ground as the client reports it now.
    pub on_ground: bool,
    /// The target is above the last good position.
    pub moved_upwards: bool,
    /// The move passed the collision checks; a rejected move ("moved wrongly", into a block)
    /// sent the player back to `from` (`to == from`).
    pub accepted: bool,
    /// `isSprinting` when the packet came (not after a later `STOP_SPRINTING` of the batch).
    pub sprinting: bool,
    /// The yaw before the packet turned the player: `jumpFromGround` comes before the move
    /// takes the packet's rotation, so a sprint jump pushes along the earlier look.
    pub y_rot: f32,
    /// The move consumed a stuck speed multiplier, stopping motion after the jump.
    pub stuck: bool,
    /// The server's collision move of the packet (`Entity.move(MoverType.PLAYER)`), also of a
    /// rejected one; `None` without one (no physics, no blocks or no movement check).
    pub collision: Option<MoveCollision>,
    /// `getKnownMovement` while the packet is handled: the client's movement before this move
    /// (`handlePlayerKnownMovement` comes after the fall check), the motion a teleport of the
    /// move's effects (farmland trampled by its landing) starts from.
    pub known_movement: Vec3,
}

/// `Entity.move(MoverType.PLAYER, delta)` of a move packet: where the collision took the
/// player, the collided movement and, for a move with a vertical part (only that sets the
/// ground state before the client's, `setOnGroundWithMovement`), `verticalCollisionBelow`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveCollision {
    /// The position after the collision move.
    pub to: Vec3,
    /// The collided movement.
    pub movement: Vec3,
    /// The move had a vertical part (`movedVertically`).
    pub vertical: bool,
    /// `verticalCollisionBelow`: the move landed on something.
    pub below: bool,
    /// The motion `Entity.move` collided (after `maybeBackOffFromEdge`).
    pub delta: Vec3,
}
pub(crate) mod ahead {
    use crate::state::survival::blocks::{FluidContact, InsideAhead};
    use hybrid_base::Vec3;

    /// The question of the server's own step ([`super::client_travel::server_step`]).
    #[derive(Debug, Default)]
    pub(crate) struct StepKey {
        pub(crate) aabb: [u64; 6],
        pub(crate) delta: [u64; 3],
        pub(crate) on_ground: bool,
        pub(crate) edge_fall: Option<u64>,
        pub(crate) fast_fall: bool,
        pub(crate) solid: Vec<[u64; 6]>,
    }

    /// One player's answers, kept by its row in the players' table.
    #[derive(Debug, Default)]
    pub struct PlayerAhead {
        /// The walk through the blocks (`applyEffectsFromBlocks`).
        pub inside: InsideAhead,
        /// The blocks the answers below hold for; `None` = no answers.
        pub(crate) stamp: Option<u64>,
        /// `updateFluidHeightAndDoFluidPushing`'s contact: the box and eye it is for.
        pub(crate) fluids: Option<([u64; 6], [u64; 3], FluidContact)>,
        /// The collision of the server's step and its result: the motion after backing off from
        /// edges and the collided movement.
        pub(crate) step: Option<(StepKey, (Vec3, Vec3))>,
        /// `noCollision` of the desired pose's box, with whether powder snow collided (a fall
        /// of more than 2.5).
        pub(crate) fits: Option<([u64; 6], bool, bool)>,
        /// The walk's movements (kept for its capacity).
        pub(crate) way: Vec<crate::state::motion::Movement>,
    }
}
