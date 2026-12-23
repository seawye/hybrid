//! [`EntityMut`]: an entity (players too) on the owner of the current callback, and mob AI.

use std::ffi::c_void;

use hybrid_abi::ai::{GoalAction, GoalMob, GoalSpec};
use hybrid_abi::entities::{AttributeModifier, AttributeValue, DamageSpec, EffectSpec};
use hybrid_abi::{self as abi, Location, Uuid, Vec3};

use crate::ctx::Ctx;
use crate::entry::{Handover, drop_box};
use crate::error::{ErrorCode, Result};
use crate::item::ItemStack;
use crate::key::Key;
use crate::props::{Action, Props};
use crate::raw;
use crate::text::Text;
use crate::value::Value;

/// An entity on the owner of the context. Each call checks the owner: one owned by another
/// owner fails with `WrongOwner`.
#[derive(Clone, Copy, Debug)]
pub struct EntityMut<'c> {
    ctx: &'c Ctx<'c>,
    uuid: Uuid,
}

/// Another entity an entity names, if any. The ABI answers `NOT_FOUND` both when it names none
/// and when it is gone itself: only then `kind` looks it up to tell them apart.
fn named(answer: Result<Uuid>, kind: impl FnOnce() -> Result<Key>) -> Result<Option<Uuid>> {
    match answer {
        Ok(uuid) => Ok((uuid.to_u128() != 0).then_some(uuid)),
        Err(e) if e.code() == ErrorCode::NotFound => kind().map(|_| None),
        Err(e) => Err(e),
    }
}

impl<'c> EntityMut<'c> {
    pub(crate) fn new(ctx: &'c Ctx<'c>, uuid: Uuid) -> Self {
        EntityMut { ctx, uuid }
    }

    /// Its UUID.
    pub fn uuid(&self) -> Uuid {
        self.uuid
    }

    pub(crate) fn ctx(&self) -> &'c Ctx<'c> {
        self.ctx
    }

    /// Where it is.
    pub fn location(&self) -> Result<Location> {
        raw::entities::location(self.ctx, self.uuid)
    }

    /// Its type.
    pub fn kind(&self) -> Result<Key> {
        raw::entities::kind(self.ctx, self.uuid).map(Key::from_raw)
    }

    /// Teleports it (within its owner's worlds; across them with
    /// [`Player::move_to`](crate::Player::move_to)).
    pub fn teleport(&self, to: &Location) -> Result<()> {
        raw::entities::teleport(self.ctx, self.uuid, to)
    }

    /// Sets its velocity in blocks per tick.
    pub fn set_velocity(&self, velocity: Vec3) -> Result<()> {
        raw::entities::set_velocity(self.ctx, self.uuid, velocity)
    }

    /// Removes it (not players).
    pub fn remove(&self) -> Result<()> {
        raw::entities::remove(self.ctx, self.uuid)
    }

    /// A property ([`abi::entities::prop`]).
    pub fn get(&self, prop: u32) -> Result<Value> {
        raw::entities::get(self.ctx, self.uuid, prop).map(|v| Value::from_raw(&v))
    }

    /// Sets a property ([`abi::entities::prop`]).
    pub fn set(&self, prop: u32, value: &Value) -> Result<()> {
        raw::entities::set(self.ctx, self.uuid, prop, &value.to_raw())
    }

    /// Its custom name as JSON text; [`ErrorCode::NotFound`] without one.
    pub fn name(&self) -> Result<String> {
        raw::entities::name(self.ctx, self.uuid)
    }

    /// Sets its custom name.
    pub fn set_name(&self, name: &Text) -> Result<()> {
        raw::entities::set_name(self.ctx, self.uuid, name)
    }

    /// Its passengers.
    pub fn passengers(&self) -> Result<Vec<Uuid>> {
        raw::values(|out| raw::entities::passengers(self.ctx, self.uuid, out))
    }

    /// What it rides; `None` when it rides nothing, [`ErrorCode::NotFound`] when the entity is
    /// gone.
    pub fn vehicle(&self) -> Result<Option<Uuid>> {
        named(raw::entities::vehicle(self.ctx, self.uuid), || self.kind())
    }

    /// Lets it ride `vehicle`.
    pub fn mount(&self, vehicle: Uuid) -> Result<()> {
        raw::entities::mount(self.ctx, self.uuid, vehicle)
    }

