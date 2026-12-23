//! The entity properties and actions of entities 1.12: the states of single mob kinds that
//! Bukkit and Paper read and set (foxes, pandas, cats, wolves, polar bears, llama caravans,
//! witches, evokers, raiders, piglins, bees, dolphins, turtles, bats, sniffers, frogs,
//! creepers, guardians, withers, horses, copper golems, creakings, armadillos, schooling fish,
//! ender dragons and vexes). Each reads or writes the game's own state of the mob; synced
//! states go to the viewers again. The states of tridents, bolts and rockets are in
//! [`super::object_state_props`].

use hybrid_abi::entities::{ActionSpec, entity_action as action, prop};
use hybrid_abi::status;
use hybrid_abi::{Value, value_tag};
use hybrid_game::entities::Entities;
use hybrid_game::mob::{self, GolemState, Kind, MobData};
use hybrid_world::entity::EntityId;

use super::entity_gaps::{block, block_of, boolean, flag, int, uuid, uuid_of, value, whole};
use super::player_props::any_entity;
use super::{PluginWorld, ReadWorld};

type Result<T> = std::result::Result<T, i32>;

/// The fox flags of `Fox.DATA_FLAGS_ID` the properties name.
const FOX_INTERESTED: u8 = 8;
const FOX_POUNCING: u8 = 16;
const FOX_FACEPLANTED: u8 = 64;
const FOX_DEFENDING: u8 = 128;
/// `Bee.FLAG_ROLL`.
const BEE_ROLL: u8 = 2;
/// The horse flags `AbstractHorse.FLAG_EATING` and `FLAG_STANDING`.
const HORSE_EATING: u8 = 16;
const HORSE_STANDING: u8 = 32;
/// `Sniffer.State.RISING`, the highest state id.
const SNIFFER_LAST_STATE: i32 = 6;

fn ours(p: u32) -> bool {
    p == prop::CREEPER_IGNITER
        || (prop::FOX_INTERESTED..=prop::VEX_OWNER).contains(&p)
            && !(prop::TRIDENT_LOYALTY..=prop::FIREWORK_ATTACHED).contains(&p)
}

/// The kinds a property belongs to.
fn kind_has(p: u32, k: Kind) -> bool {
    match p {
        prop::FOX_INTERESTED..=prop::FOX_DEFENDING => k == Kind::Fox,
        prop::PANDA_UNHAPPY_TICKS..=prop::PANDA_EAT_TICKS => k == Kind::Panda,
        prop::CAT_LYING | prop::CAT_HEAD_UP => k == Kind::Cat,
        prop::WOLF_INTERESTED | prop::WOLF_WET => k == Kind::Wolf,
        prop::POLAR_BEAR_STANDING => k == Kind::PolarBear,
        prop::LLAMA_CARAVAN_HEAD | prop::LLAMA_CARAVAN_TAIL => {
            matches!(k, Kind::Llama | Kind::TraderLlama)
        }
        prop::WITCH_DRINKING | prop::WITCH_POTION_TICKS => k == Kind::Witch,
        prop::WOLOLO_TARGET => k == Kind::Evoker,
        prop::RAIDER_CELEBRATING | prop::RAIDER_TICKS_OUTSIDE_RAID => mob::is_raider(k),
        prop::CHARGING_CROSSBOW => k == Kind::Piglin,
        prop::BEE_ROLLING | prop::BEE_TIME_SINCE_STING => k == Kind::Bee,
        prop::DOLPHIN_TREASURE => k == Kind::Dolphin,
        prop::TURTLE_GOING_HOME | prop::TURTLE_LAYING_EGG => k == Kind::Turtle,
        prop::BAT_TARGET => k == Kind::Bat,
        prop::SNIFFER_STATE => k == Kind::Sniffer,
        prop::FROG_TONGUE_TARGET => k == Kind::Frog,
        prop::CREEPER_SWELL => k == Kind::Creeper,
        prop::GUARDIAN_MOVING | prop::GUARDIAN_BEAM_TARGET => mob::is_guardian(k),
        prop::WITHER_TARGET_CENTER..=prop::WITHER_TARGET_RIGHT => k == Kind::Wither,
        prop::HORSE_EATING | prop::HORSE_REARING => k.is_abstract_horse(),
        prop::COPPER_GOLEM_STATE => k == Kind::CopperGolem,
        prop::CREAKING_ACTIVE => k == Kind::Creaking,
        prop::FISH_SCHOOL_LEADER..=prop::FISH_MAX_SCHOOL_SIZE => {
            matches!(k, Kind::Cod | Kind::Salmon | Kind::TropicalFish)
        }
        prop::DRAGON_DEATH_TICKS => k == Kind::EnderDragon,
        prop::CREEPER_IGNITER => k == Kind::Creeper,
        prop::VEX_OWNER => k == Kind::Vex,
        _ => false,
    }
}

