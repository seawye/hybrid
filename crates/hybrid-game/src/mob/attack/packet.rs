//! A packet hit that releases the level to the damage event between filtering and applying it.

use super::{
    Entities, EntityId, Env, Level, MobContext, PlayerHit, PreparedHit, combat, finish_hit,
    post_piercing_attack, prepare_attack, step_player_hurt,
};
use crate::hooks::{DamageWorld, GameHooks};
use crate::survival::{DamageTypes, PlayerHurt, lend_player, player};

#[derive(Debug)]
enum Target {
    Mob(Box<combat::MobHurt>),
    Player(Box<PlayerHurt>),
}

/// A hit in progress on the world's own thread.
#[derive(Debug)]
pub struct PacketAttack {
    hit: PreparedHit,
    attacker: u128,
    victim: u128,
    damage: Target,
}

impl PacketAttack {
    /// Start a living target's hit. A refused hit finishes here without a damage event.
    pub fn start(
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
        attacker: EntityId,
        target: EntityId,
    ) -> Option<Self> {
        let hit = prepare_attack(level, ents, env, cx, attacker, target)?;
        let uuid = ents.store.get(attacker)?.uuid();
        let victim = ents.store.get(target)?.uuid();
        let damage = if ents.mob(target).is_some() {
            Target::Mob(Box::new(combat::MobHurt::start(
                level,
                ents,
                env,
                cx,
                target,
                hit.source,
                hit.total(),
            )))
        } else {
            let Some(source) = combat::player_source(ents, env, target, hit.source) else {
                finish_hit(level, ents, env, cx, &hit, false);
                post_piercing_attack(level, ents, env, cx, attacker);
                return None;
            };
            let names = combat::source_names(ents, env, &source);
            let mut hurt = Box::new(PlayerHurt::new(
                victim,
                source,
                hit.total(),
                (Some(uuid), Some(uuid)),
                names,
            ));
            let done = step_player_hurt(level, ents, env, &mut cx.lend_spares, target, &mut hurt)?;
            if let Some(taken) = done {
                finish_hit(level, ents, env, cx, &hit, taken);
                post_piercing_attack(level, ents, env, cx, attacker);
                return None;
            }
            Target::Player(hurt)
        };
        Some(Self {
            hit,
            attacker: uuid,
            victim,
            damage,
        })
    }

    /// The caller has restored entities and random before entering the listener.
    pub fn ask(&mut self, level: &mut Level, hooks: &dyn GameHooks, types: &DamageTypes) {
        match &mut self.damage {
            Target::Mob(hit) => {
                let data = level.game_data_arc().cloned();
                hit.ask(DamageWorld::Level(level), hooks, data.as_deref(), types);
            }
            Target::Player(hurt) => hurt.ask(hooks, types, DamageWorld::Level(level)),
        }
    }

    /// Resume with the live state, preserving any changes the callback made.
    pub fn finish(
        self,
        level: &Level,
        ents: &mut Entities,
        env: &mut Env<'_>,
        cx: &mut MobContext,
    ) {
        let hit = self.hit;
        let (attacker, target) = (hit.attacker, hit.target);
        if ents
            .store
            .get(attacker)
            .is_none_or(|e| e.uuid() != self.attacker)
            || ents
                .store
                .get(target)
                .is_none_or(|e| e.uuid() != self.victim)
            || ents
                .player(attacker)
                .is_none_or(|p| p.survival.is_dead_or_dying())
        {
            return;
        }
        let taken = match self.damage {
            Target::Mob(mob) => mob.finish(level, ents, env, cx),
            Target::Player(mut hurt) => {
                if ents
                    .player(target)
                    .is_none_or(|p| p.survival.is_dead_or_dying())
                {
                    return;
                }
                let facts = PlayerHit::of(ents, env, target, &hit.source);
                let Some((taken, died)) = lend_player(
                    Some(level),
                    ents,
                    env,
                    &mut cx.lend_spares,
                    target,
                    |e, p, env| {
                        loop {
                            if let Some(taken) = hurt.step(e, p, env, facts.facts()) {
                                p.survival.blocked_by_item = None;
                                break (taken, p.survival.is_dead_or_dying());
                            }
                            // The world lent as in the player's own hurt: the death event's
                            // `setKiller` gives the kill credit.
                            let (hooks, types, world) = (env.hooks, env.types, env.hook_world);
                            player::lend_event_world(env, e, p, |lent| {
                                hurt.ask(hooks, types, lent.unwrap_or(DamageWorld::Read(world)));
                            });
                        }
                    },
                ) else {
                    return;
                };
                combat::after_player_hit(level, ents, env, cx, target, died, None);
                taken
            }
        };
        finish_hit(level, ents, env, cx, &hit, taken);
        post_piercing_attack(level, ents, env, cx, attacker);
    }
}
