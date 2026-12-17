//! Accessors of a mob tick: the mob, its navigation and the world around it.

use super::{MobData, Other, Tick, WorldAction, eye_height, light_magic_value, nav, nav_owner};
use hybrid_base::{Aabb, BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_world::entity::{EntityFlags, EntityId, EntityMut, EntityRef};

impl Tick<'_, '_> {
    /// The ticking mob's data. Panics are impossible while the mob is alive in the store;
    /// callers check [`Self::exists`] once at the start.
    #[allow(
        clippy::expect_used,
        reason = "the ticking mob stays in the store for its whole tick; callers check `exists` first"
    )]
    #[inline]
    pub fn mob(&mut self) -> &mut MobData {
        let ents = &mut *self.ents;
        ents.store
            .loc(self.id)
            .and_then(|loc| ents.kinds.mobs.get_mut(loc.kind_row))
            .expect("the ticking mob is in the mob store")
    }

    /// The ticking mob's data, read only.
    #[allow(
        clippy::expect_used,
        reason = "the ticking mob stays in the store for its whole tick; callers check `exists` first"
    )]
    #[inline]
    pub fn mob_ref(&self) -> &MobData {
        let ents = &*self.ents;
        ents.store
            .loc(self.id)
            .and_then(|loc| ents.kinds.mobs.get(loc.kind_row))
            .expect("the ticking mob is in the mob store")
    }

    /// `Mob.getTarget()`: the target through `asValidTarget`, so never a creative or
    /// spectator player nor anything `canAttack` refuses (dead, peaceful, ...). The raw
    /// field is `getTargetUnchecked`.
    #[inline]
    pub fn target(&self) -> Option<EntityId> {
        self.mob_ref()
            .target
            .filter(|&id| super::goals::can_attack(self, id))
    }

    /// The mob whose navigation and move control the ticking mob uses (`Mob.getNavigation`,
    /// `getMoveControl`): the mob vehicle it steers, down the chain, else itself.
    pub fn nav_owner(&self) -> EntityId {
        nav_owner(self.level.game_data(), self.ents, self.id)
    }

    /// `getNavigation()`: the navigation of [`Self::nav_owner`].
    #[allow(
        clippy::expect_used,
        reason = "the ticking mob and the vehicle it steers stay in the store for the whole tick"
    )]
    pub fn nav(&mut self) -> &mut nav::Navigation {
        let owner = self.nav_owner();
        if owner == self.id {
            return &mut self.mob().nav;
        }
        &mut self
            .ents
            .mob_mut(owner)
            .expect("the controlled vehicle is a mob")
            .nav
    }

    /// `getNavigation()`, read only.
    #[allow(
        clippy::expect_used,
        reason = "the ticking mob and the vehicle it steers stay in the store for the whole tick"
    )]
    pub fn nav_ref(&self) -> &nav::Navigation {
        let owner = self.nav_owner();
        if owner == self.id {
            return &self.mob_ref().nav;
        }
        &self
            .ents
            .mob(owner)
            .expect("the controlled vehicle is a mob")
            .nav
    }

    /// `getMoveControl()`: the move control of [`Self::nav_owner`].
    #[allow(
        clippy::expect_used,
        reason = "the ticking mob and the vehicle it steers stay in the store for the whole tick"
    )]
    pub fn move_ctl(&mut self) -> &mut nav::MoveControl {
        let owner = self.nav_owner();
        if owner == self.id {
            return &mut self.mob().move_ctl;
        }
        &mut self
            .ents
            .mob_mut(owner)
            .expect("the controlled vehicle is a mob")
            .move_ctl
    }

    /// Runs `f` as the mob of [`Self::nav_owner`] (the navigation calls of a mob that steers
    /// its vehicle path and move the vehicle).
    pub fn as_nav_owner<R>(&mut self, f: impl FnOnce(&mut Tick<'_, '_>) -> R) -> R {
        let owner = self.nav_owner();
        if owner == self.id {
            return f(self);
        }
        let mut v = Tick {
            level: self.level,
            ents: &mut *self.ents,
            env: &mut *self.env,
            cx: &mut *self.cx,
            id: owner,
        };
        f(&mut v)
    }

    /// Whether the ticking mob still exists.
    #[inline]
    pub fn exists(&self) -> bool {
        self.ents.mob(self.id).is_some()
    }

    /// The ticking mob's core columns.
    #[allow(
        clippy::expect_used,
        reason = "the ticking mob stays in the store for its whole tick; callers check `exists` first"
    )]
    #[inline]
    pub fn core(&self) -> EntityRef<'_> {
        self.ents
            .store
            .get(self.id)
            .expect("the ticking mob is in the store")
    }

    /// The ticking mob's core columns, mutably.
    #[allow(
        clippy::expect_used,
        reason = "the ticking mob stays in the store for its whole tick; callers check `exists` first"
    )]
    #[inline]
    pub fn core_mut(&mut self) -> EntityMut<'_> {
        self.ents
            .store
            .get_mut(self.id)
            .expect("the ticking mob is in the store")
    }

    #[inline]
    pub fn pos(&self) -> Vec3 {
        self.core().pos()
    }

    #[inline]
    pub fn velocity(&self) -> Vec3 {
        self.core().velocity()
    }

    #[inline]
    pub fn set_velocity(&mut self, v: Vec3) {
        self.core_mut().set_velocity(v);
    }

    #[inline]
    pub fn on_ground(&self) -> bool {
        self.core().flags().contains(EntityFlags::ON_GROUND)
    }

    pub fn aabb(&self) -> Aabb {
        self.core().aabb()
    }

    pub fn block_pos(&self) -> BlockPos {
        let p = self.pos();
        BlockPos::containing(p.x, p.y, p.z)
    }

    /// `getBlockState(pos)` as the ticking entity sees it. Its block changes are queued
    /// ([`WorldAction`]) and applied after its tick, while in Vanilla they are immediate: this
    /// read sees its own queued `setBlock` and `destroyBlock` like Vanilla does. Code that reads
    /// a position it may have changed in the same tick reads through this, not `t.level`.
    pub fn block(&self, pos: BlockPos) -> BlockState {
        for action in self.cx.actions.iter().rev() {
            match *action {
                WorldAction::SetBlock(at, state, _) if at == pos => return state,
                WorldAction::DestroyBlock(at, _) if at == pos => {
                    return self.level.fluid(pos).block_state();
                }
                _ => {}
            }
        }
        self.level.block(pos)
    }

    /// `getEyeY`.
    pub fn eye_y(&self) -> f64 {
        self.pos().y + eye_height(self.mob_ref())
    }

    pub fn game_time(&self) -> i64 {
        self.env.game_time
    }

    /// Position and eye height of another living entity (player or mob).
    pub fn other(&self, id: EntityId) -> Option<Other> {
        let e = self.ents.store.get(id)?;
        let eye = if let Some(m) = self.ents.mob(id) {
            if !m.is_alive() {
                return None;
            }
            eye_height(m)
        } else {
            let p = self.ents.player(id)?;
            if p.survival.is_dead_or_dying() {
                return None;
            }
            // `EntityDimensions.eyeHeight` of the player's pose, scaled with its size.
            let pose = e.pose();
            let base: f32 = match pose {
                hybrid_world::entity::Pose::Crouching => 1.27,
                hybrid_world::entity::Pose::Swimming
                | hybrid_world::entity::Pose::FallFlying
                | hybrid_world::entity::Pose::SpinAttack => 0.4,
                hybrid_world::entity::Pose::Sleeping => 0.2,
                _ => 1.62,
            };
            let unscaled = crate::player_size::dimensions(pose).height;
            let scale = if unscaled > 0.0 {
                e.dims().height / unscaled
            } else {
                1.0
            };
            f64::from(base * scale)
        };
        Some(Other {
            pos: e.pos(),
            eye_y: e.pos().y + eye,
            aabb: e.aabb(),
            height: e.dims().height,
            is_player: self.ents.player(id).is_some(),
        })
    }

    /// The light level dependent value at the mob's eyes (`getLightLevelDependentMagicValue`);
    /// always 1 for blazes, vexes, magma cubes and sulfur cubes, which override it.
    pub fn light_magic_value(&self) -> f32 {
        if matches!(
            self.mob_ref().kind,
            super::Kind::Blaze
                | super::Kind::Vex
                | super::Kind::MagmaCube
                | super::Kind::SulfurCube
        ) {
            return 1.0;
        }
        let p = self.pos();
        let pos = BlockPos::containing(p.x, self.eye_y(), p.z);
        if !self.level.is_loaded(pos) {
            return 0.0;
        }
        light_magic_value(self.level, &self.cx.env, pos)
    }
}
