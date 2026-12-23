//! Status effects on players and mobs: the [`EffectHost`]s of both, adding effects from
//! anywhere (potions, arrows, enchantments, commands), the per-tick sync (own client packets,
//! invisibility and glowing flags, particles, attributes) and the death and hurt hooks of the
//! effects (`onMobHurt`, `onMobRemoved`).

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{
    ArmorStand, CrossbowActions, Game, MobActions, MobCombat, MobKinds, MobLiving, MobUndead, Spawn,
};
use hybrid_data::names;

use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::entity::{EntityTypeId, ids};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{
    RemoveMobEffect, SoundSource, UpdateAttributes, UpdateMobEffect,
};
use hybrid_world::entity::{EntityFlags, EntityId, EntityMut};

use super::attribute::{self, Attribute};
use super::{ActiveEffects, EffectEvent, EffectHost, EffectInstance, HurtKind, MobEffect, active};
use crate::state::Entities;
use crate::state::Level;
use crate::state::PlayerData;
use crate::state::callback::Tick;
use crate::state::context::MobContext;
use crate::state::damage::DamageSource;
use crate::state::mob::Attrs;
use crate::state::mob::world_action::WorldAction;
use crate::survival::combat::{AttackerName, SourceNames};
use crate::survival::player::{self, Env};
use crate::survival::{Effect, play_sound};
mod add;
mod equipment;
pub use add::add_detached;
pub use add::add_detached_by;
pub use add::add_in_level;
pub use add::add_lent;
pub use add::add_queued;
pub use add::add_queued_by_plugin;
pub use add::add_queued_from;
pub use add::add_to_entity;
pub use add::add_to_entity_by;
pub use add::add_to_player;
pub use add::remove_queued;
pub use equipment::{player_equipment_modifiers, player_equipment_update};

/// The damage source of an effect's damage.
fn source_of(env: &Env<'_>, kind: HurtKind) -> DamageSource {
    match kind {
        HurtKind::Magic => DamageSource::of(env.types.magic),
        HurtKind::Wither => DamageSource::of(env.types.wither),
        HurtKind::IndirectMagic { direct, owner } => DamageSource {
            cause: owner,
            direct,
            ..DamageSource::of(env.types.indirect_magic)
        },
    }
}

pub use crate::state::context::PlayerHost;

impl std::fmt::Debug for PlayerHost<'_, '_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerHost").finish_non_exhaustive()
    }
}

impl EffectHost for PlayerHost<'_, '_, '_> {
    fn effects(&mut self) -> &mut ActiveEffects {
        &mut self.player.survival.effects
    }
    fn freeze_for_ticks(&mut self, data: Option<&hybrid_gamedata::GameData>, ticks: i32) {
        crate::survival::player::freeze_for_ticks(data, self.entity, self.player, ticks);
    }
    fn wants_effect_changes(&self) -> bool {
        self.env
            .hooks
            .wants(crate::hooks::EventKind::EntityPotionEffect)
    }
    fn effect_tick(&mut self, effect: MobEffect, amplifier: i32) -> bool {
        use crate::gameplay_actions::{action, effect_tick, wants};
        if !wants(self.env.hooks, action::EFFECT_TICK) {
            return true;
        }
        let (uuid, kind) = (self.entity.as_ref().uuid(), names::entity_type::PLAYER);
        player::event_world(self.env, self.entity, self.player, |hooks, world| {
            effect_tick(hooks, world, uuid, kind, effect, amplifier)
        })
    }
    fn effect_change(
        &mut self,
        change: active::EffectChange<'_>,
        _source: Option<EntityId>,
    ) -> active::EffectVerdict {
        if !self.wants_effect_changes() {
            return active::EffectVerdict::Go { replace: true };
        }
        let (uuid, kind) = (self.entity.as_ref().uuid(), names::entity_type::PLAYER);
        player::event_world(self.env, self.entity, self.player, |hooks, world| {
            crate::gameplay_actions::effect_change(hooks, world, uuid, kind, change)
        })
    }
    fn health(&self) -> f32 {
        self.player.survival.health
    }
    fn max_health(&self) -> f32 {
        self.player.survival.max_health()
    }
    fn heal(&mut self, amount: f32, reason: u32) {
        if self.player.survival.health > 0.0
            && let Some(amount) =
                player::regain(self.entity, self.player, self.env, amount, (reason, false))
        {
            player::heal(self.entity, self.player, amount);
        }
    }
    fn hurt(&mut self, kind: HurtKind, amount: f32) -> bool {
        let mut source = source_of(self.env, kind);
        // Clouds and splash potions push away from the direct entity's position.
        source.position = self
            .names
            .iter()
            .find(|(id, _, _)| Some(*id) == source.direct)
            .map(|(_, _, pos)| *pos);
        // `scalesWithDifficulty`: caused by a living entity other than a player.
        source.cause_is_mob = source.cause.is_some_and(|c| {
            self.names.iter().any(|(id, _, _)| *id == c)
                && !self.players.iter().any(|(p, _, _)| *p == c)
        });
        // `resolvePlayerResponsibleForDamage`: a causing player.
        source.responsible_player = source
            .cause
            .filter(|c| self.players.iter().any(|(p, _, _)| p == c));
        source.cause_creative_player = source.cause.is_some_and(|c| {
            self.players
                .iter()
                .any(|&(p, _, creative)| p == c && creative)
        });
        // `ServerPlayer.hurtServer`: `canHarmPlayer` of a causing player (the pvp rule).
        if !self.env.rules.bool(crate::rules::Rule::PVP)
            && let Some(cause) = source.cause
            && self.players.iter().any(|&(p, _, _)| p == cause)
        {
            return false;
        }
        // The plugins' damage and death events see a causing or direct player (the UUIDs of other
        // entities are not at hand here).
        let attackers = if player::wants_attackers(self.env.hooks) {
            let uuid_of = |id: Option<EntityId>| {
                id.and_then(|id| {
                    self.players
                        .iter()
                        .find(|(p, _, _)| *p == id)
                        .map(|(_, u, _)| *u)
                })
            };
            (uuid_of(source.cause), uuid_of(source.direct))
        } else {
            (None, None)
        };
        let own = self.entity.as_ref().id();
        let name = |id: Option<EntityId>| {
            let id = id?;
            if let Some((_, n, _)) = self.names.iter().find(|(i, _, _)| *i == id) {
                return Some(n.clone());
            }
            (id == own).then(|| AttackerName {
                name: (self.env.display_name)(
                    &self.player.profile.name,
                    self.entity.as_ref().uuid(),
                ),
                item: Game::custom_named_item(self.player.inventory.selected_item()),
            })
        };
        let names = SourceNames {
            cause: name(source.cause).map(Box::new),
            direct: name(source.direct).map(|a| Box::new(a.name)),
            responsible: name(source.responsible_player).map(|a| Box::new(a.name)),
            ..SourceNames::default()
        };
        player::hurt_with(
            self.entity,
            self.player,
            self.env,
            source,
            amount,
            player::HitFacts {
                attackers: self.attackers,
                ..player::HitFacts::default()
            },
            attackers,
            names,
        )
    }
    fn absorption(&self) -> f32 {
        self.player.survival.absorption
    }
    fn set_absorption(&mut self, amount: f32) {
        let max = self.player.survival.max_absorption();
        let amount = amount.clamp(0.0, max);
        if amount != self.player.survival.absorption {
            self.player.survival.absorption = amount;
            self.entity.mark_data_dirty();
        }
    }
    fn inverted_heal_and_harm(&self, _data: Option<&hybrid_gamedata::GameData>) -> bool {
        false
    }
    fn tick_count(&self) -> i32 {
        self.player.survival.tick_count
    }
    fn exhaust(&mut self, amount: f32) {
        player::cause_food_exhaustion(
            self.player,
            amount,
            crate::gameplay_events::exhaustion_reason::HUNGER_EFFECT,
        );
    }
    fn eat(&mut self, food: i32, saturation: f32) {
        // Bukkit's `FoodLevelChangeEvent` of the Saturation effect.
        let old = self.player.survival.food.food_level;
        let level = if crate::hook_events::wants_food(self.env.hooks) {
            let uuid = self.entity.as_ref().uuid();
            player::event_world(self.env, self.entity, self.player, |hooks, world| {
                crate::hook_events::food_level(hooks, world, uuid, old.saturating_add(food), None)
            })
        } else {
            Some(old.saturating_add(food))
        };
        let Some(level) = level else {
            return;
        };
        self.player
            .survival
            .food
            .eat_with_modifier(level.saturating_sub(old), saturation);
    }
    fn play_sound(&mut self, sound: &str) {
        let pos = self.entity.as_ref().pos();
        let seed = crate::output::sound_seed(self.env.seeds);
        play_sound(
            self.env.out,
            None,
            pos,
            sound,
            SoundSource::Players,
            1.0,
            1.0,
            seed,
        );
    }
    fn bad_omen_tick(&mut self, amplifier: i32) -> bool {
        // `BadOmenMobEffect.applyEffectTick`: in a village whose raid can still grow the omen
        // becomes a Raid Omen at the player's position.
        let view = self.player.survival.raid_omen.view;
        if self.player.game_mode != hybrid_config::GameMode::Spectator
            && self.env.difficulty != crate::rules::Difficulty::Peaceful
            && view.in_village
            && !view.raid_full
        {
            self.player
                .survival
                .effects
                .add_deferred(EffectInstance::new(MobEffect::RAID_OMEN, 600, amplifier));
            let p = self.entity.as_ref().pos();
            self.player.survival.raid_omen.position = Some(BlockPos::containing(p.x, p.y, p.z));
            return false;
        }
        true
    }
    fn raid_omen_tick(&mut self, amplifier: i32) -> bool {
        // `RaidOmenMobEffect.applyEffectTick` on its last tick: the world starts the raid.
        if self.player.game_mode == hybrid_config::GameMode::Spectator {
            return true;
        }
        let omen = &mut self.player.survival.raid_omen;
        if let Some(pos) = omen.position.take() {
            omen.start_raid = Some(pos);
            omen.start_amplifier = amplifier;
            return false;
        }
        true
    }
}

