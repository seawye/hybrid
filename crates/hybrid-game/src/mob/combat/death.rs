//! Totems and death of mobs: drops, experience and wither roses.

use super::super::living::event;
use super::super::{Kind, MobContext, kinds};
use super::carried;
use super::rewards::{equipment_drop_chances, mob_experience};
use super::{
    attacker_name, blame, dying, entity_source, named_table_loot, names, source_names, table_loot,
};
use crate::advancements::trigger::{Event, TriggerKind};
use crate::advancements::view;
use crate::item::ItemStack;
use crate::output::Effect;
use crate::rules::Rule;
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;
use crate::state::damage::DamageSource;
use hybrid_base::Vec3;
use hybrid_base::random::RandomSource;
use hybrid_gamedata::advancements::predicate::EntityView;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::EntityEvent;
use hybrid_world::entity::{EntityId, Pose};
use names::mob_name;

/// `checkTotemDeathProtection` of a dying mob: a death protection item in a hand is used up
/// and the mob lives on with one health point.
pub(super) fn mob_totem(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    kind: crate::state::damage::DamageKind,
) -> bool {
    use crate::item::EquipmentSlot;
    let env_data = env.data;
    if !crate::totem::can_protect(env.types, kind) {
        return false;
    }
    let Some(m) = ents.mob(target) else {
        return false;
    };
    let hand = crate::totem::protecting_hand(
        env_data,
        m.equipment.get(EquipmentSlot::MainHand),
        m.equipment.get(EquipmentSlot::OffHand),
    );
    let kind_name = m.kind.type_id().name();
    // Plugins hear of every death a totem could prevent, refused beforehand without one.
    let saved = match ents.store.get(target).map(|e| e.uuid()) {
        Some(uuid) => env.hooks.entity_resurrect(
            crate::hooks::HookWorld::split(level, ents),
            uuid,
            kind_name,
            hand.is_none(),
        ),
        None => hand.is_some(),
    };
    if !saved {
        return false;
    }
    let Some((slot, effects)) = hand else {
        // allowed by a plugin without a totem: one health point, nothing used up
        if let Some(m) = ents.mob_mut(target) {
            m.health = 1.0;
        }
        return true;
    };
    if let Some(m) = ents.mob_mut(target) {
        let mut stack = m.equipment.get(slot).clone();
        stack.shrink(1);
        m.equipment.set(slot, stack);
        m.health = 1.0;
    }
    // `DeathProtection.applyEffects`: every effect in order, drawing from the mob's random.
    for effect in &effects {
        use crate::effect::consume::ConsumeEffect;
        match effect {
            &ConsumeEffect::Teleport(diameter, particles) => {
                crate::mob::teleport::consume_teleport(
                    level,
                    ents,
                    env,
                    cx,
                    target,
                    f64::from(diameter),
                    particles,
                );
            }
            ConsumeEffect::PlaySound(s) => {
                let source = ents.mob(target).map(super::super::MobData::sound_source);
                if let (Some(at), Some(source)) = (ents.store.get(target).map(|e| e.pos()), source)
                {
                    crate::totem::play_consume_sound(env.seeds, env.out, at, s, source);
                }
            }
            _ => {
                let Some(m) = ents.mob_mut(target) else {
                    break;
                };
                let kind = m.kind.type_id();
                // `ApplyStatusEffectsConsumeEffect`: one roll of the mob's random.
                let roll =
                    matches!(effect, ConsumeEffect::Apply(..)).then(|| m.random.next_float());
                crate::effect::living::with_host(level, ents, env, cx, target, |host| {
                    crate::effect::consume::apply_status(env_data, effect, kind, host, &mut || {
                        roll.unwrap_or(0.0)
                    });
                });
            }
        }
    }
    if let Some(mut e) = ents.store.get_mut(target) {
        e.mark_data_dirty();
    }
    if let Some(network_id) = ents.store.get(target).map(|e| e.network_id().0) {
        crate::totem::animation(env.out, target, network_id);
    }
    ents.equipment_updates.push(target);
    true
}

/// `blameSourceForDamage(source)` and `die(source)` of a mob killed without damage (a
/// creaking whose heart was broken).
pub fn blame_and_die(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    source: DamageSource,
) {
    blame(env.data, ents, env.types, target, &source);
    die(level, ents, env, cx, target, source, false);
}

