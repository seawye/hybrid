//! Goal registration and spawn finalization of the classic mob kinds.

use super::super::MobData;
use super::super::fam::classic;
use super::super::goals::{Goal, MeleeKind};
use super::super::{equipment, fam};
use super::{FarmClimate, Kind, farm_variants, sound_variant_names};
use crate::rules::Difficulty;
use hybrid_base::Vec3;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_data::names;

/// `registerGoals` of each kind.
pub fn register_goals(m: &mut MobData) {
    if !m.kind.classic() {
        fam::init(m);
        fam::register_goals(m);
        return;
    }
    let g = &mut m.goals;
    let tg = &mut m.targets;
    match m.kind {
        // `Zombie.registerGoals`/`addBehaviourGoals` and `Spider.registerGoals`, shared with
        // the other zombies and the cave spider.
        Kind::Zombie => fam::undead::zombies::register_goals(m),
        Kind::Spider => {
            m.nav.kind = super::super::nav::NavKind::WallClimber;
            fam::undead::arthropods::register_goals(m);
        }
        Kind::Skeleton => register_skeleton_goals(m),
        Kind::Creeper => {
            g.add(1, Goal::Float);
            g.add(2, Goal::Swell);
            for kind in [Kind::Ocelot, Kind::Cat] {
                let (filter, kinds): (super::super::common::TargetFilter, _) = match kind {
                    Kind::Ocelot => (
                        |t, id| super::super::common::mob_of(t, id, Kind::Ocelot),
                        &super::super::common::OCELOTS,
                    ),
                    _ => (
                        |t, id| super::super::common::mob_of(t, id, Kind::Cat),
                        &super::super::common::CATS,
                    ),
                };
                g.add(
                    3,
                    Goal::Common(
                        super::super::common::CommonGoal::avoid(filter, 6.0, 1.0, 1.2)
                            .of_kinds(kinds),
                    ),
                );
            }
            g.add(4, Goal::melee(MeleeKind::Plain, 1.0, false));
            g.add(5, Goal::stroll(0.8));
            g.add(6, Goal::look_at_player(8.0));
            g.add(6, Goal::random_look());
            tg.add(1, Goal::nearest_player(true));
            tg.add(2, Goal::hurt_by(false));
            m.nav.can_float = true;
        }
        Kind::Enderman => register_enderman_goals(m),
        Kind::Cow | Kind::Pig | Kind::Sheep | Kind::Chicken => {
            use super::super::goals::TemptItems;
            let follow = |speed| Goal::FollowParent {
                speed,
                parent: None,
                recalc: 0,
            };
            g.add(0, Goal::Float);
            match m.kind {
                Kind::Cow => {
                    g.add(1, Goal::panic(2.0));
                    g.add(2, Goal::breed(1.0));
                    g.add(3, Goal::tempt(1.25, TemptItems::Food));
                    g.add(4, follow(1.25));
                    g.add(5, Goal::stroll(1.0));
                    g.add(6, Goal::look_at_player(6.0));
                    g.add(7, Goal::random_look());
                }
                Kind::Pig => {
                    g.add(1, Goal::panic(1.25));
                    g.add(3, Goal::breed(1.0));
                    g.add(4, Goal::tempt(1.2, TemptItems::CarrotOnAStick));
                    g.add(4, Goal::tempt(1.2, TemptItems::Food));
                    g.add(5, follow(1.1));
                    g.add(6, Goal::stroll(1.0));
                    g.add(7, Goal::look_at_player(6.0));
                    g.add(8, Goal::random_look());
                }
                Kind::Sheep => {
                    g.add(1, Goal::panic(1.25));
                    g.add(2, Goal::breed(1.0));
                    g.add(3, Goal::tempt(1.1, TemptItems::Food));
                    g.add(4, follow(1.1));
                    g.add(5, Goal::EatBlock { tick: 0 });
                    g.add(6, Goal::stroll(1.0));
                    g.add(7, Goal::look_at_player(6.0));
                    g.add(8, Goal::random_look());
                }
                _ => {
                    g.add(1, Goal::panic(1.4));
                    g.add(2, Goal::breed(1.0));
                    g.add(3, Goal::tempt(1.0, TemptItems::Food));
                    g.add(4, follow(1.1));
                    g.add(5, Goal::stroll(1.0));
                    g.add(6, Goal::look_at_player(6.0));
                    g.add(7, Goal::random_look());
                }
            }
            m.nav.can_float = true;
        }
        _ => {}
    }
    // Goals are kept sorted by insertion like Vanilla's linked set; nothing to do here.
}