/// A mob as the target of its effects.
pub struct MobHost<'t, 'a, 'e> {
    pub t: &'t mut Tick<'a, 'e>,
}

impl std::fmt::Debug for MobHost<'_, '_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MobHost").field("id", &self.t.id).finish()
    }
}

impl EffectHost for MobHost<'_, '_, '_> {
    fn effects(&mut self) -> &mut ActiveEffects {
        &mut self.t.mob().effects
    }
    fn freeze_for_ticks(&mut self, _data: Option<&hybrid_gamedata::GameData>, ticks: i32) {
        Game::freeze_for_ticks(self.t, ticks);
    }
    fn wants_effect_changes(&self) -> bool {
        self.t
            .ents
            .hooks_for(crate::hooks::EventKind::EntityPotionEffect)
            .is_some()
    }
    fn effect_tick(&mut self, effect: MobEffect, amplifier: i32) -> bool {
        let ents = &*self.t.ents;
        let Some(hooks) = ents.hooks_for(crate::hooks::EventKind::EntityEffectTick) else {
            return true;
        };
        let Some(e) = ents.store.get(self.t.id) else {
            return true;
        };
        crate::gameplay_actions::effect_tick(
            &*hooks,
            crate::hooks::HookWorld::split(self.t.level, ents),
            e.uuid(),
            e.kind().name(),
            effect,
            amplifier,
        )
    }
    fn effect_change(
        &mut self,
        mut change: active::EffectChange<'_>,
        source: Option<EntityId>,
    ) -> active::EffectVerdict {
        let ents = &*self.t.ents;
        let Some(hooks) = ents.hooks_for(crate::hooks::EventKind::EntityPotionEffect) else {
            return active::EffectVerdict::Go { replace: true };
        };
        let Some(e) = ents.store.get(self.t.id) else {
            return active::EffectVerdict::Go { replace: true };
        };
        change.source = source
            .and_then(|s| ents.store.get(s))
            .map_or(0, |s| s.uuid());
        crate::gameplay_actions::effect_change(
            &*hooks,
            crate::hooks::HookWorld::split(self.t.level, ents),
            e.uuid(),
            e.kind().name(),
            change,
        )
    }
    fn health(&self) -> f32 {
        self.t.mob_ref().health
    }
    fn max_health(&self) -> f32 {
        self.t.mob_ref().attrs.max_health as f32
    }
    fn heal(&mut self, amount: f32, reason: u32) {
        let max = self.max_health();
        if self.t.mob_ref().health <= 0.0 {
            return;
        }
        let id = self.t.id;
        let Some(amount) = Game::regain(self.t, id, amount, reason) else {
            return;
        };
        let m = self.t.mob();
        if m.health > 0.0 {
            let health = (m.health + amount).clamp(0.0, max);
            if health != m.health {
                m.health = health;
                self.t.core_mut().mark_data_dirty();
            }
        }
    }
    fn hurt(&mut self, kind: HurtKind, amount: f32) -> bool {
        let source = source_of(self.t.env, kind);
        let id = self.t.id;
        Game::combat_hurt(
            self.t.level,
            self.t.ents,
            self.t.env,
            self.t.cx,
            id,
            source,
            amount,
        )
    }
    fn absorption(&self) -> f32 {
        self.t.mob_ref().absorption
    }
    fn set_absorption(&mut self, amount: f32) {
        let m = self.t.mob();
        let max = m.effects.attribute(Attribute::MAX_ABSORPTION, 0.0);
        let amount = amount.clamp(0.0, max as f32);
        m.absorption = amount;
    }
    fn inverted_heal_and_harm(&self, data: Option<&hybrid_gamedata::GameData>) -> bool {
        super::inverted_heal_and_harm(data, self.t.core().kind())
    }
    fn tick_count(&self) -> i32 {
        self.t.mob_ref().tick_count
    }
    fn play_sound(&mut self, sound: &str) {
        // `onEffectAdded`: the mob's own sound source (`getSoundSource`).
        let pos = self.t.pos();
        let seed = crate::output::sound_seed(&self.t.level.seeds);
        let source = self.t.mob_ref().kind.sound_source();
        play_sound(self.t.env.out, None, pos, sound, source, 1.0, 1.0, seed);
    }
}

