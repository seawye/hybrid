//! Spawning mobs and the details of entities that scenarios observe.

use crate::scenario::EntitySpec;
use serde_json::{Map, Value, json};
use hybrid_base::random::LegacyRandom;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::entity::EntityTypeId;
use hybrid_game::entities::Entities;
use hybrid_game::level::Level;
use hybrid_game::minecart::{self, MinecartKind};
use hybrid_game::mob::{
    self, CommonGoal, Environment, FamGoal, Goal, Kind, MeleeKind, MobData, MoveGoal, RemoveSounds,
    Slot,
};
use hybrid_game::survival::Difficulty;
use hybrid_game::vehicle::{BoatData, BoatKind, spawn_boat};
use hybrid_world::entity::{EntityId, NetworkIds, Rotation};
use std::sync::Mutex;

/// A scenario entity besides players like `ScenarioEntities.mob` makes it: a minecart, a boat,
/// a leash knot, or a mob created with its seed, `finalizeSpawn` with the level random, made a baby if
/// asked.
pub(crate) fn spawn_mob(
    level: &mut Level,
    network_ids: &NetworkIds,
    env: Environment,
    difficulty: Difficulty,
    spec: &EntitySpec,
    index: usize,
) -> Result<EntityId, String> {
    if let Some(kind) = EntityTypeId::by_name(&spec.kind).and_then(MinecartKind::of) {
        let rot = Rotation {
            y_rot: spec.rot[0],
            x_rot: spec.rot[1],
            y_head_rot: spec.rot[0],
        };
        let pos = Vec3::new(spec.pos[0], spec.pos[1], spec.pos[2]);
        let id = minecart::spawn(
            &mut level.entities,
            network_ids,
            spec.uuid(index),
            pos,
            rot,
            minecart::MinecartData::new(kind, spec.seed),
        );
        if let (Some(m), Some(mut e)) = (spec.motion, level.entities.store.get_mut(id)) {
            e.set_velocity(Vec3::new(m[0], m[1], m[2]));
        }
        return Ok(id);
    }
    if let Some(kind) = EntityTypeId::by_name(&spec.kind).and_then(BoatKind::of) {
        let pos = Vec3::new(spec.pos[0], spec.pos[1], spec.pos[2]);
        let id = spawn_boat(
            &mut level.entities,
            network_ids,
            spec.uuid(index),
            pos,
            spec.rot[0],
            BoatData::new(kind, spec.seed),
        );
        if let Some(mut e) = level.entities.store.get_mut(id) {
            e.set_rot(Rotation {
                y_rot: spec.rot[0],
                x_rot: spec.rot[1],
                y_head_rot: spec.rot[0],
            });
            if let Some(m) = spec.motion {
                e.set_velocity(Vec3::new(m[0], m[1], m[2]));
            }
        }
        return Ok(id);
    }
    if EntityTypeId::by_name(&spec.kind) == Some(hybrid_data::entity::ids::LEASH_KNOT) {
        let pos = BlockPos::containing(spec.pos[0], spec.pos[1], spec.pos[2]);
        let knot =
            hybrid_game::mob::new_knot(&mut level.entities, network_ids, pos, spec.uuid(index));
        return Ok(knot);
    }
    let kind = EntityTypeId::by_name(&spec.kind)
        .and_then(Kind::of)
        .ok_or_else(|| format!("{}: no mob behaviour in Hybrid", spec.kind))?;
    let mut m = MobData::new(kind, spec.seed);
    // Only a `Mob` has `finalizeSpawn`.
    if spec.finalize && kind.family() != hybrid_game::mob::Family::Decor {
        // `finalizeSpawn(level, difficulty, COMMAND, null)` with the level random.
        let pos = BlockPos::containing(spec.pos[0], spec.pos[1], spec.pos[2]);
        let mut random = std::mem::replace(level.random(), LegacyRandom::new(0));
        {
            let mut ctx = hybrid_game::mob::SpawnContext::simple(
                difficulty,
                hybrid_game::mob::SpawnReason::Command,
            );
            ctx.pos = pos;
            ctx.level = Some(level);
            ctx.env = env;
            mob::finalize_spawn(level.game_data(), &mut m, &mut ctx, &mut random);
        }
        *level.random() = random;
    }
    if let Some(baby) = spec.baby {
        // `setBaby`: zombies also change their speed modifier.
        hybrid_game::mob::set_baby(&mut m, baby);
        m.baby = baby;
        m.age = if baby { -24000 } else { 0 };
    }
    if let Some(state) = &spec.weather_state {
        mob::golem_mut(&mut m).weather = mob::Weather::of(state);
    }
    m.y_body_rot = spec.rot[0];
    let rot = Rotation {
        y_rot: spec.rot[0],
        x_rot: spec.rot[1],
        y_head_rot: spec.rot[0],
    };
    let pos = Vec3::new(spec.pos[0], spec.pos[1], spec.pos[2]);
    let id = mob::spawn(
        &mut level.entities,
        network_ids,
        spec.uuid(index),
        pos,
        rot,
        m,
    );
    Ok(id)
}

