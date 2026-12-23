//! Entity pushing and the end of the player AI step.

use crate::actions::{ArmorStand, Game, MinecartActions, TridentActions, VehicleActions};

use super::super::Tick;
use super::{hurt_self, on_climbable, pushable};
use crate::rules::Rule;
use crate::state::damage::DamageSource;
use crate::state::entities::{is_chunk_entity_ticking, is_position_entity_ticking};
use crate::state::{Entities, MobData};
use hybrid_base::Vec3;
use hybrid_base::random::RandomSource;
use hybrid_world::entity::{EntityFlags, EntityId};

/// `IronGolem.doPush`: now and then turns on the enemy it bumps into.
fn golem_push(t: &mut Tick<'_, '_>, other: EntityId) {
    if t.mob_ref().kind == super::super::Kind::IronGolem
        && t.ents
            .mob(other)
            .is_some_and(|m| m.kind.is_monster() && m.kind != super::super::Kind::Creeper)
        && t.mob().random.next_int_bounded(20) == 0
    {
        super::super::goals::set_target(t, Some(other));
    }
}

/// The block and chunk facts of one `pushEntities` query. Nothing changes the blocks or the
/// ticking chunks while the query filters its candidates, so a crowd standing on a few blocks
/// looks each of them up once instead of once per entity.
#[derive(Default)]
struct PushMemo {
    chunk: Option<((i32, i32), bool)>,
    /// Direct-mapped by [`PushMemo::slot`].
    climbable: [Option<(hybrid_base::BlockPos, bool)>; 16],
    /// The feet block of the last candidate: whether it is entity ticking and climbable.
    feet: Option<(hybrid_base::BlockPos, bool, bool)>,
}

impl PushMemo {
    /// Whether a mob with its feet at `p` takes part in pushes as far as the blocks go: its
    /// chunk is entity ticking and, unless the kind ignores it (`climbs`), no climbable block
    /// is at its feet.
    #[inline]
    fn feet_allow(
        &mut self,
        level: &crate::state::Level,
        facts: &crate::survival::blocks::BlockFacts,
        store: &hybrid_world::entity::EntityStore,
        p: Vec3,
        climbs: bool,
    ) -> bool {
        let block = hybrid_base::BlockPos::containing(p.x, p.y, p.z);
        let (ticking, climbable) = match self.feet {
            Some((b, t, c)) if b == block => (t, c),
            _ => {
                let t = self.entity_ticking(&level.chunks, store, block);
                let c = t && self.climbable(level, facts, block);
                self.feet = Some((block, t, c));
                (t, c)
            }
        };
        ticking && (climbs || !climbable)
    }

    /// [`is_position_entity_ticking`] in the block `pos`.
    fn entity_ticking(
        &mut self,
        chunks: &hybrid_world::chunks::Chunks,
        store: &hybrid_world::entity::EntityStore,
        pos: hybrid_base::BlockPos,
    ) -> bool {
        let key = (pos.x >> 4, pos.z >> 4);
        if let Some((k, v)) = self.chunk
            && k == key
        {
            return v;
        }
        let v = is_chunk_entity_ticking(chunks, store, key.0, key.1);
        self.chunk = Some((key, v));
        v
    }

    /// [`super::travel::climbable_at`] at `pos`.
    fn climbable(
        &mut self,
        level: &crate::state::Level,
        facts: &crate::survival::blocks::BlockFacts,
        pos: hybrid_base::BlockPos,
    ) -> bool {
        let slot = &mut self.climbable[Self::slot(pos)];
        if let Some((p, v)) = *slot
            && p == pos
        {
            return v;
        }
        let v = super::travel::climbable_at(level, facts, pos);
        *slot = Some((pos, v));
        v
    }

    /// The slot of `pos` in [`PushMemo::climbable`]: the blocks of a 2 × 4 × 2 box (a crowd
    /// stacked a few blocks high) get different slots.
    fn slot(pos: hybrid_base::BlockPos) -> usize {
        usize::try_from((pos.x & 1) | ((pos.z & 1) << 1) | ((pos.y & 3) << 2)).unwrap_or(0)
    }
}

