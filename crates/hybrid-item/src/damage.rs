//! Damage types: the `minecraft:damage_type` registry of the data packs and its tags.

use hybrid_data::names;
/// `DamageScaling`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scaling {
    Never,
    WhenCausedByLivingNonPlayer,
    Always,
}

/// `DamageEffects`: which hurt sound a player makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effects {
    Hurt,
    Thorns,
    Drowning,
    Burning,
    Poking,
    Freezing,
}

impl Effects {
    /// `DamageEffects.sound()`.
    pub fn sound(self) -> &'static str {
        match self {
            Effects::Hurt => names::sound_event::ENTITY_PLAYER_HURT,
            Effects::Thorns => names::sound_event::ENCHANT_THORNS_HIT,
            Effects::Drowning => names::sound_event::ENTITY_PLAYER_HURT_DROWN,
            Effects::Burning => names::sound_event::ENTITY_PLAYER_HURT_ON_FIRE,
            Effects::Poking => names::sound_event::ENTITY_PLAYER_HURT_SWEET_BERRY_BUSH,
            Effects::Freezing => names::sound_event::ENTITY_PLAYER_HURT_FREEZE,
        }
    }
}

/// `DeathMessageType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeathMessageType {
    Default,
    FallVariants,
    IntentionalGameDesign,
}

/// Damage type tags the game checks (`DamageTypeTags`), as bits.
pub mod tag {
    pub const IS_FALL: u64 = 1 << 0;
    pub const IS_FIRE: u64 = 1 << 1;
    pub const IS_DROWNING: u64 = 1 << 2;
    pub const IS_FREEZING: u64 = 1 << 3;
    pub const IS_LIGHTNING: u64 = 1 << 4;
    pub const BYPASSES_INVULNERABILITY: u64 = 1 << 5;
    pub const BYPASSES_ARMOR: u64 = 1 << 6;
    pub const BYPASSES_COOLDOWN: u64 = 1 << 7;
    pub const BYPASSES_EFFECTS: u64 = 1 << 8;
    pub const BYPASSES_RESISTANCE: u64 = 1 << 9;
    pub const BYPASSES_ENCHANTMENTS: u64 = 1 << 10;
    pub const NO_IMPACT: u64 = 1 << 11;
    pub const NO_KNOCKBACK: u64 = 1 << 12;
    pub const ALWAYS_MOST_SIGNIFICANT_FALL: u64 = 1 << 13;
    pub const DAMAGES_HELMET: u64 = 1 << 14;
    pub const PANIC_CAUSES: u64 = 1 << 15;
    pub const IS_EXPLOSION: u64 = 1 << 16;
    pub const IS_PROJECTILE: u64 = 1 << 17;
    pub const BYPASSES_SHIELD: u64 = 1 << 18;
    pub const PANIC_ENVIRONMENTAL_CAUSES: u64 = 1 << 19;
    pub const IGNITES_ARMOR_STANDS: u64 = 1 << 20;
    pub const BURNS_ARMOR_STANDS: u64 = 1 << 21;
    pub const CAN_BREAK_ARMOR_STAND: u64 = 1 << 22;
    pub const ALWAYS_KILLS_ARMOR_STANDS: u64 = 1 << 23;
    pub const SULFUR_CUBE_WITH_BLOCK_IMMUNE_TO: u64 = 1 << 24;
    pub const BYPASSES_WOLF_ARMOR: u64 = 1 << 25;
    pub const WITCH_RESISTANT_TO: u64 = 1 << 26;
    pub const WITHER_IMMUNE_TO: u64 = 1 << 27;
    pub const AVOIDS_GUARDIAN_THORNS: u64 = 1 << 28;
    pub const ALWAYS_TRIGGERS_SILVERFISH: u64 = 1 << 29;
    pub const BURN_FROM_STEPPING: u64 = 1 << 30;
    pub const NO_ANGER: u64 = 1 << 31;
    pub const CANNOT_HURT_PERCHING_ENDER_DRAGON: u64 = 1 << 32;
    pub const ALWAYS_HURTS_ENDER_DRAGONS: u64 = 1 << 33;
    pub const IS_PLAYER_ATTACK: u64 = 1 << 34;
    pub const IS_MACE_SMASH: u64 = 1 << 35;
    pub const NO_WOLF_RETALIATION: u64 = 1 << 36;
    pub const NO_HURT_SOUND: u64 = 1 << 37;

