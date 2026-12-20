//! Game events and step, flap and swim sounds of moving mobs.

use super::super::{Tick, kinds};
use super::{hostile_swimmer, on_pos};
use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::BlockState;
use hybrid_data::names;

/// Queues `gameEvent(event, pos, Context.of(this mob, affected))`.
pub(crate) fn post_game_event(
    t: &mut Tick<'_, '_>,
    event: u16,
    pos: Vec3,
    affected: Option<BlockState>,
) {
    let context = crate::level::game_event::GameEventContext {
        source: Some(t.id),
        affected,
        owner: None,
    };
    t.cx.actions.push(super::super::WorldAction::Level(
        super::super::boss::warden::LevelAction::GameEvent {
            event,
            pos,
            context,
        },
    ));
}

/// `vehicle.move(MoverType.PLAYER, delta)` of `handleMoveVehicle`: a mob its rider steers
/// emits like any move ([`movement_emission`]) at the moved position, with the ground state its
/// client reported last (the server does not compute it for a client-controlled move).
pub(crate) fn steered_move_emission(t: &mut Tick<'_, '_>, movement: Vec3) {
    let effect_pos = on_pos(t, f64::from(0.2_f32));
    let effect_state = t.level.block(effect_pos);
    movement_emission(t, movement, effect_pos, effect_state);
}

/// `Entity.applyMovementEmissionAndPlaySound`: the step sounds and the `STEP` and `SWIM` game
/// events of a mob's move.
pub(super) fn movement_emission(
    t: &mut Tick<'_, '_>,
    movement: Vec3,
    effect_pos: BlockPos,
    effect_state: BlockState,
) {
    let (moved, horizontal) = (
        (movement.length() * f64::from(0.6_f32)) as f32,
        ((movement.x * movement.x + movement.z * movement.z).sqrt() * f64::from(0.6_f32)) as f32,
    );
    let supporting_pos = on_pos(t, f64::from(1.0e-5_f32));
    let supporting = t.level.block(supporting_pos);
    let climbing = t.env.facts.step_climbable(supporting.block());
    {
        let m = t.mob();
        m.move_dist += if climbing { moved } else { horizontal };
        m.fly_dist += moved;
    }
    if supporting.is_air() {
        process_flapping(t);
        return;
    }
    if t.mob_ref().move_dist <= t.mob_ref().next_step {
        return;
    }
    let on_ground = t.on_ground();
    let swimming = t
        .core()
        .flags()
        .contains(hybrid_world::entity::EntityFlags::SWIMMING);
    let pos = t.pos();
    let steps = |t: &Tick<'_, '_>, st: BlockState| {
        !st.is_air() && (on_ground || t.env.facts.step_climbable(st.block())) && !swimming
    };
    let only_effect = supporting_pos == effect_pos;
    let mut produced = false;
    if steps(t, effect_state) {
        produced = true;
        if emits_sounds(t.mob_ref().kind) {
            walking_step_sound(t, effect_pos, effect_state);
        }
        if only_effect {
            post_game_event(
                t,
                crate::game_events::events().step,
                pos,
                Some(effect_state),
            );
        }
    }
    if !only_effect && steps(t, supporting) {
        produced = true;
        post_game_event(t, crate::game_events::events().step, pos, Some(supporting));
    }
    let in_water = t.mob_ref().fluids.in_water();
    let m = t.mob();
    if produced || in_water {
        // `nextStep`: the next whole block; turtles, striders and wardens step more often.
        let next = match m.kind {
            super::super::Kind::Turtle => m.move_dist + 0.15,
            super::super::Kind::Strider => m.move_dist + 0.6,
            super::super::Kind::Warden => m.move_dist + 0.55,
            _ => (m.move_dist as i32).saturating_add(1) as f32,
        };
        m.next_step = next;
    }
    if !produced && in_water {
        if emits_sounds(t.mob_ref().kind) {
            water_swim_sound(t);
        }
        post_game_event(t, crate::game_events::events().swim, pos, None);
    }
}