/// The trace detail of the entity `id` (see [`crate::trace`]); `name_of` gives the
/// scenario names, `is_client` tells the packet-level players.
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub(crate) fn entity_detail(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &Entities,
    id: EntityId,
    name_of: &dyn Fn(EntityId) -> Option<String>,
    is_client: &dyn Fn(EntityId) -> bool,
    player_state: bool,
    sleep_state: bool,
    player_rng: bool,
) -> Option<Map<String, Value>> {
    let entity = ents.store.get(id)?;
    let mut d = Map::new();
    if let Some(name) = name_of(id) {
        d.insert("name".into(), json!(name));
    }
    if let Some(item) = ents.item(id) {
        d.insert(
            "item".into(),
            json!(hybrid_data::item::ItemId(item.stack.item).name()),
        );
        d.insert("count".into(), json!(item.stack.count));
    }
    let bits = |f: f32| json!(f.to_bits() as i32);
    let rot = entity.rot();
    let client = is_client(id);
    let living = |d: &mut Map<String, Value>, body: f32, hp: f32, death: i32| {
        // The body rotation of a client's player is the client's own look.
        let rot = if client {
            json!([bits(rot.y_rot), bits(rot.x_rot), bits(rot.y_head_rot)])
        } else {
            json!([
                bits(rot.y_rot),
                bits(rot.x_rot),
                bits(rot.y_head_rot),
                bits(body)
            ])
        };
        d.insert("rot".into(), rot);
        d.insert("hp".into(), bits(hp));
        if death > 0 {
            d.insert("death".into(), json!(death));
        }
    };
    if let Some(p) = ents.player(id) {
        living(
            &mut d,
            p.survival.y_body_rot,
            p.survival.health,
            p.survival.death_time,
        );
        if client {
            let inv: Vec<Value> = (0..=hybrid_game::inventory::OFFHAND)
                .filter_map(|slot| {
                    let s = p.inventory.get(slot);
                    (!s.is_empty())
                        .then(|| json!([slot, hybrid_game::item::item_id(s).name(), s.count]))
                })
                .collect();
            d.insert("inv".into(), Value::Array(inv));
            if player_rng {
                d.insert("prng".into(), json!(p.survival.random.state()));
                d.insert("exh".into(), bits(p.survival.food.exhaustion));
            }
            d.insert(
                "food".into(),
                json!([p.survival.food.food_level, bits(p.survival.food.saturation)]),
            );
        }
        if player_state {
            let hand = |s: &hybrid_game::item::ItemStack| {
                json!([hybrid_game::item::item_id(s).name(), s.count])
            };
            d.insert(
                "food".into(),
                json!([p.survival.food.food_level, bits(p.survival.food.saturation)]),
            );
            d.insert(
                "hands".into(),
                json!([
                    hand(p.inventory.selected_item()),
                    hand(&p.inventory.offhand)
                ]),
            );
        }
        if sleep_state {
            let s = &p.survival;
            d.insert(
                "sleep".into(),
                json!({
                    "pos": s.sleeping_pos.map(|b| json!([b.x, b.y, b.z])),
                    "timer": s.sleep_timer,
                    "pose": hybrid_game::player::pose_id(entity.pose()),
                    "spawn": s.respawn.as_ref().map(|r| json!([r.pos.x, r.pos.y, r.pos.z, r.forced])),
                }),
            );
        }
    }
    if ents.minecart(id).is_some() {
        d.insert("rot".into(), json!([bits(rot.y_rot), bits(rot.x_rot)]));
    }
    if let Some(m) = ents.mob(id) {
        living(&mut d, m.y_body_rot, m.health, m.death_time);
    }
    // Armor stands and mannequins are living entities but no `Mob`.
    if let Some(m) = ents
        .mob(id)
        .filter(|m| m.kind.family() != hybrid_game::mob::Family::Decor)
    {
        d.insert("rng".into(), json!(m.random.state()));
        // A respawn removes the old player before the goal selector clears its raw
        // target. Like Mob.getTarget(), report only a living, attackable target.
        if let Some(t) = m.target
            && let Some(target) = ents.store.get(t)
            && (ents
                .player(t)
                .is_some_and(|p| !p.unseen_or_creative() && !p.survival.is_dead_or_dying())
                || ents
                    .mob(t)
                    .is_some_and(hybrid_game::mob::MobData::is_alive))
        {
            let name = name_of(t).unwrap_or_else(|| target.kind().name().to_owned());
            d.insert("target".into(), json!(name));
        }
        d.insert("goals".into(), running(m.kind, &m.goals.slots));
        d.insert("targets".into(), running(m.kind, &m.targets.slots));
        // `getNavigation()`: a rider steering a mob vehicle reports the vehicle's.
        let nav = ents
            .mob(hybrid_game::mob::nav_owner(data, ents, id))
            .map_or(&m.nav, |o| &o.nav);
        if let Some(path) = nav.path.as_ref().filter(|p| !p.is_done()) {
            let nodes: Vec<Value> = path
                .nodes
                .iter()
                .map(|n| json!([n.x, n.y, n.z, path_type_name(n.kind)]))
                .collect();
            d.insert(
                "path".into(),
                json!({
                    "to": [path.target.x, path.target.y, path.target.z],
                    "next": path.next,
                    "reach": path.reached,
                    "nodes": nodes,
                }),
            );
        }
    }
    (!d.is_empty()).then_some(d)
}