/// `Skeleton.registerGoals` (see [`register_goals`]).
fn register_skeleton_goals(m: &mut MobData) {
    let g = &mut m.goals;
    let tg = &mut m.targets;
    g.add(2, Goal::RestrictSun);
    g.add(
        3,
        Goal::FleeSun {
            speed: 1.0,
            wanted: Vec3::ZERO,
        },
    );
    g.add(
        3,
        Goal::Common(
            super::super::common::CommonGoal::avoid(
                |t, id| super::super::common::mob_of(t, id, Kind::Wolf),
                6.0,
                1.0,
                1.2,
            )
            .of_kinds(&super::super::common::WOLVES),
        ),
    );
    g.add(5, Goal::stroll(1.0));
    g.add(6, Goal::look_at_player(8.0));
    g.add(6, Goal::random_look());
    tg.add(1, Goal::hurt_by(false));
    tg.add(2, Goal::nearest_player(true));
    tg.add(
        3,
        Goal::Common(
            super::super::common::CommonGoal::nearest(10, true, super::super::common::iron_golem)
                .of_kinds(&super::super::common::IRON_GOLEMS),
        ),
    );
    tg.add(
        3,
        Goal::Common(
            super::super::common::CommonGoal::nearest(
                10,
                true,
                super::super::common::baby_turtle_on_land,
            )
            .of_kinds(&super::super::common::TURTLES),
        ),
    );
    // The constructor's `reassessWeaponGoal` (no bow yet): the melee goal.
    g.add(4, fam::undead::skeletons::melee_goal());
}

/// `EnderMan.registerGoals` (see [`register_goals`]).
fn register_enderman_goals(m: &mut MobData) {
    let g = &mut m.goals;
    let tg = &mut m.targets;
    g.add(0, Goal::Float);
    g.add(1, Goal::EndermanFreeze { target: None });
    g.add(2, Goal::melee(MeleeKind::Plain, 1.0, false));
    g.add(7, Goal::stroll_with(1.0, 0.0));
    g.add(8, Goal::look_at_player(8.0));
    g.add(8, Goal::random_look());
    g.add(10, Goal::EndermanLeaveBlock);
    g.add(11, Goal::EndermanTakeBlock);
    tg.add(
        1,
        Goal::EndermanStare {
            state: super::super::goals::TargetState {
                must_see: false,
                unseen_ticks: 0,
                unseen_memory: 60,
                target_mob: None,
            },
            pending: None,
            aggro_time: 0,
            teleport_time: 0,
        },
    );
    tg.add(2, Goal::hurt_by(false));
    tg.add(
        3,
        Goal::Common(
            super::super::common::CommonGoal::nearest(10, true, |t, id| {
                super::super::common::mob_of(t, id, Kind::Endermite)
            })
            .of_kinds(&super::super::common::ENDERMITES),
        ),
    );
    tg.add(
        4,
        Goal::Common(super::super::common::CommonGoal::ResetUniversalAnger {
            alert_same_type: false,
            last_hurt: 0,
        }),
    );
    m.nav.can_float = true;
}

/// `finalizeSpawn`: the random spawn bonus, babies, colours and variants. Vanilla draws them
/// from the level's random (`ServerLevelAccessor.getRandom()`), passed as `random`.
pub fn finalize_spawn(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    ctx: &mut fam::SpawnContext<'_>,
    random: &mut LegacyRandom,
) {
    let mut lent = fam::SpawnRandom::Legacy(std::mem::replace(random, LegacyRandom::from_state(0)));
    finalize_spawn_with(data, m, ctx, &mut lent);
    if let fam::SpawnRandom::Legacy(back) = lent {
        *random = back;
    }
}

/// [`finalize_spawn`] with a random of either algorithm: a generation region of the overworld
/// has a Xoroshiro one.
pub fn finalize_spawn_with(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    ctx: &mut fam::SpawnContext<'_>,
    random: &mut fam::SpawnRandom,
) {
    if !m.kind.classic() {
        fam::finalize_spawn_own(m);
    }
    finalize_spawn_inner(data, m, ctx, random);
}

/// `Mob.finalizeSpawn`'s own part: the follow range bonus and left-handedness, drawn from
/// the level's random.
pub fn mob_spawn_part(m: &mut MobData, random: &mut crate::mob::fam::SpawnRandom) {
    if m.spawn_bonus == 0.0 {
        let bonus = random.triangle(0.0, 0.114_850_000_000_000_01);
        m.attrs.follow_range *= 1.0 + bonus;
        m.nav.update_max_visited_nodes(m.attrs.follow_range);
        m.spawn_bonus = bonus;
    }
    m.left_handed = random.next_float() < 0.05;
}