/// `Entity.walkingStepSound`: the step sound, then the amethyst chime on
/// `#crystal_sound_blocks` at most once a second.
fn walking_step_sound(t: &mut Tick<'_, '_>, pos: BlockPos, state: BlockState) {
    play_step_sound(t, pos, state);
    let m = t.mob_ref();
    if m.tick_count >= m.last_crystal_tick.saturating_add(20)
        && super::super::spawn::in_block_tag(
            t.level.game_data(),
            state,
            hybrid_data::tags::block::CRYSTAL_SOUND_BLOCKS,
        )
    {
        // `playAmethystStepSound`.
        let m = t.mob();
        let decay =
            hybrid_base::jmath::pow(0.997, f64::from(m.tick_count - m.last_crystal_tick)) as f32;
        m.crystal_intensity = (m.crystal_intensity * decay + 0.07).min(1.0);
        let pitch = 0.5 + m.crystal_intensity * m.random.next_float() * 1.2;
        let volume = 0.1 + m.crystal_intensity * 1.2;
        m.last_crystal_tick = m.tick_count;
        kinds::play_sound(
            t,
            names::sound_event::BLOCK_AMETHYST_BLOCK_CHIME,
            volume,
            pitch,
        );
    }
}

/// `Entity.playStepSound` (the block's step sound) and the kinds' overrides.
fn play_step_sound(t: &mut Tick<'_, '_>, pos: BlockPos, state: BlockState) {
    // The `step_sound` of the mob's sound variant.
    use super::super::Kind;
    use super::super::variants::SoundVariant as V;
    let m = t.mob_ref();
    let baby = m.baby;
    let variant = match m.kind {
        Kind::Pig => Some((V::Pig, m.sound_variant)),
        Kind::Chicken => Some((V::Chicken, m.sound_variant)),
        Kind::Cow => Some((V::Cow, m.sound_variant)),
        Kind::Wolf => Some((V::Wolf, super::super::fam::companion::st(m).sound_variant)),
        _ => None,
    };
    let data = variant
        .and_then(|(v, i)| super::super::variants::sound(t.level.game_data(), v, i, baby, "step"));
    let (sound, volume) = match m.kind {
        _ if data.is_some() => (data.unwrap_or_default(), 0.15),
        Kind::Cod
        | Kind::Salmon
        | Kind::Pufferfish
        | Kind::TropicalFish
        | Kind::Tadpole
        | Kind::HappyGhast
        | Kind::Nautilus
        | Kind::ZombieNautilus
        | Kind::Allay
        | Kind::Bee => return,
        Kind::Armadillo => (names::sound_event::ENTITY_ARMADILLO_STEP, 0.15),
        Kind::Pig if baby => (names::sound_event::ENTITY_BABY_PIG_STEP, 0.15),
        Kind::Pig => (names::sound_event::ENTITY_PIG_STEP, 0.15),
        Kind::Chicken if baby => (names::sound_event::ENTITY_BABY_CHICKEN_STEP, 0.15),
        Kind::Chicken => (names::sound_event::ENTITY_CHICKEN_STEP, 0.15),
        Kind::Wolf if baby => (names::sound_event::ENTITY_BABY_WOLF_STEP, 0.15),
        Kind::Wolf => (names::sound_event::ENTITY_WOLF_STEP, 0.15),
        Kind::Cow
            if kinds::sound_variant_names(Kind::Cow).get(usize::from(m.sound_variant))
                == Some(&"moody") =>
        {
            (names::sound_event::ENTITY_COW_MOODY_STEP, 0.15)
        }
        Kind::Cow | Kind::Mooshroom => (names::sound_event::ENTITY_COW_STEP, 0.15),
        Kind::Parrot => (names::sound_event::ENTITY_PARROT_STEP, 0.15),
        Kind::Camel | Kind::CamelHusk => {
            let sand = super::super::spawn::in_block_tag(
                t.level.game_data(),
                state,
                hybrid_data::tags::block::CAMEL_SAND_STEP_SOUND_BLOCKS,
            );
            match (m.kind == Kind::Camel, sand) {
                (true, true) => (names::sound_event::ENTITY_CAMEL_STEP_SAND, 1.0),
                (true, false) => (names::sound_event::ENTITY_CAMEL_STEP, 1.0),
                (false, true) => (names::sound_event::ENTITY_CAMEL_HUSK_STEP_SAND, 0.4),
                (false, false) => (names::sound_event::ENTITY_CAMEL_HUSK_STEP, 0.4),
            }
        }
        Kind::Sniffer => (names::sound_event::ENTITY_SNIFFER_STEP, 0.15),
        Kind::Strider if m.fluids.in_lava() => (names::sound_event::ENTITY_STRIDER_STEP_LAVA, 1.0),
        Kind::Strider => (names::sound_event::ENTITY_STRIDER_STEP, 1.0),
        Kind::Piglin => (names::sound_event::ENTITY_PIGLIN_STEP, 0.15),
        Kind::PiglinBrute => (names::sound_event::ENTITY_PIGLIN_BRUTE_STEP, 0.15),
        Kind::IronGolem => (names::sound_event::ENTITY_IRON_GOLEM_STEP, 1.0),
        Kind::Sheep => (names::sound_event::ENTITY_SHEEP_STEP, 0.15),
        Kind::CopperGolem => {
            use super::super::fam::mount::copper_golem::{Weather, golem};
            match golem(m).weather {
                Weather::Weathered => (names::sound_event::ENTITY_COPPER_GOLEM_WEATHERED_STEP, 1.0),
                Weather::Oxidized => (names::sound_event::ENTITY_COPPER_GOLEM_OXIDIZED_STEP, 1.0),
                _ => (names::sound_event::ENTITY_COPPER_GOLEM_STEP, 1.0),
            }
        }
        Kind::Frog => (names::sound_event::ENTITY_FROG_STEP, 0.15),
        Kind::Goat => (names::sound_event::ENTITY_GOAT_STEP, 0.15),
        Kind::Zombie | Kind::ZombifiedPiglin => (names::sound_event::ENTITY_ZOMBIE_STEP, 0.15),
        Kind::Husk => (names::sound_event::ENTITY_HUSK_STEP, 0.15),
        Kind::Frostbite => (names::sound_event::ENTITY_FROSTBITE_STEP, 0.15),
        Kind::Drowned => (names::sound_event::ENTITY_DROWNED_STEP, 0.15),
        Kind::ZombieVillager => (names::sound_event::ENTITY_ZOMBIE_VILLAGER_STEP, 0.15),
        Kind::Skeleton => (names::sound_event::ENTITY_SKELETON_STEP, 0.15),
        Kind::WitherSkeleton => (names::sound_event::ENTITY_WITHER_SKELETON_STEP, 0.15),
        Kind::Stray => (names::sound_event::ENTITY_STRAY_STEP, 0.15),
        Kind::Bogged => (names::sound_event::ENTITY_BOGGED_STEP, 0.15),
        Kind::Parched => (names::sound_event::ENTITY_PARCHED_STEP, 0.15),
        Kind::Turtle if baby => (names::sound_event::ENTITY_TURTLE_SHAMBLE_BABY, 0.15),
        Kind::Turtle => (names::sound_event::ENTITY_TURTLE_SHAMBLE, 0.15),
        Kind::Endermite => (names::sound_event::ENTITY_ENDERMITE_STEP, 0.15),
        Kind::Silverfish => (names::sound_event::ENTITY_SILVERFISH_STEP, 0.15),
        Kind::Ravager => (names::sound_event::ENTITY_RAVAGER_STEP, 0.15),
        Kind::Zoglin => (names::sound_event::ENTITY_ZOGLIN_STEP, 0.15),
        Kind::Hoglin => (names::sound_event::ENTITY_HOGLIN_STEP, 0.15),
        Kind::Creaking => (names::sound_event::ENTITY_CREAKING_STEP, 0.15),
        Kind::Spider | Kind::CaveSpider => (names::sound_event::ENTITY_SPIDER_STEP, 0.15),
        Kind::Warden => (names::sound_event::ENTITY_WARDEN_STEP, 10.0),
        Kind::Llama | Kind::TraderLlama => (names::sound_event::ENTITY_LLAMA_STEP, 0.15),
        Kind::PolarBear => (names::sound_event::ENTITY_POLAR_BEAR_STEP, 0.15),
        Kind::Panda => (names::sound_event::ENTITY_PANDA_STEP, 0.15),
        Kind::Horse | Kind::Donkey | Kind::Mule | Kind::SkeletonHorse | Kind::ZombieHorse => {
            horse_step_sound(t, pos, state);
            return;
        }
        Kind::SulfurCube if super::super::fam::undead::cubes::has_body_item(m) => return,
        _ => {
            let st = state.block().sound();
            let id = hybrid_protocol::packets::play::clientbound::SoundEvent(i32::from(
                st.step_sound,
            ));
            play_sound_event(t, id, st.volume * 0.15, st.pitch);
            return;
        }
    };
    kinds::play_sound(t, sound, volume, 1.0);
}