/// `tickEffects` of a player, with the client sync.
pub fn tick_player(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
    let env_data = env.data;
    if player.survival.effects.is_empty() {
        sync_player(entity, player, env);
    } else {
        let mut host = PlayerHost {
            entity,
            player,
            env,
            players: &[],
            names: &[],
            attackers: None,
        };
        active::tick(env_data, &mut host);
        sync_player(host.entity, host.player, host.env);
    }
}

/// `tickEffects` of the ticking mob, with the sync of its data.
pub fn tick_mob(t: &mut Tick<'_, '_>) {
    if !t.mob_ref().effects.is_empty() {
        active::tick(t.level.game_data(), &mut MobHost { t });
    }
    if !t.exists() {
        return;
    }
    let id = t.id;
    sync_mob(&t.level.seeds, t.ents, t.env.out, id);
}

/// `sendEffectToPassengers` / `onEffectsRemoved` of a mob: its effect events as packets to
/// the players riding it.
fn send_to_passengers(seeds: &Seeds, ents: &mut Entities, out: &mut Vec<Effect>, id: EntityId) {
    let riders: Vec<EntityId> = ents
        .passengers_of(id)
        .iter()
        .copied()
        .filter(|&p| ents.player(p).is_some())
        .collect();
    let Some((network_id, pos)) = ents.store.get(id).map(|e| (e.network_id().0, e.pos())) else {
        return;
    };
    let Some(m) = ents.mob_mut(id) else {
        return;
    };
    let source = m.kind.sound_source();
    for event in m.effects.take_events() {
        let packet = match event {
            // `onEffectAdded` of an effect added outside the mob's tick.
            EffectEvent::Sound(sound) => {
                let seed = crate::output::sound_seed(seeds);
                play_sound(out, None, pos, &sound, source, 1.0, 1.0, seed);
                continue;
            }
            EffectEvent::Update {
                instance, blend, ..
            } => SharedPacket::of(&update_packet(network_id, &instance, blend)),
            EffectEvent::Resend(instance) => {
                SharedPacket::of(&update_packet(network_id, &instance, false))
            }
            EffectEvent::Remove(effect) => SharedPacket::of(&RemoveMobEffect {
                entity_id: network_id,
                effect: i32::from(effect.0),
            }),
        };
        for &player in &riders {
            out.push(Effect::To {
                player,
                packet: std::sync::Arc::clone(&packet),
            });
        }
    }
}

/// `ServerPlayer.startRiding` (`sendActiveEffects` of a living vehicle) and `removeVehicle`
/// (a `remove_mob_effect` per effect): the vehicle's effects for its riding player.
pub fn send_vehicle_effects(ents: &mut Entities, player: EntityId, vehicle: EntityId, mount: bool) {
    let Some(network_id) = ents.store.get(vehicle).map(|e| e.network_id().0) else {
        return;
    };
    let Some(effects) = ents
        .mob(vehicle)
        .map(|m| m.effects.iter().cloned().collect::<Vec<_>>())
    else {
        return;
    };
    let Some(p) = ents.player_mut(player) else {
        return;
    };
    for e in &effects {
        if mount {
            p.connection.sink.send(&update_packet(network_id, e, false));
        } else {
            p.connection.sink.send(&RemoveMobEffect {
                entity_id: network_id,
                effect: i32::from(e.effect.0),
            });
        }
    }
}

/// Sends what changed in a player's effects: `update_mob_effect` / `remove_mob_effect` to its
/// client, the invisibility and glowing flags and particles to everyone, the changed
/// attributes to everyone tracking it and itself (`onAttributeUpdated` clamps health and
/// absorption first).
pub fn sync_player(entity: &mut EntityMut<'_>, player: &mut PlayerData, env: &mut Env<'_>) {
    let network_id = entity.as_ref().network_id().0;
    let pos = entity.as_ref().pos();
    for sound in send_player_events(network_id, pos, player) {
        // `Level.playSound`: the seed comes from `soundSeedGenerator`, not the level random.
        let seed = crate::output::sound_seed(env.seeds);
        play_sound(
            env.out,
            None,
            pos,
            &sound,
            SoundSource::Players,
            1.0,
            1.0,
            seed,
        );
    }
    // The flags of dirty effects follow in `update_dirty_flags`.
    spectator_invisible(entity, player.game_mode);
    sync_player_attributes(entity, player);
}

/// `onEffectAdded` / `onEffectUpdated` / `onEffectsRemoved` of a player: its client gets the
/// `update_mob_effect` / `remove_mob_effect` of the queued events at once, the advancements
/// learn of them. Returns the sounds of added effects for the caller to play.
pub(crate) fn send_player_events(
    network_id: i32,
    pos: hybrid_base::Vec3,
    player: &mut PlayerData,
) -> Vec<Box<str>> {
    let mut sounds = Vec::new();
    if !player.survival.effects.has_events() {
        return sounds;
    }
    let kind = crate::state::advancements::trigger::TriggerKind::EFFECTS_CHANGED;
    for event in player.survival.effects.take_events() {
        match event {
            EffectEvent::Update {
                instance,
                blend,
                source,
            } => {
                player
                    .connection
                    .sink
                    .send(&update_packet(network_id, &instance, blend));
                // `onEffectAdded`: where Levitation started.
                if blend && instance.effect == MobEffect::LEVITATION {
                    crate::advancements::tracking::levitation_started(player, pos);
                }
                // `onEffectAdded` / `onEffectUpdated`: `EFFECTS_CHANGED` with the source; its
                // view is taken with the world's entities (`view::resolve_combat`).
                if player.advancements.listens(kind) {
                    match source {
                        Some(source) => player.advancements.combat.push(
                            crate::advancements::view::PendingCombat::EffectsChanged { source },
                        ),
                        None => player.advancements.trigger(
                            crate::state::advancements::trigger::Event::EffectsChanged(None),
                        ),
                    }
                }
            }
            EffectEvent::Resend(instance) => {
                player
                    .connection
                    .sink
                    .send(&update_packet(network_id, &instance, false));
            }
            EffectEvent::Remove(effect) => {
                player.connection.sink.send(&RemoveMobEffect {
                    entity_id: network_id,
                    effect: i32::from(effect.0),
                });
                if effect == MobEffect::LEVITATION {
                    player.survival.tracking.levitation = None;
                }
                // `onEffectsRemoved`: `EFFECTS_CHANGED` without a source.
                player.advancements.trigger_with(kind, || {
                    crate::state::advancements::trigger::Event::EffectsChanged(None)
                });
            }
            EffectEvent::Sound(sound) => sounds.push(sound),
        }
    }
    sounds
}