/// The running goals by Vanilla class name, sorted.
fn running(kind: Kind, slots: &[Slot]) -> Value {
    let mut names: Vec<&str> = slots
        .iter()
        .filter(|s| s.running)
        .map(|s| goal_name(kind, &s.goal))
        .collect();
    names.sort_unstable();
    json!(names)
}

/// The Vanilla class of a goal of a mob of `kind`.
fn goal_name(kind: Kind, goal: &Goal) -> &'static str {
    match goal {
        Goal::Float => "FloatGoal",
        Goal::Panic { .. } if matches!(kind, Kind::Horse | Kind::Donkey | Kind::Mule) => {
            "MountPanicGoal"
        }
        Goal::Panic { .. } => "PanicGoal",
        Goal::Stroll { .. } => "WaterAvoidingRandomStrollGoal",
        Goal::LookAtPlayer { .. } if kind == Kind::Fox => "FoxLookAtPlayerGoal",
        Goal::LookAtPlayer { .. } if kind == Kind::Panda => "PandaLookAtPlayerGoal",
        Goal::LookAtPlayer { .. } => "LookAtPlayerGoal",
        Goal::RandomLook { .. } => "RandomLookAroundGoal",
        Goal::Melee { .. } if kind == Kind::Bee => "BeeAttackGoal",
        Goal::Melee { .. } if kind == Kind::Panda => "PandaAttackGoal",
        Goal::Melee { .. } if kind == Kind::Fox => "FoxMeleeAttackGoal",
        Goal::Melee { .. } if kind == Kind::Frostbite => "RangedZombieMeleeAttackGoal",
        Goal::Melee { kind, .. } => match kind {
            MeleeKind::Plain => "MeleeAttackGoal",
            MeleeKind::Zombie => "ZombieAttackGoal",
            MeleeKind::Spider => "SpiderAttackGoal",
        },
        Goal::Swell => "SwellGoal",
        Goal::Leap { .. } => "LeapAtTargetGoal",
        Goal::FleeSun { .. } => "FleeSunGoal",
        Goal::RestrictSun => "RestrictSunGoal",
        Goal::Bow { .. } => "RangedBowAttackGoal",
        Goal::EatBlock { .. } => "EatBlockGoal",
        Goal::FollowParent { .. } if kind == Kind::Fox => "FoxFollowParentGoal",
        Goal::FollowParent { .. } => "FollowParentGoal",
        Goal::NearestTarget { spider: true, .. } => "SpiderTargetGoal",
        Goal::NearestTarget { .. } => "NearestAttackableTargetGoal",
        Goal::HurtBy { .. } if kind == Kind::Bee => "BeeHurtByOtherGoal",
        Goal::HurtBy { .. } if kind == Kind::Panda => "PandaHurtByTargetGoal",
        Goal::HurtBy { .. } => "HurtByTargetGoal",
        Goal::EndermanFreeze { .. } => "EndermanFreezeWhenLookedAt",
        Goal::EndermanStare { .. } => "EndermanLookForPlayerGoal",
        Goal::Breed { .. } if kind == Kind::Panda => "PandaBreedGoal",
        Goal::Breed { .. } if kind == Kind::Fox => "FoxBreedGoal",
        Goal::Breed { .. } => "BreedGoal",
        Goal::Tempt { .. } => "TemptGoal",
        Goal::SitWhenOrdered => "SitWhenOrderedToGoal",
        Goal::EndermanLeaveBlock => "EndermanLeaveBlockGoal",
        Goal::EndermanTakeBlock => "EndermanTakeBlockGoal",
        Goal::FollowOwner { .. } => "FollowOwnerGoal",
        Goal::OwnerHurtBy { .. } => "OwnerHurtByTargetGoal",
        Goal::OwnerHurt { .. } => "OwnerHurtTargetGoal",
        Goal::Common(CommonGoal::NearestAttackable { .. }) if kind == Kind::Bee => {
            "BeeBecomeAngryTargetGoal"
        }
        Goal::Common(c) => common_goal_name(c),
        Goal::Fam(f) => fam_goal_name(kind, f),
        Goal::Guardian(g) => {
            use hybrid_game::mob::GuardianGoal as Gg;
            match g {
                Gg::Attack { .. } => "GuardianAttackGoal",
                Gg::MoveTowardsRestriction { .. } => "MoveTowardsRestrictionGoal",
                Gg::Stroll { .. } => "RandomStrollGoal",
                Gg::LookAtGuardian { .. } => "LookAtPlayerGoal",
                Gg::Target { .. } => "NearestAttackableTargetGoal",
            }
        }
        Goal::Wither(w) => {
            use hybrid_game::mob::WitherGoal as Wg;
            match w {
                Wg::DoNothing => "WitherDoNothingGoal",
                Wg::RangedAttack { .. } => "RangedAttackGoal",
                Wg::RandomFly { .. } => "WaterAvoidingRandomFlyingGoal",
                Wg::NearestLiving { .. } => "NearestAttackableTargetGoal",
            }
        }
    }
}

