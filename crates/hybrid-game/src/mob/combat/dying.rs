//! The plugins' event of a mob's death before anything of it happens (`ENTITY_DYING`): what
//! the mob would drop is worked out and shown, and a mob that lives on keeps all of it.

use hybrid_world::entity::EntityId;

use super::super::{Kind, MobContext, kinds};
use super::carried::Dropped;
use super::death;
use crate::hooks::{DeathSound, Dying, EventKind};
use crate::item::{EquipmentSlot, ItemStack};
use crate::state::context::Env;
use crate::state::damage::DamageSource;
use crate::state::{Entities, Level};

/// The slots a death empties, each with the stack that dropped from it.
pub(super) type Emptied = Vec<(EquipmentSlot, ItemStack)>;

/// A death the plugins let happen.
pub(super) struct Planned {
    pub drops: Vec<ItemStack>,
    pub experience: i32,
    pub emptied: Emptied,
    pub carried: Dropped,
}

/// Asks the plugins about the death of `id` with its `drops`, `experience` and `sound`.
/// `None` when none listens; a cancelled death is the caller's to undo.
#[allow(clippy::too_many_arguments, reason = "what a death consists of")]
pub fn ask(
    level: Option<&Level>,
    ents: &mut Entities,
    env: &Env<'_>,
    id: EntityId,
    source: &DamageSource,
    drops: Vec<ItemStack>,
    experience: i32,
    sound: DeathSound,
) -> Option<Dying> {
    let hooks = ents.hooks_for(EventKind::EntityDying)?;
    let e = ents.store.get(id)?;
    let mut dying = Dying {
        cancelled: false,
        entity: e.uuid(),
        entity_type: e.kind().name(),
        killer: source
            .cause
            .and_then(|c| ents.store.get(c))
            .map(|c| c.uuid())
            .or(source.remote.map(|r| r.uuid))
            .unwrap_or(0),
        damage_type: env.types.get(source.kind).id.clone(),
        drops,
        drops_changed: false,
        experience,
        sound,
        revive_health: ents.mob(id).map_or(0.0, |m| m.attrs.max_health),
    };
    // Dying while the plugins look at it, so they reach its slots and cannot kill it again.
    if let Some(m) = ents.mob_mut(id) {
        m.dead = true;
    }
    hooks.entity_dying(level, ents, &mut dying);
    if let Some(m) = ents.mob_mut(id) {
        m.dead = false;
    }
    Some(dying)
}

/// The sound and the items of a death that happens at once.
pub fn drop_all(ents: &Entities, env: &mut Env<'_>, id: EntityId, dying: &Dying) {
    let Some(pos) = ents.store.get(id).map(|e| e.pos()) else {
        return;
    };
    if dying.sound.audible() {
        crate::gameplay_events::death_sound(env, None, pos, &dying.sound);
    }
    death::spawn_items(env, pos, dying.drops.clone());
}

/// `spawnAtLocation` of `stacks` at `pos`.
pub fn spawn_at(env: &mut Env<'_>, pos: hybrid_base::Vec3, stacks: Vec<ItemStack>) {
    death::spawn_items(env, pos, stacks);
}

/// The death sound of `id` (`loud`: the blow was no weaker follow-up); draws the voice pitch.
pub fn sound(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    id: EntityId,
    loud: bool,
) -> Option<DeathSound> {
    let m = ents.mob_mut(id)?;
    let volume = super::super::fam::mob_sound_volume(m);
    let pitch = super::voice_pitch(m);
    Some(DeathSound {
        name: kinds::death_sound(data, m).to_owned(),
        source: m.sound_source(),
        volume,
        pitch,
        plays: loud && !m.silent,
    })
}

/// The mob lives on with `health`, or with its full health where that is none.
fn live_on(ents: &mut Entities, id: EntityId, health: f64) {
    let Some(m) = ents.mob_mut(id) else {
        return;
    };
    let max = m.max_health();
    #[allow(clippy::cast_possible_truncation, reason = "Java's primitive cast")]
    let health = health as f32;
    m.health = if health > 0.0 { health.min(max) } else { max };
    if let Some(mut e) = ents.store.get_mut(id) {
        e.mark_data_dirty();
    }
}

/// Works out the death of `target` and asks the plugins; its sound plays when they let it
/// happen. `None`: the mob lives on with everything it had.
pub(super) fn plan(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    source: &DamageSource,
    loud: bool,
) -> Option<Planned> {
    let worn = ents.mob(target)?.equipment.clone();
    let block = ents
        .mob_mut(target)
        .and_then(super::super::fam::classic::try_enderman_mut)
        .and_then(|e| *e.carried);
    let mut drops = death::charged_creeper_heads(level, ents, env, target, source);
    let (loot, emptied, carried) = death::all_loot(level, ents, env, target, source);
    drops.extend(loot);
    let dragon = ents.mob(target)?.kind == Kind::EnderDragon;
    let experience = if dragon {
        super::super::boss::dragon::death_experience(ents, env, cx, target)
    } else {
        death::experience(level, ents, env, target, source)
    };
    let sound = sound(level.game_data(), ents, target, loud)?;
    // The drops are copies until the plugins let the mob die.
    let m = ents.mob_mut(target)?;
    m.equipment = worn;
    if let Some(e) = super::super::fam::classic::try_enderman_mut(m) {
        *e.carried = block;
    }
    let dying = ask(
        Some(level),
        ents,
        env,
        target,
        source,
        drops,
        experience,
        sound,
    )?;
    if dying.cancelled {
        live_on(ents, target, dying.revive_health);
        return None;
    }
    if dying.sound.audible()
        && let Some(pos) = ents.store.get(target).map(|e| e.pos())
    {
        crate::gameplay_events::death_sound(env, None, pos, &dying.sound);
    }
    let mut experience = dying.experience.max(0);
    if dragon {
        super::super::boss::dragon::set_death_experience(ents, target, experience);
        experience = 0;
    }
    Some(Planned {
        drops: dying.drops,
        experience,
        emptied,
        carried,
    })
}

/// Empties the slots of `emptied` in a mob that dies: what the event showed is what drops.
pub(super) fn empty_slots(ents: &mut Entities, target: EntityId, emptied: &Emptied) {
    let Some(m) = ents.mob_mut(target) else {
        return;
    };
    for (slot, _) in emptied {
        m.equipment.items[usize::from(slot.ordinal())] = ItemStack::EMPTY;
    }
    if let Some(e) = super::super::fam::classic::try_enderman_mut(m) {
        *e.carried = None;
    }
}
