//! Unit tests of the effects on living entities.
use super::*;

/// `InfestedMobEffect.spawnSilverfish`: each silverfish comes with its hurt sound (S-12 of
/// #272).
#[test]
fn infested_silverfish_play_their_hurt_sound() {
    let seeds = &crate::seeds::Seeds::default();
    let mut fx = ActiveEffects::default();
    fx.force_add(crate::effect::EffectInstance::new(
        MobEffect::INFESTED,
        100,
        0,
    ));
    let mut out = Vec::new();
    // A seed whose first float is at most 0.1 (the 10 % chance).
    let seed = (0..10_000_i64)
        .find(|&s| LegacyRandom::new(s).next_float() <= 0.1)
        .unwrap_or(0);
    let mut random = LegacyRandom::new(seed);
    let mut level_random = LegacyRandom::new(1);
    on_hurt(
        seeds,
        &fx,
        &mut random,
        &mut level_random,
        Vec3::ZERO,
        1.8,
        Vec3::new(0.0, 0.0, 1.0),
        &mut out,
    );
    let spawned = out
        .iter()
        .filter(|e| matches!(e, Effect::SpawnMob { .. }))
        .count();
    let sounds = out
        .iter()
        .filter(|e| matches!(e, Effect::Nearby { .. }))
        .count();
    assert!(spawned >= 1);
    assert_eq!(spawned, sounds);
}