/// `onAttributeUpdated` of the player's changed attributes and their `update_attributes` for
/// the tracking (`attributesToSync`): after its effects ticked, and before the tracking sends
/// them (also what changed since, like the powder snow's speed penalty).
pub fn sync_player_attributes(entity: &mut EntityMut<'_>, player: &mut PlayerData) {
    let fx = &mut player.survival.effects;
    if !fx.modifiers.is_dirty() {
        return;
    }
    let dirty = fx.modifiers.take_dirty();
    if dirty.contains(&Attribute::SCALE) {
        let scale = super::attribute_map::scale_of(&fx.modifiers);
        let pose = entity.as_ref().pose();
        entity.set_dims(crate::player_size::scaled_dimensions(pose, scale));
    }
    let s = &mut player.survival;
    for &a in &dirty {
        if a == Attribute::MAX_HEALTH {
            let max = s.max_health();
            if s.health > max {
                s.health = max;
                entity.mark_data_dirty();
            }
        } else if a == Attribute::MAX_ABSORPTION {
            let max = s.max_absorption();
            if s.absorption > max {
                s.absorption = max;
                entity.mark_data_dirty();
            }
        }
    }
    // Every modifier goes along (equipment, sprinting, creative ranges): the client replaces an
    // attribute's modifiers. The tracking sends them with the player's other dirty attributes.
    let update = player_attributes(entity.as_ref().network_id().0, player, &dirty);
    player.survival.attribute_updates.extend(update);
}

/// `update_attributes` of the syncable attributes in `dirty` to everyone tracking the entity
/// and itself.
fn push_attributes(
    entity: &EntityMut<'_>,
    dirty: &[Attribute],
    fx: &ActiveEffects,
    kind: EntityTypeId,
    base: Option<&Attrs>,
    out: &mut Vec<Effect>,
) {
    let e = entity.as_ref();
    let Some(update) = attributes_update(e.network_id().0, dirty, fx, kind, base) else {
        return;
    };
    out.push(Effect::Tracking {
        entity: e.id(),
        with_self: true,
        packet: SharedPacket::of(&update),
    });
}

/// The `update_attributes` of the syncable attributes in `dirty`; `None` if none is.
fn attributes_update(
    network_id: i32,
    dirty: &[Attribute],
    fx: &ActiveEffects,
    kind: EntityTypeId,
    base: Option<&Attrs>,
) -> Option<UpdateAttributes> {
    let synced: Vec<(Attribute, f64)> = dirty
        .iter()
        .filter(|a| a.syncable())
        .map(|&a| {
            let value = base
                .and_then(|b| attr_field_ref(b, a))
                .or_else(|| fx.modifiers.base(a))
                .unwrap_or_else(|| a.base_of(kind));
            (a, value)
        })
        .collect();
    if synced.is_empty() {
        return None;
    }
    Some(UpdateAttributes {
        body: attribute::encode_update(network_id, &synced, &fx.modifiers),
    })
}

/// The `update_attributes` of a player's syncable `attributes` with all their modifiers
/// (effects, equipment, the creative mode ranges); `None` when none is syncable.
fn player_attributes(
    network_id: i32,
    player: &PlayerData,
    attributes: &[Attribute],
) -> Option<UpdateAttributes> {
    let own = &player.survival.effects.modifiers;
    let synced: Vec<(Attribute, f64)> = attributes
        .iter()
        .filter(|a| a.syncable())
        .map(|&a| (a, own.base(a).unwrap_or_else(|| a.base_of(ids::PLAYER))))
        .collect();
    if synced.is_empty() {
        return None;
    }
    let mut all = player.survival.effects.modifiers.clone();
    for m in player.survival.equipment_modifiers.iter() {
        all.set(m.attribute, &m.id, m.amount, m.operation);
    }
    if player.survival.creative_ranges == Some(true) {
        for (attribute, id, amount) in CREATIVE_RANGES {
            all.set(attribute, id, amount, super::Operation::AddValue);
        }
    }
    if player.survival.sprint_modifier.0 {
        all.set(
            Attribute::MOVEMENT_SPEED,
            SPRINTING,
            f64::from(0.3_f32),
            super::Operation::AddMultipliedTotal,
        );
    }
    Some(UpdateAttributes {
        body: attribute::encode_update(network_id, &synced, &all),
    })
}

/// The interaction range modifiers of creative mode (`ServerPlayer.updatePlayerAttributes`).
const CREATIVE_RANGES: [(Attribute, &str, f64); 2] = [
    (
        Attribute::BLOCK_INTERACTION_RANGE,
        "minecraft:creative_mode_block_range",
        0.5,
    ),
    (
        Attribute::ENTITY_INTERACTION_RANGE,
        "minecraft:creative_mode_entity_range",
        2.0,
    ),
];

/// `ServerPlayer.updatePlayerAttributes` in the player's tick: its first tick creates the
/// interaction range instances, which carry the creative mode modifiers while it is in
/// creative mode; a new instance or a changed modifier goes to the client.
pub fn player_range_update(network_id: i32, player: &mut PlayerData) -> Option<UpdateAttributes> {
    let creative = player.game_mode == hybrid_config::GameMode::Creative;
    if player.survival.creative_ranges == Some(creative) {
        return None;
    }
    player.survival.creative_ranges = Some(creative);
    player_attributes(
        network_id,
        player,
        &[
            Attribute::BLOCK_INTERACTION_RANGE,
            Attribute::ENTITY_INTERACTION_RANGE,
        ],
    )
}

/// `LivingEntity.SPEED_MODIFIER_SPRINTING` (0.3 of the total).
const SPRINTING: &str = "minecraft:sprinting";

/// `setSprinting` of a player since the last call (its flag, or the client's toggles
/// counted by `sprint_changes`): the movement speed with or without the sprinting modifier.
pub fn player_sprint_update(
    network_id: i32,
    player: &mut PlayerData,
    sprinting: bool,
) -> Option<UpdateAttributes> {
    let now = (sprinting, player.connection.sprint_changes);
    if player.survival.sprint_modifier == now {
        return None;
    }
    player.survival.sprint_modifier = now;
    player_attributes(network_id, player, &[Attribute::MOVEMENT_SPEED])
}

/// `updateFrozenEffectMovementSpeedPenalty` in the player's first `aiStep` creates its
/// movement speed instance, which goes to the client.
pub fn player_speed_instance(network_id: i32, player: &mut PlayerData) -> Option<UpdateAttributes> {
    if player.survival.speed_instance {
        return None;
    }
    player.survival.speed_instance = true;
    player_attributes(network_id, player, &[Attribute::MOVEMENT_SPEED])
}