/// `die` before anything of the death happens: what the kinds do first, and the plugins' event.
/// The mob's kind and what the plugins let drop (`None` when none was asked); `None` when it does
/// not die.
fn begin(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    source: DamageSource,
    loud: bool,
) -> Option<(Kind, Option<dying::Planned>)> {
    let asked = ents
        .hooks_for(crate::hooks::EventKind::EntityDying)
        .is_some();
    if loud && !asked {
        let sound = ents
            .mob(target)
            .map(|m| kinds::death_sound(level.game_data(), m));
        if let Some(sound) = sound {
            super::mob_sound(ents, env, target, sound);
        }
    }
    let m = ents.mob(target)?;
    if m.removed || m.dead {
        return None;
    }
    let mob_kind = m.kind;
    // `TamableAnimal.die`: the death message goes to the owner first.
    tame_death_message(ents, env, target, source);
    if mob_kind.family() != super::super::Family::Classic {
        let mut h = super::super::fam::Hurt {
            level,
            ents,
            env,
            cx,
            target,
            source,
        };
        super::super::fam::on_dying(&mut h, mob_kind);
    }
    if !asked {
        return Some((mob_kind, None));
    }
    let planned = dying::plan(level, ents, env, cx, target, &source, loud)?;
    Some((mob_kind, Some(planned)))
}

