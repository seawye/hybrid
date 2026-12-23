//! Read your own writes: what the queued writes of a world changed, per subject and aspect, for
//! the reads of the same world until the writes apply.
//!
//! [`seen!`] tells what a queued `[write]` call changes; the read functions of the same
//! aspects answer from it first ([`entity_prop`] and the others, called by the generated read
//! functions). An aspect no write changed reads the world.

use std::collections::HashMap;

use hybrid_abi::{self as abi, BlockPos, Location, Uuid, Vec3, WorldHandle, inventories::Holder};

use super::keep::{CallArgs, Keep, KeptData, KeptStack, KeptValue};

use super::WriteBehind;
use crate::api::{self, Error, Result, Subject};
use crate::context::CallCtx;

/// A holder of item slots as a key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HolderKey {
    kind: u32,
    entity: u128,
    pos: (i32, i32, i32),
    container: u64,
}

impl HolderKey {
    /// The holder in the world `world`.
    fn holder(&self, world: WorldHandle) -> Holder {
        Holder {
            size: abi::size_of::<Holder>(),
            kind: self.kind,
            entity: Uuid::from_u128(self.entity),
            pos: BlockPos {
                x: self.pos.0,
                y: self.pos.1,
                z: self.pos.2,
            },
            world,
            container: self.container,
        }
    }
}

impl From<&Holder> for HolderKey {
    fn from(h: &Holder) -> HolderKey {
        HolderKey {
            kind: h.kind,
            entity: h.entity.to_u128(),
            pos: (h.pos.x, h.pos.y, h.pos.z),
            container: h.container,
        }
    }
}

/// A part of a subject one write changes and reads read.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Aspect {
    /// An entity property ([`abi::entities::prop`]).
    Prop(u128, u32),
    /// Where an entity is (`teleport`), or that it is gone (`remove`).
    Location(u128),
    /// An entity's velocity.
    Velocity(u128),
    /// A persistent data entry of an entity.
    Data(u128, String),
    /// A block's state.
    Block(i32, i32, i32),
    /// A persistent data entry of a block entity.
    BlockData((i32, i32, i32), String),
    /// A named inventory slot of an entity.
    Slot(u128, String),
    /// A numbered slot of a holder.
    HolderSlot(HolderKey, u32),
}

impl Aspect {
    /// The aspect of a block.
    pub fn block(pos: BlockPos) -> Aspect {
        Aspect::Block(pos.x, pos.y, pos.z)
    }
}

/// What reads of an aspect see until the queued writes apply.
#[derive(Debug)]
pub enum Seen {
    /// A property value.
    Value(KeptValue),
    /// A location.
    Location(Location),
    /// The entity is removed.
    Removed,
    /// A vector.
    Vec3(Vec3),
    /// A data entry; `None` when removed.
    Data(Option<KeptData>),
    /// A block state.
    Block(abi::BlockState),
    /// An item stack.
    Stack(KeptStack),
    /// A slot's item, count and stack (`slot_contents`).
    Content(u32, i32, KeptStack),
}

/// The overlay of one world's queued writes: what each aspect reads, and the order number of
/// the write that changed it last.
#[derive(Default)]
pub(super) struct Overlay(HashMap<Aspect, (Seen, u64)>);

impl Overlay {
    pub(super) fn set(&mut self, aspect: Aspect, seen: Seen, seq: u64) {
        self.0.insert(aspect, (seen, seq));
    }

    pub(super) fn get(&self, aspect: &Aspect) -> Option<&Seen> {
        self.0.get(aspect).map(|(seen, _)| seen)
    }

    /// Keeps what the writes from order number `first` on changed: the earlier ones applied.
    pub(super) fn retain_from(&mut self, first: u64) {
        self.0.retain(|_, (_, seq)| *seq >= first);
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }
}

