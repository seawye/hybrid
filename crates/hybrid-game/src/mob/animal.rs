//! Players interacting with mobs (`Player.interactOn`, `Mob.interact`, `mobInteract`) and the
//! animal life cycle around it: feeding, love mode and breeding (`Animal`, `BreedGoal`),
//! babies growing up, shearing, milking, saddles and riding pigs, spawn eggs, name tags and
//! leads.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{ExperienceOrbActions, Game, MinecartActions, PlayerActions, RidingActions};
use hybrid_data::names;

use crate::hooks::codes::spawn_reason;
use hybrid_base::{Vec3, random::RandomSource};
use hybrid_config::GameMode;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{EntityEvent, SoundSource};
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_world::entity::{EntityId, Rotation};

use super::fam::classic;
use super::{Kind, MobContext, MobData, combat};
use crate::inventory::OFFHAND;
use crate::item::{self, ItemStack};
use crate::rules::Rule;
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;
use crate::survival::{Effect, play_sound};
mod held_wear;
pub use held_wear::hurt_held;
mod dye;
use dye::dye_sheep;

mod spawn_egg;
pub use spawn_egg::*;

pub use crate::state::mob::animal::Interaction;

impl Interaction {
    /// `consumesAction`.
    pub fn consumes(self) -> bool {
        self != Interaction::Pass
    }
}

/// The breeding food item tag of an animal kind (`isFood`).
pub fn food_tag(kind: Kind) -> Option<hybrid_data::tags::ItemTag> {
    Some(match kind {
        Kind::Cow => hybrid_data::tags::item::COW_FOOD,
        Kind::Pig => hybrid_data::tags::item::PIG_FOOD,
        Kind::Sheep => hybrid_data::tags::item::SHEEP_FOOD,
        Kind::Chicken => hybrid_data::tags::item::CHICKEN_FOOD,
        _ => return None,
    })
}

/// `Animal.isFood(item)`.
pub fn is_food(data: Option<&hybrid_gamedata::GameData>, kind: Kind, item: u16) -> bool {
    if kind.family() != super::Family::Classic {
        return super::fam::is_food(data, kind, item);
    }
    food_tag(kind).is_some_and(|tag| data.is_some_and(|d| d.tags.item(item, tag)))
}

/// `isPanicking`: a panic goal runs.
/// The target of `PanicGoal.canUse`: a burning mob runs to the nearest water
/// (`lookForWater(level, mob, 5)`, the block's corner), else `DefaultRandomPos.getPos(5, 4)`.
pub fn panic_pos(t: &mut super::Tick<'_, '_>) -> Option<Vec3> {
    let fire_immune = t.core().kind().info().fire_immune;
    if t.mob_ref().fire_ticks > 0 && !fire_immune {
        let me = t.block_pos();
        if t.level.block(me).collision_shape().is_empty() {
            let mut found = None;
            super::brain::behavior::for_manhattan(me, 5, 1, |p| {
                if super::is_water(t.level.block(p)) {
                    found = Some(p);
                    return true;
                }
                false
            });
            if let Some(p) = found {
                return Some(Vec3::new(f64::from(p.x), f64::from(p.y), f64::from(p.z)));
            }
        }
    }
    super::randompos::default_pos(t, 5, 4)
}

pub fn is_panicking(m: &MobData) -> bool {
    m.goals
        .slots
        .iter()
        .any(|s| s.running && matches!(s.goal, super::goals::Goal::Panic { .. }))
}

/// `BreedGoal.getFreePartner`: the closest animal of the same type in love within 8 blocks.
pub fn free_partner(t: &mut super::Tick<'_, '_>) -> Option<EntityId> {
    let kind = t.mob_ref().kind;
    let area = t.aabb().inflate(8.0, 8.0, 8.0);
    let pos = t.pos();
    let mut ids = std::mem::take(&mut t.cx.ids);
    ids.clear();
    t.ents.store.for_each_in(&area, false, |id| ids.push(id));
    let mut best: Option<(EntityId, f64)> = None;
    for &id in &ids {
        if id == t.id {
            continue;
        }
        let Some(m) = t.ents.mob(id) else {
            continue;
        };
        if !m.is_alive() {
            continue;
        }
        if kind.family() == super::Family::Classic {
            if m.kind != kind || m.in_love <= 0 {
                continue;
            }
        } else if !super::fam::can_mate(t.mob_ref(), m) {
            continue;
        }
        // `AbstractHorse.canParent`: neither parent carries a rider or rides.
        if super::fam::companion::is_horse(kind) {
            let ents = &*t.ents;
            if [t.id, id]
                .iter()
                .any(|&a| !ents.passengers_of(a).is_empty() || ents.vehicle_of(a).is_some())
            {
                continue;
            }
        }
        let Some(e) = t.ents.store.get(id) else {
            continue;
        };
        let d = e.pos().distance_to_sqr(pos);
        if d > 64.0 {
            continue;
        }
        if best.is_none_or(|(_, b)| d < b) {
            best = Some((id, d));
        }
    }
    t.cx.ids = ids;
    best.map(|(id, _)| id)
}

/// `level.broadcastEntityEvent(entity, event)`.
pub fn entity_event(ents: &Entities, env: &mut Env<'_>, id: EntityId, event: i8) {
    if let Some(e) = ents.store.get(id) {
        env.out.push(Effect::Tracking {
            entity: id,
            with_self: false,
            packet: SharedPacket::of(&EntityEvent {
                entity_id: e.network_id().0,
                event,
            }),
        });
    }
}

/// A sound at an entity's position (`playSound(sound, volume, pitch)` of the entity).
pub fn sound_at(
    ents: &Entities,
    env: &mut Env<'_>,
    id: EntityId,
    sound: &str,
    source: SoundSource,
    pitch: f32,
) {
    let Some(pos) = ents.store.get(id).map(|e| e.pos()) else {
        return;
    };
    let seed = crate::output::sound_seed(env.seeds);
    play_sound(env.out, None, pos, sound, source, 1.0, pitch, seed);
}

