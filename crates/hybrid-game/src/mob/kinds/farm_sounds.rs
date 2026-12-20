//! Moved out of the parent module to keep it within the file size limit.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;
use hybrid_data::names;

/// `getSoundSet` of pigs, cows and chickens: the ambient, hurt, death and eat sound events of
/// the mob's sound variant (`entity.<kind>[_<variant>]`; babies of pigs and chickens use
/// `entity.baby_<kind>`).
pub(super) fn farm_sound_set(
    game_data: Option<&hybrid_gamedata::GameData>,
    m: &MobData,
) -> [&'static str; 4] {
    macro_rules! sets {
        ($key:expr; $($p:literal)*) => {
            match $key {
                $($p => [
                    concat!("minecraft:entity.", $p, ".ambient"),
                    concat!("minecraft:entity.", $p, ".hurt"),
                    concat!("minecraft:entity.", $p, ".death"),
                    concat!("minecraft:entity.", $p, ".eat"),
                ],)*
                _ => [
                    names::sound_event::ENTITY_PIG_AMBIENT,
                    names::sound_event::ENTITY_PIG_HURT,
                    names::sound_event::ENTITY_PIG_DEATH,
                    names::sound_event::ENTITY_PIG_EAT,
                ],
            }
        };
    }
    let (_, sound) = farm_variants(m.kind);
    let data = ["ambient", "hurt", "death", "eat"].map(|k| {
        game_data
            .and_then(|d| d.variants.sound(sound, m.sound_variant, m.baby, k))
            .filter(|s| !s.is_empty())
    });
    if let [Some(a), Some(h), Some(d), e] = data {
        return [a, h, d, e.unwrap_or(names::sound_event::ENTITY_PIG_EAT)];
    }
    let v = sound_variant_names(m.kind)
        .get(usize::from(m.sound_variant))
        .copied()
        .unwrap_or("classic");
    let prefix = match (m.kind, m.baby, v) {
        (Kind::Pig, true, _) => "baby_pig",
        (Kind::Chicken, true, _) => "baby_chicken",
        (Kind::Pig, _, "big") => "pig_big",
        (Kind::Pig, _, "mini") => "pig_mini",
        (Kind::Cow, _, "moody") => "cow_moody",
        (Kind::Cow, ..) => "cow",
        (Kind::Chicken, _, "picky") => "chicken_picky",
        (Kind::Chicken, ..) => "chicken",
        _ => "pig",
    };
    sets!(prefix; "pig" "pig_big" "pig_mini" "baby_pig" "cow" "cow_moody" "chicken"
        "chicken_picky" "baby_chicken")
}
