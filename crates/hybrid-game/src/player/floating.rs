//! The kick for floating too long (`ServerGamePacketListenerImpl`: `clientIsFloating`,
//! `aboveGroundTickCount` and their vehicle counterparts). A move the server takes while
//! nothing is below the player (or the vehicle it steers) and no block is around it marks it
//! floating. Connection ticks count only confirmed air, and more than
//! `getMaximumFlyingTicks` disconnect the client. `allow-flight` turns it off.

use hybrid_base::math::ceil;
use hybrid_base::{Aabb, BlockPos};
use hybrid_data::names;
use hybrid_world::entity::{EntityFlags, EntityId};

use super::movement::Kick;
use crate::mob::{Kind, physics::Blocks};
use crate::state::{Entities, Level};
use hybrid_data::block::BlockState;
use hybrid_item::effect::MobEffect;

/// The player's `gravity` attribute default.
const PLAYER_GRAVITY: f64 = 0.08;
/// `getDefaultGravity` of boats.
const BOAT_GRAVITY: f64 = 0.04;

pub use crate::state::player::floating::Floating;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Terrain {
    Air,
    Pending,
    Block,
}

/// What the floating part of a connection tick reads of the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloatTick {
    /// `isSleeping() || isPassenger() || isDeadOrDying()`: the player's own count stops. A
    /// solid entity below counts only through the collision of the player's moves
    /// (`verticalCollisionBelow`), like in Vanilla.
    pub grounded: bool,
    /// `getGravity()` of the player.
    pub gravity: f64,
    /// `getGravity()` of the root vehicle, if the player steers it (`getControllingPassenger`).
    pub vehicle_gravity: Option<f64>,
    /// The area around the player or the root vehicle it steers.
    terrain: Terrain,
}

impl Floating {
    /// Whether the next connection tick counts floating ticks (and needs a [`FloatTick`]).
    pub fn active(&self) -> bool {
        self.player || self.vehicle
    }

    /// The connection tick of a connection that does not float: the counts start over.
    pub fn rest(&mut self) {
        *self = Floating {
            player_below: self.player_below,
            vehicle_below: self.vehicle_below,
            flight_allowed: self.flight_allowed,
            ..Floating::default()
        };
    }

    /// `resetFlyingTicks` of `ServerPlayer.teleportTo` (`/tp`, `/spreadplayers`, a
    /// spectator's teleport): the counts start over, the floating flags stay.
    pub fn reset_ticks(&mut self) {
        self.above_ground_ticks = 0;
        self.above_ground_vehicle_ticks = 0;
    }

    /// `PlayerList.respawn` makes a new `ServerPlayer`: no collision below it yet
    /// (`verticalCollisionBelow`) for the floating check of its moves.
    pub fn respawned(&mut self) {
        self.player_below = false;
    }

    /// The floating part of `tickPlayer`: a kick once the player or its vehicle floated
    /// longer than `getMaximumFlyingTicks` allows.
    pub fn tick(&mut self, t: &FloatTick) -> Option<Kick> {
        if !self.player || t.grounded || t.terrain == Terrain::Block {
            self.player = false;
            self.above_ground_ticks = 0;
        } else if t.terrain == Terrain::Air {
            self.above_ground_ticks = self.above_ground_ticks.saturating_add(1);
            if self.above_ground_ticks > max_flying_ticks(t.gravity) {
                log::warn!("Player was kicked for floating too long!");
                return Some(Kick::flying());
            }
        }
        match t.vehicle_gravity {
            Some(_) if self.vehicle && t.terrain == Terrain::Pending => {}
            Some(gravity) if self.vehicle && t.terrain == Terrain::Air => {
                self.above_ground_vehicle_ticks = self.above_ground_vehicle_ticks.saturating_add(1);
                if self.above_ground_vehicle_ticks > max_flying_ticks(gravity) {
                    log::warn!("Player was kicked for floating a vehicle too long!");
                    return Some(Kick::flying());
                }
            }
            Some(_) => {
                self.vehicle = false;
                self.above_ground_vehicle_ticks = 0;
            }
            None => {
                self.vehicle = false;
                self.vehicle_below = false;
                self.above_ground_vehicle_ticks = 0;
            }
        }
        None
    }
}

/// `getMaximumFlyingTicks`: 80 ticks at the default gravity, more with less.
pub fn max_flying_ticks(gravity: f64) -> i32 {
    if gravity < f64::from(1.0e-5_f32) {
        return i32::MAX;
    }
    ceil(80.0 * (0.08 / gravity).max(1.0))
}

/// `noBlocksAround`: the box grown by 1/16 and reaching 0.55 down.
fn scan_bounds(aabb: Aabb) -> (BlockPos, BlockPos) {
    let b = aabb
        .inflate(0.0625, 0.0625, 0.0625)
        .expand_towards(0.0, -0.55, 0.0);
    (
        BlockPos::containing(b.min_x, b.min_y, b.min_z),
        BlockPos::containing(b.max_x, b.max_y, b.max_z),
    )
}

/// Whether the move sees only air around the player or vehicle.
pub fn no_blocks_around(blocks: &dyn Blocks, aabb: Aabb) -> bool {
    let (min, max) = scan_bounds(aabb);
    for x in min.x..=max.x {
        for z in min.z..=max.z {
            for y in min.y..=max.y {
                if !blocks.state(BlockPos::new(x, y, z)).is_air() {
                    return false;
                }
            }
        }
    }
    true
}