/// `Animal.spawnChildFromBreeding` and `finalizeSpawnChildFromBreeding`.
pub fn breed(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    parent: EntityId,
    partner: EntityId,
) {
    let (Some(a), Some(b)) = (ents.mob(parent), ents.mob(partner)) else {
        return;
    };
    let kind = a.kind;
    let (va, vb) = (a.variant, b.variant);
    let (ca, cb) = (classic::sheep(a).color, classic::sheep(b).color);
    let cause = a.love_cause.or(b.love_cause);
    let Some(pos) = ents.store.get(parent).map(|e| e.pos()) else {
        return;
    };
    let seed = crate::seeds::new_entity_seed(env.seeds);
    let child_kind = match (ents.mob(parent), ents.mob(partner)) {
        (Some(a), Some(b)) if kind.family() != super::Family::Classic => {
            super::fam::offspring_kind(a, b)
        }
        _ => kind,
    };
    let mut child = MobData::new(child_kind, seed);
    // The horses' and llamas' `getBreedOffspring` draw only from the parent's own random, in
    // their `breed_offspring`.
    let horse_like =
        super::fam::companion::is_horse(kind) || matches!(kind, Kind::Llama | Kind::TraderLlama);
    let pick = if horse_like {
        true
    } else {
        ents.mob_mut(parent).is_none_or(|m| m.random.next_boolean())
    };
    child.variant = if pick { va } else { vb };
    if kind == Kind::Sheep {
        classic::sheep_mut(&mut child).color = offspring_color(ca, cb, pick);
    }
    if kind.family() != super::Family::Classic
        && let (Some(a), Some(b)) = (ents.mob(parent), ents.mob(partner))
    {
        if horse_like {
            let mut random = a.random.clone();
            super::fam::breed_offspring(env.data, a, b, &mut child, &mut random);
            if let Some(m) = ents.mob_mut(parent) {
                m.random = random;
            }
        } else {
            let mut random = hybrid_base::random::LegacyRandom::new(env.random.next_long());
            super::fam::breed_offspring(env.data, a, b, &mut child, &mut random);
        }
    }
    child.age = crate::mob::age_lock::baby_start_age(child.kind);
    child.baby = true;
    let uuid = crate::seeds::new_uuid(env.seeds);
    // The breed event (`crate::hooks::EventKind::EntityBreed`): the experience is drawn from
    // the parent's random first, which nothing else draws from in between.
    let mut experience = None;
    if let Some(hooks) = ents.hooks_for(crate::hooks::EventKind::EntityBreed) {
        let xp = if env.rules.bool(Rule::MOB_DROPS) {
            ents.mob_mut(parent)
                .map_or(1, |m| m.random.next_int_bounded(7) + 1)
        } else {
            0
        };
        let Some(xp) = breed_event(
            &*hooks,
            ents,
            (uuid, child.kind),
            parent,
            partner,
            cause.unwrap_or(0),
            xp,
        ) else {
            // The attempt fails: the parents lose their love.
            for id in [parent, partner] {
                if let Some(m) = ents.mob_mut(id) {
                    m.in_love = 0;
                    m.love_cause = None;
                }
            }
            return;
        };
        experience = Some(xp);
    }
    // `snapTo(pos, 0, 0)` keeps the constructor's head yaw.
    let rot = Rotation {
        y_head_rot: super::constructor_y_rot(seed),
        ..Rotation::default()
    };
    let child = super::spawn(ents, level.network_ids(), uuid, pos, rot, child);
    let parent_uuid = ents.store.get(parent).map_or(0, |e| e.uuid());
    ents.spawned(Some(level), child, spawn_reason::BREEDING, parent_uuid);
    // The breeder for the orb's trigger (`getLoveCause` of either parent).
    let breeder = [parent, partner]
        .into_iter()
        .find_map(|id| ents.mob(id).and_then(|m| m.love_cause))
        .unwrap_or(0);
    let child_uuid = uuid;
    award_breeding(env.data, ents, parent, partner, Some(child));
    for id in [parent, partner] {
        if let Some(m) = ents.mob_mut(id) {
            m.age = 6000;
            m.in_love = 0;
            m.love_cause = None;
        }
    }
    entity_event(ents, env, parent, 18);
    // `finalizeSpawnChildFromBreeding`: `addFreshEntity(new ExperienceOrb(...))`, one orb of
    // the whole value without `award`'s merge roll.
    let xp = match experience {
        Some(xp) => xp,
        None if env.rules.bool(Rule::MOB_DROPS) => ents
            .mob_mut(parent)
            .map_or(1, |m| m.random.next_int_bounded(7) + 1),
        None => 0,
    };
    if xp > 0 {
        let cause = crate::output::orb_cause(
            crate::hooks::codes::xp_orb_reason::BREED,
            child_uuid,
            breeder,
        );
        ents.with_orb_cause(cause, |ents| {
            Game::experience_orb_spawn(
                env.seeds,
                ents,
                Some(level),
                level.network_ids(),
                pos,
                Vec3::ZERO,
                xp,
            )
        });
    }
}

/// The plugins' breed event (`crate::hooks::EventKind::EntityBreed`) of `parent` and `partner`
/// about to make the child `child` (its UUID and kind, not added yet) for the player
/// `breeder` (its UUID or 0): `None` when a plugin cancelled it, else the experience
/// (`experience` or a handler's).
pub fn breed_event(
    hooks: &dyn crate::hooks::GameHooks,
    ents: &Entities,
    child: (u128, Kind),
    parent: EntityId,
    partner: EntityId,
    breeder: u128,
    experience: i32,
) -> Option<i32> {
    let uuid_of = |id| ents.store.get(id).map_or(0, |e| e.uuid());
    let mut ev = crate::hooks::Event {
        entity: child.0,
        entity_type: child.1.type_id().name().to_owned(),
        other: uuid_of(parent),
        source: uuid_of(partner),
        player: breeder,
        value: i64::from(experience),
        ..crate::hooks::Event::new(crate::hooks::EventKind::EntityBreed)
    };
    hooks.event(crate::hooks::HookWorld::entities(ents), &mut ev);
    (!ev.cancelled).then(|| crate::hooks::experience_value(ev.value))
}