/// `AbstractHorse.playStepSound`: the block's sound type (snow on top wins), galloping under a
/// rider (`Horse.playGallopSound` breathes one time in ten), wood or the horse's own step.
fn horse_step_sound(t: &mut Tick<'_, '_>, pos: BlockPos, state: BlockState) {
    use super::super::Kind;
    use hybrid_data::block::ids;
    // `BlockState.liquid()`: water and lava blocks.
    if state.block() == ids::WATER || state.block() == ids::LAVA {
        return;
    }
    let above = t.level.block(BlockPos::new(pos.x, pos.y + 1, pos.z));
    let st = if above.block() == ids::SNOW {
        above.block().sound()
    } else {
        state.block().sound()
    };
    let sound_id = |name: &str| crate::output::sound_event(name);
    let kind = t.mob_ref().kind;
    let gallops = matches!(kind, Kind::Horse | Kind::SkeletonHorse | Kind::ZombieHorse);
    let wood = [
        names::sound_event::BLOCK_WOOD_STEP,
        names::sound_event::BLOCK_NETHER_WOOD_STEP,
        names::sound_event::BLOCK_STEM_STEP,
        names::sound_event::BLOCK_CHERRY_WOOD_STEP,
        names::sound_event::BLOCK_BAMBOO_WOOD_STEP,
    ]
    .iter()
    .any(|n| crate::output::sound_event(n).0 == i32::from(st.step_sound));
    if gallops && !t.ents.passengers_of(t.id).is_empty() {
        let h = crate::mob::fam::companion::st_mut(t.mob());
        h.gallop_counter += 1;
        let counter = h.gallop_counter;
        if counter > 5 && counter % 3 == 0 {
            play_sound_event(
                t,
                sound_id(names::sound_event::ENTITY_HORSE_GALLOP),
                st.volume * 0.15,
                st.pitch,
            );
            if kind == Kind::Horse && t.mob().random.next_int_bounded(10) == 0 {
                let breathe = if t.mob_ref().baby {
                    names::sound_event::ENTITY_BABY_HORSE_BREATHE
                } else {
                    names::sound_event::ENTITY_HORSE_BREATHE
                };
                play_sound_event(t, sound_id(breathe), st.volume * 0.6, st.pitch);
            }
        } else if counter <= 5 {
            play_sound_event(
                t,
                sound_id(names::sound_event::ENTITY_HORSE_STEP_WOOD),
                st.volume * 0.15,
                st.pitch,
            );
        }
    } else if wood {
        play_sound_event(
            t,
            sound_id(names::sound_event::ENTITY_HORSE_STEP_WOOD),
            st.volume * 0.15,
            st.pitch,
        );
    } else {
        let step = if t.mob_ref().baby {
            names::sound_event::ENTITY_BABY_HORSE_STEP
        } else {
            names::sound_event::ENTITY_HORSE_STEP
        };
        play_sound_event(t, sound_id(step), st.volume * 0.15, st.pitch);
    }
}

