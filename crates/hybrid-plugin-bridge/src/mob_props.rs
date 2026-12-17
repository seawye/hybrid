//! The entity properties of single mob kinds (entities 1.4): `TAMED`, `PLAYING_DEAD`, `SPELL`,
//! `SHIVERING`, `CHARGING` and `ANGER_END` (Bukkit's `Tameable`, `Axolotl`, `Spellcaster`,
//! `Strider`, `Vex`/`Ghast` and the anger of `Wolf`, `Bee`, `PigZombie`, ...).

use hybrid_abi::entities::prop;
use hybrid_abi::status;
use hybrid_game::entities::Entities;
use hybrid_game::mob::plugin_state::{self, Flag};
use hybrid_world::entity::EntityId;

use super::PluginWorld;
use super::player_props::whole;

type Result<T> = std::result::Result<T, i32>;

fn flag_of(p: u32) -> Option<Flag> {
    Some(match p {
        prop::TAMED => Flag::Tamed,
        prop::PLAYING_DEAD => Flag::PlayingDead,
        prop::SHIVERING => Flag::Shivering,
        prop::CHARGING => Flag::Charging,
        _ => return None,
    })
}

fn ours(p: u32) -> bool {
    flag_of(p).is_some() || matches!(p, prop::SPELL | prop::ANGER_END)
}

/// One of this module's properties, `None` for the others; `INVALID_ARGUMENT` for an entity
/// without it.
pub(super) fn get(entities: &Entities, id: EntityId, p: u32) -> Option<Result<f64>> {
    if !ours(p) {
        return None;
    }
    let Some(m) = entities.mob(id) else {
        return Some(Err(status::INVALID_ARGUMENT));
    };
    let value = match (flag_of(p), p) {
        (Some(flag), _) => plugin_state::get(m, flag).map(|on| if on { 1.0 } else { 0.0 }),
        (None, prop::SPELL) => plugin_state::spell(m).map(f64::from),
        _ => plugin_state::anger_end(m).map(|t| t as f64),
    };
    Some(value.ok_or(status::INVALID_ARGUMENT))
}

/// Sets one of this module's properties, `None` for the others. Flags take 0 or 1, `SPELL` an
/// `IllagerSpell` id, `ANGER_END` a whole game time.
pub(super) fn set(w: &mut PluginWorld<'_>, id: EntityId, p: u32, value: f64) -> Option<Result<()>> {
    if !ours(p) {
        return None;
    }
    Some(set_mob(w.0.entities_mut(), id, p, value))
}

fn set_mob(entities: &mut Entities, id: EntityId, p: u32, value: f64) -> Result<()> {
    let m = entities.mob_mut(id).ok_or(status::INVALID_ARGUMENT)?;
    let done = match (flag_of(p), p) {
        (Some(flag), _) => plugin_state::set(m, flag, whole(value, 0..=1)? == 1),
        (None, prop::SPELL) => {
            let spell =
                u8::try_from(whole(value, 0..=255)?).map_err(|_| status::INVALID_ARGUMENT)?;
            plugin_state::set_spell(m, spell)
        }
        _ => {
            // Whole game times within ±2^53, exact in an f64.
            if value.fract() != 0.0 || value.abs() > 9_007_199_254_740_992.0 {
                return Err(status::INVALID_ARGUMENT);
            }
            plugin_state::set_anger_end(m, value as i64)
        }
    };
    if !done {
        return Err(status::INVALID_ARGUMENT);
    }
    if let Some(mut e) = entities.store.get_mut(id) {
        e.mark_data_dirty();
    }
    Ok(())
}