/// The player of a UUID in this world (`level.getPlayerByUUID`).
pub fn player_by_uuid(ents: &Entities, uuid: Option<u128>) -> Option<EntityId> {
    uuid.and_then(|u| ents.players_by_uuid.get(&u).copied())
}

/// The award of `finalizeSpawnChildFromBreeding` (and the turtle's and fox's breed goals):
/// the love cause of `parent`, else of `partner`, gets `animals_bred` and `bred_animals`.
/// Called before the love is reset.
pub fn award_breeding(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    parent: EntityId,
    partner: EntityId,
    child: Option<EntityId>,
) {
    use crate::advancements::trigger::{Event, TriggerKind};
    use crate::advancements::view;
    let cause = ents
        .mob(parent)
        .and_then(|m| m.love_cause)
        .and_then(|u| player_by_uuid(ents, Some(u)))
        .or_else(|| player_by_uuid(ents, ents.mob(partner).and_then(|m| m.love_cause)));
    let Some(player) = cause else {
        return;
    };
    if let Some(p) = ents.player_mut(player) {
        p.stats.award(crate::stats::custom::ANIMALS_BRED, 1);
    }
    if !view::listens(ents, player, TriggerKind::BRED_ANIMALS) {
        return;
    }
    if let (Some(a), Some(b)) = (
        view::snapshot(data, ents, parent),
        view::snapshot(data, ents, partner),
    ) {
        let c = child.and_then(|c| view::snapshot(data, ents, c));
        if let Some(p) = ents.player_mut(player) {
            p.advancements.trigger(Event::BredAnimals(a, b, c));
        }
    }
}

/// `FILLED_BUCKET.trigger(player, bucket)`.
pub fn filled_bucket(ents: &mut Entities, player: EntityId, bucket: &ItemStack) {
    if let Some(p) = ents.player_mut(player) {
        p.advancements.trigger_item(
            crate::state::advancements::trigger::TriggerKind::FILLED_BUCKET,
            bucket,
        );
    }
}

/// The entity of a UUID in this world, players first (`level.getEntity(uuid)`).
pub fn entity_by_uuid(ents: &Entities, uuid: u128) -> Option<EntityId> {
    ents.players_by_uuid.get(&uuid).copied().or_else(|| {
        ents.all_mobs()
            .map(|(id, _)| id)
            .find(|&id| ents.store.get(id).is_some_and(|e| e.uuid() == uuid))
    })
}

/// `onItemPickup(itemEntity)` of `picker` for an item entity with an owner (`thrower`):
/// `thrown_item_picked_up_by_entity` for a throwing player and, when a player picks it up,
/// `thrown_item_picked_up_by_player` (`ServerPlayer.onItemPickup`). `stack` is the item
/// entity's stack after the pickup (`getItem()`).
pub fn item_picked_up(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    picker: EntityId,
    thrower: u128,
    stack: &ItemStack,
) {
    use crate::advancements::trigger::{Event, TriggerKind};
    use crate::advancements::view;
    let by_entity = TriggerKind::THROWN_ITEM_PICKED_UP_BY_ENTITY;
    if let Some(owner) = ents.players_by_uuid.get(&thrower).copied() {
        view::fire(ents, owner, by_entity, |ents| {
            Event::EntityItem(by_entity, view::snapshot(data, ents, picker), stack.clone())
        });
    }
    let by_player = TriggerKind::THROWN_ITEM_PICKED_UP_BY_PLAYER;
    if ents.player(picker).is_some()
        && view::listens(ents, picker, by_player)
        && let Some(owner) = entity_by_uuid(ents, thrower)
    {
        view::fire(ents, picker, by_player, |ents| {
            Event::EntityItem(by_player, view::snapshot(data, ents, owner), stack.clone())
        });
    }
}

/// `SUMMONED_ENTITY.trigger(player, entity)` for each of `players`.
pub fn award_summoned(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    players: &[EntityId],
    entity: EntityId,
) {
    use crate::advancements::trigger::{Event, TriggerKind};
    use crate::advancements::view;
    let kind = TriggerKind::SUMMONED_ENTITY;
    let listening: Vec<EntityId> = players
        .iter()
        .copied()
        .filter(|&p| view::listens(ents, p, kind))
        .collect();
    if listening.is_empty() {
        return;
    }
    let Some(e) = view::snapshot(data, ents, entity) else {
        return;
    };
    for p in listening {
        if let Some(p) = ents.player_mut(p) {
            p.advancements.trigger(Event::Entity(kind, e.clone()));
        }
    }
}

/// The players whose box intersects `aabb` (`getEntitiesOfClass(ServerPlayer.class, aabb)`).
pub fn players_in(ents: &Entities, aabb: &hybrid_base::Aabb) -> Vec<EntityId> {
    ents.all_players()
        .map(|(id, _)| id)
        .filter(|&id| {
            ents.store
                .get(id)
                .is_some_and(|e| e.aabb().intersects(aabb))
        })
        .collect()
}