/// The Vanilla class of a goal many families share.
fn common_goal_name(goal: &CommonGoal) -> &'static str {
    match goal {
        CommonGoal::NearestAttackable { .. } => "NearestAttackableTargetGoal",
        CommonGoal::Avoid { .. } => "AvoidEntityGoal",
        CommonGoal::Ranged { .. } => "RangedAttackGoal",
        CommonGoal::MoveTowardsRestriction { .. } => "MoveTowardsRestrictionGoal",
        CommonGoal::ResetUniversalAnger { .. } => "ResetUniversalAngerTargetGoal",
        CommonGoal::Move(m) => match m {
            MoveGoal::RemoveBlock {
                sounds: RemoveSounds::ZombieEgg,
                ..
            } => "ZombieAttackTurtleEggGoal",
            MoveGoal::RemoveBlock { .. } => "RemoveBlockGoal",
            MoveGoal::OpenDoor { .. } => "OpenDoorGoal",
            MoveGoal::BreakDoor { .. } => "BreakDoorGoal",
            MoveGoal::BreathAir => "BreathAirGoal",
            MoveGoal::TryFindLiquid { .. } => "TryFindWaterGoal",
            MoveGoal::ClimbOnTopOfPowderSnow => "ClimbOnTopOfPowderSnowGoal",
            MoveGoal::Wander { .. } => "RandomStrollGoal",
        },
    }
}

