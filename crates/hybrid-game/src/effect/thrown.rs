//! Thrown splash and lingering potions (`ThrownSplashPotion`, `ThrownLingeringPotion`,
//! `AbstractThrownPotion`, `ThrowableItemProjectile`, `ThrowableProjectile`): throwing them
//! (`ThrowablePotionItem.use`), their flight and what they do when they land
//! ([`super::cloud::potion_hit`]). Their data lives in the special entity store
//! ([`crate::mob::boss::special::SpecialData::ThrownPotion`]).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::actions::{Game, MobActions, MobMissile, MobProjectile, SpearActions};
use hybrid_data::names;

use hybrid_base::random::RandomSource;
use hybrid_base::{Aabb, BlockPos, Direction, Vec3};
use hybrid_block::StateExt;
use hybrid_data::block::BlockState;
use hybrid_data::block::property::LIT;
use hybrid_data::entity::{EntityTypeId, ids};
use hybrid_nbt::{Compound, Tag};
use hybrid_protocol::codec::Encode;
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_world::entity::{EntityFlags, EntityId, NetworkIds, NewEntity};

use super::potion::PotionContents;
use crate::item::ItemStack;
use crate::output::play_sound;
use crate::physics;
use crate::physics::Blocks;
use crate::state::Entities;
use crate::state::context::Env;
use crate::state::context::SpecialTick;
use crate::state::mob::boss::special::SpecialData;
use crate::state::mob::world_action::WorldAction;

pub use crate::state::effect::thrown::ThrownPotion;

/// Whether `kind` is a thrown potion.
pub fn is_thrown_potion(kind: EntityTypeId) -> bool {
    kind == ids::SPLASH_POTION || kind == ids::LINGERING_POTION
}

/// The entity type a potion item is thrown as, if it is throwable.
pub fn kind_of(stack: &ItemStack) -> Option<EntityTypeId> {
    match hybrid_data::registry::ITEM.name(stack.item)? {
        names::item::SPLASH_POTION => Some(ids::SPLASH_POTION),
        names::item::LINGERING_POTION => Some(ids::LINGERING_POTION),
        _ => None,
    }
}

/// `ThrowablePotionItem.asProjectile` at `at` (a dispenser, an ominous item spawner) and
/// `Projectile.spawnProjectileUsingShoot` along `dir`: a potion of one of `stack` without an
/// owner. Returns the potion entity.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn spawn_shot(
    seeds: &crate::seeds::Seeds,
    ents: &mut Entities,
    level: Option<&crate::state::Level>,
    network_ids: &NetworkIds,
    at: Vec3,
    stack: &ItemStack,
    dir: Vec3,
    power: f32,
    uncertainty: f32,
) -> Option<EntityId> {
    let kind = kind_of(stack)?;
    // The potion's own random (its constructor takes the next entity seed), then `shoot`
    // draws the spread from it.
    let mut own = hybrid_base::random::LegacyRandom::new(crate::seeds::new_entity_seed(seeds));
    let (velocity, rot) = Game::shoot(&mut own, dir, power, uncertainty);
    let mut new = NewEntity::new(kind, network_ids.next(), crate::seeds::new_uuid(seeds), at);
    new.velocity = velocity;
    new.rot = rot;
    new.flags = EntityFlags::HAS_IMPULSE;
    let mut potion = stack.clone();
    potion.count = 1;
    let id = ents.spawn_special(
        new,
        SpecialData::ThrownPotion(Box::new(ThrownPotion {
            owner: None,
            owner_uuid: None,
            stack: potion.into(),
            left_owner: false,
            tick_count: 0,
            has_been_shot: false,
            fall_distance: 0.0,
            fluids: crate::state::motion::FluidTracking::default(),
            random_state: own.state(),
        })),
    );
    ents.launched(level, id, None).then_some(id)
}