/// `Sheep.getOffspringColor`: the dye two parent colours craft into, else one of them.
fn offspring_color(a: u8, b: u8, pick_first: bool) -> u8 {
    // `DyeColor` ids: 0 white, 1 orange, 2 magenta, 3 light blue, 4 yellow, 5 lime, 6 pink,
    // 7 gray, 8 light gray, 9 cyan, 10 purple, 11 blue, 12 brown, 13 green, 14 red, 15 black.
    let (lo, hi) = (a.min(b), a.max(b));
    let mixed = match (lo, hi) {
        (0, 15) => Some(7),
        (0, 7) => Some(8),
        (0, 14) => Some(6),
        (0, 11) => Some(3),
        (0, 13) => Some(5),
        (4, 14) => Some(1),
        (10, 6) | (6, 10) => Some(2),
        (11, 14) => Some(10),
        (11, 13) => Some(9),
        _ => None,
    };
    mixed.unwrap_or(if pick_first { a } else { b })
}

/// The inventory index of a hand.
pub fn hand_index(ents: &Entities, player: EntityId, hand: Hand) -> usize {
    match hand {
        Hand::MainHand => ents.player(player).map_or(0, |p| p.inventory.selected),
        Hand::OffHand => OFFHAND,
    }
}

/// The stack in a player's hand.
pub fn held(ents: &Entities, player: EntityId, hand: Hand) -> ItemStack {
    let i = hand_index(ents, player, hand);
    ents.player(player)
        .map(|p| p.inventory.get(i).clone())
        .unwrap_or_default()
}

pub fn infinite(ents: &Entities, player: EntityId) -> bool {
    ents.player(player)
        .is_some_and(|p| p.game_mode == GameMode::Creative)
}

/// `usePlayerItem`: one item of the hand is used up unless the player has infinite materials.
pub fn use_item(ents: &mut Entities, player: EntityId, hand: Hand) {
    if infinite(ents, player) {
        return;
    }
    let i = hand_index(ents, player, hand);
    if let Some(p) = ents.player_mut(player)
        && let Some(s) = p.inventory.get_mut(i)
    {
        s.shrink(1);
    }
}

/// `ItemUtils.createFilledResult`: the hand's stack turns into `filled` (one item of it).
pub fn fill_held(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    hand: Hand,
    filled: ItemStack,
) {
    fill_held_with(ents, env, player, hand, filled, true);
}

/// `createFilledResult(.., false)` (bucketed mobs, stew): a creative player gets `filled`
/// every time, not only once.
pub fn fill_held_unlimited(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    hand: Hand,
    filled: ItemStack,
) {
    fill_held_with(ents, env, player, hand, filled, false);
}

fn fill_held_with(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    hand: Hand,
    filled: ItemStack,
    limit_creative: bool,
) {
    let creative = infinite(ents, player);
    let i = hand_index(ents, player, hand);
    let pos = ents.store.get(player).map_or(Vec3::ZERO, |e| e.pos());
    let Some(p) = ents.player_mut(player) else {
        return;
    };
    let mut filled = filled;
    if creative {
        // The held stack is kept; with infinite materials `add` never fails.
        if !limit_creative || p.inventory.find_matching(&filled).is_none() {
            p.inventory.add(None, &mut filled, true);
        }
        return;
    }
    let Some(s) = p.inventory.get_mut(i) else {
        return;
    };
    s.shrink(1);
    if s.is_empty() {
        *s = filled;
    } else if !p.inventory.add(None, &mut filled, false) {
        // `drop(filled, false)`: it falls in front of the player.
        let (uuid, y_rot, _, item_random) = crate::seeds::new_item_entity(env.seeds);
        env.out.push(Effect::DropItem {
            dropper: None,
            random: item_random,
            uuid,
            pos: pos + Vec3::new(0.0, 1.32, 0.0),
            velocity: Vec3::new(0.0, 0.1, 0.0),
            y_rot,
            pickup_delay: 40,
            stack: filled,
        });
    }
}

/// `Player.interactOn(entity, hand, location)` for a mob: the mob's own interaction, then the
/// held item's (`interactLivingEntity`).
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn interact_on(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    player: EntityId,
    target: EntityId,
    hand: Hand,
    sneaking: bool,
) -> Interaction {
    if ents
        .player(player)
        .is_none_or(|p| p.game_mode == GameMode::Spectator)
    {
        // A spectator opens a container vehicle's menu (`entity instanceof MenuProvider`).
        if ents.player(player).is_some() {
            Game::open_container(ents, env, cx, player, target);
        }
        return Interaction::Pass;
    }
    if ents.boat(target).is_some() {
        // `AbstractBoat.interact`: leads first, then getting in.
        let r = super::tame::leash_interact(ents, env, player, target, hand, sneaking);
        if r.consumes() {
            return r;
        }
        let out_of_control = ents
            .boat(target)
            .is_some_and(|b| b.out_of_control_ticks >= 60.0);
        if !sneaking && !out_of_control && Game::start_riding(ents, env, player, target, false) {
            return Interaction::Success;
        }
        // `AbstractChestBoat.interact`: sneaking, or a boat that takes nobody more (full, or
        // with its eyes in water), opens the chest.
        if ents.boat(target).is_some_and(|b| b.kind.chest) {
            if Game::can_add_passenger(ents, target) && !sneaking {
                return Interaction::Pass;
            }
            Game::open_container(ents, env, cx, player, target);
            // `PiglinAi.angerNearbyPiglins(player, true)`.
            super::fam::brainy::piglin::anger_nearby_piglins(level, ents, env, cx, player, true);
            return Interaction::Success;
        }
        return Interaction::Pass;
    }
    if let Some(kind) = ents.minecart(target).map(|m| m.kind) {
        let r = Game::minecart_interact(ents, env, cx, player, target, hand, sneaking);
        // `MinecartChest.interact`: `PiglinAi.angerNearbyPiglins(player, true)`.
        if kind == crate::state::minecart::MinecartKind::Chest && r.consumes() {
            super::fam::brainy::piglin::anger_nearby_piglins(level, ents, env, cx, player, true);
        }
        return r;
    }
    if !ents.mob(target).is_some_and(MobData::is_alive) {
        return Interaction::Pass;
    }
    let stack = held(ents, player, hand);
    let before = stack.count;
    let r = mob_interact(level, ents, env, cx, player, target, hand, sneaking, &stack);
    if r.consumes() {
        // Creative players keep their items.
        if infinite(ents, player) {
            let i = hand_index(ents, player, hand);
            if let Some(p) = ents.player_mut(player)
                && let Some(s) = p.inventory.get_mut(i)
                && s.item == stack.item
                && s.count < before
            {
                s.count = before;
            }
        }
        return r;
    }
    if !stack.is_empty() {
        return item_interact(ents, env, player, target, hand, &stack);
    }
    Interaction::Pass
}