// LivingEntity.isPushable checks the feet of the other entity too: a player on a climbable
// block is not pushable.
fn climbing(
    level: &crate::state::Level,
    facts: &crate::survival::blocks::BlockFacts,
    ents: &crate::state::Entities,
    id: EntityId,
    memo: &mut PushMemo,
) -> bool {
    ents.store.get(id).is_some_and(|e| {
        let p = e.pos();
        memo.climbable(
            level,
            facts,
            hybrid_base::BlockPos::containing(p.x, p.y, p.z),
        )
    })
}

/// The `pushEntities` filter of a mob candidate `o` at `pos`: `isPushable` ([`mob_pushable`]),
/// with the climbing check of the block at its feet ([`climbing`]).
#[inline]
fn mob_candidate(
    level: &crate::state::Level,
    facts: &crate::survival::blocks::BlockFacts,
    ents: &crate::state::Entities,
    (o, pos): (EntityId, Option<Vec3>),
    m: &MobData,
    memo: &mut PushMemo,
) -> bool {
    use super::super::Kind;
    // `Entity.push` does nothing with the dragon, which has `noPhysics`.
    if m.kind == Kind::EnderDragon {
        return false;
    }
    // The kinds whose `onClimbable` ignores the block at their feet.
    mob_pushable_by(ents, o, m, pos, |p| {
        let k = m.kind;
        let climbs = matches!(
            k,
            Kind::Spider
                | Kind::CaveSpider
                | Kind::Parrot
                | Kind::Phantom
                | Kind::HappyGhast
                | Kind::Ghast
        ) || k.is_abstract_horse();
        memo.feet_allow(level, facts, &ents.store, p, climbs)
    })
}

/// The entities in `aabb` the ticking mob pushes and is pushed by (`EntitySelector.pushableBy`)
/// into `ids`, in Vanilla's order. With a `limit` on the pushes (`max-entity-collisions`) only
/// the first `limit` and, for the cramming check, `crowd` that ride nothing are needed: the rest
/// of a crowd is not looked at. Whether all of them are mobs that never sleep (see
/// [`plain_pushes`]).
fn candidates(
    t: &mut Tick<'_, '_>,
    aabb: &hybrid_base::Aabb,
    ids: &mut Vec<EntityId>,
    limit: usize,
    crowd: usize,
) -> bool {
    let id = t.id;
    ids.clear();
    t.ents.store.for_each_in(aabb, false, |other| {
        if other != id {
            ids.push(other);
        }
    });
    let level = t.level;
    let mut memo = PushMemo::default();
    let mut plain = true;
    let mut keep = |o: EntityId| {
        // One look-up for the mob data and the position.
        if let Some((e, loc)) = t.ents.store.get_at(o)
            && crate::mob_kind::is_mob_kind(loc.kind)
        {
            let Some(m) = t.ents.kinds.mobs.get(loc.kind_row) else {
                return false;
            };
            let kept = mob_candidate(level, t.env.facts, t.ents, (o, Some(e.pos())), m, &mut memo);
            if kept
                && matches!(
                    m.kind,
                    super::super::Kind::Villager | super::super::Kind::Fox
                )
            {
                plain = false;
            }
            return kept;
        }
        let kept = t.ents.minecart(o).is_some()
            || t.ents.boat(o).is_some()
            || t.ents.player(o).is_some_and(|p| {
                !p.survival.is_dead_or_dying()
                    && !p.unseen()
                    && !climbing(level, t.env.facts, t.ents, o, &mut memo)
            });
        plain &= !kept;
        kept
    };
    if limit == usize::MAX || t.cx.team_push.is_some() || !t.ents.kinds.paper.is_empty() {
        ids.retain(|&o| keep(o));
        pushable::retain(t.ents, t.cx.team_push.as_ref(), id, ids);
        return plain;
    }
    let (mut kept, mut free) = (0, 0);
    for i in 0..ids.len() {
        if kept >= limit.max(1) && free >= crowd {
            break;
        }
        let o = ids[i];
        if keep(o) {
            ids[kept] = o;
            kept += 1;
            if crowd > 0 && t.ents.vehicle_of(o).is_none() {
                free += 1;
            }
        }
    }
    ids.truncate(kept);
    plain
}