/// `ThrowablePotionItem.use` (with the throw sound of `SplashPotionItem` /
/// `LingeringPotionItem`): throws a copy of `stack` from the eyes of `thrower` and shrinks the
/// stack unless the thrower has infinite materials. Returns the potion entity.
pub fn throw(
    ents: &mut Entities,
    level: Option<&crate::state::Level>,
    env: &mut Env<'_>,
    network_ids: &NetworkIds,
    thrower: EntityId,
    stack: &mut ItemStack,
    infinite: bool,
) -> Option<EntityId> {
    let kind = kind_of(stack)?;
    let known_movement = Game::known_movement(ents, thrower);
    let e = ents.store.get(thrower)?;
    let (pos, rot, flags) = (e.pos(), e.rot(), e.flags());
    // `getEyeY()`: the pose's eye height (a crouching thrower's is 1.27, not 1.5 / 1.8 * 1.62).
    let eye = crate::player_size::player_eye_height(ents, thrower);
    let (sound, source) = if kind == ids::SPLASH_POTION {
        (
            names::sound_event::ENTITY_SPLASH_POTION_THROW,
            SoundSource::Players,
        )
    } else {
        (
            names::sound_event::ENTITY_LINGERING_POTION_THROW,
            SoundSource::Neutral,
        )
    };
    let pitch = 0.4 / (env.random.next_float() * 0.4 + 0.8);
    // `Level.playSound` seeds from `threadSafeRandom`, not the level random.
    let seed = crate::output::sound_seed(env.seeds);
    play_sound(env.out, None, pos, sound, source, 0.5, pitch, seed);
    // `shootFromRotation(source, xRot, yRot, -20, 0.5, 1)`.
    let rad = std::f32::consts::PI / 180.0;
    let (x_rot, y_rot) = (rot.x_rot, rot.y_rot);
    let sin = |a: f32| hybrid_base::math::sin(f64::from(a));
    let cos = |a: f32| hybrid_base::math::cos(f64::from(a));
    let dir = Vec3::new(
        f64::from(-sin(y_rot * rad) * cos(x_rot * rad)),
        f64::from(-sin((x_rot - 20.0) * rad)),
        f64::from(cos(y_rot * rad) * cos(x_rot * rad)),
    );
    // The potion's own random (its constructor takes the next entity seed), then `shoot`
    // draws the spread from it.
    let mut own = hybrid_base::random::LegacyRandom::new(crate::seeds::new_entity_seed(env.seeds));
    let (velocity, rot) = Game::shoot(&mut own, dir, 0.5, 1.0);
    let uuid = crate::seeds::new_uuid(env.seeds);
    let on_ground = flags.contains(EntityFlags::ON_GROUND);
    let velocity = velocity
        + Vec3::new(
            known_movement.x,
            if on_ground { 0.0 } else { known_movement.y },
            known_movement.z,
        );
    let start = Vec3::new(pos.x, pos.y + eye - f64::from(0.1_f32), pos.z);
    let mut new = NewEntity::new(kind, network_ids.next(), uuid, start);
    new.velocity = velocity;
    new.rot = rot;
    new.flags = EntityFlags::HAS_IMPULSE;
    let mut potion = stack.clone();
    potion.count = 1;
    let owner_uuid = ents.store.get(thrower).map(|e| e.uuid());
    let id = ents.spawn_special(
        new,
        SpecialData::ThrownPotion(Box::new(ThrownPotion {
            owner: Some(thrower),
            owner_uuid,
            stack: potion.into(),
            left_owner: false,
            tick_count: 0,
            has_been_shot: false,
            fall_distance: 0.0,
            fluids: crate::state::motion::FluidTracking::default(),
            random_state: own.state(),
        })),
    );
    if !ents.launched(level, id, Some(thrower)) {
        return None;
    }
    if !infinite {
        stack.shrink(1);
    }
    Some(id)
}

fn thrown_mut(ents: &mut Entities, id: EntityId) -> Option<&mut ThrownPotion> {
    match ents.special_mut(id)? {
        SpecialData::ThrownPotion(p) => Some(p),
        _ => None,
    }
}

