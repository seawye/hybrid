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
}

/// What a player's world last published of it ([`Presence::publish`]).
#[derive(Debug, Default)]
pub struct Presence {
    pub(crate) positions: Mutex<Slots>,
    pub(crate) hidden: std::sync::atomic::AtomicBool,
}

#[derive(Debug, Default)]
pub(crate) struct Slots {
    /// The server tick of `now`.
    pub(crate) tick: u64,
    pub(crate) now: Option<RemotePlayer>,
    /// The value of the tick before `tick`.
    pub(crate) before: Option<RemotePlayer>,
}

/// The online players of the other worlds, by UUID.
pub trait PlayersElsewhere: Send + Sync {
    /// The player `uuid` when it is online in another world.
    fn find(&self, uuid: u128) -> Option<RemotePlayer>;
    /// The server tick the world runs now (what [`Self::find`] reads is from before it).
    fn set_tick(&self, _tick: u64) {}
}

/// The [`PlayersElsewhere`] of a world's entities; none without other worlds.
#[derive(Clone, Default)]
pub struct Elsewhere(pub Option<Arc<dyn PlayersElsewhere>>);