/// `entity.gameEvent(event, source)`: at the entity's position.
pub fn entity_game_event(
    ents: &Entities,
    env: &mut Env<'_>,
    entity: EntityId,
    event: u16,
    source: Option<EntityId>,
) {
    if let Some(pos) = ents.store.get(entity).map(|e| e.pos()) {
        crate::output::game_event(env.out, event, pos, source);
    }
}

/// `Mob.interact`: name tags and spawn eggs, leads, then `mobInteract`; the important
/// interactions and `mobInteract` post `ENTITY_INTERACT` when they consume the action.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
fn mob_interact(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    player: EntityId,
    target: EntityId,
    hand: Hand,
    sneaking: bool,
    stack: &ItemStack,
) -> Interaction {
    let name = item::item_id(stack).name();
    // `CamelHusk.interact` and `AbstractNautilus.interact`: any interaction keeps it.
    if let Some(m) = ents.mob_mut(target)
        && matches!(
            m.kind,
            super::Kind::CamelHusk | super::Kind::Nautilus | super::Kind::ZombieNautilus
        )
    {
        m.persistent = true;
    }
    // `checkAndHandleImportantInteractions`.
    let interacted = |ents: &Entities, env: &mut Env<'_>| {
        let event = crate::game_events::events().entity_interact;
        entity_game_event(ents, env, target, event, Some(player));
    };
    if name == names::item::NAME_TAG {
        let r = name_tag(ents, player, target, hand, stack);
        if r.consumes() {
            interacted(ents, env);
            return r;
        }
    }
    if let Some(egg_kind) = spawn_egg_kind(stack) {
        // `SpawnEggItem.spawnOffspringFromSpawnEgg`; without an offspring the interaction
        // goes on to the leads and `mobInteract`.
        let own = ents.mob(target).map(|m| m.kind);
        if own == Some(egg_kind) && spawn_offspring(level, ents, player, target, hand) {
            interacted(ents, env);
            return Interaction::Success;
        }
    }
    // `Entity.interact`: leads (with their own game events).
    let r = super::tame::leash_interact(ents, env, player, target, hand, sneaking);
    if r != Interaction::Pass {
        return r;
    }
    // `mobInteract`.
    let r = own_interact(level, ents, env, cx, player, target, hand, sneaking, stack);
    if r.consumes() {
        interacted(ents, env);
    }
    r
}

/// `mobInteract` of the mob kinds.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
fn own_interact(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    player: EntityId,
    target: EntityId,
    hand: Hand,
    sneaking: bool,
    stack: &ItemStack,
) -> Interaction {
    let name = item::item_id(stack).name();
    let kind = ents.mob(target).map_or(Kind::Zombie, |m| m.kind);
    if kind.family() != super::Family::Classic {
        let mut ix = super::fam::Interact {
            level,
            ents,
            env,
            cx,
            player,
            target,
            hand,
            sneaking,
            stack,
        };
        return super::fam::interact(&mut ix, kind);
    }
    match kind {
        Kind::Creeper
            if super::fam::companion::in_tag(
                env.data,
                stack,
                hybrid_data::tags::item::CREEPER_IGNITERS,
            ) =>
        {
            // `Creeper.mobInteract`: the igniter's sound (not for the player), then `ignite`.
            let sound = if name == names::item::FIRE_CHARGE {
                names::sound_event::ITEM_FIRECHARGE_USE
            } else {
                names::sound_event::ITEM_FLINTANDSTEEL_USE
            };
            let Some(pos) = ents.store.get(target).map(|e| e.pos()) else {
                return Interaction::Pass;
            };
            let pitch = ents
                .mob_mut(target)
                .map_or(1.0, |m| m.random.next_float() * 0.4 + 0.8);
            let seed = crate::output::sound_seed(env.seeds);
            play_sound(
                env.out,
                Some(player),
                pos,
                sound,
                SoundSource::Hostile,
                1.0,
                pitch,
                seed,
            );
            // Paper's `CreeperIgniteEvent`: cancelled, the creeper stays calm.
            let ignite = crate::gameplay_actions::fire(
                ents,
                crate::gameplay_actions::action::CREEPER_IGNITE,
                target,
                |a| a.flags(1),
            )
            .is_none_or(|f| !f.cancelled && f.flags & 1 != 0);
            let igniter = ents.store.get(player).map_or(0, |e| e.uuid());
            if ignite
                && let Some(c) = ents
                    .mob_mut(target)
                    .and_then(super::fam::classic::try_creeper_mut)
            {
                c.ignited = true;
                c.set_igniter(igniter);
            }
            if item::is_damageable(stack) {
                hurt_held(ents, env, player, hand, 1);
            } else {
                let i = hand_index(ents, player, hand);
                if let Some(s) = ents.player_mut(player).and_then(|p| p.inventory.get_mut(i)) {
                    s.shrink(1);
                }
            }
            return Interaction::Success;
        }
        Kind::Cow if name == names::item::BUCKET && !ents.mob(target).is_some_and(|m| m.baby) => {
            // `AbstractCow.mobInteract`: the milk sound is the player's own (`player.playSound`:
            // its client plays it, the others hear it).
            if let Some(pos) = ents.store.get(player).map(|e| e.pos()) {
                let seed = crate::output::sound_seed(env.seeds);
                play_sound(
                    env.out,
                    Some(player),
                    pos,
                    names::sound_event::ENTITY_COW_MILK,
                    SoundSource::Players,
                    1.0,
                    1.0,
                    seed,
                );
            }
            if let Some(milk) = hybrid_data::registry::ITEM.id(names::item::MILK_BUCKET) {
                fill_held(ents, env, player, hand, ItemStack::new(milk, 1));
            }
            return Interaction::Success;
        }
        Kind::Sheep if name == names::item::SHEARS => {
            let ready = ents
                .mob(target)
                .is_some_and(|m| m.is_alive() && !*m.sheared && !m.baby);
            // Bukkit's `PlayerShearEntityEvent`: cancelled, nothing happens.
            if ready
                && crate::gameplay_actions::player_shear(
                    ents,
                    player,
                    target,
                    u32::from(hand == Hand::OffHand),
                    stack,
                )
            {
                shear_sheep(level, ents, env, target, SoundSource::Players, stack);
                let event = crate::game_events::events().shear;
                entity_game_event(ents, env, target, event, Some(player));
                hurt_held(ents, env, player, hand, 1);
                return Interaction::Success;
            }
            return Interaction::Consume;
        }
        Kind::Pig => {
            let food = is_food(env.data, kind, stack.item);
            let ridden = !ents.passengers_of(target).is_empty();
            let saddled = ents
                .mob(target)
                .is_some_and(crate::mob::equipment::is_saddled);
            if !food && saddled && !ridden && !sneaking {
                Game::start_riding(ents, env, player, target, false);
                return Interaction::Success;
            }
            let r = animal_interact(ents, env, player, target, hand, stack);
            if r.consumes() {
                return r;
            }
            if name == names::item::SADDLE {
                return equip_saddle(ents, env, player, target, hand);
            }
            return Interaction::Pass;
        }
        _ => {}
    }
    if kind.ageable() {
        return animal_interact(ents, env, player, target, hand, stack);
    }
    Interaction::Pass
}