/// `Entity.canBeHitByProjectile` ([`crate::mob::projectile::can_be_hit_by_projectile`]).
pub fn can_be_hit(ents: &Entities, id: EntityId) -> bool {
    Game::can_be_hit_by_projectile(ents, id)
}

/// Whether `id` is a living entity (mob or player).
pub fn is_living(ents: &Entities, id: EntityId) -> bool {
    ents.mob(id).is_some() || ents.player(id).is_some()
}

/// `ProjectileUtil.computeMargin`.
pub fn margin(tick_count: i32) -> f32 {
    let m = (tick_count - 2) as f32 / 20.0;
    m.clamp(0.0, 0.3)
}

/// `ThrowableProjectile.tick` of a thrown potion.
pub fn tick(t: &mut SpecialTick<'_, '_>) {
    let id = t.id;
    let Some(e) = t.ents.store.get(id) else {
        return;
    };
    let (pos, aabb, mut v, mut rot) = (e.pos(), e.aabb(), e.velocity(), e.rot());
    // `getOwner()`: the owner by its UUID (a loaded potion, a respawned or relogged thrower).
    let found = match t.ents.special(id) {
        Some(SpecialData::ThrownPotion(p)) => Game::resolve_owner(t.ents, p.owner, p.owner_uuid),
        _ => None,
    };
    let Some(p) = thrown_mut(t.ents, id) else {
        return;
    };
    p.owner = found;
    p.tick_count = p.tick_count.saturating_add(1);
    let (owner, left_owner, tick_count) = (p.owner, p.left_owner, p.tick_count);
    let in_water = p.fluids.in_water;
    if !t.level.is_loaded(BlockPos::containing(pos.x, pos.y, pos.z)) {
        return;
    }
    let drag = crate::state::mob::projectile::BubbleDrag::Projectile;
    // `handleFirstTickBubbleColumn`.
    if tick_count == 1 {
        Game::bubble_columns(t.level, t.ents, t.env.random, t.cx, id, None, drag);
        v = t.ents.store.get(id).map_or(v, |e| e.velocity());
    }
    // `applyGravity`, `applyInertia`.
    v = v + Vec3::new(0.0, -0.05, 0.0);
    // `isInWater()`: what the last tick's `baseTick` saw.
    v = v * f64::from(if in_water { 0.8_f32 } else { 0.99_f32 });
    // `ProjectileUtil.getHitResultOnMoveVector`.
    let to = pos + v;
    let falling = thrown_mut(t.ents, id).is_some_and(|p| p.fall_distance > 2.5);
    let block_hit = physics::clip_projectile(t.level as &dyn Blocks, pos, to, falling);
    let end = block_hit.map_or(to, |(_, p)| p);
    let m = margin(tick_count);
    let area = aabb.expand_towards(v.x, v.y, v.z).inflate(1.0, 1.0, 1.0);
    let mut candidates = Vec::new();
    t.ents.store.for_each_in(&area, false, |other| {
        if other != id {
            candidates.push(other);
        }
    });
    let mut best: Option<(EntityId, f64, Vec3)> = None;
    for other in candidates {
        // `canHitEntity`: the owner (and what rides with it) only after the potion left it.
        if !Game::can_hit_entity(t.ents, other, owner, left_owner) {
            continue;
        }
        let Some(oe) = t.ents.store.get(other) else {
            continue;
        };
        // `getEntityHitResult` with a margin only clips: nothing when the potion starts inside
        // the grown box.
        let grown = oe.aabb().inflate(f64::from(m), f64::from(m), f64::from(m));
        if let Some(frac) = crate::clipping::segment_box(pos, end, &grown) {
            let at = pos + (end - pos) * frac;
            let d = pos.distance_to_sqr(at);
            if best.is_none_or(|(_, bd, _)| d < bd) {
                best = Some((other, d, at));
            }
        }
    }
    let hit_entity = best.map(|(e, _, at)| (e, at));
    // Bukkit's `ProjectileHitEvent`: a cancelled hit is ignored, the potion flies on.
    let hit_event = |what| Game::hit_event(t.level, t.ents, id, owner, what);
    let hit_entity = hit_entity
        .filter(|&(target, _)| hit_event(crate::state::mob::missile::HitWhat::Entity(target)));
    let block_hit = block_hit.filter(|&(block, at)| {
        hit_entity.is_some() || hit_event(crate::state::mob::missile::HitWhat::Block(block, at))
    });
    let hit = hit_entity.map(|(_, at)| at).or(block_hit.map(|(_, at)| at));
    let new_pos = hit.unwrap_or(to);
    // `updateRotation`.
    let hd = (v.x * v.x + v.z * v.z).sqrt();
    {
        rot.x_rot = lerp_rotation(rot.x_rot, Game::atan2_deg(v.y, hd) as f32);
        rot.y_rot = lerp_rotation(rot.y_rot, Game::atan2_deg(v.x, v.z) as f32);
    }
    let new_box = {
        let Some(mut e) = t.ents.store.get_mut(id) else {
            return;
        };
        e.set_pos(new_pos);
        e.set_velocity(v);
        e.set_rot(rot);
        e.as_ref().aabb()
    };
    // `applyEffectsFromBlocks`: the bubble columns on the way.
    Game::bubble_columns(t.level, t.ents, t.env.random, t.cx, id, Some(pos), drag);
    v = t.ents.store.get(id).map_or(v, |e| e.velocity());
    // `Projectile.tick` (`super.tick()` after the move): the first tick posts
    // `PROJECTILE_SHOOT` from the thrower at the new position.
    if thrown_mut(t.ents, id).is_some_and(|p| !std::mem::replace(&mut p.has_been_shot, true)) {
        Game::shoot_event(t.env.out, new_pos, owner);
    }
    // `checkLeftOwner`.
    if !left_owner {
        let probe = new_box.expand_towards(v.x, v.y, v.z).inflate(1.0, 1.0, 1.0);
        let left = Game::outside_owner_range(t.ents, owner, &probe);
        if let Some(p) = thrown_mut(t.ents, id) {
            p.left_owner = left;
        }
    }
    Game::update_special_fluids(t);
    if hit.is_none() {
        return;
    }
    let block = if hit_entity.is_none() {
        block_hit.map(|(b, at)| (b, hit_face(pos, at, b)))
    } else {
        None
    };
    on_hit(t, new_box, m, hit_entity.map(|(e, _)| e), block, new_pos);
}