/// A teleport acknowledgement can precede the full chunk. Recheck even without
/// another move, since the collision view returns air for missing terrain.
fn terrain(level: &Level, aabb: Aabb) -> Terrain {
    let (mut min, mut max) = scan_bounds(aabb);
    min.y = min.y.max(level.min_y());
    max.y = max.y.min(level.max_y());
    let mut result = Terrain::Air;
    level
        .chunks
        .view()
        .blocks_in(min, max, |state| match state {
            Some(id) if !BlockState(id).is_air() => result = Terrain::Block,
            None if result == Terrain::Air => result = Terrain::Pending,
            _ => {}
        });
    result
}

/// The player may float without a kick: a spectator, flight allowed by its abilities
/// (`mayfly`), Levitation, or a riptide spin.
pub fn may_fly(player: &super::PlayerData) -> bool {
    player.game_mode == hybrid_config::GameMode::Spectator
        || player.survival.abilities.mayfly
        || player.survival.effects.has(MobEffect::LEVITATION)
        || player.survival.spin_attack.is_some()
}

/// `getGravity()` of an entity that is no player: a mob's `gravity` attribute, a boat's 0.04;
/// none without gravity.
pub fn vehicle_gravity(ents: &Entities, vehicle: EntityId) -> f64 {
    if ents
        .store
        .get(vehicle)
        .is_none_or(|e| e.flags().contains(EntityFlags::NO_GRAVITY))
    {
        return 0.0;
    }
    ents.mob(vehicle).map_or(BOAT_GRAVITY, |m| m.attrs.gravity)
}

/// `isFlyingVehicle`: a grown happy ghast.
pub fn is_flying_vehicle(ents: &Entities, vehicle: EntityId) -> bool {
    ents.mob(vehicle)
        .is_some_and(|m| m.kind == Kind::HappyGhast && !m.baby)
}

/// The [`FloatTick`] of the player `id`.
pub fn float_tick(level: &Level, id: EntityId) -> Option<FloatTick> {
    let ents = &level.entities;
    let entity = ents.store.get(id)?;
    let player = ents.player(id)?;
    // `getGravity()`: the `gravity` attribute with its base, equipment and effect modifiers.
    let gravity = if entity.flags().contains(EntityFlags::NO_GRAVITY) {
        0.0
    } else {
        crate::mob::attack::player_data_attribute(
            player,
            names::attribute::GRAVITY,
            PLAYER_GRAVITY,
            -1.0,
            1.0,
        )
    };
    let mut root = id;
    while let Some(v) = ents.vehicle_of(root) {
        root = v;
    }
    let vehicle_gravity = (root != id && crate::riding::controls(ents, id, root))
        .then(|| vehicle_gravity(ents, root));
    let bounds = if root == id {
        entity.aabb()
    } else {
        ents.store.get(root)?.aabb()
    };
    Some(FloatTick {
        grounded: player.survival.sleeping_pos.is_some()
            || root != id
            || player.survival.health <= 0.0,
        gravity,
        vehicle_gravity,
        terrain: terrain(level, bounds),
    })
}

#[cfg(test)]
mod tests {
    use super::{FloatTick, Floating, Terrain, max_flying_ticks};

    #[test]
    fn flying_ticks_follow_gravity() {
        assert_eq!(max_flying_ticks(0.08), 80);
        assert_eq!(max_flying_ticks(0.04), 160);
        assert_eq!(max_flying_ticks(0.5), 80);
        assert_eq!(max_flying_ticks(0.0), i32::MAX);
    }

    #[test]
    fn floating_longer_than_allowed_kicks() {
        let t = FloatTick {
            terrain: Terrain::Air,
            grounded: false,
            gravity: 0.08,
            vehicle_gravity: None,
        };
        let mut f = Floating {
            player: true,
            ..Floating::default()
        };
        for _ in 0..80 {
            assert!(f.tick(&t).is_none());
        }
        assert!(f.tick(&t).is_some());
        // A sleeping, riding or dead player starts over.
        let mut f = Floating {
            player: true,
            ..Floating::default()
        };
        for _ in 0..200 {
            assert!(
                f.tick(&FloatTick {
                    grounded: true,
                    ..t
                })
                .is_none()
            );
        }
        assert!(!f.active());
    }

    #[test]
    fn a_teleport_starts_the_count_over() {
        let t = FloatTick {
            terrain: Terrain::Air,
            grounded: false,
            gravity: 0.08,
            vehicle_gravity: Some(0.08),
        };
        let mut f = Floating {
            player: true,
            vehicle: true,
            ..Floating::default()
        };
        for _ in 0..80 {
            assert!(f.tick(&t).is_none());
        }
        // `/tp` of a falling player (#621): `resetFlyingTicks`, the flags stay.
        f.reset_ticks();
        assert!(f.active());
        for _ in 0..80 {
            assert!(f.tick(&t).is_none());
        }
        assert!(f.tick(&t).is_some());
    }

    #[test]
    fn a_floating_vehicle_kicks_its_driver() {
        let t = FloatTick {
            terrain: Terrain::Air,
            grounded: true,
            gravity: 0.08,
            vehicle_gravity: Some(0.04),
        };
        let mut f = Floating {
            vehicle: true,
            ..Floating::default()
        };
        for _ in 0..160 {
            assert!(f.tick(&t).is_none());
        }
        assert!(f.tick(&t).is_some());
        let mut f = Floating {
            vehicle: true,
            ..Floating::default()
        };
        assert!(
            f.tick(&FloatTick {
                vehicle_gravity: None,
                ..t
            })
            .is_none()
        );
        assert!(!f.active());
    }
}