/// `Animal.mobInteract`: food makes adults fall in love and babies grow faster.
/// `ItemUtils.createFilledResult` for the family kinds: the held item becomes `item`.
pub fn fill_held_pub(ix: &mut super::fam::Interact<'_, '_>, item: &str) {
    if let Some(id) = hybrid_data::registry::ITEM.id(item) {
        fill_held(ix.ents, ix.env, ix.player, ix.hand, ItemStack::new(id, 1));
    }
}

/// `stack.consume(1, player)` for the family kinds (creative players keep it).
pub fn use_held_pub(ix: &mut super::fam::Interact<'_, '_>) {
    use_item(ix.ents, ix.player, ix.hand);
}

/// `hurtAndBreak(amount, player, hand)` of the held item for the family kinds.
pub fn hurt_held_pub(ix: &mut super::fam::Interact<'_, '_>, amount: i32) {
    hurt_held(ix.ents, ix.env, ix.player, ix.hand, amount);
}

/// `Animal.usePlayerItem`; `Axolotl.usePlayerItem` turns a bucket of tropical fish into a
/// water bucket.
fn use_player_item(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    target: EntityId,
    hand: Hand,
    stack: &ItemStack,
) {
    let axolotl = ents.mob(target).is_some_and(|m| m.kind == Kind::Axolotl);
    if axolotl
        && Some(stack.item) == hybrid_data::registry::ITEM.id(names::item::TROPICAL_FISH_BUCKET)
    {
        if let Some(id) = hybrid_data::registry::ITEM.id(names::item::WATER_BUCKET) {
            fill_held(ents, env, player, hand, ItemStack::new(id, 1));
        }
    } else {
        use_item_with_remainder(ents, env, player, hand);
    }
}

/// `Mob.usePlayerItem`: one item used up, then the stack's `use_remainder`
/// (`UseRemainder.convertIntoRemainder`): it replaces an emptied stack, else goes to the
/// inventory or is dropped (`handleExtraItemsCreatedOnUse`).
fn use_item_with_remainder(ents: &mut Entities, env: &mut Env<'_>, player: EntityId, hand: Hand) {
    if infinite(ents, player) {
        return;
    }
    let i = hand_index(ents, player, hand);
    let mut extra = None;
    if let Some(p) = ents.player_mut(player)
        && let Some(s) = p.inventory.get_mut(i)
    {
        let remainder = hybrid_item::consumable::use_remainder(s);
        let before = s.count;
        s.shrink(1);
        if let Some(rest) = remainder.filter(|_| s.count < before) {
            if s.is_empty() {
                *s = rest;
            } else {
                extra = Some(rest);
            }
        }
        if let Some(rest) = &mut extra
            && p.inventory.add(None, rest, false)
        {
            extra = None;
        }
    }
    if let Some(rest) = extra.filter(|r| !r.is_empty()) {
        Game::drop_from_player(ents, env, player, rest, false);
    }
}

/// `Animal.mobInteract` for the family kinds: feeding, love mode and growing babies.
pub fn animal_interact_pub(ix: &mut super::fam::Interact<'_, '_>) -> Interaction {
    animal_interact(ix.ents, ix.env, ix.player, ix.target, ix.hand, ix.stack)
}