fn finalize_spawn_inner(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    ctx: &mut fam::SpawnContext<'_>,
    random: &mut crate::mob::fam::SpawnRandom,
) {
    if m.kind == Kind::CaveSpider
        || m.kind == Kind::Axolotl && ctx.reason == fam::SpawnReason::Bucket
    {
        // `CaveSpider.finalizeSpawn` calls no `super`: not even `Mob.finalizeSpawn`; nor does
        // `Axolotl.finalizeSpawn` for a mob from a bucket.
        return;
    }
    // `Mob.finalizeSpawn`: follow range bonus and left-handedness; the kinds that call
    // `super.finalizeSpawn` after their own draws run it last, the kinds with draws on both
    // sides of it run it themselves.
    let mob_part = mob_spawn_part;
    if !m.kind.classic() {
        if fam::mob_spawn_part_inside(m.kind) {
            fam::finalize_spawn(data, m, ctx, random);
            return;
        }
        let last = fam::mob_spawn_part_last(m.kind);
        if !last {
            mob_part(m, random);
        }
        fam::finalize_spawn(data, m, ctx, random);
        if last {
            mob_part(m, random);
        }
        return;
    }
    let (difficulty, climate, group_index) = (ctx.difficulty, ctx.climate, ctx.group_index);
    if matches!(m.kind, Kind::Cow | Kind::Pig | Kind::Sheep | Kind::Chicken) {
        // `Cow`, `Pig` and `Chicken.finalizeSpawn`: the variant of the biome
        // (`selectVariantToSpawn` picks one of the matching entries: one draw) and a random
        // sound variant; `Sheep.finalizeSpawn`: the colour. Then `AgeableMob.finalizeSpawn`
        // (5 % babies after the first of a group) and `Mob.finalizeSpawn` last.
        if m.kind == Kind::Sheep {
            let color = sheep_color(climate, random);
            classic::sheep_mut(m).color = color;
        } else {
            let (variant, sound) = farm_variants(m.kind);
            if let Some(v) = super::super::variants::pick(data, variant, ctx, random) {
                m.variant = v;
            }
            // `*SoundVariants.pickRandomSoundVariant`: any entry of the registry.
            let sounds = sound_variant_names(m.kind).len();
            m.sound_variant = super::super::variants::random_sound(data, sound, random, sounds);
        }
        if group_index > 0 && random.next_float() <= 0.05 {
            m.age = crate::mob::age_lock::baby_start_age(m.kind);
            m.baby = true;
        }
        mob_part(m, random);
        return;
    }
    mob_part(m, random);
    match m.kind {
        Kind::Zombie => {
            // `Zombie.finalizeSpawn`, shared with the zombie variants.
            fam::undead::zombies::finalize_spawn(data, m, ctx, random);
        }
        Kind::Skeleton => {
            // `populateDefaultEquipmentSlots`: armour and the bow.
            equipment::populate_default_armor(m, difficulty, ctx.special_multiplier, random);
            m.equipment.set(
                crate::item::EquipmentSlot::MainHand,
                equipment::stack(names::item::BOW),
            );
            equipment::populate_default_enchantments(data, m, ctx.special_multiplier, random);
            fam::undead::skeletons::reassess_weapon_goal(m, difficulty);
            m.can_pick_up_loot = random.next_float() < 0.55 * ctx.special_multiplier;
            halloween_head(m, random);
        }
        Kind::Spider => spider_finalize(data, m, ctx, random),
        _ => {}
    }
}

/// `Spider.finalizeSpawn` (after `Mob.finalizeSpawn`): 1 % carry a skeleton, and on hard the
/// first spider of a group may choose a lasting effect for the whole group.
fn spider_finalize(
    data: Option<&hybrid_gamedata::GameData>,
    m: &mut MobData,
    ctx: &mut fam::SpawnContext<'_>,
    random: &mut crate::mob::fam::SpawnRandom,
) {
    use crate::effect::{EffectInstance, MobEffect};
    if random.next_int_bounded(100) == 0 {
        let seed = crate::seeds::new_entity_seed(&ctx.seeds);
        let mut rider = MobData::new(Kind::Skeleton, seed);
        let mut inner = fam::SpawnContext {
            seeds: ctx.seeds.clone(),
            group: fam::GroupData::None,
            group_index: 0,
            extra: Vec::new(),
            ride: None,
            ..*ctx
        };
        finalize_spawn_with(data, &mut rider, &mut inner, random);
        ctx.extra.push(fam::ExtraMob {
            mob: rider,
            offset: Vec3::ZERO,
            relation: fam::Relation::RidesIt,
        });
    }
    let effect = if let fam::GroupData::Spider(effect) = ctx.group {
        effect
    } else {
        let mut effect = None;
        if ctx.difficulty == Difficulty::Hard && random.next_float() < 0.1 * ctx.special_multiplier
        {
            // `SpiderEffectsGroupData.setRandomEffect`.
            effect = Some(match random.next_int_bounded(5) {
                0 | 1 => MobEffect::SPEED,
                2 => MobEffect::STRENGTH,
                3 => MobEffect::REGENERATION,
                _ => MobEffect::INVISIBILITY,
            });
        }
        ctx.group = fam::GroupData::Spider(effect);
        effect
    };
    if let Some(effect) = effect {
        m.effects.force_add(EffectInstance::new(effect, -1, 0));
    }
}

