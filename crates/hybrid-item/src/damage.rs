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

    /// Tag names and their bits.
    pub const NAMES: [(&str, u64); 33] = [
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
        (
            hybrid_data::tags::damage_type::NO_IMPACT.name(),
            NO_IMPACT,
        ),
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

/// The damage types of the server, with the ids of those the game creates itself.
#[derive(Clone, Debug)]
pub struct DamageTypes {
    types: Vec<DamageType>,
    pub in_fire: DamageKind,
    pub lightning_bolt: DamageKind,
    pub on_fire: DamageKind,
    pub lava: DamageKind,
    pub hot_floor: DamageKind,
    pub in_wall: DamageKind,
    pub outside_border: DamageKind,
    pub drown: DamageKind,
    pub starve: DamageKind,
    pub fall: DamageKind,
    pub stalagmite: DamageKind,
    pub out_of_world: DamageKind,
    pub generic: DamageKind,
    pub generic_kill: DamageKind,
    pub cramming: DamageKind,
    pub mob_attack: DamageKind,
    pub player_attack: DamageKind,
    pub arrow: DamageKind,
    pub explosion: DamageKind,
    pub player_explosion: DamageKind,
    pub magic: DamageKind,
    pub indirect_magic: DamageKind,
    pub wither: DamageKind,
    pub mob_projectile: DamageKind,
    pub sting: DamageKind,
    pub thorns: DamageKind,
    pub freeze: DamageKind,
    pub wither_skull: DamageKind,
    pub dragon_breath: DamageKind,
    pub sonic_boom: DamageKind,
    pub fireworks: DamageKind,
    pub fly_into_wall: DamageKind,
    pub cactus: DamageKind,
    pub sweet_berry_bush: DamageKind,
    pub campfire: DamageKind,
    pub falling_block: DamageKind,
    pub falling_anvil: DamageKind,
    pub falling_stalactite: DamageKind,
    pub bad_respawn_point: DamageKind,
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
    /// The types in network id order. Missing well-known types map to the first entry.
    pub fn new(types: Vec<DamageType>) -> DamageTypes {
        let find = |id: &str| {
            DamageKind(
                types
                    .iter()
                    .position(|t| t.id == id)
                    .and_then(|i| u16::try_from(i).ok())
                    .unwrap_or(0),
            )
        };
        DamageTypes {
            in_fire: find(names::damage_type::IN_FIRE),
            lightning_bolt: find(names::damage_type::LIGHTNING_BOLT),
            on_fire: find(names::damage_type::ON_FIRE),
            lava: find(names::damage_type::LAVA),
            hot_floor: find(names::damage_type::HOT_FLOOR),
            in_wall: find(names::damage_type::IN_WALL),
            outside_border: find(names::damage_type::OUTSIDE_BORDER),
            drown: find(names::damage_type::DROWN),
            starve: find(names::damage_type::STARVE),
            fall: find(names::damage_type::FALL),
            stalagmite: find(names::damage_type::STALAGMITE),
            out_of_world: find(names::damage_type::OUT_OF_WORLD),
            generic: find(names::damage_type::GENERIC),
            generic_kill: find(names::damage_type::GENERIC_KILL),
            cramming: find(names::damage_type::CRAMMING),
            mob_attack: find(names::damage_type::MOB_ATTACK),
            player_attack: find(names::damage_type::PLAYER_ATTACK),
            arrow: find(names::damage_type::ARROW),
            explosion: find(names::damage_type::EXPLOSION),
            player_explosion: find(names::damage_type::PLAYER_EXPLOSION),
            magic: find(names::damage_type::MAGIC),
            indirect_magic: find(names::damage_type::INDIRECT_MAGIC),
            wither: find(names::damage_type::WITHER),
            mob_projectile: find(names::damage_type::MOB_PROJECTILE),
            sting: find(names::damage_type::STING),
            thorns: find(names::damage_type::THORNS),
            freeze: find(names::damage_type::FREEZE),
            wither_skull: find(names::damage_type::WITHER_SKULL),
            dragon_breath: find(names::damage_type::DRAGON_BREATH),
            sonic_boom: find(names::damage_type::SONIC_BOOM),
            fireworks: find(names::damage_type::FIREWORKS),
            fly_into_wall: find(names::damage_type::FLY_INTO_WALL),
            cactus: find(names::damage_type::CACTUS),
            sweet_berry_bush: find(names::damage_type::SWEET_BERRY_BUSH),
            campfire: find(names::damage_type::CAMPFIRE),
            falling_block: find(names::damage_type::FALLING_BLOCK),
            falling_anvil: find(names::damage_type::FALLING_ANVIL),
            falling_stalactite: find(names::damage_type::FALLING_STALACTITE),
            bad_respawn_point: find(names::damage_type::BAD_RESPAWN_POINT),
            types,
        }
    }

    /// A few built-in types, for servers without data packs.
    pub fn built_in() -> DamageTypes {
        DamageTypes::new(
            BUILT_IN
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
                .collect(),
        )
    }

    /// The kind of a type id, e.g. `minecraft:generic`.
    pub fn kind(&self, id: &str) -> Option<DamageKind> {
        self.types
            .iter()
            .position(|t| t.id == id)
            .and_then(|i| u16::try_from(i).ok())
            .map(DamageKind)
    }

    /// The kind of a damage type by id (`minecraft:fireball`); the first type when unknown.
    pub fn named(&self, id: &str) -> DamageKind {
        DamageKind(
            self.types
                .iter()
                .position(|t| t.id == id)
                .and_then(|i| u16::try_from(i).ok())
                .unwrap_or(0),
        )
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