/// The `maxEntityCramming` check of [`push_entities`] with the rule above 0: more than
/// `cramming_limit` that ride nothing hurt the mob, now and then. Whether it was hurt.
fn cramming(t: &mut Tick<'_, '_>, ids: &[EntityId], cramming_limit: usize) -> bool {
    if ids.len() > cramming_limit
        && t.mob().random.next_int_bounded(4) == 0
        // Passengers do not count.
        && ids
            .iter()
            .filter(|&&o| t.ents.vehicle_of(o).is_none())
            .count()
            > cramming_limit
    {
        let source = DamageSource::of(t.env.types.cramming);
        hurt_self(t, source, 6.0);
        return true;
    }
    false
}

/// `pushEntities`: pushes and is pushed by the entities in its box; too many hurt
/// (`maxEntityCramming`).
pub(super) fn push_entities(t: &mut Tick<'_, '_>) {
    let aabb = t.aabb();
    let id = t.id;
    if t.mob_ref().kind == super::super::Kind::ArmorStand {
        Game::push_minecarts(t.ents, id);
        return;
    }
    // `Bat.pushEntities` does nothing; the dragon (`noPhysics`) pushes nobody.
    if matches!(
        t.mob_ref().kind,
        super::super::Kind::Bat | super::super::Kind::EnderDragon
    ) {
        return;
    }
    let max_cramming = t.env.rules.get(Rule::MAX_ENTITY_CRAMMING);
    let cramming_limit = usize::try_from(max_cramming - 1).unwrap_or(usize::MAX);
    // `max-entity-collisions`: only the first ones push.
    let limit =
        t.cx.settings
            .max_entity_collisions
            .map_or(usize::MAX, |n| usize::try_from(n).unwrap_or(usize::MAX));
    let crowd = if max_cramming > 0 {
        cramming_limit.saturating_add(1)
    } else {
        0
    };
    let mut ids = std::mem::take(&mut t.cx.ids);
    let mut plain = candidates(t, &aabb, &mut ids, limit, crowd);
    if ids.is_empty() {
        t.cx.ids = ids;
        return;
    }
    if max_cramming > 0 && cramming(t, &ids, cramming_limit) {
        // Damage handlers may change anything the filter saw.
        plain = false;
        if !t.exists() {
            t.cx.ids = ids;
            return;
        }
    }
    // `Entity.push` does nothing while either side has `noPhysics`: a vex has it during its
    // own tick, so it only gets pushed by the others' ticks.
    if t.mob_ref().kind == super::super::Kind::Vex {
        t.cx.ids = ids;
        return;
    }
    // `!isVehicle() && isPushable()`: climbing counts for the kinds without an override.
    let kind = t.mob_ref().kind;
    let pushable_self = t.ents.passengers_of(id).is_empty()
        && crate::mob::living::mob_pushable(&t.level.chunks, t.ents, id, t.mob_ref())
        && (kind == super::super::Kind::Parrot || kind.is_abstract_horse() || !on_climbable(t));
    let root = super::super::root_vehicle(t.ents, id);
    // Only these kinds act on what they push; they and the plugins' collision handlers can
    // remove the mob during the loop.
    let golem = kind == super::super::Kind::IronGolem;
    let contact = golem || kind == super::super::Kind::SulfurCube;
    let warden = kind == super::super::Kind::Warden;
    let collide_hooked = t
        .ents
        .hooks_for(crate::hooks::EventKind::EntityCollide)
        .is_some();
    let may_vanish = contact || warden || collide_hooked;
    if plain && !may_vanish && t.ents.riding_is_empty() {
        plain_pushes(t, &ids[..limit.min(ids.len())], pushable_self);
        t.cx.ids = ids;
        return;
    }
    // The mob's own velocity while only plain pushes change it: written back before anything
    // else may read or change it (a minecart or boat push) and after the loop.
    let mut own: Option<Vec3> = None;
    for &other in ids.iter().take(limit) {
        // Paper's `EntityCollideWithEntityEvent`: cancelled, neither pushes.
        if collide_hooked && !crate::gameplay_actions::collide(t.ents, id, other) {
            continue;
        }
        if golem {
            golem_push(t, other);
        }
        // A mob is neither a minecart, a boat nor a player.
        let (is_mob, sleeping) = t.ents.mob(other).map_or((false, false), |m| {
            (
                true,
                crate::mob::fam::village::villager::is_villager_sleeping(m)
                    || crate::mob::fam::companion::fox::is_sleeping(m),
            )
        });
        if !is_mob && push_vehicle(t, other, &aabb, root, &mut own) {
            continue;
        }
        // `Entity.push`: nothing between passengers of the same vehicle; a sleeper's
        // `LivingEntity.push(this)` does nothing.
        if super::super::root_vehicle(t.ents, other) == root
            || (if is_mob {
                sleeping
            } else {
                crate::mob::living::ignores_pushes(t.ents, other)
            })
        {
            if contact {
                push_contact(t, other);
            }
            if may_vanish && !t.exists() {
                break;
            }
            continue;
        }
        let Some(o) = t.ents.store.get(other) else {
            continue;
        };
        let op = o.pos();
        let p = t.pos();
        // `other.push(this)`.
        let mut xa = p.x - op.x;
        let mut za = p.z - op.z;
        let mut dd = xa.abs().max(za.abs());
        if dd < f64::from(0.01_f32) {
            if contact {
                push_contact(t, other);
            }
            if may_vanish && !t.exists() {
                break;
            }
            continue;
        }
        dd = dd.sqrt();
        xa /= dd;
        za /= dd;
        let pow = (1.0 / dd).min(1.0);
        // `xa *= pow; xa *= 0.05F`: two roundings.
        xa = xa * pow * f64::from(0.05_f32);
        za = za * pow * f64::from(0.05_f32);
        if warden {
            // `Warden.doPush`.
            super::super::boss::warden::do_push(t, other);
        }
        // Players take the push in their server-side motion too; only one the server moves
        // itself is synced (a client moves the others).
        let synced = is_mob
            || t.ents
                .player(other)
                .is_none_or(|p| p.survival.simulate_movement);
        // `Entity.push(entity)`: each side moves only if it is pushable and carries nobody (a
        // dying mob pushes but stays where it is). `push(xa, 0.0, za)` adds 0.0 to y, which
        // turns a -0.0 into +0.0.
        if t.ents.passengers_of(other).is_empty()
            && let Some(mut e) = t.ents.store.get_mut(other)
        {
            let v = e.as_ref().velocity();
            e.set_velocity(Vec3::new(v.x - xa, v.y + 0.0, v.z - za));
            if synced {
                e.set_flags(EntityFlags::HAS_IMPULSE, true);
            }
        }
        if pushable_self {
            let v = own.get_or_insert_with(|| t.velocity());
            *v = Vec3::new(v.x + xa, v.y + 0.0, v.z + za);
            if may_vanish {
                write_own(t, &mut own);
            }
        }
        if contact {
            push_contact(t, other);
        }
        if may_vanish && !t.exists() {
            break;
        }
    }
    write_own(t, &mut own);
    t.cx.ids = ids;
}