/// `updateInvisibilityStatus` + `updateGlowingStatus`; the particles are part of the entity
/// data, so the data is marked dirty.
/// `ChunkMap.sendEntityChanges` → `updateDataBeforeSync` → `updateDirtyEffects` (26.4: after
/// the entity tick, no longer before it): the invisibility and glowing flags of the players and
/// mobs whose effects changed. An effect given before the entities tick is not seen by them
/// until the next tick.
pub fn update_dirty_flags(ents: &mut Entities) {
    let Entities {
        store,
        kinds,
        effect_flags,
        ..
    } = ents;
    for (id, player) in kinds.players.iter_mut() {
        if !player.survival.effects.take_dirty() {
            continue;
        }
        if let Some(mut entity) = store.get_mut(id) {
            let before = synched_flags(&entity);
            let data = update_flags(&mut entity, &mut player.survival.effects);
            spectator_invisible(&mut entity, player.game_mode);
            if data || synched_flags(&entity) != before {
                entity.mark_data_dirty();
            }
        }
    }
    for id in effect_flags.drain(..) {
        let Some(m) = store
            .loc(id)
            .and_then(|loc| kinds.mobs.get_mut(loc.kind_row))
        else {
            continue;
        };
        let Some(mut entity) = store.get_mut(id) else {
            continue;
        };
        if !m.effects.take_dirty() {
            continue;
        }
        let before = synched_flags(&entity);
        let data = update_flags(&mut entity, &mut m.effects);
        if m.persistent_invisible {
            entity.set_flags(EntityFlags::INVISIBLE, true);
        }
        // `ArmorStand.updateInvisibilityStatus` keeps its own `Invisible`; the `Glowing` tag
        // stays (`isCurrentlyGlowing`: the effect or the tag).
        if let Some(s) = Game::stand_state(m) {
            entity.set_flags(EntityFlags::INVISIBLE, s.invisible);
            if s.glowing {
                entity.set_flags(EntityFlags::GLOWING, true);
            }
        }
        if data || synched_flags(&entity) != before {
            entity.mark_data_dirty();
        }
    }
}

/// `ServerPlayer.updateInvisibilityStatus`: spectators are invisible.
fn spectator_invisible(entity: &mut EntityMut<'_>, mode: hybrid_config::GameMode) {
    if mode == hybrid_config::GameMode::Spectator
        && !entity.as_ref().flags().contains(EntityFlags::INVISIBLE)
    {
        entity.set_flags(EntityFlags::INVISIBLE, true);
        entity.mark_data_dirty();
    }
}

/// The shared flags `updateDirtyEffects` sets: invisible and glowing.
fn synched_flags(entity: &EntityMut<'_>) -> (bool, bool) {
    let flags = entity.as_ref().flags();
    (
        flags.contains(EntityFlags::INVISIBLE),
        flags.contains(EntityFlags::GLOWING),
    )
}

/// Sets the invisibility and glowing flags; returns whether the effect particles or ambience
/// changed. The caller marks the data dirty only when a value changed.
fn update_flags(entity: &mut EntityMut<'_>, fx: &mut ActiveEffects) -> bool {
    entity.set_flags(EntityFlags::INVISIBLE, fx.has(MobEffect::INVISIBILITY));
    // `isCurrentlyGlowing`: the effect or the `Glowing` tag.
    let tagged = entity.as_ref().flags().contains(EntityFlags::GLOWING_TAG);
    entity.set_flags(EntityFlags::GLOWING, tagged || fx.has(MobEffect::GLOWING));
    fx.take_data_change()
}

/// `ClientboundUpdateMobEffectPacket(entityId, effect, blend)`.
pub fn update_packet(network_id: i32, e: &EffectInstance, blend: bool) -> UpdateMobEffect {
    let flags = u8::from(e.ambient)
        | (u8::from(e.visible) << 1)
        | (u8::from(e.show_icon) << 2)
        | (u8::from(blend) << 3);
    UpdateMobEffect {
        entity_id: network_id,
        effect: i32::from(e.effect.0),
        amplifier: e.amplifier(),
        duration: e.duration,
        flags,
    }
}

/// The `Attrs` field of an attribute effects modify.
fn attr_field(attrs: &mut Attrs, a: Attribute) -> Option<&mut f64> {
    Some(match a {
        Attribute::AIR_DRAG_MODIFIER => &mut attrs.air_drag_modifier,
        Attribute::ARMOR_TOUGHNESS => &mut attrs.armor_toughness,
        Attribute::ATTACK_KNOCKBACK => &mut attrs.attack_knockback,
        Attribute::EXPLOSION_KNOCKBACK_RESISTANCE => &mut attrs.explosion_knockback_resistance,
        Attribute::FLYING_SPEED => &mut attrs.flying_speed,
        Attribute::FRICTION_MODIFIER => &mut attrs.friction_modifier,
        Attribute::MOVEMENT_EFFICIENCY => &mut attrs.movement_efficiency,
        Attribute::STEP_HEIGHT => &mut attrs.step_height,
        Attribute::WATER_MOVEMENT_EFFICIENCY => &mut attrs.water_movement_efficiency,
        Attribute::MOVEMENT_SPEED => &mut attrs.movement_speed,
        Attribute::ATTACK_DAMAGE => &mut attrs.attack_damage,
        Attribute::MAX_HEALTH => &mut attrs.max_health,
        Attribute::SAFE_FALL_DISTANCE => &mut attrs.safe_fall_distance,
        Attribute::FOLLOW_RANGE => &mut attrs.follow_range,
        Attribute::KNOCKBACK_RESISTANCE => &mut attrs.knockback_resistance,
        Attribute::ARMOR => &mut attrs.armor,
        Attribute::GRAVITY => &mut attrs.gravity,
        Attribute::JUMP_STRENGTH => &mut attrs.jump_strength,
        Attribute::FALL_DAMAGE_MULTIPLIER => &mut attrs.fall_damage_multiplier,
        _ => return None,
    })
}

fn attr_field_ref(attrs: &Attrs, a: Attribute) -> Option<f64> {
    let mut copy = *attrs;
    attr_field(&mut copy, a).map(|v| *v)
}