/// The face of block `b` a segment from `from` entered it through at `at`.
fn hit_face(from: Vec3, at: Vec3, b: BlockPos) -> Direction {
    let local = at - Vec3::new(f64::from(b.x), f64::from(b.y), f64::from(b.z));
    let d = at - from;
    // The axis whose face the hit point lies on (closest to a face of the cube along the
    // movement).
    let faces = [
        (local.x.abs(), d.x > 0.0, Direction::West),
        ((1.0 - local.x).abs(), d.x < 0.0, Direction::East),
        (local.y.abs(), d.y > 0.0, Direction::Down),
        ((1.0 - local.y).abs(), d.y < 0.0, Direction::Up),
        (local.z.abs(), d.z > 0.0, Direction::North),
        ((1.0 - local.z).abs(), d.z < 0.0, Direction::South),
    ];
    faces
        .iter()
        .filter(|f| f.1)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Direction::Up, |f| f.2)
}

/// Paper's `Projectile.hitEntity` (`target`) and `ThrownPotion.splash` (none) of a thrown
/// potion: its `onHit` at `at` where it is now, then it is gone; false for another entity.
pub(crate) fn forced_hit(t: &mut SpecialTick<'_, '_>, target: Option<EntityId>, at: Vec3) -> bool {
    let Some(SpecialData::ThrownPotion(p)) = t.ents.special(t.id) else {
        return false;
    };
    let m = margin(p.tick_count);
    let Some(aabb) = t.ents.store.get(t.id).map(|e| e.aabb()) else {
        return false;
    };
    on_hit(t, aabb, m, target, None, at);
    true
}