/// The loop of [`push_entities`] when every candidate is a mob that never sleeps, nothing rides
/// anything and neither the ticking mob nor a plugin acts on a push: each pair only moves apart
/// (`Entity.push`), with one look-up of the other entity.
fn plain_pushes(t: &mut Tick<'_, '_>, ids: &[EntityId], pushable_self: bool) {
    let p = t.pos();
    let mut own: Option<Vec3> = None;
    for &other in ids {
        let Some(mut e) = t.ents.store.get_mut(other) else {
            continue;
        };
        let op = e.as_ref().pos();
        // `other.push(this)`, as in [`push_entities`].
        let mut xa = p.x - op.x;
        let mut za = p.z - op.z;
        let mut dd = xa.abs().max(za.abs());
        if dd < f64::from(0.01_f32) {
            continue;
        }
        dd = dd.sqrt();
        xa /= dd;
        za /= dd;
        let pow = (1.0 / dd).min(1.0);
        xa = xa * pow * f64::from(0.05_f32);
        za = za * pow * f64::from(0.05_f32);
        let v = e.as_ref().velocity();
        e.set_velocity(Vec3::new(v.x - xa, v.y + 0.0, v.z - za));
        e.set_flags(EntityFlags::HAS_IMPULSE, true);
        if pushable_self {
            let v = own.get_or_insert_with(|| t.velocity());
            *v = Vec3::new(v.x + xa, v.y + 0.0, v.z + za);
        }
    }
    write_own(t, &mut own);
}