    /// Tag names and their bits.
    pub const NAMES: [(&str, u64); 38] = [
        (hybrid_data::tags::damage_type::IS_FALL.name(), IS_FALL),
        (hybrid_data::tags::damage_type::IS_FIRE.name(), IS_FIRE),
        (
            hybrid_data::tags::damage_type::IS_DROWNING.name(),
            IS_DROWNING,
        ),
        (
            hybrid_data::tags::damage_type::IS_FREEZING.name(),
            IS_FREEZING,
        ),
        (
            hybrid_data::tags::damage_type::IS_LIGHTNING.name(),
            IS_LIGHTNING,
        ),
        (
            hybrid_data::tags::damage_type::BYPASSES_INVULNERABILITY.name(),
            BYPASSES_INVULNERABILITY,
        ),
        (
            hybrid_data::tags::damage_type::BYPASSES_ARMOR.name(),
            BYPASSES_ARMOR,
        ),
        (
            hybrid_data::tags::damage_type::BYPASSES_COOLDOWN.name(),
            BYPASSES_COOLDOWN,
        ),
        (
            hybrid_data::tags::damage_type::BYPASSES_EFFECTS.name(),
            BYPASSES_EFFECTS,
        ),
        (
            hybrid_data::tags::damage_type::BYPASSES_RESISTANCE.name(),
            BYPASSES_RESISTANCE,
        ),
        (
            hybrid_data::tags::damage_type::BYPASSES_ENCHANTMENTS.name(),
            BYPASSES_ENCHANTMENTS,
        ),
        (hybrid_data::tags::damage_type::NO_IMPACT.name(), NO_IMPACT),
        (
            hybrid_data::tags::damage_type::NO_KNOCKBACK.name(),
            NO_KNOCKBACK,
        ),
        (
            hybrid_data::tags::damage_type::ALWAYS_MOST_SIGNIFICANT_FALL.name(),
            ALWAYS_MOST_SIGNIFICANT_FALL,
        ),
        (
            hybrid_data::tags::damage_type::DAMAGES_HELMET.name(),
            DAMAGES_HELMET,
        ),
        (
            hybrid_data::tags::damage_type::PANIC_CAUSES.name(),
            PANIC_CAUSES,
        ),
        (
            hybrid_data::tags::damage_type::IS_EXPLOSION.name(),
            IS_EXPLOSION,
        ),
        (
            hybrid_data::tags::damage_type::IS_PROJECTILE.name(),
            IS_PROJECTILE,
        ),
        (
            hybrid_data::tags::damage_type::BYPASSES_SHIELD.name(),
            BYPASSES_SHIELD,
        ),
        (
            hybrid_data::tags::damage_type::PANIC_ENVIRONMENTAL_CAUSES.name(),
            PANIC_ENVIRONMENTAL_CAUSES,
        ),
        (
            hybrid_data::tags::damage_type::IGNITES_ARMOR_STANDS.name(),
            IGNITES_ARMOR_STANDS,
        ),
        (
            hybrid_data::tags::damage_type::BURNS_ARMOR_STANDS.name(),
            BURNS_ARMOR_STANDS,
        ),
        (
            hybrid_data::tags::damage_type::CAN_BREAK_ARMOR_STAND.name(),
            CAN_BREAK_ARMOR_STAND,
        ),
        (
            hybrid_data::tags::damage_type::ALWAYS_KILLS_ARMOR_STANDS.name(),
            ALWAYS_KILLS_ARMOR_STANDS,
        ),
        (
            hybrid_data::tags::damage_type::SULFUR_CUBE_WITH_BLOCK_IMMUNE_TO.name(),
            SULFUR_CUBE_WITH_BLOCK_IMMUNE_TO,
        ),
        (
            hybrid_data::tags::damage_type::BYPASSES_WOLF_ARMOR.name(),
            BYPASSES_WOLF_ARMOR,
        ),
        (
            hybrid_data::tags::damage_type::WITCH_RESISTANT_TO.name(),
            WITCH_RESISTANT_TO,
        ),
        (
            hybrid_data::tags::damage_type::WITHER_IMMUNE_TO.name(),
            WITHER_IMMUNE_TO,
        ),
        (
            hybrid_data::tags::damage_type::AVOIDS_GUARDIAN_THORNS.name(),
            AVOIDS_GUARDIAN_THORNS,
        ),
        (
            hybrid_data::tags::damage_type::ALWAYS_TRIGGERS_SILVERFISH.name(),
            ALWAYS_TRIGGERS_SILVERFISH,
        ),
        (
            hybrid_data::tags::damage_type::BURN_FROM_STEPPING.name(),
            BURN_FROM_STEPPING,
        ),
        (hybrid_data::tags::damage_type::NO_ANGER.name(), NO_ANGER),
        (
            hybrid_data::tags::damage_type::CANNOT_HURT_PERCHING_ENDER_DRAGON.name(),
            CANNOT_HURT_PERCHING_ENDER_DRAGON,
        ),
        (
            hybrid_data::tags::damage_type::ALWAYS_HURTS_ENDER_DRAGONS.name(),
            ALWAYS_HURTS_ENDER_DRAGONS,
        ),
        (
            hybrid_data::tags::damage_type::IS_PLAYER_ATTACK.name(),
            IS_PLAYER_ATTACK,
        ),
        (
            hybrid_data::tags::damage_type::MACE_SMASH.name(),
            IS_MACE_SMASH,
        ),
        (
            hybrid_data::tags::damage_type::NO_WOLF_RETALIATION.name(),
            NO_WOLF_RETALIATION,
        ),
        (
            hybrid_data::tags::damage_type::NO_HURT_SOUND.name(),
            NO_HURT_SOUND,
        ),
    ];
}