/// `AbstractThrownPotion.onHit` (with `onHitBlock`'s fire dousing), then the potion is gone.
fn on_hit(
    t: &mut SpecialTick<'_, '_>,
    potion_box: Aabb,
    margin: f32,
    hit_entity: Option<EntityId>,
    block: Option<(BlockPos, Direction)>,
    at: Vec3,
) {
    let id = t.id;
    let Some(SpecialData::ThrownPotion(p)) = t.ents.special(id) else {
        return;
    };
    let (owner, stack) = (p.owner, p.stack.clone());
    // `super.onHitBlock`: the target block reacts first (applied after the tick).
    if let Some((pos, _)) = block {
        Game::hit_block(t.level, t.cx, id, pos, at);
    }
    // `Projectile.onHit`: a `#redirectable_projectile` it hits flies off along the owner's
    // look, then the land game event.
    if let Some(target) = hit_entity {
        Game::aim_deflect(t.ents, target, owner, owner);
    }
    Game::land_event(t.env.out, t.level, id, owner, block.map(|(b, _)| b), at);
    if let Some((pos, face)) = block
        && PotionContents::of_stack(&stack).is_in(
            t.level.game_data(),
            hybrid_data::tags::potion::DOUSES_FIRE.name(),
        )
    {
        // `douseFire` around the block in front of the hit face.
        let at = pos.relative(face);
        douse_fire(t, at, owner);
        douse_fire(t, at.relative(face.opposite()), owner);
        for d in [
            Direction::North,
            Direction::East,
            Direction::South,
            Direction::West,
        ] {
            douse_fire(t, at.relative(d), owner);
        }
    }
    super::cloud::potion_hit(
        t.level,
        t.ents,
        t.env,
        t.cx,
        Some(id),
        owner,
        &stack,
        potion_box,
        margin,
        hit_entity,
    );
    t.cx.discard_hit(id);
}

/// `AbstractThrownPotion.douseFire`: fire goes out, lit candles and campfires are put out.
fn douse_fire(t: &mut SpecialTick<'_, '_>, pos: BlockPos, owner: Option<EntityId>) {
    use hybrid_data::block::ids as block_ids;
    let state = t.level.block(pos);
    let blocks = &hybrid_block::tags().blocks;
    let lit = state.get(LIT) == Some(true);
    let (level, id) = (t.level, t.id);
    let allowed =
        |ents: &Entities, state| crate::hook_events::change_block_of(level, ents, id, pos, state);
    if state.is(block_ids::FIRE) || state.is(block_ids::SOUL_FIRE) {
        if !allowed(t.ents, BlockState::AIR) {
            return;
        }
        t.cx.actions.push(WorldAction::DestroyBlock(pos, false));
    } else if lit && (blocks.candles.contains(state) || blocks.candle_cakes.contains(state)) {
        if !allowed(t.ents, state.set(LIT, false)) {
            return;
        }
        // `AbstractCandleBlock.extinguish`.
        if let Some(off) = state.with(LIT, false) {
            t.cx.actions
                .push(WorldAction::SetBlock(pos, off, crate::level::update::ALL));
        }
        // `Level.playSound` seeds from `threadSafeRandom`, not the level random.
        let seed = crate::output::sound_seed(&t.level.seeds);
        play_sound(
            t.env.out,
            None,
            Vec3::new(
                f64::from(pos.x) + 0.5,
                f64::from(pos.y) + 0.5,
                f64::from(pos.z) + 0.5,
            ),
            names::sound_event::BLOCK_CANDLE_EXTINGUISH,
            SoundSource::Blocks,
            1.0,
            1.0,
            seed,
        );
    } else if lit && blocks.campfires.contains(state) {
        if !allowed(t.ents, state.set(LIT, false)) {
            return;
        }
        // The extinguish level event, `CampfireBlock.douse` (`BLOCK_CHANGE` by the owner),
        // then unlit.
        t.cx.actions.push(WorldAction::LevelEvent(1009, pos, 0));
        t.cx.actions.push(WorldAction::Level(
            crate::state::mob::boss::warden::LevelAction::GameEvent {
                event: crate::game_events::events().block_change,
                pos: Vec3::new(
                    f64::from(pos.x) + 0.5,
                    f64::from(pos.y) + 0.5,
                    f64::from(pos.z) + 0.5,
                ),
                context: crate::level::game_event::GameEventContext::of(owner),
            },
        ));
        if let Some(off) = state.with(LIT, false) {
            t.cx.actions
                .push(WorldAction::SetBlock(pos, off, crate::level::update::ALL));
        }
    }
}