/// The push of the ticking mob and `other` if `other` is a minecart or a boat (whether it is).
fn push_vehicle(
    t: &mut Tick<'_, '_>,
    other: EntityId,
    aabb: &hybrid_base::Aabb,
    root: EntityId,
    own: &mut Option<Vec3>,
) -> bool {
    let id = t.id;
    if t.ents.minecart(other).is_some() {
        write_own(t, own);
        // `AbstractMinecart.push(this)`.
        Game::push_by(t.ents, other, id);
    } else if t.ents.boat(other).is_some() {
        write_own(t, own);
        // `AbstractBoat.push(this)`: a mob whose bottom is not above the boat's pushes and is
        // pushed (`Entity.push`: not a passenger of the same vehicle).
        let below = t
            .ents
            .store
            .get(other)
            .is_some_and(|b| aabb.min_y <= b.aabb().min_y);
        if below && super::super::root_vehicle(t.ents, other) != root {
            Game::push_apart(t.ents, other, id);
        }
    } else {
        return false;
    }
    push_contact(t, other);
    true
}

/// Writes the velocity [`push_entities`] keeps for the mob back, with the impulse its pushes
/// give it.
fn write_own(t: &mut Tick<'_, '_>, own: &mut Option<Vec3>) {
    if let Some(v) = own.take() {
        t.set_velocity(v);
        t.core_mut().set_flags(EntityFlags::HAS_IMPULSE, true);
    }
}

/// Contact damage after `doPush`, including a cube pushed by a golem.
fn push_contact(t: &mut Tick<'_, '_>, other: EntityId) {
    if t.mob_ref().kind == super::super::Kind::IronGolem {
        super::super::fam::undead::cubes::pushed_by_golem(t, other);
    } else if t.mob_ref().kind == super::super::Kind::SulfurCube {
        let id = t.id;
        super::super::fam::undead::cubes::contact_damage(t.level, t.ents, t.env, t.cx, id, other);
    }
}

/// The end of `Player.aiStep` after [`crate::survival::player::do_tick_ai`]: the riptide hit,
/// `pushEntities` and `touch` (the cubes, then what `touch_more` touches) from where the player's
/// server-side travel took it ([`crate::survival::player::Survival::server_step`]), then the
/// player goes back where it was (`ServerGamePacketListenerImpl.tickPlayer` puts it back
/// where its client's validated movement has it).
pub fn player_ai_step_end(
    level: &crate::state::Level,
    ents: &mut super::super::Entities,
    env: &mut crate::state::context::Env<'_>,
    cx: &mut super::super::MobContext,
    player: EntityId,
    touch_more: impl FnOnce(&mut super::super::Entities, &hybrid_base::Aabb),
) {
    // `LivingEntity.tick` skips the whole `aiStep` of a player `tickDeath` removed.
    let Some(p) = ents.player(player).filter(|p| !p.survival.removed) else {
        return;
    };
    let spectator = p.unseen();
    let step = p.survival.server_step;
    let Some(home) = ents.store.get(player).map(|e| e.pos()) else {
        return;
    };
    if step != Vec3::ZERO
        && let Some(mut e) = ents.store.get_mut(player)
    {
        e.set_pos(home + step);
    }
    // The entity stands at the step itself meanwhile.
    let at_step = ents
        .player_mut(player)
        .map(|p| std::mem::replace(&mut p.survival.at_server_step, false));
    // `autoSpinAttackTicks`: `checkAutoSpinAttack` before `pushEntities`.
    Game::check_spin_attack(level, ents, env, cx, player);
    // `Entity.push` does nothing for a spectator (`noPhysics`).
    if !spectator {
        player_push_entities(level, env.facts, ents, cx.team_push.as_ref(), player);
    }
    let touches = !spectator && ents.player(player).is_some_and(|p| p.survival.health > 0.0);
    if touches
        && let Some(reach) = ents
            .store
            .get(player)
            .map(|e| player_touch_area(ents, player, e.aabb()))
    {
        super::super::fam::undead::cubes::player_touch(level, ents, env, cx, player, &reach);
        touch_more(ents, &reach);
    }
    if step != Vec3::ZERO
        && let Some(mut e) = ents.store.get_mut(player)
    {
        e.set_pos(home);
    }
    if let (Some(at), Some(p)) = (at_step, ents.player_mut(player)) {
        p.survival.at_server_step = at;
    }
    // `Player.aiStep` ends with `handleShoulderEntities`.
    let mut ids = std::mem::take(&mut cx.ids);
    crate::survival::shoulder::handle(ents, env, player, &mut ids);
    cx.ids = ids;
}