pub fn animal_interact(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    target: EntityId,
    hand: Hand,
    stack: &ItemStack,
) -> Interaction {
    let Some(m) = ents.mob(target) else {
        return Interaction::Pass;
    };
    if !is_food(env.data, m.kind, stack.item) {
        // `AgeableMob.mobInteract`: the golden dandelion.
        return super::age_lock::interact(ents, env, player, target, hand, stack)
            .unwrap_or(Interaction::Pass);
    }
    let age = m.age;
    let uuid = ents.store.get(player).map(|e| e.uuid());
    // `canFallInLove`: the happy ghast never falls in love from food, a `Turtle` not while
    // it carries an egg, a `Hoglin` not while pacified.
    let can_fall_in_love = m.in_love <= 0
        && m.kind != Kind::HappyGhast
        && !(m.kind == Kind::Turtle && super::fam::wildlife::st(m).has_egg)
        && !(m.kind == Kind::Hoglin
            && m.brain
                .as_deref()
                .is_some_and(|b| b.has(super::brain::MemoryType::Pacified)));
    if age == 0 && can_fall_in_love {
        use_player_item(ents, env, player, target, hand, stack);
        // Bukkit's `EntityEnterLoveModeEvent`: cancelled, the food is eaten without love.
        let ticks = match crate::gameplay_actions::fire(
            ents,
            crate::gameplay_actions::action::ENTER_LOVE_MODE,
            target,
            |a| a.other_of(ents, Some(player)).value(600),
        ) {
            Some(f) if f.cancelled => None,
            Some(f) => Some(i32::try_from(f.value).unwrap_or(600)),
            None => Some(600),
        };
        if let Some(ticks) = ticks {
            if let Some(m) = ents.mob_mut(target) {
                m.in_love = ticks;
                m.love_cause = uuid;
            }
            entity_event(ents, env, target, 18);
        }
        eating_sound(ents, env, target);
        return Interaction::Success;
    }
    // `canAgeUp`: a locked baby passes on to the golden dandelion (not food).
    if m.baby && !m.age_locked {
        use_player_item(ents, env, player, target, hand, stack);
        if let Some(m) = ents.mob_mut(target) {
            age_up(m, speed_up_seconds_when_feeding(-age), true);
        }
        eating_sound(ents, env, target);
        return Interaction::Success;
    }
    // `super.mobInteract`: nothing else uses the food on the server.
    Interaction::Pass
}

/// `AgeableMob.getSpeedUpSecondsWhenFeeding`.
pub fn speed_up_seconds_when_feeding(ticks_until_adult: i32) -> i32 {
    ((ticks_until_adult / 20) as f32 * 0.1) as i32
}

/// `AgeableMob.ageUp(seconds, forced)`: a forced age up adds to `forcedAge` (and starts the
/// particle timer); reaching age 0 sets the age to `forcedAge`, the breeding cooldown.
pub fn age_up(m: &mut MobData, seconds: i32, forced: bool) {
    let new_age = (m.age + seconds * 20).min(0);
    let delta = new_age - m.age;
    m.age = new_age;
    if forced {
        m.forced_age += delta;
        if m.forced_age_timer == 0 {
            m.forced_age_timer = 40;
        }
    }
    if m.age == 0 {
        m.age = m.forced_age;
    }
}

/// `playEatingSound`: pigs and frogs have one.
pub fn eating_sound(ents: &mut Entities, env: &mut Env<'_>, target: EntityId) {
    let sound = match ents.mob(target) {
        // `Frog.playEatingSound`: follows the frog, no voice pitch.
        Some(m) if m.kind == Kind::Frog => {
            crate::survival::play_entity_sound(
                env.seeds,
                env.out,
                ents,
                None,
                target,
                names::sound_event::ENTITY_FROG_EAT,
                SoundSource::Neutral,
                2.0,
                1.0,
            );
            return;
        }
        Some(m) if m.kind == Kind::Pig => super::kinds::pig_eat_sound(env.data, m),
        _ => return,
    };
    combat::mob_sound(ents, env, target, sound);
}

/// `Sheep.shear`: the wool of the loot table `shearing/sheep` (1 to 3 of its colour) pops
/// out, one item each, pushed by the sheep's random.
pub(crate) fn shear_sheep(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    target: EntityId,
    source: SoundSource,
    tool: &ItemStack,
) {
    crate::survival::play_entity_sound(
        env.seeds,
        env.out,
        ents,
        None,
        target,
        names::sound_event::ENTITY_SHEEP_SHEAR,
        source,
        1.0,
        1.0,
    );
    let Some(pos) = ents.store.get(target).map(|e| e.pos()) else {
        return;
    };
    // `dropFromShearingLootTable` while the sheep still has its wool.
    let params = super::fam::brainy::InteractionParams::Shearing(tool);
    let table = names::loot_table::SHEARING_SHEEP;
    let drops = super::fam::brainy::interaction_loot(
        level, ents, env.types, env.random, target, table, &params,
    );
    let dropper = ents.dropper(target);
    for drop in drops {
        for _ in 0..drop.count {
            let Some(m) = ents.mob_mut(target) else {
                return;
            };
            // `spawnAtLocation(stack, 1.0F)`: an item one block up with the default motion.
            let (uuid, y_rot, velocity, item_random) = crate::seeds::new_item_entity(env.seeds);
            let r = &mut m.random;
            let extra = Vec3::new(
                f64::from((r.next_float() - r.next_float()) * 0.1),
                f64::from(r.next_float() * 0.05),
                f64::from((r.next_float() - r.next_float()) * 0.1),
            );
            env.out.push(Effect::DropItem {
                dropper,
                random: item_random,
                uuid,
                pos: pos + Vec3::new(0.0, 1.0, 0.0),
                velocity: velocity + extra,
                y_rot,
                pickup_delay: 10,
                stack: drop.with_count(1),
            });
        }
    }
    if let Some(m) = ents.mob_mut(target) {
        *m.sheared = true;
    }
    if let Some(mut e) = ents.store.get_mut(target) {
        e.mark_data_dirty();
    }
}