/// The Vanilla class of a family goal of a mob of `kind`, read from the goal's `Debug` form
/// (`Illager(Spell(UseSpell { spell: 1, .. }))`): the family, its variant and what selects the
/// class inside it.
fn fam_goal_name(kind: Kind, goal: &FamGoal) -> &'static str {
    let debug = format!("{goal:?}");
    let words: Vec<&str> = debug
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|s| !s.is_empty())
        .collect();
    let word = |i: usize| words.get(i).copied().unwrap_or("");
    let field = |name: &str| {
        words
            .iter()
            .position(|w| *w == name)
            .map_or("", |i| word(i + 1))
    };
    let (family, variant) = (word(0), word(1));
    match (family, variant) {
        ("Undead", "DrownedMelee") => "DrownedAttackGoal",
        ("Undead", "DrownedTrident") => "DrownedTridentAttackGoal",
        ("Undead", "FrostbiteRanged") => "RangedZombieRangedAttackGoal",
        ("Undead", "HurtByIgnoringDrowned") => "HurtByTargetGoal",
        ("Undead", "SkeletonMelee") => "MeleeAttackGoal",
        ("Undead", "CubeFloat") => "CubeMobFloatGoal",
        ("Undead", "CubeAttack") => "CubeMobAttackGoal",
        ("Undead", "CubeRandomDirection") => "CubeMobRandomDirectionGoal",
        ("Undead", "CubeKeepOnJumping") => "CubeMobKeepOnJumpingGoal",
        ("Undead", "PhantomSweep") => "PhantomSweepAttackGoal",
        ("Undead", "PhantomCircle") => "PhantomCircleAroundAnchorGoal",
        ("Undead", "PhantomTargetPlayer") => "PhantomAttackPlayerTargetGoal",
        ("Illager", "Patrol") => "LongDistancePatrolGoal",
        ("Illager", "HoldGround") => "HoldGroundAttackGoal",
        ("Illager", "HurtBy") => "HurtByTargetGoal",
        ("Illager", "LookAt") => "LookAtPlayerGoal",
        ("Illager", "Stroll") => "RandomStrollGoal",
        ("Illager", "Locked") => common_name_of(word(2)),
        ("Illager", "Target") => match field("gate") {
            "WitchCanAttack" => "NearestAttackableWitchTargetGoal",
            "Johnny" => "VindicatorJohnnyAttackGoal",
            "NotPeaceful" => "ShulkerNearestAttackGoal",
            "InTeam" => "ShulkerDefenseAttackGoal",
            _ => "NearestAttackableTargetGoal",
        },
        ("Illager", "WitchHeal") => "NearestHealableRaiderTargetGoal",
        ("Illager", "MoveThroughVillage") => "RaiderMoveThroughVillageGoal",
        ("Illager", "Crossbow") => "RangedCrossbowAttackGoal",
        ("Illager", "SpellCasting") => match kind {
            Kind::Evoker => "EvokerCastingSpellGoal",
            _ => "SpellcasterCastingSpellGoal",
        },
        ("Illager", "Spell") => match field("spell") {
            "1" => "EvokerSummonSpellGoal",
            "2" => "EvokerAttackSpellGoal",
            "3" => "EvokerWololoSpellGoal",
            "4" => "IllusionerMirrorSpellGoal",
            "5" => "IllusionerBlindnessSpellGoal",
            _ => "SpellcasterUseSpellGoal",
        },
        ("Illager", "VexCharge") => "VexChargeAttackGoal",
        ("Illager", "VexCopyOwner") => "VexCopyOwnerTargetGoal",
        ("Illager", "GhastFloat") => "RandomFloatAroundGoal",
        ("Illager", "GhastShoot") => "GhastShootFireballGoal",
        ("Companion", "Guard") => match (word(3), kind) {
            ("Avoid", Kind::Cat) => "CatAvoidEntityGoal",
            ("Avoid", Kind::Ocelot) => "OcelotAvoidEntityGoal",
            ("NearestAttackable", _) if word(2) == "NotTame" => "NonTameRandomTargetGoal",
            (inner, _) => common_name_of(inner),
        },
        ("Companion", "TamePanic") => "TamableAnimalPanicGoal",
        ("Companion", "ClimbPowderSnow") => "ClimbOnTopOfPowderSnowGoal",
        ("Companion", _) => match (variant, word(2)) {
            ("Horse", "RunAround") => "RunAroundLikeCrazyGoal",
            ("Llama", "FollowCaravan") => "LlamaFollowCaravanGoal",
            ("Llama", "AttackWolf") => "LlamaAttackWolfGoal",
            ("Llama", "DefendTrader") => "TraderLlamaDefendWanderingTraderGoal",
            ("Wolf", "AvoidLlama") => "WolfAvoidEntityGoal",
            ("Feline", "RelaxOnOwner") => "CatRelaxOnOwnerGoal",
            ("Feline", "LieOnBlock") => "CatLieOnBedGoal",
            ("Feline", "SitOnBlock") => "CatSitOnBlockGoal",
            ("Feline", "Attack") => "OcelotAttackGoal",
            ("Parrot", "Wander") => "ParrotWanderGoal",
            ("Fox", "Float") => "FoxFloatGoal",
            ("Fox", "Panic") => "FoxPanicGoal",
            ("Fox", "Avoid") => "AvoidEntityGoal",
            ("Fox", "Pounce") => "FoxPounceGoal",
            ("Fox", "EatBerries") => "FoxEatBerriesGoal",
            ("Fox", "StrollThroughVillage") => "FoxStrollThroughVillageGoal",
            ("Fox", "SearchForItems") => "FoxSearchForItemsGoal",
            ("Fox", "DefendTrusted") => "DefendTrustedTargetGoal",
            ("Panda", "BreedCheck") => "PandaBreedGoal",
            ("Panda", inner) => leak(format!("Panda{inner}Goal")),
            ("Bear", "Panic") => "PolarBearPanicGoal",
            ("Bear", "AttackPlayers") => "PolarBearAttackPlayersGoal",
            ("Rabbit", "Panic") => "RabbitPanicGoal",
            ("Rabbit", "Avoid") => "RabbitAvoidEntityGoal",
            (_, inner) => leak(format!("{inner}Goal")),
        },
        ("Mount", "Ghast") => match word(2) {
            "Float" => "HappyGhastFloatGoal",
            "Tempt" => "ForNonPathfinders",
            _ => "RandomFloatAroundGoal",
        },
        ("Wildlife", "Swim") => match kind {
            Kind::Dolphin => "RandomSwimmingGoal",
            _ => "FishSwimGoal",
        },
        ("Wildlife", "Puff") => "PufferfishPuffGoal",
        ("Wildlife", "FollowRidden") => "FollowPlayerRiddenEntityGoal",
        ("Wildlife", "TurtleStroll") => "TurtleRandomStrollGoal",
        ("Wildlife", "GolemStroll") => "GolemRandomStrollInVillageGoal",
        ("Wildlife", "BeeValidateFlower") => "ValidateFlowerGoal",
        ("Wildlife", "BeeValidateHive") => "ValidateHiveGoal",
        ("Village", "Trader") => match word(2) {
            "LookAt" if field("players") == "true" => "InteractGoal",
            "LookAt" => "LookAtPlayerGoal",
            inner => leak(format!("{inner}Goal")),
        },
        (_, variant) => leak(if variant.ends_with("Goal") {
            variant.to_owned()
        } else {
            format!("{variant}Goal")
        }),
    }
}

/// The Vanilla class of a [`CommonGoal`] variant by name.
fn common_name_of(variant: &str) -> &'static str {
    match variant {
        "NearestAttackable" => "NearestAttackableTargetGoal",
        "Avoid" => "AvoidEntityGoal",
        "Ranged" => "RangedAttackGoal",
        "MoveTowardsRestriction" => "MoveTowardsRestrictionGoal",
        "ResetUniversalAnger" => "ResetUniversalAngerTargetGoal",
        other => leak(format!("{other}Goal")),
    }
}

/// A name for the trace, kept for the process (one per distinct name).
fn leak(name: String) -> &'static str {
    use std::collections::HashSet;
    static NAMES: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut names = NAMES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let names = names.get_or_insert_with(HashSet::new);
    if let Some(n) = names.get(name.as_str()) {
        return n;
    }
    let n: &'static str = Box::leak(name.into_boxed_str());
    names.insert(n);
    n
}

/// `PathType.name()`: `WalkableDoor` → `WALKABLE_DOOR`.
fn path_type_name(t: mob::PathType) -> String {
    let mut out = String::new();
    for (i, c) in format!("{t:?}").chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
    }
    out
}