/// The area `Player.aiStep` touches entities in, for a player whose box is `own`: a
/// passenger of a vehicle that is not removed touches the box spanning it and its vehicle,
/// grown by (1, 0, 1); any other player its box grown by (1, 0.5, 1).
pub fn player_touch_area(
    ents: &super::super::Entities,
    player: EntityId,
    own: hybrid_base::Aabb,
) -> hybrid_base::Aabb {
    match ents
        .vehicle_of(player)
        .and_then(|v| ents.store.get(v))
        .map(|v| v.aabb())
    {
        Some(b) => hybrid_base::Aabb::new(
            own.min_x.min(b.min_x),
            own.min_y.min(b.min_y),
            own.min_z.min(b.min_z),
            own.max_x.max(b.max_x),
            own.max_y.max(b.max_y),
            own.max_z.max(b.max_z),
        )
        .inflate(1.0, 0.0, 1.0),
        None => own.inflate(1.0, 0.5, 1.0),
    }
}

/// `LivingEntity.pushEntities` of a player ([`player_ai_step_end`]): it pushes and is pushed
/// by the mobs, minecarts and players in its box.
pub fn player_push_entities(
    level: &crate::state::Level,
    facts: &crate::survival::blocks::BlockFacts,
    ents: &mut super::super::Entities,
    teams: Option<&crate::scoreboard::TeamPush>,
    player: EntityId,
) {
    let Some(aabb) = ents.store.get(player).map(|e| e.aabb()) else {
        return;
    };
    let mut ids = Vec::new();
    ents.store.for_each_in(&aabb, false, |other| {
        if other != player {
            ids.push(other);
        }
    });
    // `isPassengerOfSameVehicle`: neither its vehicle nor what rides with it.
    let root = super::super::root_vehicle(ents, player);
    let mut memo = PushMemo::default();
    ids.retain(|&o| {
        if super::super::root_vehicle(ents, o) == root {
            return false;
        }
        ents.mob(o).is_some_and(|m| {
            let pos = ents.store.get(o).map(|e| e.pos());
            mob_candidate(level, facts, ents, (o, pos), m, &mut memo)
        }) || ents.minecart(o).is_some()
            || ents.player(o).is_some_and(|p| {
                !p.survival.is_dead_or_dying()
                    && !p.unseen()
                    && !climbing(level, facts, ents, o, &mut memo)
            })
    });
    pushable::retain(ents, teams, player, &mut ids);
    // `isPushable()` of the player itself: a dead or dying one still pushes the others but
    // stays where it is (`Entity.push` moves only a pushable side).
    let pushable_self = ents.player(player).is_some_and(|p| {
        !p.survival.is_dead_or_dying()
            && !p.unseen()
            && !climbing(level, facts, ents, player, &mut memo)
    });
    for other in ids {
        if ents.minecart(other).is_some() {
            Game::push_by(ents, other, player);
            continue;
        }
        // A sleeper's `LivingEntity.push(player)` does nothing.
        if crate::mob::living::ignores_pushes(ents, other) {
            continue;
        }
        let (Some(o), Some(p)) = (ents.store.get(other), ents.store.get(player)) else {
            continue;
        };
        // `other.push(player)`.
        let (op, pp) = (o.pos(), p.pos());
        let mut xa = pp.x - op.x;
        let mut za = pp.z - op.z;
        let mut dd = xa.abs().max(za.abs());
        if dd < f64::from(0.01_f32) {
            continue;
        }
        dd = dd.sqrt();
        xa /= dd;
        za /= dd;
        let pow = (1.0 / dd).min(1.0);
        // `xa *= pow; xa *= 0.05F`: two roundings.
        xa = xa * pow * f64::from(0.05_f32);
        za = za * pow * f64::from(0.05_f32);
        // A player its client moves takes the push in its server-side motion; only one the
        // server moves itself is synced.
        let synced = ents
            .player(other)
            .is_none_or(|p| p.survival.simulate_movement);
        // Each side moves only if it carries nobody (`!isVehicle()`).
        for (id, x, z, sync) in [(other, -xa, -za, synced), (player, xa, za, true)] {
            if (id != player || pushable_self)
                && ents.passengers_of(id).is_empty()
                && let Some(mut e) = ents.store.get_mut(id)
            {
                let v = e.as_ref().velocity();
                e.set_velocity(Vec3::new(v.x + x, v.y + 0.0, v.z + z));
                if sync {
                    e.set_flags(EntityFlags::HAS_IMPULSE, true);
                }
            }
        }
    }
}