/// `LivingEntity.die` of a mob; `loud`: with its death sound.
pub(super) fn die(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    source: DamageSource,
    loud: bool,
) {
    let Some((mob_kind, planned)) = begin(level, ents, env, cx, target, source, loud) else {
        return;
    };
    let Some(m) = ents.mob_mut(target) else {
        return;
    };
    m.dead = true;
    death_hook(level, ents, env, target, &source);
    if mob_kind.family() != super::super::Family::Classic {
        let mut h = super::super::fam::Hurt {
            level,
            ents,
            env,
            cx,
            target,
            source,
        };
        super::super::fam::on_die(&mut h, mob_kind);
    }
    if ents.mob(target).is_none() {
        return;
    }
    if let Some(cause) = source.cause
        && let Some(p) = ents.player_mut(cause)
    {
        // `awardKillScore`.
        p.survival.score = p.survival.score.saturating_add(1);
    }
    let Some(e) = ents.store.get(target) else {
        return;
    };
    let pos = e.pos();
    let network_id = e.network_id().0;
    let victim_uuid = e.uuid();
    let victim_kind = e.kind();
    // `getKillCredit().awardKillScore(this, source)`: the player that hurt it last (here or in
    // another world), else the last attacking mob.
    let (credit, remote) = kill_credit(ents, target);
    // `ServerPlayer.awardKillScore`: `PLAYER_KILLED_ENTITY` of the player with the credit,
    // before the death loot (the victim still wears its equipment), also in another world.
    player_killed_entity(ents, env, target, &source, credit, mob_kind, pos);
    remote_kill(ents, env, target, &source, remote);
    // `Creeper.killedEntity`: a charged creeper's kill drops `charged_creeper/root` (the
    // mob heads) once.
    if planned.is_none() {
        let heads = charged_creeper_heads(level, ents, env, target, &source);
        spawn_items(env, pos, heads);
    }
    // `gameEvent(ENTITY_DIE)`: a sculk catalyst nearby takes the experience
    // (`CatalystListener`, `skipDropExperience`); vibration listeners hear the death.
    let consumed = crate::block::sculk_catalyst::catalyst_near(level, pos);
    // `getExperienceReward` draws from the mob's random: only where Vanilla asks for it, a sculk
    // catalyst at the death, else `dropExperience` after the loot.
    let reward = if consumed {
        reward(level, ents, env, target, &source)
    } else {
        0
    };
    if consumed && reward > 0 {
        sculk_catalyst_advancement(ents, env, target, mob_kind, pos);
    }
    if consumed {
        cx.actions.push(super::super::WorldAction::Level(
            super::super::boss::warden::LevelAction::SculkDeath {
                pos,
                experience: reward,
            },
        ));
    }
    cx.actions.push(super::super::WorldAction::Level(
        super::super::boss::warden::LevelAction::GameEvent {
            event: crate::game_events::events().entity_die,
            pos,
            context: crate::level::game_event::GameEventContext::of(Some(target)),
        },
    ));
    // `dropAllDeathLoot`: the loot table, then the experience, drawn after the loot (item
    // entities use their own random).
    let (mut drops, mut experience, emptied, carried) = if let Some(p) = planned {
        dying::empty_slots(ents, target, &p.emptied);
        (p.drops, p.experience, p.emptied, p.carried)
    } else {
        let (drops, emptied, carried) = all_loot(level, ents, env, target, &source);
        (drops, -1, emptied, carried)
    };
    unequipped(ents, env, cx, target, pos, &emptied);
    if consumed {
        experience = 0;
    } else if experience < 0 {
        experience = self::experience(level, ents, env, target, &source);
    }
    let killer = credit.or(source.cause);
    let killer_uuid = killer
        .and_then(|id| ents.store.get(id))
        .map(|e| e.uuid())
        .or(remote.or(source.remote).map(|r| r.uuid))
        .unwrap_or(0);
    if let Some(hooks) = ents.hooks_for(crate::hooks::EventKind::EntityDrops)
        && let Some(e) = ents.store.get(target)
    {
        let mut ev = crate::hooks::Event {
            entity: e.uuid(),
            entity_type: e.kind().name().to_owned(),
            other: source
                .cause
                .and_then(|c| ents.store.get(c))
                .map(|c| c.uuid())
                .or(source.remote.map(|r| r.uuid))
                .unwrap_or(0),
            key: env.types.get(source.kind).id.clone(),
            item: crate::hooks::items_snbt(&drops),
            value: i64::from(experience),
            to: crate::hooks::Place::at(pos),
            ..crate::hooks::Event::new(crate::hooks::EventKind::EntityDrops)
        };
        hooks.event_entities(Some(level), ents, &mut ev);
        if let Some(new) = crate::hooks::drops_out(&ev) {
            drops = new;
        }
        experience = crate::hooks::experience_value(ev.value);
    }
    carried::clear(ents, env, target, carried);
    spawn_death_drops(env, victim_uuid, killer_uuid, pos, drops, experience);
    create_wither_rose(level, ents, env, cx, pos, credit);
    let victim = if ents.store.detached(target) {
        None
    } else {
        ents.store.get_mut(target)
    };
    env.out.push(Effect::Died {
        victim: target,
        removed_victim: victim.is_none().then_some((victim_uuid, victim_kind)),
        killer,
        killer_kind: None,
        message: None,
    });
    let Some(mut victim) = victim else {
        return;
    };
    victim.set_pose(Pose::Dying);
    env.out.push(Effect::Tracking {
        entity: target,
        with_self: false,
        packet: SharedPacket::of(&EntityEvent {
            entity_id: network_id,
            event: event::DEATH,
        }),
    });
    env.out.push(Effect::DyingPose(target));
}

/// `TamableAnimal.die`: the death message of a tame mob goes to its owner.
fn tame_death_message(ents: &Entities, env: &mut Env<'_>, target: EntityId, source: DamageSource) {
    if let Some(m) = ents.mob(target)
        && m.tame
        && matches!(
            m.kind,
            Kind::Wolf | Kind::Cat | Kind::Parrot | Kind::Nautilus | Kind::ZombieNautilus
        )
        && env.rules.bool(Rule::SHOW_DEATH_MESSAGES)
    {
        let name = attacker_name(ents, env, target).map_or_else(|| mob_name(m), |a| a.name);
        // `getKillCredit`.
        let credit = kill_credit(ents, target)
            .0
            .and_then(|c| attacker_name(ents, env, c))
            .map(|a| a.name);
        if let Some(owner) =
            super::super::tame::owner_of(ents, m).filter(|&o| ents.player(o).is_some())
        {
            let mut tracker = crate::survival::combat::CombatTracker::default();
            tracker.record_damage(
                crate::survival::combat::CombatEntry::new(
                    &source,
                    0.0,
                    None,
                    0.0,
                    source_names(ents, env, &source),
                ),
                0,
                false,
                false,
            );
            env.out.push(Effect::To {
                player: owner,
                packet: SharedPacket::of(
                    &hybrid_protocol::packets::play::clientbound::SystemChat {
                        content: tracker.death_message(env.types, name, credit),
                        overlay: false,
                    },
                ),
            });
        }
    }
}