    /// Lets it get off.
    pub fn dismount(&self) -> Result<()> {
        raw::entities::dismount(self.ctx, self.uuid)
    }

    /// An attribute's base and current value.
    pub fn attribute(&self, attribute: Key) -> Result<AttributeValue> {
        raw::entities::attribute(self.ctx, self.uuid, attribute.raw())
    }

    /// Sets an attribute's base value.
    pub fn set_attribute_base(&self, attribute: Key, base: f64) -> Result<()> {
        raw::entities::set_attribute_base(self.ctx, self.uuid, attribute.raw(), base)
    }

    /// Adds a modifier to an attribute (`operation` from [`abi::entities::attribute_op`]).
    pub fn add_modifier(
        &self,
        attribute: Key,
        id: &str,
        amount: f64,
        operation: u32,
    ) -> Result<()> {
        let modifier = AttributeModifier {
            id: abi::Str::new(id),
            amount,
            operation,
        };
        raw::entities::add_modifier(self.ctx, self.uuid, attribute.raw(), &modifier)
    }

    /// Removes a modifier of an attribute.
    pub fn remove_modifier(&self, attribute: Key, id: &str) -> Result<()> {
        raw::entities::remove_modifier(self.ctx, self.uuid, attribute.raw(), id)
    }

    /// Adds an effect (`flags` from [`abi::entities::effect_flag`]).
    pub fn add_effect(
        &self,
        effect: Key,
        duration_ticks: i32,
        amplifier: i32,
        flags: u32,
    ) -> Result<()> {
        let spec = EffectSpec {
            size: hybrid_abi::size_of::<EffectSpec>(),
            effect: effect.raw(),
            duration_ticks,
            amplifier,
            flags,
        };
        raw::entities::add_effect(self.ctx, self.uuid, &spec)
    }

    /// Removes an effect.
    pub fn remove_effect(&self, effect: Key) -> Result<()> {
        raw::entities::remove_effect(self.ctx, self.uuid, effect.raw())
    }

    /// Its data as SNBT, for export.
    pub fn nbt(&self) -> Result<String> {
        raw::entities::nbt(self.ctx, self.uuid)
    }

    /// Merges SNBT into its data.
    pub fn merge_nbt(&self, snbt: &str) -> Result<()> {
        raw::entities::merge_nbt(self.ctx, self.uuid, snbt)
    }

    /// A value of its persistent data (`namespace:key`): its type and bytes; `None` without
    /// one, also when the entity is gone. Typed: [`DataHolder::get_data`](crate::DataHolder::get_data).
    pub fn data(&self, key: &str) -> Result<Option<(u32, Vec<u8>)>> {
        crate::data_holder::found(|out| raw::entities::data(self.ctx, self.uuid, key, out))
    }

    /// An `int` of its persistent data.
    pub fn data_int(&self, key: &str) -> Result<Option<i32>> {
        Ok(self.data(key)?.and_then(|(kind, bytes)| {
            (kind == abi::data_type::INT).then(|| bytes.try_into().ok().map(i32::from_le_bytes))?
        }))
    }

    /// Sets a value of its persistent data (`kind` from [`abi::data_type`], the bytes as it
    /// says: little-endian numbers, UTF-8 strings). Typed:
    /// [`DataHolder::put_data`](crate::DataHolder::put_data).
    pub fn set_data(&self, key: &str, kind: u32, bytes: &[u8]) -> Result<()> {
        let value = abi::DataValue {
            kind,
            bytes: abi::Bytes::new(bytes),
        };
        raw::entities::set_data(self.ctx, self.uuid, key, &value)
    }

    /// Sets an `int` of its persistent data.
    pub fn set_data_int(&self, key: &str, value: i32) -> Result<()> {
        self.set_data(key, abi::data_type::INT, &value.to_le_bytes())
    }

    /// Removes a value of its persistent data.
    pub fn remove_data(&self, key: &str) -> Result<()> {
        raw::entities::remove_data(self.ctx, self.uuid, key)
    }

    /// The stack in an equipment or inventory slot (`mainhand`, `armor.head`,
    /// `container.5`, as in `/item`).
    pub fn slot(&self, slot: &str) -> Result<ItemStack> {
        raw::inventories::slot(self.ctx, self.uuid, slot).map(ItemStack::from_handle)
    }