/// `isPushable` of an entity in the mob store (`LivingEntity.isPushable` and the kinds'
/// overrides): a living entity outside entity-ticking chunks is not pushed and pushes nobody
/// in the others' `pushEntities`. A climbing spider (`Spider.onClimbable`) is not pushable
/// either; a `#climbable` block at the feet is the caller's (only the ticking mob checks it).
pub fn mob_pushable(
    chunks: &hybrid_world::chunks::Chunks,
    ents: &Entities,
    id: EntityId,
    m: &MobData,
) -> bool {
    let pos = ents.store.get(id).map(|e| e.pos());
    mob_pushable_by(ents, id, m, pos, |p| {
        is_position_entity_ticking(chunks, &ents.store, p)
    })
}

/// [`mob_pushable`] of the mob at `pos`, with `entity_ticking` saying whether a position is
/// entity ticking.
#[inline]
fn mob_pushable_by(
    ents: &Entities,
    id: EntityId,
    m: &MobData,
    pos: Option<Vec3>,
    entity_ticking: impl FnOnce(Vec3) -> bool,
) -> bool {
    use crate::mob::Kind;
    match m.kind {
        Kind::ArmorStand | Kind::Bat => false,
        Kind::Parrot => true,
        // `AbstractHorse.isPushable`: not while carrying someone.
        k if k.is_abstract_horse() => ents.passengers_of(id).is_empty(),
        k => {
            m.is_alive()
                && !(matches!(k, Kind::Spider | Kind::CaveSpider) && m.climbing)
                && pos.is_some_and(entity_ticking)
                && (k != Kind::Creaking || crate::mob::fam::mount::creaking::can_move(m))
                && (k != Kind::Warden
                    || !crate::mob::boss::warden::is_digging_or_emerging(ents, id))
        }
    }
}

/// `LivingEntity.push(Entity)` does nothing while the entity sleeps (`isSleeping`: a villager
/// in bed, a sleeping fox, a player in bed): another's `doPush` moves neither of them.
pub fn ignores_pushes(ents: &Entities, id: EntityId) -> bool {
    if let Some(m) = ents.mob(id) {
        return crate::mob::fam::village::villager::is_villager_sleeping(m)
            || crate::mob::fam::companion::fox::is_sleeping(m);
    }
    ents.player(id)
        .is_some_and(|p| p.survival.sleeping_pos.is_some())
}