/// Sync of a mob after its effects changed: flags and particles, the attribute values
/// (`attrs` carries the modified values, the unmodified ones wait in `base_attrs`), health and
/// absorption clamped, and the synced attributes to the trackers. Riding players hear of the
/// changes (`sendEffectToPassengers`).
pub fn sync_mob(seeds: &Seeds, ents: &mut Entities, out: &mut Vec<Effect>, id: EntityId) {
    if ents.mob(id).is_some_and(|m| m.effects.has_events()) {
        send_to_passengers(seeds, ents, out, id);
    }
    let Entities {
        store,
        kinds,
        waypoint_mobs,
        waypoint_retrack,
        effect_flags,
        ..
    } = ents;
    let mobs = &mut kinds.mobs;
    let Some(mut entity) = store.get_mut(id) else {
        return;
    };
    let row = entity.as_ref().kind_row();
    let kind = entity.as_ref().kind();
    let Some(m) = mobs.get_mut(row) else {
        return;
    };
    if m.effects.has_events() {
        m.effects.take_events();
    }
    if m.effects.is_dirty() {
        effect_flags.push(id);
    }
    if !m.effects.modifiers.is_dirty() {
        return;
    }
    let dirty = m.effects.modifiers.take_dirty();
    // `onAttributeUpdated(WAYPOINT_TRANSMIT_RANGE)`: the locator bar looks at it from now on.
    if dirty.contains(&Attribute::WAYPOINT_TRANSMIT_RANGE) {
        waypoint_mobs.insert(id);
        waypoint_retrack.insert(id);
    }
    let base = apply_mob_modifiers(m, &dirty);
    if m.health > 0.0 {
        entity.mark_data_dirty();
    }
    // `onAttributeUpdated(SCALE)`: `refreshDimensions`.
    if dirty.contains(&Attribute::SCALE) {
        let dims = Game::mob_dimensions(m);
        if entity.as_ref().dims() != dims {
            entity.set_dims(dims);
        }
    }
    push_attributes(&entity, &dirty, &m.effects, kind, Some(&base), out);
}

/// Whether a mob was given a `waypoint_transmit_range` of its own (a base value or a
/// modifier): only then may it transmit a waypoint (its type's default is 0).
pub fn has_waypoint_range(m: &crate::state::MobData) -> bool {
    let modifiers = &m.effects.modifiers;
    modifiers.base(Attribute::WAYPOINT_TRANSMIT_RANGE).is_some()
        || modifiers
            .of(Attribute::WAYPOINT_TRANSMIT_RANGE)
            .next()
            .is_some()
}

/// Folds the effect modifiers of `dirty` attributes into the mob's `attrs` (the unmodified
/// values wait in `base_attrs` while modifiers are active) and clamps health and absorption
/// (`onAttributeUpdated`). Returns the unmodified values.
pub fn apply_mob_modifiers(m: &mut crate::state::MobData, dirty: &[Attribute]) -> Attrs {
    let base = **m.base_attrs.get_or_insert_with(|| Box::new(m.attrs));
    for &a in dirty {
        let (Some(b), Some(field)) = (attr_field_ref(&base, a), attr_field(&mut m.attrs, a)) else {
            continue;
        };
        *field = m.effects.attribute(a, b);
    }
    let max = m.attrs.max_health as f32;
    m.health = m.health.min(max);
    if m.effects.modifiers.is_empty()
        && let Some(b) = m.base_attrs.take()
    {
        m.attrs = *b;
    }
    if dirty
        .iter()
        .any(|&a| a == Attribute::FOLLOW_RANGE || a == Attribute::TEMPT_RANGE)
    {
        m.nav.update_max_visited_nodes(m.attrs.follow_range);
    }
    let max_absorption = m.effects.attribute(Attribute::MAX_ABSORPTION, 0.0) as f32;
    m.absorption = m.absorption.min(max_absorption);
    base
}

/// `AttributeInstance.getBaseValue` of an attribute a mob keeps a value of (`None` for the
/// others: their base is the type's default).
pub fn mob_attribute_base(m: &crate::state::MobData, a: Attribute) -> Option<f64> {
    attr_field_ref(m.base_attrs.as_deref().unwrap_or(&m.attrs), a)
}

/// The `update_attributes` of a mob's attribute instances (`ServerEntity.sendPairingData`):
/// those it was given (NBT, commands) and every one whose base differs from the type's
/// default (`randomizeAttributes`: a horse's max health, speed and jump strength) or that
/// carries modifiers; `None` when the client's defaults already match.
pub fn mob_pairing_attributes(
    network_id: i32,
    m: &crate::state::MobData,
    speed_instance: bool,
    given: Option<&crate::state::mob::entity_nbt::NbtAttributes>,
) -> Option<UpdateAttributes> {
    let kind = m.kind.type_id();
    let mut synced: Vec<(Attribute, f64)> = Vec::new();
    for i in 0..hybrid_data::entity::ATTRIBUTES.len() {
        let Ok(id) = u8::try_from(i) else {
            break;
        };
        let a = Attribute(id);
        if !a.syncable() {
            continue;
        }
        let own = mob_attribute_base(m, a).or_else(|| m.effects.modifiers.base(a));
        let default = a.base_of(kind);
        let base = own.unwrap_or(default);
        let listed = given.is_some_and(|g| g.0.iter().any(|x| x.attribute == a));
        if listed
            || base.to_bits() != default.to_bits()
            || m.effects.modifiers.of(a).next().is_some()
            || (a == Attribute::MOVEMENT_SPEED && speed_instance)
        {
            synced.push((a, base));
        }
    }
    (!synced.is_empty()).then(|| UpdateAttributes {
        body: attribute::encode_update(network_id, &synced, &m.effects.modifiers),
    })
}

/// The `update_attributes` of a mob's `attributes` with their modifiers.
pub fn mob_attributes_update(
    network_id: i32,
    m: &crate::state::MobData,
    attributes: &[Attribute],
) -> Option<UpdateAttributes> {
    let kind = m.kind.type_id();
    let synced: Vec<(Attribute, f64)> = attributes
        .iter()
        .filter(|a| a.syncable())
        .map(|&a| {
            let own = mob_attribute_base(m, a).or_else(|| m.effects.modifiers.base(a));
            (a, own.unwrap_or_else(|| a.base_of(kind)))
        })
        .collect();
    (!synced.is_empty()).then(|| UpdateAttributes {
        body: attribute::encode_update(network_id, &synced, &m.effects.modifiers),
    })
}

/// The `update_attributes` of the attributes a command or plugin changed on a player and of
/// the instances its ticks created, for the players that start to see it
/// (`ServerEntity.sendPairingData`).
pub fn player_pairing_attributes(network_id: i32, p: &PlayerData) -> Option<UpdateAttributes> {
    let mut attributes: Vec<Attribute> = p
        .survival
        .attributes
        .0
        .iter()
        .map(|a| a.attribute)
        .collect();
    if p.survival.creative_ranges.is_some() {
        attributes.extend([
            Attribute::BLOCK_INTERACTION_RANGE,
            Attribute::ENTITY_INTERACTION_RANGE,
        ]);
    }
    if p.survival.speed_instance {
        attributes.push(Attribute::MOVEMENT_SPEED);
    }
    attributes.sort_unstable_by_key(|a| a.0);
    attributes.dedup();
    player_attributes(network_id, p, &attributes)
}