    /// Puts a copy of a stack into a slot.
    pub fn set_slot(&self, slot: &str, stack: &ItemStack) -> Result<()> {
        raw::inventories::set_slot(self.ctx, self.uuid, slot, stack.handle())
    }

    /// A mob's attack target; `None` without one, [`ErrorCode::NotFound`] when the mob is gone.
    pub fn target(&self) -> Result<Option<Uuid>> {
        named(raw::ai::target(self.ctx, self.uuid), || self.kind())
    }

    /// Sets a mob's attack target ([`Uuid::NIL`] for none).
    pub fn set_target(&self, target: Uuid) -> Result<()> {
        raw::ai::set_target(self.ctx, self.uuid, target)
    }

    /// Lets a mob find a path to a position.
    pub fn navigate(&self, to: Vec3, speed: f64) -> Result<()> {
        raw::ai::navigate(self.ctx, self.uuid, to, speed)
    }

    /// Moves a mob straight towards a position.
    pub fn move_to(&self, to: Vec3, speed: f64) -> Result<()> {
        raw::ai::move_to(self.ctx, self.uuid, to, speed)
    }

    /// Lets a mob attack an entity now; whether it hit.
    pub fn attack(&self, target: Uuid) -> Result<bool> {
        raw::ai::attack(self.ctx, self.uuid, target)
    }

    /// Adds a goal to a mob; its id.
    pub fn add_goal(&self, goal: Goal) -> Result<u64> {
        goal.add(self.ctx, self.uuid)
    }

    /// Removes a goal.
    pub fn remove_goal(&self, goal: u64) -> Result<()> {
        raw::ai::remove_goal(self.ctx, self.uuid, goal)
    }

    /// Its boss bar (a wither's, the ender dragon's of its fight).
    pub fn boss_bar(&self) -> crate::bossbar::EntityBar<'c> {
        crate::bossbar::EntityBar::new(self.ctx, self.uuid)
    }

    /// Removes a mob's goals (`which` from [`abi::ai::goal_clear`]).
    pub fn clear_goals(&self, which: u32) -> Result<()> {
        raw::ai::clear_goals(self.ctx, self.uuid, which)
    }

    /// Does an action ([`Action`]); what it writes, as its documentation says.
    pub fn act(&self, action: &Action) -> Result<Value> {
        raw::entities::act(self.ctx, self.uuid, &action.to_raw()).map(|v| Value::from_raw(&v))
    }

    /// Does an action that writes a text (those marked "for `act_text`").
    pub fn act_text(&self, action: &Action) -> Result<String> {
        raw::entities::act_text(self.ctx, self.uuid, &action.to_raw())
    }

    /// Hurts it as any damage does (armour, effects, invulnerability, the hurt events;
    /// Bukkit's `Damageable.damage`); whether it was hurt.
    pub fn damage(&self, amount: f32, source: &Damage) -> Result<bool> {
        raw::entities::damage(self.ctx, self.uuid, amount, &source.0)
    }
}

impl Props for EntityMut<'_> {
    fn prop(&self, prop: u32) -> Result<Value> {
        self.get(prop)
    }

    fn set_prop(&self, prop: u32, value: &Value) -> Result<()> {
        self.set(prop, value)
    }
}

/// Where damage comes from ([`EntityMut::damage`]): its type, the responsible and the direct
/// entity and the position.
#[derive(Clone, Copy, Debug)]
pub struct Damage(DamageSpec);

impl Damage {
    /// Damage of a type (`minecraft:damage_type`, e.g. `Key::of("magic")?`).
    pub fn of(kind: Key) -> Damage {
        Damage(DamageSpec {
            size: hybrid_abi::size_of::<DamageSpec>(),
            kind: kind.raw(),
            causing: Uuid::NIL,
            direct: Uuid::NIL,
            has_pos: 0,
            pos: Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
        })
    }

    /// `minecraft:generic` damage.
    pub fn generic() -> Damage {
        Damage::of(Key::NONE)
    }

    /// The responsible entity (`causingEntity`).
    #[must_use]
    pub fn by(mut self, causing: Uuid) -> Damage {
        self.0.causing = causing;
        self
    }

    /// The entity that hit (`directEntity`), e.g. a projectile.
    #[must_use]
    pub fn direct(mut self, direct: Uuid) -> Damage {
        self.0.direct = direct;
        self
    }

