//! The types, names and families shared by mob state and behaviour.

use hybrid_data::entity::{EntityTypeId, ids as entity_ids};

/// Declares every mob kind with its name, entity type and family.
macro_rules! kinds {
    ($($kind:ident $name:literal $id:ident $family:ident;)*) => {
        /// The mob kinds with behaviour.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Kind {
            $($kind,)*
        }

        impl Kind {
            /// All kinds.
            pub const ALL: &[Kind] = &[$(Kind::$kind,)*];

            /// The entity type.
            pub fn type_id(self) -> EntityTypeId {
                match self {
                    $(Kind::$kind => entity_ids::$id,)*
                }
            }

            /// The id without namespace (`zombie`).
            pub fn name(self) -> &'static str {
                match self {
                    $(Kind::$kind => $name,)*
                }
            }

            /// `entity.minecraft.<name>`.
            pub fn translation_key(self) -> &'static str {
                match self {
                    $(Kind::$kind => concat!("entity.minecraft.", $name),)*
                }
            }

            /// The family that implements the kind.
            pub fn family(self) -> Family {
                match self {
                    $(Kind::$kind => Family::$family,)*
                }
            }

            /// `minecraft:entity.<name>.<suffix>`: the default ambient, hurt and death sounds.
            pub fn default_sound(self, sound: DefaultSound) -> &'static str {
                match (self, sound) {
                    $(
                        (Kind::$kind, DefaultSound::Ambient) => concat!("minecraft:entity.", $name, ".ambient"),
                        (Kind::$kind, DefaultSound::Hurt) => concat!("minecraft:entity.", $name, ".hurt"),
                        (Kind::$kind, DefaultSound::Death) => concat!("minecraft:entity.", $name, ".death"),
                    )*
                }
            }
        }
    };
}

kinds! {
    Zombie "zombie" ZOMBIE Classic;
    Skeleton "skeleton" SKELETON Classic;
    Creeper "creeper" CREEPER Classic;
    Spider "spider" SPIDER Classic;
    Enderman "enderman" ENDERMAN Classic;
    Cow "cow" COW Classic;
    Pig "pig" PIG Classic;
    Sheep "sheep" SHEEP Classic;
    Chicken "chicken" CHICKEN Classic;
    Husk "husk" HUSK Undead;
    Frostbite "frostbite" FROSTBITE Undead;
    Drowned "drowned" DROWNED Undead;
    ZombieVillager "zombie_villager" ZOMBIE_VILLAGER Undead;
    ZombifiedPiglin "zombified_piglin" ZOMBIFIED_PIGLIN Undead;
    Giant "giant" GIANT Undead;
    Stray "stray" STRAY Undead;
    Bogged "bogged" BOGGED Undead;
    Parched "parched" PARCHED Undead;
    WitherSkeleton "wither_skeleton" WITHER_SKELETON Undead;
    CaveSpider "cave_spider" CAVE_SPIDER Undead;
    Silverfish "silverfish" SILVERFISH Undead;
    Endermite "endermite" ENDERMITE Undead;
    Slime "slime" SLIME Undead;
    MagmaCube "magma_cube" MAGMA_CUBE Undead;
    SulfurCube "sulfur_cube" SULFUR_CUBE Undead;
    Phantom "phantom" PHANTOM Undead;
    Witch "witch" WITCH Illager;
    Pillager "pillager" PILLAGER Illager;
    Vindicator "vindicator" VINDICATOR Illager;
    Evoker "evoker" EVOKER Illager;
    Illusioner "illusioner" ILLUSIONER Illager;
    Vex "vex" VEX Illager;
    Ravager "ravager" RAVAGER Illager;
    Ghast "ghast" GHAST Illager;
    Blaze "blaze" BLAZE Illager;
    Shulker "shulker" SHULKER Illager;
    Piglin "piglin" PIGLIN Brainy;
    PiglinBrute "piglin_brute" PIGLIN_BRUTE Brainy;
    Hoglin "hoglin" HOGLIN Brainy;
    Zoglin "zoglin" ZOGLIN Brainy;
    Goat "goat" GOAT Brainy;
    Axolotl "axolotl" AXOLOTL Brainy;
    Frog "frog" FROG Brainy;
    Tadpole "tadpole" TADPOLE Brainy;
    Armadillo "armadillo" ARMADILLO Brainy;
    Sniffer "sniffer" SNIFFER Brainy;
    Camel "camel" CAMEL Mount;
    CamelHusk "camel_husk" CAMEL_HUSK Mount;
    HappyGhast "happy_ghast" HAPPY_GHAST Mount;
    Nautilus "nautilus" NAUTILUS Mount;
    ZombieNautilus "zombie_nautilus" ZOMBIE_NAUTILUS Mount;
    Allay "allay" ALLAY Mount;
    CopperGolem "copper_golem" COPPER_GOLEM Mount;
    Breeze "breeze" BREEZE Mount;
    Creaking "creaking" CREAKING Mount;
    Horse "horse" HORSE Companion;
    Donkey "donkey" DONKEY Companion;
    Mule "mule" MULE Companion;
    SkeletonHorse "skeleton_horse" SKELETON_HORSE Companion;
    ZombieHorse "zombie_horse" ZOMBIE_HORSE Companion;
    Llama "llama" LLAMA Companion;
    TraderLlama "trader_llama" TRADER_LLAMA Companion;
    Wolf "wolf" WOLF Companion;
    Cat "cat" CAT Companion;
    Ocelot "ocelot" OCELOT Companion;
    Parrot "parrot" PARROT Companion;
    Fox "fox" FOX Companion;
    Panda "panda" PANDA Companion;
    PolarBear "polar_bear" POLAR_BEAR Companion;
    Rabbit "rabbit" RABBIT Companion;
    Bee "bee" BEE Wildlife;
    Turtle "turtle" TURTLE Wildlife;
    Mooshroom "mooshroom" MOOSHROOM Wildlife;
    Strider "strider" STRIDER Wildlife;
    SnowGolem "snow_golem" SNOW_GOLEM Wildlife;
    IronGolem "iron_golem" IRON_GOLEM Wildlife;
    Bat "bat" BAT Wildlife;
    Squid "squid" SQUID Wildlife;
    GlowSquid "glow_squid" GLOW_SQUID Wildlife;
    Dolphin "dolphin" DOLPHIN Wildlife;
    Cod "cod" COD Wildlife;
    Salmon "salmon" SALMON Wildlife;
    Pufferfish "pufferfish" PUFFERFISH Wildlife;
    TropicalFish "tropical_fish" TROPICAL_FISH Wildlife;
    Guardian "guardian" GUARDIAN Boss;
    ElderGuardian "elder_guardian" ELDER_GUARDIAN Boss;
    Wither "wither" WITHER Boss;
    EnderDragon "ender_dragon" ENDER_DRAGON Boss;
    Warden "warden" WARDEN Boss;
    ArmorStand "armor_stand" ARMOR_STAND Decor;
    Mannequin "mannequin" MANNEQUIN Decor;
    Villager "villager" VILLAGER Village;
    WanderingTrader "wandering_trader" WANDERING_TRADER Village;
}