/// What a queued write changes, for the overlay: `(aspect, seen)` pairs from its arguments.
pub fn seen_of_set(entity: Uuid, prop: u32, value: &abi::Value) -> Vec<(Aspect, Seen)> {
    use abi::{entities::prop as key, game_mode, value_tag};
    let mut canonical = *value;
    // The Java bridge passes every number as FLOAT, but a normal read (and the
    // no-op check made before queuing) uses INT for modes and BOOL for flight.
    if matches!(
        prop,
        key::PLAYER_GAME_MODE | key::PLAYER_MAY_FLY | key::PLAYER_FLYING
    ) {
        let number = match value.tag {
            value_tag::INT | value_tag::BOOL => u32::try_from(value.i).ok(),
            value_tag::FLOAT => (0..=3).find(|&v| f64::from(v) == value.f),
            _ => None,
        };
        let Some(number) = number else {
            return Vec::new();
        };
        canonical.tag = if prop == key::PLAYER_GAME_MODE {
            value_tag::INT
        } else {
            value_tag::BOOL
        };
        canonical.i = i64::from(number);
        canonical.f = f64::from(number);
    }
    let Some(kept) = KeptValue::plain(&canonical) else {
        return Vec::new();
    };
    let aspect = |key| Aspect::Prop(entity.to_u128(), key);
    let mut seen = vec![(aspect(prop), Seen::Value(kept))];
    if !matches!(prop, key::PLAYER_GAME_MODE | key::PLAYER_MAY_FLY) {
        return seen;
    }
    let number = u32::try_from(canonical.i).ok();
    // Reads must see the same derived flight flags as GameType.updatePlayerAbilities
    // and CraftPlayer.setAllowFlight, even before the owner gets the player back.
    let mut flag = |key, on| {
        let mut v = *value;
        v.tag = value_tag::BOOL;
        v.i = i64::from(on);
        v.f = f64::from(u8::from(on));
        if let Some(kept) = KeptValue::plain(&v) {
            seen.push((aspect(key), Seen::Value(kept)));
        }
    };
    match (prop, number) {
        (key::PLAYER_MAY_FLY, Some(0)) => flag(key::PLAYER_FLYING, false),
        (key::PLAYER_GAME_MODE, Some(game_mode::CREATIVE)) => {
            // Creative only clears flying near the ground; only the owner knows that.
            flag(key::PLAYER_MAY_FLY, true);
        }
        (
            key::PLAYER_GAME_MODE,
            Some(game_mode::SURVIVAL | game_mode::ADVENTURE | game_mode::SPECTATOR),
        ) => {
            let spectator = number == Some(game_mode::SPECTATOR);
            flag(key::PLAYER_MAY_FLY, spectator);
            flag(key::PLAYER_FLYING, spectator);
        }
        _ => {}
    }
    seen
}

