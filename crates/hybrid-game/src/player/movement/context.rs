//! What a move is checked with: the rules, the player and the world around it, and the plugins
//! asked about a move that failed.

use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_config::MovementRules;
use hybrid_data::names;

use super::MovesAhead;
use crate::gameplay_actions::{self, Action, action};
use crate::hooks::codes::fail_move_flag as flag;
use crate::hooks::{GameHooks, HookWorld};
use crate::player::PacketSink;

/// What the movement checks need from the world.
#[derive(Clone, Copy)]
pub struct MoveContext<'a> {
    /// The tick rate manager runs normally (not frozen).
    pub runs_normally: bool,
    /// The world's movement rules.
    pub rules: &'a MovementRules,
    /// No "moved wrongly" check for this player (`isCreative()`, `isSpectator()`).
    pub no_wrong_move_check: bool,
    /// The player has no physics (`noPhysics`, spectators): moves are not collided.
    pub no_physics: bool,
    /// The player's size in its pose (`getDimensions`).
    pub dims: hybrid_world::entity::Dimensions,
    /// The blocks the player collides with (`None`: no block collision).
    pub blocks: Option<&'a dyn crate::mob::physics::Blocks>,
    /// The `player_movement_check` game rule.
    pub movement_check: bool,
    /// The player is in `movement.too-fast-exempt`: no "moved too quickly" check, like
    /// Vanilla's `isSingleplayerOwner`.
    pub too_fast_exempt: bool,
    /// The player's `fallDistance` before this tick's moves.
    pub fall_distance: f64,
    /// Hybrid: current flying speed, or Vanilla's 0.05 while not flying.
    pub fly_speed: f32,
    /// `isStayingOnGroundSurface` and not `abilities.flying`: the player's moves back off
    /// from edges ([`crate::player::edge::back_off`]).
    pub staying_on_surface: bool,
    /// The `elytra_movement_check` game rule.
    pub elytra_movement_check: bool,
    /// Collision answers of this batch's moves worked out ahead ([`super::Movement::collide_ahead`]).
    pub ahead: Option<&'a MovesAhead>,
    /// The server's `allow-flight`: nobody is kicked for floating.
    pub allow_flight: bool,
    /// This player may float ([`crate::player::floating::may_fly`]).
    pub may_fly: bool,
    /// The chunks the player was sent, for `movement.unsent-chunk-check` (`None`: no check).
    pub chunks: Option<&'a crate::player::chunks::PlayerChunks>,
    /// The player sleeps (`isSleeping`): its moves only turn it back to its bed.
    pub sleeping: bool,
    /// Asks Paper's `PlayerFailMoveEvent` about a move that failed a check (`None`: no plugin
    /// can ask, the move fails).
    pub fail_move: Option<&'a FailMoveFn<'a>>,
    /// The boxes of the entities the player collides with (boats, shulkers, happy ghasts:
    /// `getEntityCollisions`) around an area, into the list (`None`: none).
    pub solids: Option<&'a SolidsFn<'a>>,
    /// Sends the block at a position to the client again: `ClientboundBlockUpdatePacket(level,
    /// pos)` and the block entity's update packet (`None`: nothing is sent).
    pub resend_block: Option<&'a ResendBlockFn<'a>>,
}

impl<'a> MoveContext<'a> {
    /// The checks of `rules` for a standing player in no world: nothing to collide with, no
    /// exceptions and no plugin to ask.
    pub fn new(rules: &'a MovementRules) -> Self {
        MoveContext {
            runs_normally: true,
            rules,
            no_wrong_move_check: false,
            no_physics: false,
            dims: hybrid_world::entity::Dimensions::of(hybrid_data::entity::ids::PLAYER),
            blocks: None,
            movement_check: true,
            too_fast_exempt: false,
            fall_distance: 0.0,
            fly_speed: 0.05,
            staying_on_surface: false,
            elytra_movement_check: true,
            ahead: None,
            allow_flight: false,
            may_fly: false,
            chunks: None,
            sleeping: false,
            fail_move: None,
            solids: None,
            resend_block: None,
        }
    }
}

impl std::fmt::Debug for MoveContext<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MoveContext")
            .field("runs_normally", &self.runs_normally)
            .field("no_wrong_move_check", &self.no_wrong_move_check)
            .field("no_physics", &self.no_physics)
            .field("dims", &self.dims)
            .finish_non_exhaustive()
    }
}

/// The checks of a move, as the reasons of Paper's `PlayerFailMoveEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveCheck {
    /// `MOVED_TOO_QUICKLY`.
    TooQuickly,
    /// `MOVED_WRONGLY`: the way there is blocked.
    Wrongly,
    /// `CLIPPED_INTO_BLOCK`: it ends in a block or entity the player was not in before.
    Clipped,
    /// `MOVED_INTO_UNLOADED_CHUNK`: [`MovementRules::unsent_chunk_check`].
    UnloadedChunk,
}

/// A move that failed a check, for [`MoveContext::fail_move`].
#[derive(Clone, Copy, Debug)]
pub struct FailedMove {
    /// The check it failed.
    pub check: MoveCheck,
    /// The player before the move: position, yaw and pitch.
    pub from: (Vec3, f32, f32),
    /// Where the client says it moved.
    pub to: (Vec3, f32, f32),
}

impl FailedMove {
    /// Paper's `PlayerFailMoveEvent` of the player `uuid`: whether its move goes through after
    /// all, and whether the warning is logged. The handlers read the player's `world`, as on
    /// Paper (is it flying, is the chunk there loaded); it is only asked for where a plugin
    /// listens.
    pub fn ask<'w>(
        self,
        hooks: &dyn GameHooks,
        world: impl FnOnce() -> HookWorld<'w>,
        uuid: u128,
    ) -> (bool, bool) {
        let warns = matches!(self.check, MoveCheck::TooQuickly | MoveCheck::Wrongly);
        if !gameplay_actions::wants(hooks, action::FAIL_MOVE) {
            return (false, warns);
        }
        let (cause, check) = match self.check {
            MoveCheck::TooQuickly => (0, 0),
            MoveCheck::Wrongly => (1, 0),
            MoveCheck::Clipped => (1, flag::CLIPPED),
            MoveCheck::UnloadedChunk => (1, flag::UNLOADED_CHUNK),
        };
        let (from, to) = (self.from, self.to);
        let decided = Action::new(action::FAIL_MOVE, uuid, names::entity_type::PLAYER)
            .cause(cause)
            .from(from.0, from.1, from.2)
            .to(to.0, to.1, to.2)
            .flags(check | if warns { flag::WARN } else { 0 })
            .fire(hooks, world());
        (
            decided.flags & flag::ALLOWED != 0,
            decided.flags & flag::WARN != 0,
        )
    }
}

/// What the plugins decide about a [`FailedMove`]: whether it goes through after all, and
/// whether its warning is logged.
pub type FailMoveFn<'a> = dyn Fn(FailedMove) -> (bool, bool) + 'a;

/// Finds the boxes of the entities a player collides with around an area, into the list.
pub type SolidsFn<'a> = dyn Fn(&Aabb, &mut Vec<Aabb>) + Sync + 'a;

/// Sends the block at a position to the client, see [`MoveContext::resend_block`].
pub type ResendBlockFn<'a> = dyn Fn(BlockPos, &dyn PacketSink) + Sync + 'a;