    /// Where it came from (`sourcePosition`); else the direct entity's position.
    #[must_use]
    pub fn from_pos(mut self, pos: Vec3) -> Damage {
        self.0.has_pos = 1;
        self.0.pos = pos;
        self
    }
}

type CanUse = dyn Fn(&GoalMob) -> bool + Send + Sync;
type Tick = dyn Fn(&GoalMob, &mut GoalAction) + Send + Sync;

struct GoalFns {
    can_use: Box<CanUse>,
    tick: Box<Tick>,
}

/// A mob goal: when it may run and what it does each tick (the mob's state in, actions out).
/// It runs on the mob's owner, without the plugin's state.
pub struct Goal {
    priority: i32,
    flags: u32,
    target: bool,
    fns: GoalFns,
}

impl std::fmt::Debug for Goal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Goal")
            .field("priority", &self.priority)
            .field("flags", &self.flags)
            .finish_non_exhaustive()
    }
}

impl Goal {
    /// A goal with a priority (lower runs first) and the controls it takes
    /// ([`abi::ai::goal_flag`]).
    pub fn new(
        priority: i32,
        flags: u32,
        can_use: impl Fn(&GoalMob) -> bool + Send + Sync + 'static,
        tick: impl Fn(&GoalMob, &mut GoalAction) + Send + Sync + 'static,
    ) -> Goal {
        Goal {
            priority,
            flags,
            target: false,
            fns: GoalFns {
                can_use: Box::new(can_use),
                tick: Box::new(tick),
            },
        }
    }

    /// Makes it a target goal.
    #[must_use]
    pub fn targeting(mut self) -> Goal {
        self.target = true;
        self
    }

    fn add(self, ctx: &Ctx<'_>, mob: Uuid) -> Result<u64> {
        unsafe extern "C" fn can_use(user: *mut c_void, mob: *const GoalMob) -> abi::Bool {
            // SAFETY: `user` is this goal's functions; the record is valid for the call.
            let (fns, mob) = unsafe { (&*user.cast::<GoalFns>(), mob.as_ref()) };
            let ok = mob.is_some_and(|mob| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (fns.can_use)(mob)))
                    .unwrap_or(false)
            });
            abi::Bool::from(ok)
        }
        unsafe extern "C" fn tick(user: *mut c_void, mob: *const GoalMob, action: *mut GoalAction) {
            // SAFETY: `user` is this goal's functions; the records are valid for the call.
            let (fns, mob, action) =
                unsafe { (&*user.cast::<GoalFns>(), mob.as_ref(), action.as_mut()) };
            if let (Some(mob), Some(action)) = (mob, action) {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    (fns.tick)(mob, action);
                }));
            }
        }
        let user = Handover::new(self.fns);
        let spec = GoalSpec {
            size: hybrid_abi::size_of::<GoalSpec>(),
            priority: self.priority,
            flags: self.flags,
            target: abi::Bool::from(self.target),
            can_use,
            can_continue: None,
            start: None,
            stop: None,
            tick,
            drop: Some(drop_box::<GoalFns>),
            user: user.user(),
        };
        user.settle(raw::ai::add_goal(ctx, mob, &spec))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    /// `vehicle` and `target` of an entity that rides or targets nothing are `None`; of one
    /// that is gone they stay an error, and only a `NOT_FOUND` looks it up.
    #[test]
    fn naming_no_entity_is_none_and_a_gone_entity_an_error() {
        let refuse = |code| Error::new(code, "refused");
        let here = || Ok(Key::from_raw(1));
        let unasked = || -> Result<Key> { panic!("asked without need") };
        let other = Uuid::from_u128(7);
        let found = named(Ok(other), unasked).unwrap();
        assert_eq!(found.map(Uuid::to_u128), Some(7));
        assert!(named(Ok(Uuid::NIL), unasked).unwrap().is_none());
        let none = Err(refuse(ErrorCode::NotFound));
        assert!(named(none, here).unwrap().is_none());
        let gone = named(Err(refuse(ErrorCode::NotFound)), || {
            Err(refuse(ErrorCode::NotFound))
        });
        assert_eq!(gone.unwrap_err().code(), ErrorCode::NotFound);
        let wrong = named(Err(refuse(ErrorCode::WrongOwner)), unasked);
        assert_eq!(wrong.unwrap_err().code(), ErrorCode::WrongOwner);
    }
}