/// `Entity.playSound` of a sound event id.
pub(super) fn play_sound_event(
    t: &mut Tick<'_, '_>,
    sound: hybrid_protocol::packets::play::clientbound::SoundEvent,
    volume: f32,
    pitch: f32,
) {
    if t.mob_ref().silent || sound.0 == i32::from(hybrid_data::block::NO_SOUND) {
        return;
    }
    let pos = t.pos();
    let source = t.mob_ref().sound_source();
    let seed = crate::output::sound_seed(&t.level.seeds);
    crate::output::play_sound_event(t.env.out, None, pos, sound, source, volume, pitch, seed);
}

/// `Entity.processFlappingMovement`: bees flap every other tick in the air, chickens and
/// parrots whenever their flight passes `nextFlap`, allays in the air, bats and phantoms on
/// their beat; each flap is a `flap` game event.
fn process_flapping(t: &mut Tick<'_, '_>) {
    use super::super::Kind;
    let kind = t.mob_ref().kind;
    let flapping = match kind {
        // `Bee.isFlapping`: `TICKS_PER_FLAP` is 2.
        Kind::Bee => !t.on_ground() && t.mob_ref().tick_count % 2 == 0,
        Kind::Chicken | Kind::Parrot => t.mob_ref().fly_dist > t.mob_ref().next_flap,
        Kind::Allay => !t.on_ground(),
        Kind::Bat => {
            !super::super::fam::wildlife::st(t.mob_ref()).resting
                && t.mob_ref().tick_count % 10 == 0
        }
        // `getUniqueFlapTickOffset` is the entity id times 3; `TICKS_PER_FLAP` is 25.
        Kind::Phantom => {
            let id = t.core().network_id().0;
            id.wrapping_mul(3).wrapping_add(t.mob_ref().tick_count) % 25 == 0
        }
        // Vexes move without physics: their moves make no events.
        _ => false,
    };
    if !flapping {
        return;
    }
    match kind {
        Kind::Chicken => {
            let m = t.mob();
            m.next_flap = m.fly_dist + super::super::fam::classic::chicken(m).flap_speed / 2.0;
        }
        Kind::Parrot => {
            kinds::play_sound(t, names::sound_event::ENTITY_PARROT_FLY, 0.15, 1.0);
            let m = t.mob();
            m.next_flap = m.fly_dist + super::super::fam::companion::st(m).flap / 2.0;
        }
        _ => {}
    }
    let pos = t.pos();
    post_game_event(t, crate::game_events::events().flap, pos, None);
}