/// Tells what the `[write]` call `$f` of trait `$w` with arguments `($p…)` changes, for reads
/// of the same world until it applies (a `Result<Vec<(Aspect, Seen)>>`).
macro_rules! seen {
    ($args:ident, EntitiesWrite set ($entity:ident, $prop:ident, $value:ident)) => {
        Ok::<_, $crate::api::Error>($crate::api::write_behind::overlay::seen_of_set(
            $entity, $prop, $value,
        ))
    };
    ($args:ident, EntitiesWrite teleport ($entity:ident, $to:ident)) => {
        Ok::<_, $crate::api::Error>(vec![(
            $crate::api::write_behind::Aspect::Location($entity.to_u128()),
            $crate::api::write_behind::Seen::Location(*$to),
        )])
    };
    ($args:ident, EntitiesWrite teleport_with ($entity:ident, $to:ident, $flags:ident)) => {
        Ok::<_, $crate::api::Error>(vec![(
            $crate::api::write_behind::Aspect::Location($entity.to_u128()),
            $crate::api::write_behind::Seen::Location(*$to),
        )])
    };
    ($args:ident, EntitiesWrite set_velocity ($entity:ident, $v:ident)) => {
        Ok::<_, $crate::api::Error>(vec![(
            $crate::api::write_behind::Aspect::Velocity($entity.to_u128()),
            $crate::api::write_behind::Seen::Vec3($v),
        )])
    };
    ($args:ident, EntitiesWrite remove ($entity:ident)) => {
        Ok::<_, $crate::api::Error>(vec![(
            $crate::api::write_behind::Aspect::Location($entity.to_u128()),
            $crate::api::write_behind::Seen::Removed,
        )])
    };
    ($args:ident, EntitiesWrite set_data ($entity:ident, $key:ident, $value:ident)) => {
        $crate::api::write_behind::keep::Keep::keep($value, &$args).map(|v| {
            vec![(
                $crate::api::write_behind::Aspect::Data($entity.to_u128(), $key.to_owned()),
                $crate::api::write_behind::Seen::Data(Some(v)),
            )]
        })
    };
    ($args:ident, EntitiesWrite remove_data ($entity:ident, $key:ident)) => {
        Ok::<_, $crate::api::Error>(vec![(
            $crate::api::write_behind::Aspect::Data($entity.to_u128(), $key.to_owned()),
            $crate::api::write_behind::Seen::Data(None),
        )])
    };
    ($args:ident, BlocksWrite set_data ($world:ident, $pos:ident, $key:ident, $value:ident)) => {
        $crate::api::write_behind::keep::Keep::keep($value, &$args).map(|v| {
            vec![(
                $crate::api::write_behind::Aspect::BlockData(
                    ($pos.x, $pos.y, $pos.z),
                    $key.to_owned(),
                ),
                $crate::api::write_behind::Seen::Data(Some(v)),
            )]
        })
    };
    ($args:ident, BlocksWrite remove_data ($world:ident, $pos:ident, $key:ident)) => {
        Ok::<_, $crate::api::Error>(vec![(
            $crate::api::write_behind::Aspect::BlockData(($pos.x, $pos.y, $pos.z), $key.to_owned()),
            $crate::api::write_behind::Seen::Data(None),
        )])
    };
    ($args:ident, InventoriesWrite set_slot ($holder:ident, $slot:ident, $stack:ident)) => {
        $args.stack($stack).map(|s| {
            vec![(
                $crate::api::write_behind::Aspect::Slot($holder.to_u128(), $slot.to_owned()),
                $crate::api::write_behind::Seen::Stack(s),
            )]
        })
    };
    ($args:ident, InventoriesWrite set_slots ($holder:ident, $first:ident, $stacks:ident)) => {
        $crate::api::write_behind::overlay::seen_of_slots(&$args, $holder, $first, $stacks)
    };
    ($args:ident, InventoriesWrite set_slot_contents ($holder:ident, $first:ident, $contents:ident)) => {
        $crate::api::write_behind::overlay::seen_of_contents(&$args, $holder, $first, $contents)
    };
    ($args:ident, $w:ident $f:ident $p:tt) => {
        Ok::<
            Vec<(
                $crate::api::write_behind::Aspect,
                $crate::api::write_behind::Seen,
            )>,
            $crate::api::Error,
        >(Vec::new())
    };
}

pub(crate) use seen;

/// What `set_slots` changes.
pub fn seen_of_slots(
    args: &CallArgs,
    holder: &Holder,
    first: u32,
    stacks: &[abi::ItemStack],
) -> Result<Vec<(Aspect, Seen)>> {
    let key = HolderKey::from(holder);
    (first..)
        .zip(stacks)
        .map(|(i, s)| {
            Ok((
                Aspect::HolderSlot(key.clone(), i),
                Seen::Stack(args.stack(*s)?),
            ))
        })
        .collect()
}

/// What `set_slot_contents` changes.
pub fn seen_of_contents(
    args: &CallArgs,
    holder: &Holder,
    first: u32,
    contents: &[abi::inventories::SlotContent],
) -> Result<Vec<(Aspect, Seen)>> {
    let key = HolderKey::from(holder);
    (first..)
        .zip(contents)
        .map(|(i, c)| {
            Ok((
                Aspect::HolderSlot(key.clone(), i),
                Seen::Content(c.item, c.count, args.stack(c.stack)?),
            ))
        })
        .collect()
}