/// `Zombie.finalizeSpawn`'s chicken jockey of a baby: 5 % ride a free chicken nearby, else
/// 5 % a new chicken.
#[allow(
    clippy::same_functions_in_if_condition,
    reason = "Vanilla draws a new random number in each condition"
)]
pub fn zombie_chicken_jockey(
    data: Option<&hybrid_gamedata::GameData>,
    ctx: &mut fam::SpawnContext<'_>,
    random: &mut crate::mob::fam::SpawnRandom,
) {
    if random.next_float() < 0.05 {
        let p = ctx.pos;
        let center = Vec3::new(f64::from(p.x) + 0.5, f64::from(p.y), f64::from(p.z) + 0.5);
        let area = hybrid_base::Aabb::new(
            center.x - 0.3 - 5.0,
            center.y - 3.0,
            center.z - 0.3 - 5.0,
            center.x + 0.3 + 5.0,
            center.y + 1.95 + 3.0,
            center.z + 0.3 + 5.0,
        );
        if let Some(level) = ctx.level {
            let ents = &level.entities;
            let mut found = None;
            ents.store.for_each_in(&area, false, |id| {
                if found.is_none()
                    && ents.mob(id).is_some_and(|c| c.kind == Kind::Chicken)
                    && ents.passengers_of(id).is_empty()
                {
                    found = Some(id);
                }
            });
            if let Some(chicken) = found {
                ctx.ride = Some(chicken);
            }
        }
    } else if random.next_float() < 0.05 {
        let seed = crate::seeds::new_entity_seed(&ctx.seeds);
        let mut chicken = MobData::new(Kind::Chicken, seed);
        let mut inner = fam::SpawnContext {
            seeds: ctx.seeds.clone(),
            reason: fam::SpawnReason::Jockey,
            extra: Vec::new(),
            ride: None,
            ..*ctx
        };
        finalize_spawn_with(data, &mut chicken, &mut inner, random);
        classic::chicken_mut(&mut chicken).jockey = true;
        ctx.extra.push(fam::ExtraMob {
            mob: chicken,
            offset: Vec3::ZERO,
            relation: fam::Relation::CarriesIt,
        });
    }
}

/// The pumpkin heads of Halloween (`SpecialDates.isHalloween`): 25 % without a helmet, 10 %
/// of them a jack o'lantern; they never drop.
pub fn halloween_head(m: &mut MobData, random: &mut crate::mob::fam::SpawnRandom) {
    use crate::item::EquipmentSlot;
    if m.equipment.get(EquipmentSlot::Head).is_empty()
        && fam::is_halloween()
        && random.next_float() < 0.25
    {
        let head = if random.next_float() < 0.1 {
            names::item::JACK_O_LANTERN
        } else {
            names::item::CARVED_PUMPKIN
        };
        m.equipment.set(EquipmentSlot::Head, equipment::stack(head));
        m.equipment.set_drop_chance(EquipmentSlot::Head, 0.0);
    }
}

/// `SheepColorSpawnRules.getSheepColor`.
fn sheep_color(climate: FarmClimate, random: &mut impl RandomSource) -> u8 {
    const WHITE: u8 = 0;
    const LIGHT_GRAY: u8 = 8;
    const GRAY: u8 = 7;
    const BLACK: u8 = 15;
    const BROWN: u8 = 12;
    const PINK: u8 = 6;
    let (singles, common): ([(u8, i32); 4], u8) = match climate {
        FarmClimate::Temperate => ([(BLACK, 5), (GRAY, 5), (LIGHT_GRAY, 5), (BROWN, 3)], WHITE),
        FarmClimate::Warm => ([(GRAY, 5), (LIGHT_GRAY, 5), (WHITE, 5), (BLACK, 3)], BROWN),
        FarmClimate::Cold => ([(LIGHT_GRAY, 5), (GRAY, 5), (WHITE, 5), (BROWN, 3)], BLACK),
    };
    let mut roll = random.next_int_bounded(100);
    for (color, weight) in singles {
        if roll < weight {
            return color;
        }
        roll -= weight;
    }
    if random.next_int_bounded(500) < 499 {
        common
    } else {
        PINK
    }
}
