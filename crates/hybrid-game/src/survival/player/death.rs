//! A player's death: the combat packets, the death itself and its drops.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// `ServerPlayer.die`; `killer` is the UUID of the source's causing entity (the kill credit)
/// for the plugins' death event, when the caller resolved it.
/// `ServerPlayer.onLeaveCombat` and `onEnterCombat`: `player_combat_end` and
/// `player_combat_enter` to the player itself.
pub(super) fn combat_packets(env: &mut Env<'_>, player: EntityId, change: combat::CombatChange) {
    use hybrid_protocol::packets::play::clientbound::{PlayerCombatEnd, PlayerCombatEnter};
    if let Some(duration) = change.left {
        env.out.push(Effect::To {
            player,
            packet: SharedPacket::of(&PlayerCombatEnd { duration }),
        });
    }
    if change.entered {
        env.out.push(Effect::To {
            player,
            packet: SharedPacket::of(&PlayerCombatEnter),
        });
    }
}

/// `ServerPlayer.die` up to the plugins' death event: nothing of the death has happened yet
/// ([`die_drops`] does it, [`revive`] when a plugin cancels the event). `loud`: the death sound
/// plays.
pub(super) fn die_start(
    entity: &EntityMut<'_>,
    player: &PlayerData,
    env: &Env<'_>,
    loud: bool,
) -> crate::hooks::Death {
    let uuid = entity.as_ref().uuid();
    let asked = env.hooks.wants(crate::hooks::EventKind::PlayerDeath);
    let shown = env.rules.bool(Rule::SHOW_DEATH_MESSAGES);
    let message = (shown || asked).then(|| {
        let name = (env.display_name)(&player.profile.name, uuid);
        // `getKillCredit`: the player that hurt it last, else the last attacker.
        let credit = super::kill_credit_name(&player.survival);
        player
            .survival
            .combat
            .death_message(env.types, name, credit)
    });
    let (message, hidden_message) = if shown {
        (message, None)
    } else {
        (None, message)
    };
    let keep = env.rules.bool(Rule::KEEP_INVENTORY) || player.game_mode == GameMode::Spectator;
    let drops = if asked && !keep {
        kept::listed_drops(env.data, &player.inventory)
    } else {
        Vec::new()
    };
    crate::hooks::Death {
        cancelled: false,
        message,
        hidden_message,
        screen_message: None,
        keep_inventory: keep,
        levels: crate::hooks::LevelFate::default(),
        drops,
        drops_out: None,
        experience: if keep || player.survival.experience_consumed {
            0
        } else {
            base_experience(player)
        },
        experience_out: None,
        sound: crate::hooks::DeathSound {
            name: names::sound_event::ENTITY_PLAYER_DEATH.to_owned(),
            source: SoundSource::Players,
            volume: 1.0,
            pitch: 1.0,
            plays: loud && !(asked && player.survival.silent),
        },
        revive_health: f64::from(player.survival.max_health()),
    }
}

/// `Player.getBaseExperienceReward` of a player that does not keep its experience.
fn base_experience(player: &PlayerData) -> i32 {
    player.survival.xp.level.saturating_mul(7).min(100)
}

/// A plugin cancelled the death: a player it did not heal itself gets the event's health.
pub(super) fn revive(player: &mut PlayerData, health: f64) {
    let s = &mut player.survival;
    if s.health > 0.0 {
        return;
    }
    let max = s.max_health();
    #[allow(clippy::cast_possible_truncation, reason = "Java's primitive cast")]
    let health = health as f32;
    s.health = if health > 0.0 { health.min(max) } else { max };
}

/// The sound of the death, `gameEvent(ENTITY_DIE)` and the ender pearls. Returns whether a sculk
/// catalyst took the experience.
fn announce(
    entity: &EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    sound: &crate::hooks::DeathSound,
) -> bool {
    let e = entity.as_ref();
    let (id, uuid, pos) = (e.id(), e.uuid(), e.pos());
    if sound.audible() {
        crate::gameplay_events::death_sound(env, Some(id), pos, sound);
    }
    crate::output::game_event(
        env.out,
        crate::game_events::events().entity_die,
        pos,
        Some(id),
    );
    // `CatalystListener.handleGameEvent(ENTITY_DIE)`: the nearest sculk catalyst takes the
    // experience reward as charge (`skipDropExperience`: no orbs) and blooms.
    let consumed_before = player.survival.experience_consumed;
    let consumed =
        consumed_before || crate::block::sculk_catalyst::catalyst_block_near(env.blocks, pos);
    if consumed && !consumed_before {
        let keeps = env.rules.bool(Rule::KEEP_INVENTORY) || player.game_mode == GameMode::Spectator;
        let experience = if keeps { 0 } else { base_experience(player) };
        player
            .survival
            .world_actions
            .push(crate::state::mob::world_action::WorldAction::Level(
                crate::state::mob::boss::warden::LevelAction::SculkDeath { pos, experience },
            ));
    }
    env.out.push(Effect::PearlsVanish(uuid));
    consumed
}