/// `Creeper.killedEntity`: a charged creeper's kill drops `charged_creeper/root` (the mob
/// heads) once.
pub(super) fn charged_creeper_heads(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    target: EntityId,
    source: &DamageSource,
) -> Vec<ItemStack> {
    let Some(cause) = source.cause.filter(|_| env.rules.bool(Rule::MOB_DROPS)) else {
        return Vec::new();
    };
    let charged = ents.mob(cause).is_some_and(|c| {
        c.kind == Kind::Creeper && {
            let s = super::super::fam::classic::creeper(c);
            s.powered && !s.dropped_skulls
        }
    });
    if !charged {
        return Vec::new();
    }
    let mut heads = named_table_loot(
        level,
        ents,
        env,
        target,
        source,
        hybrid_data::names::loot_table::CHARGED_CREEPER_ROOT,
        0,
    )
    .unwrap_or_default();
    heads.retain(|s| !s.is_empty());
    if !heads.is_empty()
        && let Some(c) = ents.mob_mut(cause)
    {
        super::super::fam::classic::creeper_mut(c).dropped_skulls = true;
    }
    heads
}

/// `shouldDropExperience`: `Monster` and `Hoglin` give experience as babies too.
fn gives_experience(ents: &Entities, target: EntityId) -> bool {
    ents.mob(target)
        .is_some_and(|m| !m.baby || m.kind.is_monster())
}

/// `getExperienceReward`, drawn from the mob's random.
fn reward(
    level: &Level,
    ents: &mut Entities,
    env: &Env<'_>,
    target: EntityId,
    source: &DamageSource,
) -> i32 {
    let base = ents.mob_mut(target).map_or(0, kinds::experience_reward);
    if gives_experience(ents, target) {
        let (data, killer) = (env.data, source.cause);
        mob_experience(data, Some(level), ents, env.types, target, killer, base)
    } else {
        0
    }
}

/// The experience a mob drops: none unless a player hurt it lately.
pub(super) fn experience(
    level: &Level,
    ents: &mut Entities,
    env: &Env<'_>,
    target: EntityId,
    source: &DamageSource,
) -> i32 {
    let by_player = ents
        .mob(target)
        .is_some_and(|m| m.last_hurt_by_player_time > 0);
    if by_player && gives_experience(ents, target) && env.rules.bool(Rule::MOB_DROPS) {
        reward(level, ents, env, target, source)
    } else {
        0
    }
}

/// `dropAllDeathLoot`: everything the mob drops. The slots it comes from are empty, but nobody
/// heard of it yet ([`unequipped`]); what it carries is still there ([`carried::clear`]).
pub(super) fn all_loot(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    target: EntityId,
    source: &DamageSource,
) -> (Vec<ItemStack>, dying::Emptied, carried::Dropped) {
    let mut emptied = Vec::new();
    let mut drops = fox_mouth_item(ents, target, &mut emptied);
    // `shouldDropLoot`: `Monster` drops as a baby too (the hoglin is an animal).
    let drops_loot = env.rules.bool(Rule::MOB_DROPS)
        && ents
            .mob(target)
            .is_some_and(|m| !m.baby || m.kind.is_monster() && m.kind != Kind::Hoglin);
    if drops_loot {
        drops.extend(death_loot(level, ents, env, target, source, &mut emptied));
    }
    let carried = carried::add_drops(level, ents, target, drops_loot, &mut drops);
    (drops, emptied, carried)
}