/// `AttributeInstance.setBaseValue` of an attribute a mob keeps a value of; the value with
/// the modifiers follows with the mob's next effect sync (`onAttributeUpdated`, the update to
/// the trackers). Returns `false` for an attribute the mob keeps no value of.
pub fn set_mob_attribute_base(m: &mut crate::state::MobData, a: Attribute, value: f64) -> bool {
    let base = match m.base_attrs.as_deref_mut() {
        Some(b) => b,
        None => &mut m.attrs,
    };
    let Some(field) = attr_field(base, a) else {
        return false;
    };
    *field = value;
    m.effects.modifiers.touch(a);
    true
}

/// Runs `f` with the effect host of a living entity and syncs it afterwards; `None` when it
/// is no living entity.
pub fn with_host<R>(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    f: impl FnOnce(&mut dyn EffectHost) -> R,
) -> Option<R> {
    with_host_from(level, ents, env, cx, target, HurtKind::Magic, f)
}

/// [`with_host`] where `f` may hurt with `source`: a player knows the names of its entities
/// for the death message.
pub fn with_host_from<R>(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    source: HurtKind,
    f: impl FnOnce(&mut dyn EffectHost) -> R,
) -> Option<R> {
    if ents.mob(target).is_some() {
        let r = {
            let mut t = Tick {
                level,
                ents,
                env,
                cx,
                id: target,
            };
            f(&mut MobHost { t: &mut t })
        };
        sync_mob(env.seeds, ents, env.out, target);
        return Some(r);
    }
    let (mut names, mut players) = (Vec::new(), Vec::new());
    if let HurtKind::IndirectMagic { direct, owner } = source {
        for id in [direct, owner].into_iter().flatten() {
            let Some(e) = ents.store.get(id) else {
                continue;
            };
            if let Some(n) = Game::attacker_name(ents, env, id) {
                names.push((id, n, e.pos()));
            }
            if let Some(p) = ents.player(id) {
                let creative = p.game_mode == hybrid_config::GameMode::Creative;
                players.push((id, e.uuid(), creative));
            }
        }
    }
    let attackers = Game::attackers(env.data, ents, target, &source_of(env, source));
    // The plugins' effect and damage events see the player in the world.
    let spares = &mut cx.lend_spares;
    player::lend_player(
        Some(level),
        ents,
        env,
        spares,
        target,
        |entity, data, env| {
            let r = {
                let mut host = PlayerHost {
                    entity: &mut *entity,
                    player: &mut *data,
                    env: &mut *env,
                    players: &players,
                    names: &names,
                    attackers: attackers.as_deref(),
                };
                f(&mut host)
            };
            // `onEffectAdded` and its kin send the player's effect packets at once.
            let pos = entity.as_ref().pos();
            let network_id = entity.as_ref().network_id().0;
            for sound in send_player_events(network_id, pos, data) {
                let seed = crate::output::sound_seed(env.seeds);
                play_sound(
                    env.out,
                    None,
                    pos,
                    &sound,
                    SoundSource::Players,
                    1.0,
                    1.0,
                    seed,
                );
            }
            r
        },
    )
}

/// `LivingEntity.remove(KILLED)` → `triggerOnDeathMobEffects`: Oozing spawns slimes, Weaving
/// spreads cobwebs, Wind Charged bursts (`WindChargedMobEffect.onMobRemoved`), then the
/// effects are gone.
pub fn on_mob_killed(t: &mut Tick<'_, '_>) {
    if t.mob_ref().effects.is_empty() {
        return;
    }
    let effects = t.mob().effects.take_all();
    let pos = t.pos();
    for e in &effects {
        match e.effect {
            MobEffect::OOZING => {
                // `numberOfSlimesToSpawn` with `maxEntityCramming`: slimes within 2 blocks count.
                let requested = 2;
                let cramming = t.env.rules.get(crate::rules::Rule::MAX_ENTITY_CRAMMING);
                let area = t.aabb().inflate(2.0, 2.0, 2.0);
                let me = t.id;
                let mut nearby = 0;
                t.ents.store.for_each_in(&area, false, |other| {
                    if other != me
                        && t.ents
                            .store
                            .get(other)
                            .is_some_and(|o| o.kind() == ids::SLIME)
                    {
                        nearby += 1;
                    }
                });
                let count = if cramming < 1 {
                    requested
                } else {
                    (cramming - nearby.min(cramming)).clamp(0, requested)
                };
                // `spawnSlimeOffspring`: a size-2 slime (`setSize(2, true)`) with the level
                // random's yaw, added at once.
                let network_ids = std::sync::Arc::clone(t.level.network_ids_arc());
                for _ in 0..count {
                    let seed = crate::seeds::new_entity_seed(&t.level.seeds);
                    let mut slime = crate::state::MobData::new(crate::mob_kind::Kind::Slime, seed);
                    Game::set_size(&mut slime, 2, true);
                    // `setSize` turns head and body to the constructor's yaw, `snapTo` only
                    // the body's yaw to the level random's.
                    let seed_yaw = Game::constructor_y_rot(seed);
                    slime.y_body_rot = seed_yaw;
                    let y_rot = t.env.random.next_float() * 360.0;
                    let id = Game::spawn_mob(
                        t.ents,
                        &network_ids,
                        crate::seeds::new_uuid(&t.level.seeds),
                        Vec3::new(pos.x, pos.y + 0.5, pos.z),
                        hybrid_world::entity::Rotation {
                            y_rot,
                            x_rot: 0.0,
                            y_head_rot: seed_yaw,
                        },
                        slime,
                    );
                    t.spawned(id, crate::hooks::codes::spawn_reason::TRIGGERED, 0);
                }
            }
            MobEffect::WEAVING if t.env.rules.bool(crate::rules::Rule::MOB_GRIEFING) => {
                spread_cobwebs(t, pos);
            }
            MobEffect::WIND_CHARGED => {
                let (center, radius) = wind_burst(pos, t.core().dims().height, &mut t.mob().random);
                t.cx.actions.push(WorldAction::WindBurst(
                    crate::state::mob::world_action::WindBurst {
                        source: Some(t.id),
                        pos: center,
                        radius,
                        knockback: WIND_CHARGED_KNOCKBACK,
                        sound: WIND_CHARGED_SOUND,
                    },
                ));
            }
            _ => {}
        }
    }
}

/// The knockback multiplier of a Wind Charged burst (`AbstractWindCharge.EXPLOSION_DAMAGE_CALCULATOR`).
pub const WIND_CHARGED_KNOCKBACK: f64 = 1.22;
/// The sound of a Wind Charged burst (`SoundEvents.BREEZE_WIND_CHARGE_BURST`).
pub const WIND_CHARGED_SOUND: &str = names::sound_event::ENTITY_BREEZE_WIND_BURST;

/// The centre (half the entity's height up) and strength (3 to 5, from the entity's random)
/// of a Wind Charged burst (`WindChargedMobEffect.onMobRemoved`).
pub fn wind_burst(pos: Vec3, height: f32, random: &mut LegacyRandom) -> (Vec3, f32) {
    let strength = 3.0 + random.next_float() * 2.0;
    (
        Vec3::new(pos.x, pos.y + f64::from(height / 2.0), pos.z),
        strength,
    )
}