/// Runs `f` with the queued writes of the context's world when writes wait there and the world
/// owns `subject`; `None` otherwise (no lookup while nothing waits).
fn with_overlay<R>(
    ctx: &CallCtx<'_, '_>,
    subject: Subject,
    f: impl FnOnce(&WriteBehind) -> Option<Result<R>>,
) -> Option<Result<R>> {
    let world = ctx.world.as_deref()?;
    let behind = world.write_behind().filter(|b| b.is_pending())?;
    world.owns(&subject).then(|| f(behind)).flatten()
}

/// [`with_overlay`] for the context `raw` names; `None` for no running callback's.
fn with_overlay_of<R>(
    raw: abi::Ctx,
    subject: Subject,
    f: impl FnOnce(&WriteBehind) -> Option<Result<R>>,
) -> Option<Result<R>> {
    let mut found = None;
    let _ = api::with_context(raw, |ctx| {
        found = with_overlay(ctx, subject, f);
        Ok(())
    });
    found
}

/// The answer of a read of one aspect from the queued writes.
fn answer<R>(
    ctx: &CallCtx<'_, '_>,
    subject: Subject,
    aspect: impl FnOnce() -> Aspect,
    answer: impl FnOnce(&Seen) -> Result<R>,
) -> Option<Result<R>> {
    with_overlay(ctx, subject, |behind| behind.seen(&aspect(), answer))
}

/// `entities.get`: a queued property write first.
pub(crate) fn entity_prop(
    ctx: &CallCtx<'_, '_>,
    entity: Uuid,
    prop: u32,
) -> Option<Result<abi::Value>> {
    let aspect = || Aspect::Prop(entity.to_u128(), prop);
    answer(ctx, Subject::Entity(entity), aspect, |seen| match seen {
        Seen::Value(v) => Ok(abi::Value::lend(v)),
        _ => Err(Error::unsupported()),
    })
}

/// `entities.location`: a queued teleport or removal first.
pub(crate) fn entity_location(ctx: &CallCtx<'_, '_>, entity: Uuid) -> Option<Result<Location>> {
    let aspect = || Aspect::Location(entity.to_u128());
    answer(ctx, Subject::Entity(entity), aspect, |seen| match seen {
        Seen::Location(l) => Ok(*l),
        _ => Err(Error::not_found("the entity was removed")),
    })
}

/// `entities.velocity`: a queued velocity first.
pub(crate) fn entity_velocity(ctx: &CallCtx<'_, '_>, entity: Uuid) -> Option<Result<Vec3>> {
    let aspect = || Aspect::Velocity(entity.to_u128());
    answer(ctx, Subject::Entity(entity), aspect, |seen| match seen {
        Seen::Vec3(v) => Ok(*v),
        _ => Err(Error::unsupported()),
    })
}

/// `entities.data` and `blocks.data`: a queued data write first (nothing for a removed entry).
pub(crate) fn data(
    raw: abi::Ctx,
    subject: Subject,
    aspect: &Aspect,
    out: &mut dyn FnMut(&abi::DataValue),
) -> Option<Result<()>> {
    let answer = |seen: &Seen| match seen {
        Seen::Data(Some(v)) => {
            out(&abi::DataValue::lend(v));
            Ok(())
        }
        Seen::Data(None) => Ok(()),
        _ => Err(Error::unsupported()),
    };
    with_overlay_of(raw, subject, |behind| behind.seen(aspect, answer))
}

