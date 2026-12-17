//! `Entities.act` (`hybrid.entities` 1.2) of the world a plugin call runs on: what entities do that no
//! property or data merge gives (a creeper exploding, shearing, a goat's ram, villager
//! restocks, levels, sleep and conversion), each on the tick of its mob.

use hybrid_abi::entities::{ActionSpec, entity_action as action};
use hybrid_abi::status;
use hybrid_abi::{Uuid, Value, Vec3, key, value_tag};
use hybrid_base::{BlockPos, Vec3 as GameVec3};
use hybrid_game::item::ItemStack;
use hybrid_game::mob::{self, Kind, MemValue, MemoryType, Tick, WorldAction};

use super::goals::{MobAccess, with_mob};

type Result<T> = std::result::Result<T, i32>;

/// The highest villager level (`VillagerData.MAX_VILLAGER_LEVEL`).
const MAX_LEVEL: i64 = 5;

fn value(tag: u32, i: i64, uuid: Uuid) -> Value {
    Value {
        tag,
        i,
        f: 0.0,
        v: Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        uuid,
        key: key::NONE,
        text: hybrid_abi::Str::new(""),
    }
}

pub(super) fn flag(on: bool) -> Value {
    value(value_tag::BOOL, i64::from(on), Uuid::NIL)
}

/// `INVALID_ARGUMENT` unless the mob of the tick is of `kind`.
fn require(t: &Tick<'_, '_>, kind: Kind) -> Result<()> {
    if t.mob_ref().kind == kind {
        Ok(())
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

/// A count an action takes: at least 1.
fn count(arg: i64) -> Result<i64> {
    if arg >= 1 {
        Ok(arg)
    } else {
        Err(status::INVALID_ARGUMENT)
    }
}

/// Runs the action of `spec` on the mob `entity`.
pub(super) fn act(w: &mut impl MobAccess, entity: u128, spec: &ActionSpec) -> Result<Value> {
    if (spec.size as usize) < std::mem::offset_of!(ActionSpec, data) {
        return Err(status::INVALID_ARGUMENT);
    }
    let spec = *spec;
    with_mob(w, entity, |t| match spec.action {
        action::CREEPER_EXPLODE => {
            require(t, Kind::Creeper)?;
            hybrid_game::mob::explode_creeper(t);
            Ok(flag(true))
        }
        action::SHEAR => shear(t, spec.arg),
        action::GOAT_RAM => {
            require(t, Kind::Goat)?;
            let target = t
                .ents
                .store
                .by_uuid(spec.target.to_u128())
                .and_then(|id| t.ents.store.get(id))
                .map(|e| e.pos())
                .ok_or(status::NOT_FOUND)?;
            mob::brain(t).set(MemoryType::RamTarget, MemValue::Vec3(target));
            Ok(flag(true))
        }
        _ => villager_action(t, &spec),
    })
}

/// `Shearable.shear(source)` with a fresh pair of shears when the mob is ready for it.
fn shear(t: &mut Tick<'_, '_>, source: i64) -> Result<Value> {
    let source = u8::try_from(source)
        .ok()
        .filter(|&s| s <= 10)
        .ok_or(status::INVALID_ARGUMENT)?;
    if !hybrid_game::mob::shear_ready(t.level.game_data(), t.mob_ref()) {
        return Ok(flag(false));
    }
    let source = hybrid_command_exec::sound::sound_source(source);
    let tool = ItemStack::new(hybrid_data::item::ids::SHEARS.0, 1);
    let id = t.id;
    hybrid_game::mob::shear(t.level, t.ents, t.env, t.cx, id, source, &tool);
    Ok(flag(true))
}

/// The actions of villagers.
fn villager_action(t: &mut Tick<'_, '_>, spec: &ActionSpec) -> Result<Value> {
    require(t, Kind::Villager)?;
    match spec.action {
        action::VILLAGER_RESTOCK => mob::merchant_restock(t),
        action::VILLAGER_UPDATE_DEMAND => mob::update_demand(t),
        action::VILLAGER_INCREASE_LEVEL => {
            let n = count(spec.arg)?;
            if i64::from(mob::villager_vs(t.mob_ref()).level) + n > MAX_LEVEL {
                return Err(status::INVALID_ARGUMENT);
            }
            // `increaseMerchantCareer` per level: the next level, then its offers.
            for _ in 0..n {
                mob::villager_vs_mut(t.mob()).level += 1;
                mob::update_trades(t);
            }
            t.core_mut().mark_data_dirty();
        }
        action::VILLAGER_ADD_TRADES => {
            for _ in 0..count(spec.arg)? {
                mob::update_trades(t);
            }
        }
        action::VILLAGER_SHAKE_HEAD => {
            let id = t.id;
            mob::set_unhappy(t.ents, t.env, id);
        }
        action::VILLAGER_WAKE_UP => {
            let slept = mob::villager_vs(t.mob_ref()).sleeping_pos.is_some();
            mob::stop_sleeping(t);
            return Ok(flag(slept));
        }
        action::VILLAGER_SLEEP => {
            let bed = BlockPos::new(spec.pos.x, spec.pos.y, spec.pos.z);
            if mob::villager_vs(t.mob_ref()).sleeping_pos.is_some() || !t.level.is_loaded(bed) {
                return Ok(flag(false));
            }
            return Ok(flag(mob::start_sleeping(t, bed)));
        }
        action::VILLAGER_ZOMBIFY => return zombify(t),
        _ => return Err(status::INVALID_ARGUMENT),
    }
    Ok(flag(true))
}

/// `Zombie.convertVillagerToZombieVillager` with the villager as its own killer: the infection
/// sound at its block unless it is silent.
fn zombify(t: &mut Tick<'_, '_>) -> Result<Value> {
    let silent = t.mob_ref().silent;
    let pos: GameVec3 = t.pos();
    let id = mob::conversions_zombify(t).ok_or(status::ERROR)?;
    if !silent {
        t.cx.actions.push(WorldAction::LevelEvent(
            1026,
            BlockPos::containing(pos.x, pos.y, pos.z),
            0,
        ));
    }
    let uuid = t
        .ents
        .store
        .get(id)
        .map(|e| e.uuid())
        .ok_or(status::NOT_FOUND)?;
    Ok(value(value_tag::UUID, 0, Uuid::from_u128(uuid)))
}
