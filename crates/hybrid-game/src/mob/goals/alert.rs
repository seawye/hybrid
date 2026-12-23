//! Moved out of the parent module to keep it within the file size limit.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// `HurtByTargetGoal.alertOther`: the mob `id`, which has no target, takes `by` as its target
/// unless `asValidTarget` refuses it or a plugin cancels it.
pub(crate) fn alert_other(t: &mut Tick<'_, '_>, id: EntityId, by: EntityId) {
    let valid = t
        .ents
        .mob(id)
        .is_some_and(|m| mob_can_attack(t.ents, t.env.difficulty, (id, m), by, None));
    if valid
        && target_event(
            t.ents,
            id,
            None,
            Some(by),
            crate::hooks::codes::target_reason::RETALIATE,
        )
        && let Some(m) = t.ents.mob_mut(id)
    {
        assign_target(m, false, Some(by));
    }
}

/// `HurtByTargetGoal.alertOthers` for mobs of the same class.
pub(super) fn alert_others(t: &mut Tick<'_, '_>, by: EntityId) {
    let range = t.mob_ref().attrs.follow_range;
    let p = t.pos();
    let area =
        Aabb::new(p.x, p.y, p.z, p.x + 1.0, p.y + 1.0, p.z + 1.0).inflate(range, 10.0, range);
    let kind = t.mob_ref().kind;
    let owner = t.mob_ref().owner;
    let tamable = crate::mob::fam::companion::is_tamable(kind)
        || matches!(kind, Kind::Nautilus | Kind::ZombieNautilus);
    let mut ids = std::mem::take(&mut t.cx.ids);
    ids.clear();
    t.ents.store.for_each_in(&area, false, |id| ids.push(id));
    let mut bee_sees = None;
    for &id in &ids {
        if id == t.id {
            continue;
        }
        let alerted = t
            .ents
            .mob(id)
            .is_some_and(|m| alerts_kind(kind, m.kind))
            && !has_target(t.ents, t.env.difficulty, id)
            // `alertOthers` of a pet: only the pets of the same owner.
            && (!tamable || t.ents.mob(id).is_some_and(|o| o.owner == owner))
            // `PandaHurtByTargetGoal.alertOther`: only aggressive pandas join in.
            && (kind != Kind::Panda
                || t.ents
                    .mob(id)
                    .is_some_and(crate::mob::fam::companion::panda::is_aggressive))
            && !crate::mob::attack::is_allied(t.ents, t.env, id, by)
            // `BeeHurtByOtherGoal.alertOther`: only while the hurt bee sees the attacker.
            && (kind != Kind::Bee || *bee_sees.get_or_insert_with(|| has_line_of_sight(t, by)));
        if alerted {
            alert_other(t, id, by);
        }
    }
    t.cx.ids = ids;
}