/// `blocks.get`: a queued block write first.
pub(crate) fn block(
    ctx: &CallCtx<'_, '_>,
    world: WorldHandle,
    pos: BlockPos,
) -> Option<Result<abi::BlockState>> {
    answer(
        ctx,
        Subject::Block(world, pos),
        || Aspect::block(pos),
        |seen| match seen {
            Seen::Block(state) => Ok(*state),
            _ => Err(Error::unsupported()),
        },
    )
}

/// `inventories.slot`: a queued slot write first.
pub(crate) fn slot(
    ctx: &CallCtx<'_, '_>,
    holder: Uuid,
    name: &str,
) -> Option<Result<abi::ItemStack>> {
    let aspect = || Aspect::Slot(holder.to_u128(), name.to_owned());
    answer(ctx, Subject::Entity(holder), aspect, |seen| match seen {
        Seen::Stack(s) => s.copy_for_reader(),
        _ => Err(Error::unsupported()),
    })
}

/// `inventories.slots` after the world answered: the slots queued writes changed are replaced
/// in `out`, and the handles the world put there released.
pub(crate) fn patch_slots(
    raw: abi::Ctx,
    holder: &Holder,
    first: u32,
    out: &mut [abi::ItemStack],
) -> Result<()> {
    let key = HolderKey::from(holder);
    with_overlay_of(raw, Subject::from(holder), |behind| {
        for (i, slot) in (first..).zip(out.iter_mut()) {
            let aspect = Aspect::HolderSlot(key.clone(), i);
            let patched = behind.seen(&aspect, |seen| match seen {
                Seen::Stack(s) | Seen::Content(_, _, s) => s.replace_reader(slot),
                _ => Err(Error::unsupported()),
            });
            if let Some(Err(e)) = patched {
                return Some(Err(e));
            }
        }
        Some(Ok(()))
    })
    .unwrap_or(Ok(()))
}

/// `inventories.slot_contents` after the world answered, as [`patch_slots`].
pub(crate) fn patch_contents(
    raw: abi::Ctx,
    holder: &Holder,
    first: u32,
    out: &mut [abi::inventories::SlotContent],
) -> Result<()> {
    let key = HolderKey::from(holder);
    with_overlay_of(raw, Subject::from(holder), |behind| {
        for (i, slot) in (first..).zip(out.iter_mut()) {
            let aspect = Aspect::HolderSlot(key.clone(), i);
            let patched = behind.seen(&aspect, |seen| match seen {
                Seen::Content(item, count, s) => {
                    s.replace_reader(&mut slot.stack)?;
                    slot.item = *item;
                    slot.count = *count;
                    Ok(())
                }
                Seen::Stack(s) => s.replace_reader(&mut slot.stack),
                _ => Err(Error::unsupported()),
            });
            if let Some(Err(e)) = patched {
                return Some(Err(e));
            }
        }
        Some(Ok(()))
    })
    .unwrap_or(Ok(()))
}

/// `inventories.player_stamps` after the world answered: 0 for the slots queued writes changed.
pub(crate) fn patch_stamps(raw: abi::Ctx, player: Uuid, out: &mut [u64]) -> Result<()> {
    use std::fmt::Write as _;
    with_overlay_of(raw, Subject::Entity(player), |behind| {
        let holder = HolderKey {
            kind: abi::inventories::holder::ENTITY,
            entity: player.to_u128(),
            pos: (0, 0, 0),
            container: 0,
        };
        let mut named = Aspect::Slot(holder.entity, String::new());
        for (i, stamp) in (0u32..).zip(out.iter_mut()) {
            if let Aspect::Slot(_, name) = &mut named {
                name.clear();
                let _ = match i {
                    0..36 => write!(name, "container.{i}"),
                    36 => name.write_str("armor.feet"),
                    37 => name.write_str("armor.legs"),
                    38 => name.write_str("armor.chest"),
                    39 => name.write_str("armor.head"),
                    40 => name.write_str("weapon.offhand"),
                    41 => name.write_str("player.cursor"),
                    42..46 => write!(name, "player.crafting.{}", i - 42),
                    _ => write!(name, "enderchest.{}", i - 46),
                };
            }
            let numbered = i <= 40 && behind.changed(&Aspect::HolderSlot(holder.clone(), i));
            if numbered || behind.changed(&named) {
                *stamp = 0;
            }
        }
        Some(Ok(()))
    })
    .unwrap_or(Ok(()))
}