/// The default sounds of a kind (`minecraft:entity.<name>.<suffix>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultSound {
    Ambient,
    Hurt,
    Death,
}

/// The family of a kind: which module implements it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Family {
    /// The kinds in `kinds.rs`.
    Classic,
    /// Zombie and skeleton variants, small monsters, cubes, phantoms.
    Undead,
    /// Raiders, vexes, ghasts, blazes, shulkers.
    Illager,
    /// Brain AI mobs: piglins, hoglins, goats, axolotls, frogs, armadillos, sniffers.
    Brainy,
    /// Brain AI mounts and helpers: camels, happy ghasts, nautiluses, allays, copper golems,
    /// breezes, creakings.
    Mount,
    /// Horses, llamas, wolves, cats, parrots, foxes, pandas, polar bears, rabbits.
    Companion,
    /// Bees, turtles, mooshrooms, striders, golems, bats, squids, dolphins, fish.
    Wildlife,
    /// Guardians, the wither, the ender dragon and the warden (`crate::mob::boss`).
    Boss,
    /// Armor stands and mannequins: living entities without AI (`crate::decoration::stand`).
    Decor,
    /// Villagers and wandering traders (`AbstractVillager`).
    Village,
}

/// Whether entities of `kind` keep their data in the mob store.
#[inline]
pub fn is_mob_kind(kind: EntityTypeId) -> bool {
    Kind::of(kind).is_some()
}

impl Kind {
    /// The kind of an entity type, `None` for types without mob behaviour yet.
    pub fn of(t: EntityTypeId) -> Option<Kind> {
        static BY_TYPE: std::sync::OnceLock<Vec<Option<Kind>>> = std::sync::OnceLock::new();
        BY_TYPE
            .get_or_init(|| {
                let mut v = Vec::new();
                for &k in Kind::ALL {
                    let i = usize::from(k.type_id().0);
                    if v.len() <= i {
                        v.resize(i + 1, None);
                    }
                    v[i] = Some(k);
                }
                v
            })
            .get(usize::from(t.0))
            .copied()
            .flatten()
    }
}