/// `WeavingMobEffect.spawnCobwebsRandomlyAround`.
fn spread_cobwebs(t: &mut Tick<'_, '_>, pos: Vec3) {
    let center = BlockPos::containing(pos.x, pos.y, pos.z);
    let m = t.mob();
    let max = m.random.next_int_bounded(2) + 2;
    let mut chosen: Vec<BlockPos> = Vec::new();
    for _ in 0..15 {
        let m = t.mob();
        let p = BlockPos::new(
            center.x - 1 + m.random.next_int_bounded(3),
            center.y - 1 + m.random.next_int_bounded(3),
            center.z - 1 + m.random.next_int_bounded(3),
        );
        let below = BlockPos::new(p.x, p.y - 1, p.z);
        if !chosen.contains(&p)
            && crate::block_types::can_be_replaced(t.level.block(p))
            && crate::block_types::is_face_sturdy(t.level.block(below), hybrid_base::Direction::Up)
        {
            chosen.push(p);
            if i32::try_from(chosen.len()).unwrap_or(i32::MAX) >= max {
                break;
            }
        }
    }
    let cobweb = hybrid_data::block::ids::COBWEB.default_state();
    for p in chosen {
        t.cx.actions.push(WorldAction::SetBlock(p, cobweb, 3));
        t.cx.actions.push(WorldAction::LevelEvent(3018, p, 0));
    }
}

/// `onMobHurt` of the active effects after a living entity took damage: Infested may release
/// silverfish (`InfestedMobEffect`). `random` is the entity's random, `look` its view vector.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn on_hurt(
    seeds: &Seeds,
    fx: &ActiveEffects,
    random: &mut LegacyRandom,
    level_random: &mut LegacyRandom,
    pos: Vec3,
    height: f32,
    look: Vec3,
    out: &mut Vec<Effect>,
) {
    if !fx.has(MobEffect::INFESTED) {
        return;
    }
    if random.next_float() > 0.1 {
        return;
    }
    let count = random.next_int_bounded(2) + 1;
    for _ in 0..count {
        // `viewDirection = look * 0.3 * (1, 1.5, 1)` rotated around Y by a random angle.
        let angle = random.next_float() * std::f32::consts::PI - std::f32::consts::FRAC_PI_2;
        let (x, y, z) = (
            (look.x as f32) * 0.3,
            (look.y as f32) * 0.3 * 1.5,
            (look.z as f32) * 0.3,
        );
        let sin = hybrid_base::jmath::sin(f64::from(angle)) as f32;
        let cos = Game::cos_from_sin(sin, angle);
        // JOML `rotateY`: x' = cos*x + sin*z, z' = -sin*x + cos*z.
        let velocity = Vec3::new(
            f64::from(cos * x + sin * z),
            f64::from(y),
            f64::from(-sin * x + cos * z),
        );
        let y_rot = level_random.next_float() * 360.0;
        let at = Vec3::new(pos.x, pos.y + f64::from(height) / 2.0, pos.z);
        out.push(Effect::SpawnMob {
            kind: ids::SILVERFISH,
            pos: at,
            y_rot,
            velocity,
        });
        // `silverfish.playSound(SILVERFISH_HURT)` once it is added.
        crate::output::play_sound(
            out,
            None,
            at,
            names::sound_event::ENTITY_SILVERFISH_HURT,
            hybrid_protocol::packets::play::clientbound::SoundSource::Hostile,
            1.0,
            1.0,
            crate::output::sound_seed(seeds),
        );
    }
}

/// `Entity.calculateViewVector(xRot, yRot)`.
pub fn view_vector(x_rot: f32, y_rot: f32) -> Vec3 {
    use hybrid_base::math::{cos, sin};
    let rx = f64::from(x_rot * (std::f32::consts::PI / 180.0));
    let ry = f64::from(-y_rot * (std::f32::consts::PI / 180.0));
    let (ys, yc) = (sin(ry), cos(ry));
    let (xs, xc) = (sin(rx), cos(rx));
    Vec3::new(f64::from(ys * xc), f64::from(-xs), f64::from(yc * xc))
}

/// The enchantment entity effect `minecraft:apply_mob_effect` (`ApplyMobEffect.apply`, e.g.
/// Bane of Arthropods' Slowness): one of `candidates` with a duration (seconds) and amplifier
/// between the bounds already calculated for the enchantment level, drawn from the target's
/// own random. Returns whether the effect changed.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn apply_mob_effect(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    candidates: &[MobEffect],
    duration: (f32, f32),
    amplifier: (f32, f32),
) -> bool {
    let draw = |random: &mut LegacyRandom| -> Option<EffectInstance> {
        // `HolderSet.getRandomElement`: `Util.getRandomSafe`.
        if candidates.is_empty() {
            return None;
        }
        let n = i32::try_from(candidates.len()).unwrap_or(i32::MAX);
        let effect = *candidates.get(usize::try_from(random.next_int_bounded(n)).ok()?)?;
        let between =
            |r: &mut LegacyRandom, (min, max): (f32, f32)| r.next_float() * (max - min) + min;
        // `Math.round(float)`.
        let ticks = (between(random, duration) * 20.0 + 0.5).floor() as i32;
        let amp = ((between(random, amplifier) + 0.5).floor() as i32).max(0);
        Some(EffectInstance::new(effect, ticks, amp))
    };
    let instance = if let Some(m) = ents.mob_mut(target) {
        draw(&mut m.random)
    } else if let Some(p) = ents.player_mut(target) {
        draw(&mut p.survival.random)
    } else {
        None
    };
    match instance {
        Some(e) => add_to_entity(level, ents, env, cx, target, e),
        None => false,
    }
}

/// `addEffect` on a mob when only its data is at hand (another mob's attack, its own
/// conversion, a witch's drink), with `canBeAffected`; like [`add_detached`], the packets,
/// attributes and the sound follow with the mob's next tick. Instantaneous effects are kept
/// and apply with the mob's next effect tick (`InstantenousMobEffect.shouldApplyEffectTickThisTick`),
/// as `addEffect` does. Returns whether the effect changed.
pub fn add_to_mob(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut crate::state::MobData,
    new: EffectInstance,
) -> bool {
    let kind = m.kind.type_id();
    if !super::can_be_affected(data, kind, new.effect) || super::refuses_all_effects(kind) {
        return false;
    }
    active::add(
        &mut BareMobHost {
            m: bare::Holder::Data(m),
            kind,
            gate: None,
        },
        new,
    )
}

mod death;
mod slots;
pub use death::player_death_effects;

mod bare;
use crate::seeds::Seeds;
use bare::{BareHost, BareMobHost};

#[cfg(test)]
mod tests;
