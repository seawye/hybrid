//! The pose a player's attack packet saw.
use super::{AttackPose, Entities, EntityFlags, EntityId, Vec3};

/// Runs `attack` with the attacker as its `attack` packet found it ([`AttackPose`]):
/// position, rotation, ground, sprint and gliding state, hotbar slot, known movement and fall
/// distance. Afterwards the attacker is as the tick's later packets left it, keeping what the
/// attack changed: a knockback attack stops sprinting unless the client changed sprinting
/// after the attack, and a smash attack's fall reset stays.
pub fn with_attack_pose<R>(
    ents: &mut Entities,
    player: EntityId,
    pose: &AttackPose,
    attack: impl FnOnce(&mut Entities) -> R,
) -> R {
    let saved = SavedPose::enter(ents, player, pose);
    let result = attack(ents);
    if let Some(saved) = saved {
        saved.restore(ents);
    }
    result
}

#[derive(Debug)]
pub struct SavedPose {
    player: EntityId,
    pose: AttackPose,
    pos: Vec3,
    rot: hybrid_world::entity::Rotation,
    flags: EntityFlags,
    selected: usize,
    known: Vec3,
    fall: f64,
}

impl SavedPose {
    pub fn enter(ents: &mut Entities, player: EntityId, pose: &AttackPose) -> Option<Self> {
        use hybrid_world::entity::Rotation;
        let e = ents.store.get(player)?;
        let (pos, rot, flags) = (e.pos(), e.rot(), e.flags());
        let p = ents.player_mut(player)?;
        let selected = p.inventory.selected;
        let known = p.connection.movement.known_movement;
        let fall = p.survival.fall_distance;
        let pose_fall = pose.fall_distance.unwrap_or(fall);
        p.inventory.selected = pose.selected;
        p.connection.movement.known_movement = pose.known_movement;
        p.survival.fall_distance = pose_fall;
        let poses = [
            (EntityFlags::ON_GROUND, pose.on_ground),
            (EntityFlags::SPRINTING, pose.sprinting),
            (EntityFlags::FALL_FLYING, pose.fall_flying),
        ];
        if let Some(mut e) = ents.store.get_mut(player) {
            if pos != pose.pos {
                e.set_pos(pose.pos);
            }
            e.set_rot(Rotation {
                y_rot: pose.y_rot,
                x_rot: pose.x_rot,
                ..rot
            });
            for (flag, on) in poses {
                if flags.contains(flag) != on {
                    e.set_flags(flag, on);
                }
            }
        }
        Some(Self {
            player,
            pose: *pose,
            pos,
            rot,
            flags,
            selected,
            known,
            fall,
        })
    }

    pub fn restore(self, ents: &mut Entities) {
        use hybrid_world::entity::Rotation;
        let Self {
            player,
            pose,
            pos,
            rot,
            flags,
            selected,
            known,
            fall,
        } = self;
        let pose_fall = pose.fall_distance.unwrap_or(fall);
        let Some(p) = ents.player_mut(player) else {
            return;
        };
        p.inventory.selected = selected;
        p.connection.movement.known_movement = known;
        if p.survival.fall_distance == pose_fall {
            p.survival.fall_distance = fall;
        }
        let sprint_later = p.connection.sprint_changes != pose.sprint_changes;
        if let Some(mut e) = ents.store.get_mut(player) {
            let sprinting = if sprint_later {
                flags.contains(EntityFlags::SPRINTING)
            } else {
                e.as_ref().flags().contains(EntityFlags::SPRINTING)
            };
            if e.as_ref().pos() == pose.pos && pos != pose.pos {
                e.set_pos(pos);
            }
            let y_head_rot = e.as_ref().rot().y_head_rot;
            e.set_rot(Rotation { y_head_rot, ..rot });
            for (flag, on) in [
                (
                    EntityFlags::ON_GROUND,
                    flags.contains(EntityFlags::ON_GROUND),
                ),
                (EntityFlags::SPRINTING, sprinting),
                (
                    EntityFlags::FALL_FLYING,
                    flags.contains(EntityFlags::FALL_FLYING),
                ),
            ] {
                if e.as_ref().flags().contains(flag) != on {
                    e.set_flags(flag, on);
                }
            }
        }
    }
}