/// `ServerPlayer.die` from the plugins' death event to their drops event (see
/// [`PlayerHurt`]).
#[derive(Debug)]
pub(super) struct DeathDrops {
    /// A sculk catalyst took the experience.
    pub(super) consumed: bool,
    /// The death message for the others.
    pub(super) broadcast: Option<Component>,
    /// The stacks that drop, the experience and where they drop from (`None`: the
    /// inventory is kept).
    pub(super) loot: Option<(Vec<crate::item::ItemStack>, i32, Vec3)>,
    /// The plugins' drops event, when one listens.
    pub(super) event: Option<crate::hooks::Event>,
}

/// `ServerPlayer.die` after the plugins' death event: stops before their drops event
/// (`Some`, see [`PlayerHurt`]), else goes on to the end.
pub(super) fn die_drops(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: DamageSource,
    death: crate::hooks::Death,
) -> Option<Box<DeathDrops>> {
    use crate::hooks::LevelFate;
    let consumed = announce(entity, player, env, &death.sound);
    let network_id = entity.as_ref().network_id().0;
    let uuid = entity.as_ref().uuid();
    player.connection.sink.send(&PlayerCombatKill {
        player_id: network_id,
        message: death
            .screen_message
            .clone()
            .or_else(|| death.message.clone())
            .unwrap_or_else(Component::empty),
    });
    let broadcast = death.message;
    let keep = death.keep_inventory;
    player.survival.death_levels = death.levels;
    // With rules per world the respawn may be in a world with another value: the world of the
    // death decides, once, so nothing is lost or kept twice.
    if env.rules.of_one_world() || keep != env.rules.bool(Rule::KEEP_INVENTORY) {
        player.survival.keep_inventory_override = Some(keep);
    }
    crate::survival::shoulder::remove_entities(entity, player, env);
    let mut rest = DeathDrops {
        consumed,
        broadcast,
        loot: None,
        event: None,
    };
    // `getBaseExperienceReward`, unless a plugin set another experience or the levels' fate.
    let amount = match (death.levels, death.experience_out) {
        (LevelFate::WithInventory, _) if keep => 0,
        (LevelFate::WithInventory, None) => base_experience(player),
        (_, out) => out.unwrap_or(death.experience).max(0),
    };
    // `dropAllDeathLoot` → `dropEquipment` and `dropExperience`.
    let own = (!keep).then(|| kept::take_drops(env.data, &mut player.inventory));
    if death.levels != LevelFate::WithInventory {
        // Paper goes on with the same player: what reaches its inventory from here on stays.
        player.survival.keep_inventory_override = Some(true);
    }
    let drops = death.drops_out.or(own);
    if !keep || amount > 0 || drops.as_ref().is_some_and(|d| !d.is_empty()) {
        let drops = drops.unwrap_or_default();
        let (pos, from) = drop_place(entity, player);
        if env.hooks.wants(crate::hooks::EventKind::EntityDrops) {
            rest.event = Some(crate::hooks::Event {
                entity: uuid,
                entity_type: hybrid_data::entity::ids::PLAYER.name().to_owned(),
                key: env.types.get(source.kind).id.clone(),
                item: crate::hooks::items_snbt(&drops),
                value: i64::from(amount),
                to: crate::hooks::Place::at(pos),
                ..crate::hooks::Event::new(crate::hooks::EventKind::EntityDrops)
            });
        }
        rest.loot = Some((drops, amount, from));
        if rest.event.is_some() {
            return Some(Box::new(rest));
        }
    } else if let Some((ev, from)) = kept::drops_event(entity, player, env, &source, keep) {
        rest.event = Some(ev);
        rest.loot = Some((Vec::new(), 0, from));
        return Some(Box::new(rest));
    }
    die_end(entity, player, env, source, rest);
    None
}

/// Where a dying player is and where its items drop from: a player that dies after its travel in
/// `aiStep` drops where the travel took it.
fn drop_place(entity: &EntityMut<'_>, player: &PlayerData) -> (Vec3, Vec3) {
    let pos = entity.as_ref().pos()
        + if player.survival.at_server_step {
            player.survival.server_step
        } else {
            Vec3::ZERO
        };
    // `getEyeY()` with the pose's float eye height.
    let eye = match entity.as_ref().pose() {
        Pose::Crouching => 1.27f32,
        Pose::Swimming | Pose::FallFlying | Pose::SpinAttack => 0.4,
        Pose::Sleeping | Pose::Dying => 0.2,
        _ => 1.62,
    };
    let eye_y = pos.y + f64::from(eye);
    let from = Vec3::new(pos.x, eye_y - f64::from(0.3_f32), pos.z);
    (pos, from)
}