/// `getMovementEmission().emitsSounds()`: kinds whose moves make no sound.
fn emits_sounds(kind: super::super::Kind) -> bool {
    use super::super::Kind;
    !matches!(
        kind,
        Kind::Silverfish
            | Kind::Breeze
            | Kind::Squid
            | Kind::GlowSquid
            | Kind::Bat
            | Kind::Guardian
            | Kind::ElderGuardian
            | Kind::Endermite
            | Kind::Shulker
    )
}

/// `Entity.waterSwimSound` → `playSwimSound(volume)`: the swim sound of a move in water.
fn water_swim_sound(t: &mut Tick<'_, '_>) {
    use super::super::Kind;
    let v = t.velocity();
    let point_two = f64::from(0.2_f32);
    let speed =
        ((v.x * v.x * point_two + v.y * v.y + v.z * v.z * point_two).sqrt() as f32 * 0.35).min(1.0);
    let kind = t.mob_ref().kind;
    let volume = match kind {
        Kind::Turtle => speed * 1.5,
        Kind::SkeletonHorse if t.on_ground() => 0.3,
        Kind::SkeletonHorse => (speed * 25.0).min(0.1),
        _ => speed,
    };
    let baby = t.mob_ref().baby;
    let sound = match kind {
        Kind::Cod | Kind::Salmon | Kind::Pufferfish | Kind::TropicalFish | Kind::Tadpole => {
            names::sound_event::ENTITY_FISH_SWIM
        }
        Kind::Axolotl => names::sound_event::ENTITY_AXOLOTL_SWIM,
        Kind::Drowned => names::sound_event::ENTITY_DROWNED_SWIM,
        Kind::Dolphin => names::sound_event::ENTITY_DOLPHIN_SWIM,
        Kind::Turtle => names::sound_event::ENTITY_TURTLE_SWIM,
        Kind::SkeletonHorse => names::sound_event::ENTITY_SKELETON_HORSE_SWIM,
        Kind::Nautilus if baby => names::sound_event::ENTITY_BABY_NAUTILUS_SWIM,
        Kind::Nautilus => names::sound_event::ENTITY_NAUTILUS_SWIM,
        Kind::ZombieNautilus => names::sound_event::ENTITY_ZOMBIE_NAUTILUS_SWIM,
        _ if hostile_swimmer(kind) => names::sound_event::ENTITY_HOSTILE_SWIM,
        _ => names::sound_event::ENTITY_GENERIC_SWIM,
    };
    let r = &mut t.mob().random;
    let pitch = 1.0 + (r.next_float() - r.next_float()) * 0.4;
    super::super::kinds::play_sound(t, sound, volume, pitch);
}
