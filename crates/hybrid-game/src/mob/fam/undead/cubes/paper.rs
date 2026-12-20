//! What plugins read and do with a sulfur cube (Paper's `SulfurCube`): its fuse, lighting it
//! and swallowing an item.

use super::{cs, cs_mut, has_body_item, is_primed, prime, swallowable};
use crate::item::{EquipmentSlot, ItemStack};
use crate::mob::{Kind, MobData, Tick};
use hybrid_base::Vec3;
use hybrid_data::names;

/// A sulfur cube's `fuse`: the ticks until it explodes, -1 when it is not lit; `None` for
/// other mobs.
pub fn sulfur_fuse(m: &MobData) -> Option<i32> {
    (m.kind == Kind::SulfurCube).then(|| cs(m).map_or(-1, |c| c.fuse))
}

/// Sets a sulfur cube's fuse: -1 puts it out, a fuse of 0 or more lights it (as `primeTime`
/// does, without its sound). False for other mobs, a fuse below -1 or a cube that cannot
/// explode.
pub fn set_sulfur_fuse(m: &mut MobData, ticks: i32) -> bool {
    if m.kind != Kind::SulfurCube || ticks < -1 {
        return false;
    }
    let lit = is_primed(m);
    if ticks >= 0 && cs(m).is_none_or(|c| c.traits.explosion.is_none()) {
        return false;
    }
    let c = cs_mut(m);
    c.fuse = ticks;
    if ticks < 0 {
        c.max_fuse = -1;
        c.invulnerable = false;
    } else if !lit {
        c.max_fuse = ticks;
        c.invulnerable = true;
    }
    true
}

/// `primeTime(imminent)` of a sulfur cube; false when it is no sulfur cube, burns already or
/// cannot explode.
pub fn ignite(t: &mut Tick<'_, '_>, imminent: bool) -> bool {
    if t.mob_ref().kind != Kind::SulfurCube {
        return false;
    }
    let (level, id) = (t.level, t.id);
    prime(level, t.ents, t.env, id, imminent)
}

/// `equipItem` of a sulfur cube: it swallows one of `stack`, drops the block it held and plays
/// its sound. False for a baby, a lit cube, an item it cannot swallow or the item it holds.
pub fn swallow(t: &mut Tick<'_, '_>, stack: &ItemStack) -> bool {
    let m = t.mob_ref();
    if m.kind != Kind::SulfurCube
        || m.baby
        || is_primed(m)
        || !swallowable(t.level.game_data(), stack)
    {
        return false;
    }
    if has_body_item(m) && m.equipment.get(EquipmentSlot::Body).item == stack.item {
        return false;
    }
    let old = m.equipment.get(EquipmentSlot::Body).clone();
    let pos = t.pos();
    let height = f64::from(t.core().dims().height);
    let dropper = Some((t.core().uuid(), t.core().kind()));
    super::super::drop_item(t.env, pos + Vec3::new(0.0, height, 0.0), old, dropper);
    let m = t.mob();
    m.equipment.set(EquipmentSlot::Body, stack.with_count(1));
    m.equipment.set_guaranteed_drop(EquipmentSlot::Body);
    let seed = crate::output::sound_seed(&t.level.seeds);
    crate::output::play_sound(
        t.env.out,
        None,
        pos,
        names::sound_event::ENTITY_SULFUR_CUBE_ABSORB,
        hybrid_protocol::packets::play::clientbound::SoundSource::Neutral,
        1.0,
        1.0,
        seed,
    );
    true
}
