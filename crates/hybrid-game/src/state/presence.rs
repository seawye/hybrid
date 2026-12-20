use hybrid_base::Vec3;
use std::sync::{Arc, Mutex};

/// An online player as another world sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RemotePlayer {
    /// `getEyePosition()`.
    pub eye: Vec3,
    /// `position()` (feet).
    pub pos: Vec3,
    /// `getYRot()` and `getXRot()` in degrees.
    pub rot: (f32, f32),
    /// `isAlive()`.
    pub alive: bool,
    /// `isSpectator()`.
    pub spectator: bool,
    /// The world the player is in (the server's world number).
    pub world: u16,
    /// `getDeltaMovement()`.
    pub velocity: Vec3,
    /// `isFallFlying()`.
    pub fall_flying: bool,
    /// `getHandHoldingItemAngle(FIREWORK_ROCKET)` while fall flying, else zero: where an
    /// attached rocket sits next to the player.
    pub rocket_hand: Vec3,
    /// The player's network id: a new login is a new player.
    pub network_id: i32,
    /// [`Presence::lives`]: a respawn is a new player.
    pub lives: u32,
}

/// How many property values [`PlayerValues`] holds.
pub const PLAYER_PROPS: usize = 28;

/// A player as its world ended a tick, as the plugin bridge reads it: what plugin callbacks
/// of other worlds read of it while its world ticks ([`Presence::publish_values`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerValues {
    /// The world the player is in (the server's world number).
    pub world: u16,
    /// That world's load generation (plugins' world handles).
    pub generation: u32,
    /// `position()` (feet).
    pub pos: Vec3,
    /// `getYRot()` and `getXRot()` in degrees.
    pub rot: (f32, f32),
    /// `getDeltaMovement()`.
    pub velocity: Vec3,
    /// Property values in the bridge's order.
    pub props: [f64; PLAYER_PROPS],
}

/// What a player's world last published of it ([`Presence::publish`]).
#[derive(Debug, Default)]
pub struct Presence {
    pub(crate) positions: Mutex<Slots<RemotePlayer>>,
    /// Published at the end of the world's tick while plugins are loaded.
    pub(crate) values: Mutex<Slots<PlayerValues>>,
    pub(crate) hidden: std::sync::atomic::AtomicBool,
    pub(crate) item_use: std::sync::atomic::AtomicU8,
    /// The respawns of this login (`PlayerList.respawn` makes a new `ServerPlayer`).
    pub(crate) lives: std::sync::atomic::AtomicU32,
}

#[derive(Debug)]
pub(crate) struct Slots<T> {
    /// The server tick of `now`.
    pub(crate) tick: u64,
    pub(crate) now: Option<T>,
    /// The value of the tick before `tick`.
    pub(crate) before: Option<T>,
}

impl<T> Default for Slots<T> {
    fn default() -> Self {
        Slots {
            tick: 0,
            now: None,
            before: None,
        }
    }
}

impl<T: Copy> Slots<T> {
    /// `value` as it is at the end of server tick `tick`.
    pub(crate) fn publish(&mut self, tick: u64, value: T) {
        if self.tick != tick {
            self.before = self.now;
            self.tick = tick;
        }
        self.now = Some(value);
    }

    /// The value as published before server tick `tick`.
    pub(crate) fn read(&self, tick: u64) -> Option<T> {
        if self.tick >= tick {
            self.before
        } else {
            self.now
        }
    }
}

/// The online players of the other worlds, by UUID.
pub trait PlayersElsewhere: Send + Sync {
    /// The player `uuid` when it is online in another world.
    fn find(&self, uuid: u128) -> Option<RemotePlayer>;
    /// The name of the player `uuid` when it is online in another world.
    fn name(&self, _uuid: u128) -> Option<String> {
        None
    }
    /// The server tick the world runs now (what [`Self::find`] reads is from before it).
    fn set_tick(&self, _tick: u64) {}
    /// What the player `uuid` in another world was at the end of its world's last tick
    /// before the current one ([`Presence::publish_values`]).
    fn values(&self, _uuid: u128) -> Option<PlayerValues> {
        None
    }
}

/// The [`PlayersElsewhere`] of a world's entities; none without other worlds.
#[derive(Clone, Default)]
pub struct Elsewhere(pub Option<Arc<dyn PlayersElsewhere>>);

/// Which player object a player is (`ServerPlayer` identity, kept by an `EntityReference`
/// across worlds): its network id (new on every join) and its respawns (each makes a new
/// player, `PlayerList.respawn`). Never 0.
pub fn life(network_id: i32, respawns: u32) -> u64 {
    (u64::from(network_id.cast_unsigned()) << 32 | u64::from(respawns)).max(1)
}

impl RemotePlayer {
    /// Which player object it is ([`life`]).
    pub fn life(&self) -> u64 {
        life(self.network_id, self.lives)
    }
}