/// One `minecraft:damage_type` entry.
#[derive(Clone, Debug, PartialEq)]
pub struct DamageType {
    /// Registry id, e.g. `minecraft:fall`.
    pub id: String,
    /// `message_id`.
    pub msg_id: String,
    pub scaling: Scaling,
    pub exhaustion: f32,
    pub effects: Effects,
    pub death_message_type: DeathMessageType,
    /// [`tag`] bits.
    pub tags: u64,
}

/// A damage type by its network id (index in the registry).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DamageKind(pub u16);

/// [`DamageTypes`] with a field for each of Vanilla's damage types. A field takes its id from
/// the `names::damage_type` constant beside it, so an id that is no damage type (an item's or an
/// entity's name) does not compile.
macro_rules! built_in_kinds {
    ($($field:ident: $name:ident,)*) => {
        /// The damage types of the server, with the kinds of Vanilla's own types.
        #[derive(Clone, Debug)]
        pub struct DamageTypes {
            types: Vec<DamageType>,
            $(pub $field: DamageKind,)*
        }

        impl DamageTypes {
            /// The ids of Vanilla's damage types ([`names::damage_type`]).
            pub const VANILLA: &'static [&'static str] = &[$(names::damage_type::$name,)*];

            /// The types in network id order. A Vanilla type that `types` lacks (a data pack
            /// may filter it out, see [`DamageTypes::missing`]) acts as `generic`, without that
            /// as the first type.
            pub fn new(types: Vec<DamageType>) -> DamageTypes {
                let fallback =
                    kind_in(&types, names::damage_type::GENERIC).unwrap_or(DamageKind(0));
                DamageTypes {
                    $($field: kind_in(&types, names::damage_type::$name).unwrap_or(fallback),)*
                    types,
                }
            }
        }
    };
}

