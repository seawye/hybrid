//! Mooshrooms (`MushroomCow`): cows of the mushroom fields that give stew and suspicious
//! stew, turn into cows when sheared and switch colour when lightning strikes.

use hybrid_base::Vec3;
use hybrid_base::random::{LegacyRandom, RandomSource};
use hybrid_data::names;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_world::entity::{EntityId, Rotation};

use super::{st, st_mut};
use crate::item::ItemStack;
use crate::mob::animal::{Interaction, animal_interact, fill_held, hurt_held, sound_at, use_item};
use crate::mob::fam::{Hurt, Interact};
use crate::mob::goals::{Goal as MobGoal, TemptItems};
use crate::mob::kinds::Kind;
use crate::output::Effect;
use crate::state::MobData;
use hybrid_item::effect::MobEffect;

/// `AbstractCow.registerGoals`.
pub(super) fn register_goals(m: &mut MobData) {
    let g = &mut m.goals;
    g.add(0, MobGoal::Float);
    g.add(1, MobGoal::panic(2.0));
    g.add(2, MobGoal::breed(1.0));
    g.add(3, MobGoal::tempt(1.25, TemptItems::Food));
    g.add(
        4,
        MobGoal::FollowParent {
            speed: 1.25,
            parent: None,
            recalc: 0,
        },
    );
    g.add(5, MobGoal::stroll(1.0));
    g.add(6, MobGoal::look_at_player(6.0));
    g.add(7, MobGoal::random_look());
    m.nav.can_float = true;
}

/// The suspicious stew effect of a flower item (`SuspiciousEffectHolder`), in ticks.
pub(crate) fn flower_effect(name: &str) -> Option<(MobEffect, i32)> {
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    Some(match name {
        "dandelion" | "golden_dandelion" | "blue_orchid" => (MobEffect::SATURATION, 7),
        "torchflower" | "poppy" | "cornflower" => {
            if name == "cornflower" {
                (MobEffect::JUMP_BOOST, 100)
            } else {
                (MobEffect::NIGHT_VISION, 100)
            }
        }
        "allium" => (MobEffect::FIRE_RESISTANCE, 60),
        "azure_bluet" | "open_eyeblossom" => (MobEffect::BLINDNESS, 220),
        "red_tulip" | "orange_tulip" | "white_tulip" | "pink_tulip" => (MobEffect::WEAKNESS, 140),
        "oxeye_daisy" => (MobEffect::REGENERATION, 140),
        "wither_rose" => (MobEffect::WITHER, 140),
        "lily_of_the_valley" => (MobEffect::POISON, 220),
        "closed_eyeblossom" => (MobEffect::NAUSEA, 140),
        _ => return None,
    })
}

/// The `suspicious_stew_effects` component value of one effect.
fn stew_component(effect: MobEffect, duration: i32) -> Box<[u8]> {
    let mut out = Vec::new();
    hybrid_protocol::codec::write_varint(&mut out, 1);
    hybrid_protocol::codec::write_varint(&mut out, i32::from(effect.0));
    hybrid_protocol::codec::write_varint(&mut out, duration);
    out.into()
}