/// The stamp of what `aspect` is now in `world`: a hash of the value its read answers; `None`
/// when the world cannot tell (and for persistent data entries).
pub(crate) fn aspect_stamp(world: &dyn api::World, aspect: &Aspect) -> Option<u64> {
    use api::{BlocksRead, EntitiesRead, WorldRead};
    let read: &dyn WorldRead = world;
    match aspect {
        Aspect::Prop(entity, prop) => EntitiesRead::get(read, Uuid::from_u128(*entity), *prop)
            .ok()
            .and_then(|v| value_stamp(&v)),
        Aspect::Location(entity) => EntitiesRead::location(read, Uuid::from_u128(*entity))
            .ok()
            .map(|l| location_stamp(&l)),
        Aspect::Velocity(entity) => EntitiesRead::velocity(read, Uuid::from_u128(*entity))
            .ok()
            .map(|v| vec3_stamp(&v)),
        Aspect::Block(x, y, z) => {
            let pos = BlockPos {
                x: *x,
                y: *y,
                z: *z,
            };
            BlocksRead::get(read, world.handle(), pos)
                .ok()
                .map(u64::from)
        }
        Aspect::Slot(entity, name) => {
            world.stamp(&super::Take::Slot(Uuid::from_u128(*entity), name.clone()))
        }
        Aspect::HolderSlot(key, slot) => {
            world.stamp(&super::Take::Slots(key.holder(world.handle()), *slot, 1))
        }
        Aspect::Data(..) | Aspect::BlockData(..) => None,
    }
}

/// The stamp [`aspect_stamp`] gives an aspect whose value is `seen`; `None` when `world` cannot
/// tell.
pub(crate) fn seen_stamp(world: &dyn api::World, seen: &Seen) -> Option<u64> {
    match seen {
        Seen::Value(kept) => value_stamp(&abi::Value::lend(kept)),
        Seen::Location(location) => Some(location_stamp(location)),
        Seen::Vec3(v) => Some(vec3_stamp(v)),
        Seen::Block(state) => Some(u64::from(*state)),
        Seen::Stack(stack) => world.stack_stamp(stack.handle()),
        Seen::Removed | Seen::Data(_) | Seen::Content(..) => None,
    }
}

fn hash(value: impl std::hash::Hash) -> u64 {
    use std::hash::BuildHasher;
    rustc_hash::FxBuildHasher.hash_one(value)
}

/// A property value by its kind; texts have none (they read back in the world's form).
fn value_stamp(value: &abi::Value) -> Option<u64> {
    use abi::value_tag;
    let v = value.v;
    match value.tag {
        value_tag::NONE => Some(hash((value.tag, 0u64))),
        value_tag::BOOL | value_tag::INT => Some(hash((value.tag, value.i))),
        value_tag::FLOAT => Some(hash((value.tag, value.f.to_bits()))),
        value_tag::VEC3 => Some(hash((
            value.tag,
            v.x.to_bits(),
            v.y.to_bits(),
            v.z.to_bits(),
        ))),
        value_tag::UUID => Some(hash((value.tag, value.uuid.to_u128()))),
        value_tag::KEY => Some(hash((value.tag, value.key))),
        _ => None,
    }
}

fn location_stamp(l: &Location) -> u64 {
    hash((
        l.world.index,
        l.pos.x.to_bits(),
        l.pos.y.to_bits(),
        l.pos.z.to_bits(),
        l.yaw.to_bits(),
        l.pitch.to_bits(),
    ))
}

fn vec3_stamp(v: &Vec3) -> u64 {
    hash((v.x.to_bits(), v.y.to_bits(), v.z.to_bits()))
}