built_in_kinds! {
    in_fire: IN_FIRE,
    campfire: CAMPFIRE,
    lightning_bolt: LIGHTNING_BOLT,
    on_fire: ON_FIRE,
    lava: LAVA,
    hot_floor: HOT_FLOOR,
    sulfur_cube_hot: SULFUR_CUBE_HOT,
    in_wall: IN_WALL,
    cramming: CRAMMING,
    drown: DROWN,
    starve: STARVE,
    cactus: CACTUS,
    fall: FALL,
    ender_pearl: ENDER_PEARL,
    fly_into_wall: FLY_INTO_WALL,
    out_of_world: OUT_OF_WORLD,
    generic: GENERIC,
    magic: MAGIC,
    wither: WITHER,
    dragon_breath: DRAGON_BREATH,
    dry_out: DRY_OUT,
    sweet_berry_bush: SWEET_BERRY_BUSH,
    freeze: FREEZE,
    stalagmite: STALAGMITE,
    falling_block: FALLING_BLOCK,
    falling_anvil: FALLING_ANVIL,
    falling_stalactite: FALLING_STALACTITE,
    sting: STING,
    mob_attack: MOB_ATTACK,
    mob_attack_no_aggro: MOB_ATTACK_NO_AGGRO,
    player_attack: PLAYER_ATTACK,
    spear: SPEAR,
    arrow: ARROW,
    trident: TRIDENT,
    mob_projectile: MOB_PROJECTILE,
    spit: SPIT,
    wind_charge: WIND_CHARGE,
    fireworks: FIREWORKS,
    fireball: FIREBALL,
    unattributed_fireball: UNATTRIBUTED_FIREBALL,
    wither_skull: WITHER_SKULL,
    thrown: THROWN,
    indirect_magic: INDIRECT_MAGIC,
    thorns: THORNS,
    explosion: EXPLOSION,
    player_explosion: PLAYER_EXPLOSION,
    sonic_boom: SONIC_BOOM,
    bad_respawn_point: BAD_RESPAWN_POINT,
    outside_border: OUTSIDE_BORDER,
    generic_kill: GENERIC_KILL,
    mace_smash: MACE_SMASH,
}

/// The kind of the type `id` among `types`.
fn kind_in(types: &[DamageType], id: &str) -> Option<DamageKind> {
    types
        .iter()
        .position(|t| t.id == id)
        .and_then(|i| u16::try_from(i).ok())
        .map(DamageKind)
}

/// The built-in types of Vanilla 26.3 with their values, for servers without data packs (tests).
const BUILT_IN: &[(&str, &str, Scaling, f32, Effects, DeathMessageType, u64)] = {
    use DeathMessageType as D;
    use Effects as E;
    use Scaling as S;
    &[
        (
            names::damage_type::FALL,
            "fall",
            S::WhenCausedByLivingNonPlayer,
            0.0,
            E::Hurt,
            D::FallVariants,
            tag::IS_FALL | tag::BYPASSES_ARMOR,
        ),
        (
            names::damage_type::GENERIC,
            "generic",
            S::WhenCausedByLivingNonPlayer,
            0.0,
            E::Hurt,
            D::Default,
            tag::BYPASSES_ARMOR,
        ),
        (
            names::damage_type::GENERIC_KILL,
            "genericKill",
            S::WhenCausedByLivingNonPlayer,
            0.0,
            E::Hurt,
            D::Default,
            tag::BYPASSES_INVULNERABILITY
                | tag::BYPASSES_ARMOR
                | tag::BYPASSES_EFFECTS
                | tag::BYPASSES_RESISTANCE
                | tag::BYPASSES_ENCHANTMENTS
                | tag::BYPASSES_COOLDOWN,
        ),
        (
            names::damage_type::OUT_OF_WORLD,
            "outOfWorld",
            S::WhenCausedByLivingNonPlayer,
            0.0,
            E::Hurt,
            D::Default,
            tag::BYPASSES_INVULNERABILITY
                | tag::BYPASSES_ARMOR
                | tag::BYPASSES_EFFECTS
                | tag::BYPASSES_RESISTANCE
                | tag::BYPASSES_ENCHANTMENTS,
        ),
    ]
};

impl DamageTypes {
    /// Vanilla's types for servers without data packs (tests): those of [`BUILT_IN`] with their
    /// values, the others with the values of `generic`.
    pub fn built_in() -> DamageTypes {
        let mut types: Vec<DamageType> = BUILT_IN
            .iter()
            .map(
                |&(id, msg, scaling, exhaustion, effects, dm, tags)| DamageType {
                    id: id.to_owned(),
                    msg_id: msg.to_owned(),
                    scaling,
                    exhaustion,
                    effects,
                    death_message_type: dm,
                    tags: tags | armor_stand_tags(id) | perching_dragon_tags(id),
                },
            )
            .collect();
        for id in Self::VANILLA {
            if types.iter().all(|t| t.id != *id) {
                types.push(DamageType {
                    id: (*id).to_owned(),
                    msg_id: "generic".to_owned(),
                    scaling: Scaling::WhenCausedByLivingNonPlayer,
                    tags: tag::BYPASSES_ARMOR | armor_stand_tags(id) | perching_dragon_tags(id),
                    ..FALLBACK.clone()
                });
            }
        }
        DamageTypes::new(types)
    }