/// `MushroomCow.mobInteract`.
pub(super) fn interact(ix: &mut Interact<'_, '_>) -> Interaction {
    let name = crate::item::item_id(ix.stack).name();
    let Some(m) = ix.ents.mob(ix.target) else {
        return Interaction::Pass;
    };
    let (baby, variant, stew) = (m.baby, st(m).variant, st(m).stew_effects);
    if name == names::item::BOWL && !baby {
        let (mut stack, sound) = match stew {
            Some((effect, duration)) => {
                let mut s = crate::mob::equipment::stack(names::item::SUSPICIOUS_STEW);
                if let Some(id) = hybrid_data::registry::DATA_COMPONENT_TYPE
                    .id(names::data_component_type::SUSPICIOUS_STEW_EFFECTS)
                {
                    s.set_component(id, stew_component(effect, duration));
                }
                (s, names::sound_event::ENTITY_MOOSHROOM_SUSPICIOUS_MILK)
            }
            None => (
                crate::mob::equipment::stack(names::item::MUSHROOM_STEW),
                names::sound_event::ENTITY_MOOSHROOM_MILK,
            ),
        };
        if let Some(m) = ix.ents.mob_mut(ix.target) {
            st_mut(m).stew_effects = None;
        }
        stack.count = 1;
        crate::mob::animal::fill_held_unlimited(ix.ents, ix.env, ix.player, ix.hand, stack);
        sound_at(ix.ents, ix.env, ix.target, sound, SoundSource::Neutral, 1.0);
        return Interaction::Success;
    }
    if name == names::item::SHEARS && !baby && crate::gameplay_actions::shear_ok(ix) {
        shear(
            ix.level,
            ix.ents,
            ix.env,
            ix.cx,
            ix.target,
            SoundSource::Players,
            ix.stack,
        );
        crate::mob::animal::entity_game_event(
            ix.ents,
            ix.env,
            ix.target,
            crate::game_events::events().shear,
            Some(ix.player),
        );
        hurt_held(ix.ents, ix.env, ix.player, ix.hand, 1);
        return Interaction::Success;
    }
    if variant == 1
        && !baby
        && let Some(effect) = flower_effect(name)
    {
        // Smoke when it already has an effect, else the effect swirl; the spread is the speed.
        if let Some((e, h)) = ix
            .ents
            .store
            .get(ix.target)
            .map(|e| (e.pos(), e.dims().height))
        {
            let (particle, count) = if stew.is_some() {
                (
                    crate::level::particles::simple(names::particle_type::SMOKE),
                    2,
                )
            } else {
                (
                    crate::level::particles::spell(names::particle_type::EFFECT, -1, 1.0),
                    4,
                )
            };
            let mut packet = crate::level::particles::packet(
                particle,
                Vec3::new(e.x, e.y + f64::from(h) * 0.5, e.z),
                count,
                Vec3::new(0.5, 0.0, 0.5),
                0.0,
            );
            packet.y_max_speed = 0.2;
            packet.randomization = crate::level::particles::ALTERNATIVE_WITH_SPEED;
            ix.cx
                .actions
                .push(crate::mob::WorldAction::Particles(Box::new(packet)));
        }
        if stew.is_none() {
            use_item(ix.ents, ix.player, ix.hand);
            if let Some(m) = ix.ents.mob_mut(ix.target) {
                st_mut(m).stew_effects = Some(effect);
            }
            sound_at(
                ix.ents,
                ix.env,
                ix.target,
                names::sound_event::ENTITY_MOOSHROOM_EAT,
                SoundSource::Neutral,
                1.0,
            );
        }
        return Interaction::Success;
    }
    // `AbstractCow.mobInteract`: milk.
    if name == names::item::BUCKET && !baby {
        if let Some(pos) = ix.ents.store.get(ix.player).map(|e| e.pos()) {
            let seed = crate::output::sound_seed(&ix.level.seeds);
            crate::output::play_sound(
                ix.env.out,
                None,
                pos,
                names::sound_event::ENTITY_COW_MILK,
                SoundSource::Players,
                1.0,
                1.0,
                seed,
            );
        }
        fill_held(
            ix.ents,
            ix.env,
            ix.player,
            ix.hand,
            crate::mob::equipment::stack(names::item::MILK_BUCKET),
        );
        return Interaction::Success;
    }
    animal_interact(ix.ents, ix.env, ix.player, ix.target, ix.hand, ix.stack)
}

/// `MushroomCow.shear`: the mooshroom turns into a cow and drops five mushrooms.
pub(crate) fn shear(
    level: &crate::state::Level,
    ents: &mut crate::state::Entities,
    env: &mut crate::state::context::Env<'_>,
    cx: &mut crate::mob::MobContext,
    target: hybrid_world::entity::EntityId,
    source: SoundSource,
    tool: &ItemStack,
) {
    crate::survival::play_entity_sound(
        env.seeds,
        env.out,
        ents,
        None,
        target,
        names::sound_event::ENTITY_MOOSHROOM_SHEAR,
        source,
        1.0,
        1.0,
    );
    let (Some(m), Some(e)) = (ents.mob(target), ents.store.get(target)) else {
        return;
    };
    let (pos, rot, height) = (e.pos(), e.rot(), f64::from(e.dims().height));
    // `convertTo(COW, ConversionParams.single(this, false, false))`.
    let seed = crate::seeds::new_entity_seed(env.seeds);
    let mut cow = MobData::new(Kind::Cow, seed);
    crate::mob::conversion::copy_data(env.data, m, &mut cow, false, false);
    let flags = crate::mob::conversion::copied_flags(e.flags(), m);
    let velocity = e.velocity();
    let uuid = crate::seeds::new_uuid(env.seeds);
    let parent = e.uuid();
    // Paper makes the cow before the event and adds it after: it is not added yet.
    let id = crate::mob::spawn(
        ents,
        level.network_ids(),
        uuid,
        pos,
        // `copyPosition` turns the cow like the mooshroom; its head keeps the yaw of
        // `LivingEntity`'s constructor.
        Rotation {
            y_head_rot: crate::mob::constructor_y_rot(seed),
            ..rot
        },
        cow,
    );
    if !ents.transforming_into(target, id, crate::hooks::codes::transform_reason::SHEARED) {
        ents.despawn_unspawned(id);
        return;
    }
    if let Some(m) = ents.mob_mut(target) {
        m.removed = true;
    }
    cx.discarded.push(target);
    if ents.spawned(
        Some(level),
        id,
        crate::hooks::codes::spawn_reason::CONVERSION,
        parent,
    ) {
        if let Some(mut e) = ents.store.get_mut(id) {
            e.set_velocity(velocity);
        }
        crate::mob::conversion::finish_in(ents, env, &mut cx.actions, target, id, flags);
    }
    cx.send_particles(
        crate::level::particles::simple(names::particle_type::EXPLOSION),
        pos + Vec3::new(0.0, height * 0.5, 0.0),
        1,
        Vec3::ZERO,
        0.0,
    );
    // `shearing/mooshroom` (five mushrooms of its colour): one item entity per item.
    let params = crate::mob::fam::brainy::InteractionParams::Shearing(tool);
    let table = names::loot_table::SHEARING_MOOSHROOM;
    let drops = crate::mob::fam::brainy::interaction_loot(
        level, ents, env.types, env.random, target, table, &params,
    );
    let dropper = ents.dropper(target);
    for drop in drops {
        for _ in 0..drop.count {
            let (uuid, y_rot, velocity, item_random) = crate::seeds::new_item_entity(env.seeds);
            env.out.push(Effect::DropItem {
                dropper,
                random: item_random,
                uuid,
                pos: pos + Vec3::new(0.0, height, 0.0),
                velocity,
                y_rot,
                pickup_delay: 0,
                stack: drop.with_count(1),
            });
        }
    }
}