/// The end of `ServerPlayer.die`, after the plugins' drops event.
pub(super) fn die_end(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    source: DamageSource,
    rest: DeathDrops,
) {
    let DeathDrops {
        consumed,
        broadcast,
        loot,
        event,
    } = rest;
    let network_id = entity.as_ref().network_id().0;
    let id = entity.as_ref().id();
    if let Some((mut drops, mut amount, from)) = loot {
        if let Some(ev) = &event {
            if let Some(new) = crate::hooks::drops_out(ev) {
                drops = new;
            }
            amount = crate::hooks::experience_value(ev.value);
        }
        let (pos, dead) = (entity.as_ref().pos(), entity.as_ref().uuid());
        throw_drops(drops, &mut player.survival.random, from, env);
        if amount > 0 && !consumed {
            crate::gameplay_events::player_death_orbs(env, pos, amount, dead, source.cause);
        }
    }
    // `getKillCredit`: `ENTITY_KILLED_BY`, `awardKillScore` (`entity_killed_player`); a
    // player in another world gets its part there.
    let (credit, killer_kind) = match super::kill_credit_at(&player.survival) {
        Some(super::KillCredit::Here(killer)) if killer != id => {
            let combat = crate::advancements::view::PendingCombat::Died { source, killer };
            player.advancements.combat.push(combat);
            (Some(killer), None)
        }
        Some(super::KillCredit::Elsewhere(killer, world)) => {
            let combat = crate::advancements::view::PendingCombat::DiedElsewhere {
                source,
                killer,
                world,
            };
            player.advancements.combat.push(combat);
            (None, Some(hybrid_data::entity::ids::PLAYER))
        }
        _ => (None, None),
    };
    env.out.push(Effect::Died {
        victim: id,
        removed_victim: None,
        killer: credit,
        killer_kind,
        message: broadcast.map(Box::new),
    });
    env.out.push(Effect::Tracking {
        entity: id,
        with_self: true,
        packet: SharedPacket::of(&EntityEvent {
            entity_id: network_id,
            event: entity_event::DEATH,
        }),
    });
    // `ServerPlayer.die` does not call `LivingEntity.die`: the pose (and the box) stay.
    let s = &mut player.survival;
    // `die`: a sleeper leaves its bed.
    if s.sleeping_pos.is_some() {
        s.wake = true;
    }
    s.fire_ticks = s.fire_ticks.min(0);
    s.ticks_frozen = 0;
    entity.set_flags(EntityFlags::ON_FIRE, false);
    let alive = s.health > 0.0;
    let left = s.combat.recheck_status(s.tick_count, alive);
    combat_packets(
        env,
        id,
        combat::CombatChange {
            left,
            entered: false,
        },
    );
    let s = &mut player.survival;
    s.last_death = Some((env.dimension.to_owned(), block_pos(entity.as_ref().pos())));
    player.stats.award(custom::DEATHS, 1);
    env.out.push(Effect::DeathStats(id));
    player.stats.reset(custom::TIME_SINCE_DEATH);
    player.stats.reset(custom::TIME_SINCE_REST);
    player.connection.movement.mark_client_unloaded();
}

/// `Inventory.dropAll`'s throws: every stack in a random direction from `from`
/// (`createItemStackToDrop(stack, true, false)`).
fn throw_drops(
    drops: Vec<crate::item::ItemStack>,
    random: &mut LegacyRandom,
    from: Vec3,
    env: &mut Env<'_>,
) {
    for stack in drops {
        // `new ItemEntity(level, x, y, z, stack)`; the throw replaces its motion and draws
        // from the player's own random.
        let (uuid, y_rot, _, item_random) = crate::seeds::new_item_entity(env.seeds);
        let pow = random.next_float() * 0.5;
        let dir = random.next_float() * std::f32::consts::TAU;
        let velocity = Vec3::new(
            f64::from(-hybrid_base::math::sin(f64::from(dir)) * pow),
            f64::from(0.2f32),
            f64::from(hybrid_base::math::cos(f64::from(dir)) * pow),
        );
        env.out.push(Effect::DropItem {
            dropper: None,
            random: item_random,
            uuid,
            pos: from,
            velocity,
            y_rot,
            pickup_delay: 40,
            stack,
        });
    }
}
