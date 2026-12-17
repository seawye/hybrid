//! The entity properties of entities 1.12 that belong to no mob: a thrown trident's loyalty and
//! glint, a lightning bolt's flashes, life and whether it only shows, and the entity a firework
//! rocket is attached to (attaching and detaching it).

use hybrid_abi::Value;
use hybrid_abi::entities::prop;
use hybrid_abi::status;
use hybrid_game::entities::Entities;
use hybrid_game::mob::{MissileData, MissileKind};
use hybrid_world::entity::EntityId;

use super::entity_gaps::{boolean, flag, int, uuid_of, whole};
use super::player_props::any_entity;
use super::{PluginWorld, ReadWorld};

type Result<T> = std::result::Result<T, i32>;

fn ours(p: u32) -> bool {
    (prop::TRIDENT_LOYALTY..=prop::FIREWORK_ATTACHED).contains(&p)
}

fn missile(ents: &Entities, id: EntityId, kind: MissileKind) -> Result<&MissileData> {
    ents.missile(id)
        .filter(|d| d.kind == kind)
        .ok_or(status::INVALID_ARGUMENT)
}

/// One of this module's properties, `None` for the others.
pub(super) fn get(w: &impl ReadWorld, entity: u128, p: u32) -> Option<Result<Value>> {
    ours(p).then(|| read(w.entities()?, entity, p))
}

fn read(ents: &Entities, entity: u128, p: u32) -> Result<Value> {
    let id = any_entity(ents, entity)?;
    Ok(match p {
        prop::TRIDENT_LOYALTY => int(i64::from(missile(ents, id, MissileKind::Trident)?.ints[3])),
        prop::TRIDENT_GLINT => flag(missile(ents, id, MissileKind::Trident)?.foil),
        prop::FIREWORK_ATTACHED => {
            uuid_of(ents, missile(ents, id, MissileKind::FireworkRocket)?.target)
        }
        _ => {
            let b = ents.bolt(id).ok_or(status::INVALID_ARGUMENT)?;
            match p {
                prop::LIGHTNING_FLASHES => int(i64::from(b.flashes)),
                prop::LIGHTNING_LIFE => int(i64::from(b.life)),
                _ => flag(b.visual_only),
            }
        }
    })
}

/// Sets one of this module's properties, `None` for the others.
pub(super) fn set(w: &mut PluginWorld<'_>, entity: u128, p: u32, v: &Value) -> Option<Result<()>> {
    ours(p).then(|| write(w.0.entities_mut(), entity, p, v))
}

fn write(ents: &mut Entities, entity: u128, p: u32, v: &Value) -> Result<()> {
    let id = any_entity(ents, entity)?;
    match p {
        prop::TRIDENT_LOYALTY | prop::TRIDENT_GLINT => {
            missile(ents, id, MissileKind::Trident)?;
            let d = ents.missile_mut(id).ok_or(status::NOT_FOUND)?;
            if p == prop::TRIDENT_LOYALTY {
                let n = whole(v)?;
                if !(0..=127).contains(&n) {
                    return Err(status::INVALID_ARGUMENT);
                }
                d.ints[3] = n;
            } else {
                d.foil = boolean(v)?;
            }
            let mut e = ents.store.get_mut(id).ok_or(status::NOT_FOUND)?;
            e.mark_data_dirty();
        }
        prop::LIGHTNING_FLASHES | prop::LIGHTNING_LIFE => {
            let n = whole(v)?;
            if n < 0 {
                return Err(status::INVALID_ARGUMENT);
            }
            let b = ents.bolt_mut(id).ok_or(status::INVALID_ARGUMENT)?;
            if p == prop::LIGHTNING_FLASHES {
                b.flashes = n;
            } else {
                b.life = n;
            }
        }
        prop::FIREWORK_ATTACHED => {
            if v.tag != hybrid_abi::value_tag::UUID {
                return Err(status::INVALID_ARGUMENT);
            }
            let done = if v.uuid.is_nil() {
                hybrid_game::firework::detach(ents, id)
            } else {
                let to = ents
                    .store
                    .by_uuid(v.uuid.to_u128())
                    .ok_or(status::NOT_FOUND)?;
                if ents.mob(to).is_none() && ents.player(to).is_none() {
                    return Err(status::INVALID_ARGUMENT);
                }
                hybrid_game::firework::attach(ents, id, to)
            };
            if !done {
                return Err(status::INVALID_ARGUMENT);
            }
        }
        _ => return Err(status::INVALID_ARGUMENT),
    }
    Ok(())
}