/// `MushroomCow.thunderHit`: red and brown swap.
/// `lastLightningBoltUUID`: whether `bolt` differs from the last bolt that struck the
/// mooshroom; remembers it.
pub(crate) fn new_bolt(ents: &mut crate::state::Entities, id: EntityId, bolt: u128) -> bool {
    let Some(m) = ents.mob_mut(id) else {
        return false;
    };
    let s = st_mut(m);
    if s.last_bolt == Some(bolt) {
        return false;
    }
    s.last_bolt = Some(bolt);
    true
}

pub(super) fn thunder_hit(h: &mut Hurt<'_, '_>) {
    let Some(m) = h.ents.mob_mut(h.target) else {
        return;
    };
    let s = st_mut(m);
    s.variant = i32::from(s.variant != 1);
    let silent = m.silent;
    let seed = crate::output::sound_seed(&h.level.seeds);
    let pos = h.ents.store.get(h.target).map(|e| e.pos());
    if let Some(mut e) = h.ents.store.get_mut(h.target) {
        e.mark_data_dirty();
    }
    if let Some(pos) = pos
        && !silent
    {
        crate::output::play_sound(
            h.env.out,
            None,
            pos,
            names::sound_event::ENTITY_MOOSHROOM_CONVERT,
            SoundSource::Neutral,
            2.0,
            1.0,
            seed,
        );
    }
}

/// `MushroomCow.getOffspringVariant`: 1 in 1024 babies of same-coloured parents mutate.
pub(super) fn offspring(
    parent: &MobData,
    partner: &MobData,
    child: &mut MobData,
    random: &mut LegacyRandom,
) {
    let (a, b) = (st(parent).variant, st(partner).variant);
    let v = if a == b && random.next_int_bounded(1024) == 0 {
        i32::from(a != 1)
    } else if random.next_boolean() {
        a
    } else {
        b
    };
    st_mut(child).variant = v;
}

/// `addAdditionalSaveData`: `Type` and `stew_effects`.
pub(super) fn save(m: &MobData, out: &mut Compound) {
    let s = st(m);
    out.insert("Type", if s.variant == 1 { "brown" } else { "red" });
    if let Some((effect, duration)) = s.stew_effects
        && let name = effect.key()
    {
        let mut c = Compound::new();
        c.insert("id", name);
        c.insert("duration", duration);
        out.insert("stew_effects", List(vec![Tag::Compound(c)]));
    }
}

/// `readAdditionalSaveData`.
pub(super) fn load(m: &mut MobData, tag: &Compound) {
    let s = st_mut(m);
    s.variant = i32::from(tag.get("Type").and_then(Tag::as_str) == Some("brown"));
    s.stew_effects = match tag.get("stew_effects") {
        Some(Tag::List(l)) => l.0.iter().find_map(|t| {
            let Tag::Compound(c) = t else {
                return None;
            };
            let effect = c
                .get("id")
                .and_then(Tag::as_str)
                .and_then(MobEffect::by_name)?;
            Some((effect, super::int(c, "duration").unwrap_or(160)))
        }),
        _ => None,
    };
}