/// `CatalystListener.tryAwardItSpreadsAdvancement` of a mob's death.
fn sculk_catalyst_advancement(
    ents: &mut Entities,
    env: &Env<'_>,
    target: EntityId,
    mob_kind: Kind,
    pos: Vec3,
) {
    // `CatalystListener.tryAwardItSpreadsAdvancement`: the player that hurt it last, with
    // the damage source before the killing blow (else a player attack).
    let last = ents.mob(target).and_then(|m| {
        m.last_hurt_by_mob
            .filter(|&p| ents.player(p).is_some())
            .map(|p| (p, m.last_damage_source(env.game_time)))
    });
    if let Some((player, last_kind)) = last {
        let types = env.types;
        let kind = TriggerKind::KILL_MOB_NEAR_SCULK_CATALYST;
        view::fire(ents, player, kind, |ents| {
            let blow = match last_kind {
                Some(k) => DamageSource::of(k),
                None => entity_source(ents, types.player_attack, player, player),
            };
            let victim = view::snapshot(env.data, ents, target)
                .unwrap_or_else(|| Box::new(EntityView::new(mob_kind.name(), pos)));
            Event::Killed(
                kind,
                victim,
                Box::new(view::damage_view(env.data, ents, types, &blow)),
            )
        });
    }
}

/// `setItemSlot(slot, EMPTY)` of the slots a death emptied: `onEquipItem` posts the unequip
/// game event (an empty slot makes no sound), and a skeleton reassesses its weapon goal at once
/// (no bow, no bow goal).
fn unequipped(
    ents: &mut Entities,
    env: &Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    pos: Vec3,
    emptied: &dying::Emptied,
) {
    let Some(m) = ents.mob_mut(target).filter(|_| !emptied.is_empty()) else {
        return;
    };
    for (slot, old) in emptied {
        let equipped = crate::equip::mob_on_equip(m, *slot, old, &ItemStack::EMPTY);
        if let Some(event) = equipped.event {
            cx.actions.push(super::super::WorldAction::Level(
                super::super::boss::warden::LevelAction::GameEvent {
                    event,
                    pos,
                    context: crate::level::game_event::GameEventContext::of(Some(target)),
                },
            ));
        }
    }
    super::super::fam::undead::skeletons::reassess_due_now(m, env.difficulty);
}

/// What a dying fox holds in its mouth (`Fox.dropAllDeathLoot`), nothing for other mobs.
fn fox_mouth_item(
    ents: &mut Entities,
    target: EntityId,
    emptied: &mut dying::Emptied,
) -> Vec<ItemStack> {
    let Some((held, stack)) = ents
        .mob_mut(target)
        .and_then(super::super::fam::companion::fox::take_mouth_item)
    else {
        return Vec::new();
    };
    emptied.push((crate::item::EquipmentSlot::MainHand, held));
    // `spawnAtLocation` leaves out empty and broken stacks.
    if stack.is_empty() || crate::item::is_broken(&stack) {
        return Vec::new();
    }
    vec![stack]
}

/// `dropAllDeathLoot` of a mob: the loot table and the equipment.
fn death_loot(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    target: EntityId,
    source: &DamageSource,
    emptied: &mut dying::Emptied,
) -> Vec<ItemStack> {
    let killed_by_player = ents
        .mob(target)
        .is_some_and(|m| m.last_hurt_by_player_time > 0);
    let mut loot = table_loot(level, ents, env, target, source)
        .or_else(|| {
            ents.mob_mut(target)
                .map(|m| kinds::death_loot(m, killed_by_player))
        })
        .unwrap_or_default();
    // `dropCustomDeathLoot` / `dropEquipment`: the equipment (with the saddle) and the
    // enderman's block.
    // `LivingEntity.dropEquipment` drops nothing; `Mob` and the players drop theirs.
    let chances = ents
        .mob(target)
        .filter(|m| m.kind.family() != super::super::Family::Decor)
        .map(|m| m.equipment.drop_chances)
        .map(|c| equipment_drop_chances(env.data, Some(level), ents, env.types, source, c));
    if let Some(chances) = chances
        && let Some(m) = ents.mob_mut(target)
    {
        let mut slots = Vec::new();
        let before = loot.len();
        super::super::equipment::death_drops(
            env.data,
            m,
            killed_by_player,
            &chances,
            &mut loot,
            &mut slots,
        );
        let dropped = loot[before..].iter().cloned();
        emptied.extend(slots.into_iter().zip(dropped));
        if let Some(block) =
            super::super::fam::classic::try_enderman_mut(m).and_then(|e| e.carried.take())
            && let Some(item) = hybrid_data::registry::ITEM.id(block.block().info().name)
        {
            loot.push(ItemStack::new(item, 1));
        }
    }
    // `spawnAtLocation` leaves out broken stacks (an equipment drop damaged to its end).
    loot.retain(|s| !crate::item::is_broken(s));
    loot
}