    /// The kind of a type id from data or a plugin, e.g. `minecraft:generic`. The game's own
    /// types are the fields.
    pub fn kind(&self, id: &str) -> Option<DamageKind> {
        kind_in(&self.types, id)
    }

    /// The Vanilla types this server does not have.
    pub fn missing(&self) -> impl Iterator<Item = &'static str> + '_ {
        Self::VANILLA
            .iter()
            .copied()
            .filter(|id| self.kind(id).is_none())
    }

    /// The type of a kind.
    #[inline]
    pub fn get(&self, kind: DamageKind) -> &DamageType {
        self.types
            .get(usize::from(kind.0))
            .or_else(|| self.types.first())
            .unwrap_or(&FALLBACK)
    }

    /// Whether a kind has a tag bit.
    #[inline]
    pub fn is(&self, kind: DamageKind, tag: u64) -> bool {
        self.get(kind).tags & tag != 0
    }
}

/// The armor stand tags of Vanilla 26.3's built-in types.
fn armor_stand_tags(id: &str) -> u64 {
    match id {
        names::damage_type::IN_FIRE | names::damage_type::CAMPFIRE => tag::IGNITES_ARMOR_STANDS,
        names::damage_type::ON_FIRE => tag::BURNS_ARMOR_STANDS,
        names::damage_type::PLAYER_EXPLOSION
        | names::damage_type::PLAYER_ATTACK
        | names::damage_type::SPEAR
        | names::damage_type::MACE_SMASH => tag::CAN_BREAK_ARMOR_STAND,
        names::damage_type::ARROW
        | names::damage_type::TRIDENT
        | names::damage_type::FIREBALL
        | names::damage_type::WITHER_SKULL
        | names::damage_type::WIND_CHARGE => tag::ALWAYS_KILLS_ARMOR_STANDS,
        _ => 0,
    }
}

/// `#cannot_hurt_perching_ender_dragon` of Vanilla 26.4's built-in types.
fn perching_dragon_tags(id: &str) -> u64 {
    match id {
        names::damage_type::ARROW
        | names::damage_type::THROWN
        | names::damage_type::TRIDENT
        | names::damage_type::WIND_CHARGE => tag::CANNOT_HURT_PERCHING_ENDER_DRAGON,
        _ => 0,
    }
}

static FALLBACK: DamageType = DamageType {
    id: String::new(),
    msg_id: String::new(),
    scaling: Scaling::Never,
    exhaustion: 0.0,
    effects: Effects::Hurt,
    death_message_type: DeathMessageType::Default,
    tags: 0,
};

#[cfg(test)]
mod tests {
    use super::*;

    /// Without data packs too, no Vanilla type stands in for another.
    #[test]
    fn the_built_in_types_are_complete() {
        let types = DamageTypes::built_in();
        assert_eq!(types.missing().count(), 0);
        assert_ne!(types.mace_smash, types.generic);
    }

    /// Every built-in tag has a bit: data that names one (advancements, loot tables) is
    /// evaluated, not unsupported.
    #[test]
    fn every_built_in_tag_has_its_own_bit() {
        type Tag = hybrid_data::tags::DamageTypeTag;
        let mut bits = 0;
        for (name, bit) in tag::NAMES {
            assert!(Tag::by_name(name).is_some(), "{name}");
            assert_eq!(bits & bit, 0, "{name}");
            bits |= bit;
        }
        for tag in (0..Tag::COUNT).filter_map(Tag::from_index) {
            assert!(
                tag::NAMES.iter().any(|(n, _)| *n == tag.name()),
                "{}",
                tag.name()
            );
        }
    }
}