/// `Projectile.lerpRotation`.
fn lerp_rotation(old: f32, new: f32) -> f32 {
    let mut old = old;
    while new - old < -180.0 {
        old -= 360.0;
    }
    while new - old >= 180.0 {
        old += 360.0;
    }
    old + (new - old) * 0.2
}

/// The synched data of a thrown potion: the item (`DATA_ITEM_STACK`, 8).
pub fn entity_data(out: &mut Vec<u8>, p: &ThrownPotion, all: bool) {
    if all {
        // `EntityDataSerializers.ITEM_STACK`.
        crate::entity_data::item(out, 8, 7, |o| p.stack.encode(o));
    }
}

/// The potion's NBT (`Projectile` and `ThrowableItemProjectile` fields).
pub fn save(p: &ThrownPotion, out: &mut Compound) {
    if let Some(u) = p.owner_uuid {
        out.insert("Owner", Tag::uuid(u));
    }
    if p.left_owner {
        out.insert("LeftOwner", true);
    }
    out.insert("HasBeenShot", p.has_been_shot);
    out.insert(
        "Item",
        Tag::Compound(hybrid_item::item_nbt::stack_to_nbt(&p.stack)),
    );
}

/// Reads a thrown potion's NBT; a missing item is the default potion item of `kind`.
pub fn load(kind: EntityTypeId, tag: &Compound) -> ThrownPotion {
    let owner_uuid = tag.get_uuid("Owner");
    let stack = match tag.get("Item") {
        Some(Tag::Compound(c)) => hybrid_item::item_nbt::stack_from_nbt(c),
        _ => ItemStack::default(),
    };
    let stack = if stack.is_empty() {
        let name = if kind == ids::LINGERING_POTION {
            names::item::LINGERING_POTION
        } else {
            names::item::SPLASH_POTION
        };
        ItemStack::new(hybrid_data::registry::ITEM.id(name).unwrap_or(0), 1)
    } else {
        stack
    };
    ThrownPotion {
        owner: None,
        owner_uuid,
        stack: stack.into(),
        left_owner: tag.get_bool_or("LeftOwner", false),
        tick_count: 0,
        has_been_shot: tag.get_bool_or("HasBeenShot", false),
        fall_distance: 0.0,
        fluids: crate::state::motion::FluidTracking::default(),
        random_state: 0,
    }
}

/// `EnderMan.hurtServer`'s thrown potion (`AbstractThrownPotion` as the direct entity):
/// `Some(hurts)`, true for a potion in `#hurts_water_sensitive_entities` (water); `None` for
/// any other damage.
pub(crate) fn enderman_potion_hurts(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &crate::state::Entities,
    direct: Option<EntityId>,
) -> Option<bool> {
    let id = direct?;
    let kind = ents.store.get(id)?.kind();
    if !crate::effect::thrown::is_thrown_potion(kind) {
        return None;
    }
    let hurts = match ents.special(id) {
        Some(crate::state::mob::boss::special::SpecialData::ThrownPotion(p)) => {
            crate::effect::potion::PotionContents::of_stack(&p.stack).is_in(
                data,
                hybrid_data::tags::potion::HURTS_WATER_SENSITIVE_ENTITIES.name(),
            )
        }
        _ => false,
    };
    Some(hurts)
}