/// Saddles a pig (`Equippable.equipOnTarget`: the saddle's `equippable` component with
/// `equip_on_interact`): `setItemSlot` with one of the held stack, a guaranteed drop.
fn equip_saddle(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    target: EntityId,
    hand: Hand,
) -> Interaction {
    let ok = ents
        .mob(target)
        .is_some_and(|m| m.is_alive() && !crate::mob::equipment::is_saddled(m) && !m.baby);
    if !ok {
        return Interaction::Pass;
    }
    let i = hand_index(ents, player, hand);
    let saddle = ents
        .player(player)
        .map(|p| p.inventory.get(i).with_count(1))
        .unwrap_or_default();
    let slot = item::EquipmentSlot::Saddle;
    let equipped = ents.mob_mut(target).map(|m| {
        let equipped = crate::equip::mob_set_slot(m, slot, saddle);
        m.equipment.set_guaranteed_drop(slot);
        equipped
    });
    if let Some(equipped) = equipped {
        ents.equipment_updates.push(target);
        equipped.emit_to(ents, env.out, target);
    }
    use_item(ents, player, hand);
    Interaction::Success
}

/// `NameTagItem.interactLivingEntity`: a named tag names the mob and keeps it from
/// despawning.
fn name_tag(
    ents: &mut Entities,
    player: EntityId,
    target: EntityId,
    hand: Hand,
    stack: &ItemStack,
) -> Interaction {
    let Some(name) = stack.component(hybrid_protocol::components::ids::CUSTOM_NAME) else {
        return Interaction::Pass;
    };
    let name: Box<[u8]> = name.into();
    // Paper's `PlayerNameEntityEvent`: cancelled, the tag stays unused.
    if !crate::gameplay_actions::allowed(
        ents,
        crate::gameplay_actions::action::NAME_ENTITY,
        player,
        |a| a.other_of(ents, Some(target)).item(stack),
    ) {
        return Interaction::Pass;
    }
    if let Some(m) = ents.mob_mut(target) {
        m.custom_name = Some(name);
        m.persistent = true;
    }
    if let Some(mut e) = ents.store.get_mut(target) {
        e.mark_data_dirty();
    }
    use_item(ents, player, hand);
    Interaction::Success
}

/// `ItemStack.interactLivingEntity` after the mob passed: the stack's `equippable` component
/// with `equip_on_interact` (`Equippable.equipOnTarget`), then the item's own
/// `interactLivingEntity` (dyes on sheep; name tags are in [`mob_interact`]). A consumed
/// interaction posts `ENTITY_INTERACT` (`Player.interactOn`).
fn item_interact(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    target: EntityId,
    hand: Hand,
    stack: &ItemStack,
) -> Interaction {
    let mut r = equip_on_target(ents, env, player, target, hand, stack);
    if r == Interaction::Pass {
        r = dye_sheep(ents, env, player, target, hand, stack);
    }
    if r.consumes() {
        let event = crate::game_events::events().entity_interact;
        entity_game_event(ents, env, target, event, Some(player));
    }
    r
}

/// `itemStack.interactLivingEntity(player, mob, hand)` for the family kinds that call it in
/// their `mobInteract` (saddles and harnesses through `Equippable.equipOnTarget`).
pub fn item_interact_pub(ix: &mut super::fam::Interact<'_, '_>) -> Interaction {
    item_interact(ix.ents, ix.env, ix.player, ix.target, ix.hand, ix.stack)
}

/// `LivingEntity.canUseSlot` of the kinds that restrict their saddle or body slot.
pub fn can_use_slot(m: &MobData, slot: item::EquipmentSlot) -> bool {
    use item::EquipmentSlot::{Body, Saddle};
    let adult = m.is_alive() && !m.baby;
    match (m.kind, slot) {
        (Kind::Pig | Kind::Strider, Saddle) | (Kind::HappyGhast | Kind::SulfurCube, Body) => adult,
        // `Camel.isTamed` is always true.
        (Kind::Camel | Kind::CamelHusk, Saddle) => adult,
        (Kind::Donkey | Kind::Mule, Saddle)
        | (Kind::Nautilus | Kind::ZombieNautilus, Saddle | Body) => adult && m.tame,
        _ => true,
    }
}

/// `Equippable.equipOnTarget` for the items whose component has `equip_on_interact` (saddles,
/// harnesses, nautilus armor): an alive mob of the component's allowed entities with that slot
/// usable and empty takes one item, which it drops for sure when it dies.
fn equip_on_target(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    target: EntityId,
    hand: Hand,
    stack: &ItemStack,
) -> Interaction {
    let Some(equippable) = item::equippable(stack).filter(|e| e.equip_on_interact) else {
        return Interaction::Pass;
    };
    let slot = equippable.slot;
    let Some(m) = ents.mob(target) else {
        return Interaction::Pass;
    };
    let kind = m.kind;
    // A pig keeps its saddle as a flag and takes it in its own `mobInteract`.
    let fits = kind != Kind::Pig
        && can_use_slot(m, slot)
        && m.equipment.get(slot).is_empty()
        && m.is_alive()
        && equippable.can_be_equipped_by(env.data, kind.type_id().0);
    if !fits {
        return Interaction::Pass;
    }
    let one = stack.with_count(1);
    // `itemStack.split(1)`: taken from the hand in creative too.
    let i = hand_index(ents, player, hand);
    if let Some(p) = ents.player_mut(player)
        && let Some(s) = p.inventory.get_mut(i)
    {
        s.shrink(1);
    }
    let Some(m) = ents.mob_mut(target) else {
        return Interaction::Pass;
    };
    // `setItemSlot` with `onEquipItem`, then `setGuaranteedDrop`.
    let equipped = crate::equip::mob_set_slot(m, slot, one);
    m.equipment.set_guaranteed_drop(slot);
    equipped.emit_to(ents, env.out, target);
    if let Some(update) = super::equipment::tracking_update(ents, target) {
        env.out.push(update);
    }
    Interaction::Success
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheep_colours_mix_like_dyes() {
        // White and black make gray, red and yellow orange; others keep a parent's colour.
        assert_eq!(offspring_color(0, 15, true), 7);
        assert_eq!(offspring_color(14, 4, false), 1);
        assert_eq!(offspring_color(1, 3, true), 1);
        assert_eq!(offspring_color(1, 3, false), 3);
    }
}