/// The plugins' `entity_death` hook of a dying mob.
fn death_hook(
    level: &Level,
    ents: &Entities,
    env: &Env<'_>,
    target: EntityId,
    source: &DamageSource,
) {
    if let Some(e) = ents.store.get(target) {
        let killer = source
            .cause
            .and_then(|c| ents.store.get(c))
            .map(|c| c.uuid());
        env.hooks.entity_death(
            crate::hooks::HookWorld::split(level, ents),
            e.uuid(),
            e.kind().name(),
            &env.types.get(source.kind).id,
            killer,
        );
    }
}

/// `ServerPlayer.awardKillScore` of `remote`, the kill credit of the dying `target` in another
/// world: sent there after the tick.
fn remote_kill(
    ents: &mut Entities,
    env: &Env<'_>,
    target: EntityId,
    source: &DamageSource,
    remote: Option<crate::state::damage::RemoteCause>,
) {
    let (Some(r), Some((victim, victim_kind))) =
        (remote, ents.store.get(target).map(|e| (e.uuid(), e.kind())))
    else {
        return;
    };
    let kill = view::RemoteKill {
        killer: r.uuid,
        world: r.world,
        victim,
        victim_name: hybrid_protocol::types::Uuid(victim).to_string(),
        victim_kind,
        victim_view: view::snapshot(env.data, ents, target),
        damage: view::damage_view(env.data, ents, env.types, source),
        victim_listens: false,
    };
    ents.remote_awards.push(view::RemoteAward::Kill(kill));
}

/// `getKillCredit` of a mob: [`last_hurt_by_player`], here or in another world, else the last
/// attacking mob.
fn kill_credit(
    ents: &Entities,
    target: EntityId,
) -> (Option<EntityId>, Option<crate::state::damage::RemoteCause>) {
    let Some(m) = ents.mob(target) else {
        return (None, None);
    };
    match last_hurt_by_player(ents, m) {
        Some(LastPlayer::Here(p)) => (Some(p), None),
        Some(LastPlayer::Elsewhere(r)) => (None, Some(r)),
        // A remembered player that is not found (dead and removed) gives no credit: the mob
        // is only asked while no player is remembered.
        None if m.last_hurt_by_player_time > 0 && m.last_hurt_by_player.is_some() => (None, None),
        None => (m.last_hurt_by_mob, None),
    }
}

/// Where `getLastHurtByPlayer()` of a mob is.
pub(crate) enum LastPlayer {
    Here(EntityId),
    /// A player in another world (the owner of a projectile that hit it), with the world it is
    /// in now.
    Elsewhere(crate::state::damage::RemoteCause),
}

/// `getLastHurtByPlayer()` of a mob while remembered: a player of this world, or one in another
/// world that hit it through a projectile, as the same player object (wherever it went since,
/// while it is online).
pub(crate) fn last_hurt_by_player(
    ents: &Entities,
    m: &crate::state::MobData,
) -> Option<LastPlayer> {
    if m.last_hurt_by_player_time <= 0 {
        return None;
    }
    // `EntityReference.getEntity`: a dead player that `tickDeath` removed from the level is
    // not found (until it respawns), so its kill drops no `killed_by_player` loot.
    let removed = |id| ents.player(id).is_some_and(|p| p.survival.removed);
    if let Some(p) = m.last_hurt_by_player {
        return (!removed(p)).then_some(LastPlayer::Here(p));
    }
    let r = *m.last_hurt_by_remote.as_deref()?;
    let here = ents.store.by_uuid(r.uuid).filter(|&id| {
        let (Some(e), Some(p)) = (ents.store.get(id), ents.player(id)) else {
            return false;
        };
        !p.survival.removed
            && crate::state::presence::life(e.network_id().0, p.connection.presence.lives())
                == r.life
    });
    if let Some(id) = here {
        return Some(LastPlayer::Here(id));
    }
    let now = ents.elsewhere.find(r.uuid).filter(|p| p.life() == r.life)?;
    Some(LastPlayer::Elsewhere(crate::state::damage::RemoteCause {
        world: now.world,
        ..r
    }))
}

