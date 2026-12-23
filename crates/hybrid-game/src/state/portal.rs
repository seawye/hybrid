use hybrid_base::{BlockPos, ChunkPos, Vec3};
use hybrid_world::entity::EntityId;

/// The portal a player stands in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PortalKind {
    /// `NetherPortalBlock`.
    Nether,
    /// `EndPortalBlock`.
    End,
    /// `EndGatewayBlock`.
    Gateway,
}

/// `PortalProcessor`: the portal an entity is in and for how long.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Process {
    pub(crate) kind: PortalKind,
    pub(crate) entry: BlockPos,
    pub(crate) time: i32,
    pub(crate) inside_this_tick: bool,
}

/// The portal state of a player (`portalProcess`, `portalCooldown`, `seenCredits`, `wonGame`,
/// `enteredNetherPosition`); other entities use the process and the cooldown with
/// [`ENTITY_PORTAL_COOLDOWN`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PortalState {
    /// `portalCooldown`.
    pub cooldown: i32,
    pub(crate) process: Option<Process>,
    /// `seenCredits`: the player saw the end credits.
    pub seen_credits: bool,
    /// `wonGame`: the credits are showing; the player waits for its respawn.
    pub won_game: bool,
    /// `enteredNetherPosition`: where the player left the overworld for the Nether.
    pub entered_nether_pos: Option<Vec3>,
    /// The player's world hands it over to another place as soon as that is ready, during
    /// this tick only. Vanilla teleports at once, so the player enters no portal meanwhile.
    pub departing: bool,
}

// --- Entities besides players -----------------------------------------------------------

/// What an entity's tick asks of its world beyond the level: chunk tickets, exits that need
/// chunks first, and ender pearl owners in other worlds. The world handles them after the
/// entities' tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TravelRequest {
    /// `placePortalTicket`: the chunks within [`PORTAL_TICKET_RADIUS`] of the position stay
    /// loaded and ticking for 300 ticks.
    PortalTicket(BlockPos),
    /// `ServerPlayer.placeEnderPearlTicket`: the chunks within 2 of the chunk stay loaded and
    /// ticking for 40 ticks (`TicketType.ENDER_PEARL`).
    PearlTicket(ChunkPos),
    /// The entity goes through the End gateway at `entry` once the gateway's exit exists and
    /// its chunks are loaded (Vanilla loads them on the spot).
    Gateway { entity: EntityId, entry: BlockPos },
    /// An ender pearl landed at `pos` and its owner, a player of another world, comes over
    /// (`ThrownEnderpearl.onHit` with a cross-dimension teleport): the owner's world sends it
    /// with [`PearlArrival`].
    PearlOwner { owner: u128, arrival: PearlArrival },
    /// The entity goes through the nether or end portal at `entry` into another world
    /// (`teleportCrossDimension`): it left this world's tick; the world moves it.
    Portal {
        entity: EntityId,
        kind: PortalKind,
        entry: BlockPos,
        /// A falling block kept ticking here after the teleport
        /// (`forceTickAfterTeleportToDuplicate`) and that tick removed it (it landed, broke or
        /// dropped): if the teleport does not happen, it is gone all the same.
        removed_here: bool,
    },
}

/// What happens to a player an ender pearl brings to its world: where it lands, whether an
/// endermite spawns where it was (the 5 % roll of the pearl's random came up) and whether the
/// pearl was on portal cooldown (`setPortalCooldown` of the owner).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PearlArrival {
    pub pos: Vec3,
    pub endermite: bool,
    pub cooldown: bool,
}

/// `Player.getDimensionChangingDelay`: the portal cooldown after a teleport, in ticks.
pub const PLAYER_PORTAL_COOLDOWN: i32 = 10;