/// The mob of a property, `INVALID_ARGUMENT` for an entity of another kind.
fn mob_of(ents: &Entities, entity: u128, p: u32) -> Result<EntityId> {
    let id = any_entity(ents, entity)?;
    let m = ents.mob(id).ok_or(status::INVALID_ARGUMENT)?;
    if kind_has(p, m.kind) {
        Ok(id)
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

/// One of this module's properties, `None` for the others.
pub(super) fn get(w: &impl ReadWorld, entity: u128, p: u32) -> Option<Result<Value>> {
    ours(p).then(|| read(w.entities()?, entity, p))
}

fn optional_block(pos: Option<hybrid_base::BlockPos>) -> Value {
    pos.map_or_else(|| value(value_tag::NONE), block)
}

fn read(ents: &Entities, entity: u128, p: u32) -> Result<Value> {
    let id = mob_of(ents, entity, p)?;
    let m = ents.mob(id).ok_or(status::NOT_FOUND)?;
    let comp = mob::companion_st(m);
    let ill = mob::illager_st(m);
    let wl = mob::wildlife_st(m);
    Ok(match p {
        prop::FOX_INTERESTED..=prop::FOX_DEFENDING => flag(comp.fox_flags & fox_bit(p) != 0),
        prop::PANDA_UNHAPPY_TICKS => int(i64::from(comp.unhappy)),
        prop::PANDA_SNEEZE_TICKS => int(i64::from(comp.sneeze)),
        prop::PANDA_EAT_TICKS => int(i64::from(comp.eat)),
        prop::CAT_LYING => flag(comp.lying),
        prop::CAT_HEAD_UP => flag(comp.relax_one),
        prop::WOLF_INTERESTED => flag(comp.interested),
        prop::WOLF_WET => flag(comp.wet),
        prop::POLAR_BEAR_STANDING => flag(comp.standing),
        prop::LLAMA_CARAVAN_HEAD => uuid_of(ents, comp.caravan_head),
        prop::LLAMA_CARAVAN_TAIL => uuid_of(ents, comp.caravan_tail),
        prop::WITCH_DRINKING => flag(ill.drinking),
        prop::WITCH_POTION_TICKS => int(i64::from(ill.using_time)),
        prop::WOLOLO_TARGET => uuid_of(ents, ill.wololo_target),
        prop::RAIDER_CELEBRATING => flag(ill.celebrating),
        prop::RAIDER_TICKS_OUTSIDE_RAID => int(i64::from(ill.ticks_outside_raid)),
        prop::CHARGING_CROSSBOW => flag(mob::brainy_state(m).charging_crossbow),
        prop::BEE_ROLLING => flag(wl.bee_flags & BEE_ROLL != 0),
        prop::BEE_TIME_SINCE_STING => int(i64::from(wl.time_since_sting)),
        prop::DOLPHIN_TREASURE => optional_block(wl.treasure_pos),
        prop::TURTLE_GOING_HOME => flag(wl.going_home),
        prop::TURTLE_LAYING_EGG => flag(wl.laying_egg),
        prop::BAT_TARGET => optional_block(wl.bat_target),
        prop::SNIFFER_STATE => int(i64::from(mob::brainy_state(m).sniffer_state)),
        prop::FROG_TONGUE_TARGET => uuid_of(ents, mob::brainy_state(m).tongue_target),
        prop::CREEPER_SWELL => int(i64::from(mob::creeper(m).swell)),
        prop::GUARDIAN_MOVING => flag(m.boss.guardian().is_some_and(|g| g.moving)),
        prop::GUARDIAN_BEAM_TARGET => {
            let net = m.boss.guardian().map_or(0, |g| g.attack_target);
            uuid_of(ents, (net != 0).then(|| ents.by_network_id(net)).flatten())
        }
        prop::WITHER_TARGET_CENTER..=prop::WITHER_TARGET_RIGHT => {
            let head = wither_head(p);
            let target = m
                .boss
                .wither()
                .and_then(|s| s.targets.get(head).copied().flatten());
            uuid_of(ents, target.map(|(t, _)| t))
        }
        prop::CREEPER_IGNITER => uuid(mob::creeper(m).igniter()),
        prop::HORSE_EATING => flag(comp.horse_flags & HORSE_EATING != 0),
        prop::HORSE_REARING => flag(comp.horse_flags & HORSE_STANDING != 0),
        prop::COPPER_GOLEM_STATE => int(golem_state_id(mob::golem(m).state)),
        prop::CREAKING_ACTIVE => flag(mob::creaking(m).active),
        prop::FISH_SCHOOL_LEADER => uuid_of(ents, wl.leader),
        prop::FISH_SCHOOL_SIZE => int(i64::from(wl.school_size)),
        prop::FISH_MAX_SCHOOL_SIZE => int(i64::from(mob::max_school_size(m.kind))),
        prop::DRAGON_DEATH_TICKS => int(i64::from(m.boss.dragon().map_or(0, |d| d.death_time))),
        _ => match ill.owner_id {
            Some(owner) => uuid_of(ents, Some(owner)),
            None => uuid(ill.owner.unwrap_or(0)),
        },
    })
}

fn fox_bit(p: u32) -> u8 {
    match p {
        prop::FOX_INTERESTED => FOX_INTERESTED,
        prop::FOX_LEAPING => FOX_POUNCING,
        prop::FOX_FACEPLANTED => FOX_FACEPLANTED,
        _ => FOX_DEFENDING,
    }
}

fn wither_head(p: u32) -> usize {
    match p {
        prop::WITHER_TARGET_CENTER => 0,
        prop::WITHER_TARGET_LEFT => 1,
        _ => 2,
    }
}

fn golem_state_id(s: GolemState) -> i64 {
    match s {
        GolemState::Idle => 0,
        GolemState::GettingItem => 1,
        GolemState::GettingNoItem => 2,
        GolemState::DroppingItem => 3,
        GolemState::DroppingNoItem => 4,
    }
}

fn golem_state(id: i32) -> Result<GolemState> {
    Ok(match id {
        0 => GolemState::Idle,
        1 => GolemState::GettingItem,
        2 => GolemState::GettingNoItem,
        3 => GolemState::DroppingItem,
        4 => GolemState::DroppingNoItem,
        _ => return Err(status::INVALID_ARGUMENT),
    })
}

fn set_bit(flags: &mut u8, bit: u8, on: bool) {
    if on {
        *flags |= bit;
    } else {
        *flags &= !bit;
    }
}

/// The entity a [`value_tag::UUID`] names in this world, `None` for nil.
fn entity_of(ents: &Entities, v: &Value) -> Result<Option<EntityId>> {
    if v.tag != value_tag::UUID {
        return Err(status::INVALID_ARGUMENT);
    }
    if v.uuid.is_nil() {
        return Ok(None);
    }
    ents.store
        .by_uuid(v.uuid.to_u128())
        .map(Some)
        .ok_or(status::NOT_FOUND)
}

/// Sets one of this module's properties that need the mob's tick (a sniffer's state), `None`
/// for the others.
pub(super) fn set(w: &mut PluginWorld<'_>, entity: u128, p: u32, v: &Value) -> Option<Result<()>> {
    (p == prop::SNIFFER_STATE).then(|| sniff(w, entity, p, v))
}

/// Whether `p` is one of this module's properties that need the mob's tick.
pub(super) fn needs_tick(p: u32) -> bool {
    p == prop::SNIFFER_STATE
}

fn sniff(w: &mut PluginWorld<'_>, entity: u128, p: u32, v: &Value) -> Result<()> {
    mob_of(w.0.entities(), entity, p)?;
    let s = whole(v)?;
    let s = u8::try_from(s)
        .ok()
        .filter(|s| i32::from(*s) <= SNIFFER_LAST_STATE)
        .ok_or(status::INVALID_ARGUMENT)?;
    super::goals::with_mob(w, entity, |t| {
        mob::transition_to(t, s);
        Ok(())
    })
}

/// Sets one of this module's properties that only the entity store holds, `None` for the
/// others.
pub(super) fn set_stored(
    ents: &mut Entities,
    entity: u128,
    p: u32,
    v: &Value,
) -> Option<Result<()>> {
    (ours(p) && !needs_tick(p)).then(|| write(ents, entity, p, v))
}

fn write(ents: &mut Entities, entity: u128, p: u32, v: &Value) -> Result<()> {
    let id = mob_of(ents, entity, p)?;
    match p {
        prop::CREEPER_IGNITER => {
            let source = match v.tag {
                value_tag::UUID => Some(v.uuid.to_u128()),
                value_tag::BOOL if v.i == 0 => None,
                _ => return Err(status::INVALID_ARGUMENT),
            };
            let c = mob::creeper_mut(mob_mut(ents, id)?);
            c.ignited = source.is_some();
            c.set_igniter(source.unwrap_or(0));
            return Ok(());
        }
        prop::LLAMA_CARAVAN_HEAD => return caravan(ents, id, v),
        prop::FISH_SCHOOL_LEADER => return follow(ents, id, v),
        prop::VEX_OWNER => {
            let owner = entity_of(ents, v)?;
            if owner.is_some_and(|o| o == id || ents.mob(o).is_none()) {
                return Err(status::INVALID_ARGUMENT);
            }
            let owner_uuid = owner.and_then(|o| ents.store.get(o)).map(|e| e.uuid());
            let s = mob::illager_st_mut(mob_mut(ents, id)?);
            s.owner = owner_uuid;
            s.owner_id = owner;
            return Ok(());
        }
        prop::WOLOLO_TARGET => {
            let target = entity_of(ents, v)?;
            if target.is_some_and(|t| ents.mob(t).is_none_or(|m| m.kind != Kind::Sheep)) {
                return Err(status::INVALID_ARGUMENT);
            }
            mob::illager_st_mut(mob_mut(ents, id)?).wololo_target = target;
            return Ok(());
        }
        prop::FROG_TONGUE_TARGET | prop::GUARDIAN_BEAM_TARGET => {
            let target = entity_of(ents, v)?;
            let net = target
                .and_then(|t| ents.store.get(t))
                .map_or(0, |e| e.network_id().0);
            let mob = mob_mut(ents, id)?;
            if p == prop::FROG_TONGUE_TARGET {
                let state = mob::brainy_state_mut(mob);
                state.tongue_target = target;
                state.tongue_net_id = if target.is_some() { net + 1 } else { 0 };
            } else {
                mob.boss
                    .guardian_mut()
                    .ok_or(status::INVALID_ARGUMENT)?
                    .attack_target = net;
            }
            return dirty(ents, id);
        }
        prop::WITHER_TARGET_CENTER..=prop::WITHER_TARGET_RIGHT => {
            let target = entity_of(ents, v)?;
            let value = target.and_then(|t| ents.store.get(t).map(|e| (t, e.network_id().0)));
            let s = mob_mut(ents, id)?
                .boss
                .wither_mut()
                .ok_or(status::INVALID_ARGUMENT)?;
            let slot = s
                .targets
                .get_mut(wither_head(p))
                .ok_or(status::INVALID_ARGUMENT)?;
            *slot = value;
            return dirty(ents, id);
        }
        prop::DOLPHIN_TREASURE | prop::BAT_TARGET => {
            let pos = block_of(v)?;
            let s = mob::wildlife_st_mut(mob_mut(ents, id)?);
            if p == prop::DOLPHIN_TREASURE {
                s.treasure_pos = pos;
            } else {
                s.bat_target = pos;
            }
            return Ok(());
        }
        _ => {}
    }
    let m = mob_mut(ents, id)?;
    write_simple(m, p, v)?;
    dirty(ents, id)
}

/// The properties that are a flag or a number of the mob's own state.
fn write_simple(m: &mut MobData, p: u32, v: &Value) -> Result<()> {
    match p {
        prop::FOX_INTERESTED..=prop::FOX_DEFENDING => {
            let on = boolean(v)?;
            set_bit(&mut mob::companion_st_mut(m).fox_flags, fox_bit(p), on);
        }
        prop::PANDA_UNHAPPY_TICKS => mob::companion_st_mut(m).unhappy = whole(v)?,
        prop::PANDA_SNEEZE_TICKS => mob::companion_st_mut(m).sneeze = whole(v)?,
        prop::PANDA_EAT_TICKS => mob::companion_st_mut(m).eat = whole(v)?,
        prop::CAT_LYING => mob::companion_st_mut(m).lying = boolean(v)?,
        prop::CAT_HEAD_UP => mob::companion_st_mut(m).relax_one = boolean(v)?,
        prop::WOLF_INTERESTED => mob::companion_st_mut(m).interested = boolean(v)?,
        prop::POLAR_BEAR_STANDING => mob::companion_st_mut(m).standing = boolean(v)?,
        prop::WITCH_POTION_TICKS => mob::illager_st_mut(m).using_time = whole(v)?,
        prop::RAIDER_CELEBRATING => mob::illager_st_mut(m).celebrating = boolean(v)?,
        prop::RAIDER_TICKS_OUTSIDE_RAID => mob::illager_st_mut(m).ticks_outside_raid = whole(v)?,
        prop::CHARGING_CROSSBOW => mob::brainy_state_mut(m).charging_crossbow = boolean(v)?,
        prop::BEE_TIME_SINCE_STING => mob::wildlife_st_mut(m).time_since_sting = whole(v)?,
        prop::CREEPER_SWELL => {
            let c = mob::creeper_mut(m);
            let swell = whole(v)?;
            if !(0..=c.max_swell).contains(&swell) {
                return Err(status::INVALID_ARGUMENT);
            }
            c.swell = swell;
        }
        prop::HORSE_EATING | prop::HORSE_REARING => {
            let on = boolean(v)?;
            let s = mob::companion_st_mut(m);
            if p == prop::HORSE_EATING {
                set_bit(&mut s.horse_flags, HORSE_EATING, on);
            } else {
                // `setStanding` stops eating; standing ends when its counter runs out.
                if on {
                    set_bit(&mut s.horse_flags, HORSE_EATING, false);
                }
                set_bit(&mut s.horse_flags, HORSE_STANDING, on);
            }
        }
        prop::COPPER_GOLEM_STATE => mob::golem_mut(m).state = golem_state(whole(v)?)?,
        // Read only: wet wolves, drinking witches, rolling bees, turtles, guardians' moving,
        // active creakings.
        _ => return Err(status::INVALID_ARGUMENT),
    }
    Ok(())
}

fn mob_mut(ents: &mut Entities, id: EntityId) -> Result<&mut MobData> {
    ents.mob_mut(id).ok_or(status::NOT_FOUND)
}

fn dirty(ents: &mut Entities, id: EntityId) -> Result<()> {
    let mut e = ents.store.get_mut(id).ok_or(status::NOT_FOUND)?;
    e.mark_data_dirty();
    Ok(())
}

/// `joinCaravan(head)` (it becomes the head's tail) or `leaveCaravan` for nil.
fn caravan(ents: &mut Entities, id: EntityId, v: &Value) -> Result<()> {
    let head = entity_of(ents, v)?;
    if let Some(h) = head
        && (h == id
            || ents
                .mob(h)
                .is_none_or(|m| !matches!(m.kind, Kind::Llama | Kind::TraderLlama)))
    {
        return Err(status::INVALID_ARGUMENT);
    }
    mob::leave_caravan(ents, id);
    if let Some(h) = head {
        mob::companion_st_mut(mob_mut(ents, id)?).caravan_head = Some(h);
        mob::companion_st_mut(mob_mut(ents, h)?).caravan_tail = Some(id);
    }
    Ok(())
}

/// `stopFollowing`, then `startFollowing(leader)` for a fish; nil only stops.
fn follow(ents: &mut Entities, id: EntityId, v: &Value) -> Result<()> {
    let leader = entity_of(ents, v)?;
    if let Some(l) = leader
        && (l == id
            || ents
                .mob(l)
                .is_none_or(|m| !kind_has(prop::FISH_SCHOOL_LEADER, m.kind)))
    {
        return Err(status::INVALID_ARGUMENT);
    }
    let old = mob::wildlife_st_mut(mob_mut(ents, id)?).leader.take();
    if let Some(o) = old
        && let Some(m) = ents.mob_mut(o)
    {
        mob::wildlife_st_mut(m).school_size -= 1;
    }
    if let Some(l) = leader {
        mob::wildlife_st_mut(mob_mut(ents, id)?).leader = Some(l);
        mob::wildlife_st_mut(mob_mut(ents, l)?).school_size += 1;
    }
    Ok(())
}

/// Runs one of this module's actions, `None` for the others.
pub(super) fn act(
    w: &mut PluginWorld<'_>,
    entity: u128,
    spec: &ActionSpec,
) -> Option<Result<Value>> {
    let kind = match spec.action {
        action::ARMADILLO_ROLL_UP | action::ARMADILLO_ROLL_OUT => Kind::Armadillo,
        action::CREAKING_ACTIVATE | action::CREAKING_DEACTIVATE => Kind::Creaking,
        _ => return None,
    };
    let what = spec.action;
    let target = spec.target.to_u128();
    Some(super::goals::with_mob(w, entity, |t| {
        if t.mob_ref().kind != kind {
            return Err(status::INVALID_ARGUMENT);
        }
        Ok(match what {
            action::ARMADILLO_ROLL_UP | action::ARMADILLO_ROLL_OUT => {
                let up = what == action::ARMADILLO_ROLL_UP;
                let before = mob::armadillo_is_scared(t.mob_ref());
                if up {
                    mob::roll_up(t);
                } else {
                    mob::roll_out(t);
                }
                flag(before != mob::armadillo_is_scared(t.mob_ref()))
            }
            action::CREAKING_ACTIVATE => {
                let player = t
                    .ents
                    .store
                    .by_uuid(target)
                    .filter(|p| t.ents.player(*p).is_some())
                    .ok_or(status::INVALID_ARGUMENT)?;
                mob::creaking_activate(t, player);
                flag(true)
            }
            _ => {
                mob::creaking_deactivate(t);
                flag(true)
            }
        })
    }))
}