/// `ServerPlayer.awardKillScore`: `PLAYER_KILLED_ENTITY` of the player with the credit.
fn player_killed_entity(
    ents: &mut Entities,
    env: &Env<'_>,
    target: EntityId,
    source: &DamageSource,
    credit: Option<EntityId>,
    mob_kind: Kind,
    pos: Vec3,
) {
    if let Some(player) = credit
        .or(source.cause)
        .filter(|&k| k != target && ents.player(k).is_some())
    {
        let types = env.types;
        view::fire(ents, player, TriggerKind::PLAYER_KILLED_ENTITY, |ents| {
            let victim = view::snapshot(env.data, ents, target)
                .unwrap_or_else(|| Box::new(EntityView::new(mob_kind.name(), pos)));
            Event::Killed(
                TriggerKind::PLAYER_KILLED_ENTITY,
                victim,
                Box::new(view::damage_view(env.data, ents, types, source)),
            )
        });
    }
}

/// `spawnAtLocation` of a death's stacks.
pub(super) fn spawn_items(env: &mut Env<'_>, pos: Vec3, drops: Vec<ItemStack>) {
    for stack in drops {
        // `spawnAtLocation`: an item entity with the default random motion.
        let (uuid, y_rot, velocity, item_random) = crate::seeds::new_item_entity(env.seeds);
        env.out.push(Effect::DropItem {
            dropper: None,
            random: item_random,
            uuid,
            pos,
            velocity,
            y_rot,
            pickup_delay: 10,
            stack,
        });
    }
}

/// `dropAllDeathLoot` of a mob: the item entities of the drops, then the experience orbs.
fn spawn_death_drops(
    env: &mut Env<'_>,
    target: u128,
    killer: u128,
    pos: Vec3,
    drops: Vec<ItemStack>,
    experience: i32,
) {
    spawn_items(env, pos, drops);
    if experience > 0 {
        let cause = crate::output::orb_cause(
            crate::hooks::codes::xp_orb_reason::ENTITY_DEATH,
            target,
            killer,
        );
        env.out.push(Effect::Experience {
            pos,
            amount: experience,
            cause,
        });
    }
}

/// `LivingEntity.createWitherRose`: a victim of the wither leaves a wither rose, planted
/// where it died if `mob_griefing` allows and the rose survives there, else as an item.
pub fn create_wither_rose(
    level: &Level,
    ents: &Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    pos: Vec3,
    killer: Option<EntityId>,
) {
    use hybrid_data::block::ids;
    if !killer.is_some_and(|k| ents.mob(k).is_some_and(|m| m.kind == Kind::Wither)) {
        return;
    }
    let block_pos = hybrid_base::BlockPos::new(
        hybrid_base::math::floor(pos.x),
        hybrid_base::math::floor(pos.y),
        hybrid_base::math::floor(pos.z),
    );
    let rose = ids::WITHER_ROSE.default_state();
    if env.rules.bool(Rule::MOB_GRIEFING)
        && level.block(block_pos).is_air()
        && crate::block::place::can_survive(env.data, rose, block_pos, level)
    {
        cx.actions.push(super::super::WorldAction::SetBlock(
            block_pos,
            rose,
            crate::level::update::ALL,
        ));
        return;
    }
    let Some(item) = hybrid_data::registry::ITEM.id(hybrid_data::names::item::WITHER_ROSE) else {
        return;
    };
    let (uuid, y_rot, velocity, item_random) = crate::seeds::new_item_entity(env.seeds);
    env.out.push(Effect::DropItem {
        dropper: None,
        random: item_random,
        uuid,
        pos,
        velocity,
        y_rot,
        pickup_delay: 0,
        stack: ItemStack::new(item, 1),
    });
}

/// `ExperienceOrb.award`: the world splits `amount` into orbs from the [`Effect::Experience`].
pub fn award_experience(env: &mut Env<'_>, pos: Vec3, amount: i32) {
    let cause = crate::output::OrbCause::default();
    env.out.push(Effect::Experience { pos, amount, cause });
}
