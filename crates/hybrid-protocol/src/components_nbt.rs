//! Data component values between their wire form and their persistent NBT form (Vanilla 26.3
//! `DataComponentType.codec()` written with `NbtOps`), for item stacks in saved data
//! (`ItemStack.CODEC`: `{id, count, components: {"minecraft:<type>": …, "!minecraft:<type>": {}}}`).
//!
//! The server keeps component values as their wire bytes (see [`crate::item`]); saved data must
//! be what Vanilla writes so that worlds move between Vanilla and Hybrid without losing item
//! data. Every component type is described once as a [`S`] schema that is walked in both
//! directions, so the two conversions cannot drift apart:
//!
//! - records list their fields in stream codec order with the persistent field name and how
//!   the persistent codec treats a missing field (required, `optionalFieldOf` without a default
//!   = a wire `optional`, with a default = omitted when equal, `optionalAlwaysPresentFieldOf`);
//! - registry references become names, holders a name or an inline value, holder sets `#tag`,
//!   one name or a list of names, enums their serialized names;
//! - lists of bytes, ints and longs become array tags as `NbtOps` writes them.
//!
//! Types without a stream codec already travel as their persistent NBT tag and map directly.
//! Transient types (`creative_slot_lock`, `additional_trade_cost`, `map_post_processing`) have
//! no persistent form: Vanilla drops them on save.
//!
//! Values that do not fit the persistent codec (e.g. an inline painting variant, which Vanilla
//! can send but not save) fail to convert; callers keep such values in their own form. Values
//! read from NBT are checked with [`crate::components::validate`] before they are used.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "colour channels: Vanilla's (int) then (byte) casts, bit for bit"
)]

use std::borrow::Cow;

use hybrid_base::jcast;
use hybrid_data::names;
use hybrid_data::registry::{DATA_COMPONENT_TYPE, Registry, qualify};
use hybrid_nbt::{Budget, Compound, List, Tag};

use crate::codec::{Error, Reader, Result, write_varint};
use crate::components::{Registries, STACK_SIZES};
use crate::work::{At, Work};

mod hash;
mod nbt_to_wire;
mod predicates;
mod wire_to_nbt;

pub use hash::hash;
pub use predicates::{check_item_predicate, check_patch, check_predicate, check_predicates};
pub(crate) use predicates::{check_item_predicate_at, check_patch_at, check_predicate_at};

/// `CustomData.COMPOUND_TAG_CODEC`: a compound, or an SNBT string of one
/// (`TagParser.FLATTENED_CODEC`).
fn snbt_or_compound(tag: &Tag) -> Result<Compound> {
    match tag {
        Tag::Compound(c) => Ok(c.clone()),
        Tag::String(s) => {
            hybrid_nbt::snbt::parse_compound(s).map_err(|_| Error::Invalid("bad SNBT compound"))
        }
        _ => Err(Error::Invalid("expected compound tag")),
    }
}

/// Names of registry entries by id and back, for registries that are not static (the dynamic
/// registries of the data packs, e.g. `minecraft:enchantment`). Static registries are looked up
/// in [`hybrid_data::registry`] first.
pub trait RegistryNames: Registries {
    /// The name of entry `id` of `registry`.
    fn entry_name(&self, registry: &str, id: usize) -> Option<Cow<'_, str>>;
    /// The id of entry `name` (a full identifier) of `registry`.
    fn entry_id(&self, registry: &str, name: &str) -> Option<usize>;
}

/// Most elements of one list (also bounds the tags of holder sets).
const MAX_ELEMENTS: usize = 1 << 16;

/// Whether a component type has no persistent codec (`DataComponentType.isTransient`).
pub fn is_transient(type_id: u16) -> bool {
    matches!(
        DATA_COMPONENT_TYPE.name(type_id),
        Some(
            names::data_component_type::CREATIVE_SLOT_LOCK
                | names::data_component_type::ADDITIONAL_TRADE_COST
                | names::data_component_type::MAP_POST_PROCESSING
        )
    )
}

/// The persistent NBT form of one component value in its wire form. `None` for transient
/// types and values without a persistent form.
pub fn to_nbt(type_id: u16, wire: &[u8], names: &dyn RegistryNames) -> Result<Tag> {
    let work = Work::stored();
    let mut c = Conv::new(names, At::start(&work));
    let mut r = Reader::new(wire);
    let tag = c.value_to_nbt(type_id, &mut r)?;
    if r.remaining() == 0 {
        Ok(tag)
    } else {
        Err(Error::Invalid("trailing bytes after component value"))
    }
}

/// The wire form of one component value from its persistent NBT form, checked like a value
/// from a client but for its size.
pub fn from_nbt(type_id: u16, tag: &Tag, names: &dyn RegistryNames) -> Result<Box<[u8]>> {
    let work = Work::stored();
    let mut c = Conv::new(names, At::start(&work));
    c.checked(type_id, tag).map(Vec::into_boxed_slice)
}

/// [`from_nbt`] with the codec's message where Vanilla's is known (an unknown entry of a static
/// registry), else the error's text.
pub fn from_nbt_message(
    type_id: u16,
    tag: &Tag,
    names: &dyn RegistryNames,
) -> std::result::Result<Box<[u8]>, String> {
    let work = Work::stored();
    let mut c = Conv::new(names, At::start(&work));
    c.strict = true;
    match c.checked(type_id, tag) {
        Ok(out) => Ok(out.into_boxed_slice()),
        Err(e) => Err(c.unknown.take().unwrap_or_else(|| e.to_string())),
    }
}

/// The persistent key of a component type (`minecraft:<type>`).
pub fn type_name(type_id: u16) -> Option<&'static str> {
    DATA_COMPONENT_TYPE.name(type_id)
}

/// The component type of a persistent key (namespace optional).
pub fn type_by_name(name: &str) -> Option<u16> {
    DATA_COMPONENT_TYPE.id(name)
}

// ---- schema ---------------------------------------------------------------------------------

/// The shape of a value in both forms.
#[derive(Clone, Copy, Debug)]
enum S {
    /// `Unit`: no bytes; `{}`.
    Unit,
    /// VarInt; int.
    VarInt,
    /// VarInt of [`STACK_SIZES`]; int.
    StackSize,
    /// Fixed int; int.
    Int,
    /// Fixed int; int, or `[r, g, b]` floats read as an opaque colour
    /// (`ExtraCodecs.RGB_COLOR_CODEC`).
    Rgb,
    /// Float; float.
    Float,
    /// Double; double.
    Double,
    /// Boolean; byte 0/1.
    Bool,
    /// VarInt 0–255; byte (`ExtraCodecs.UNSIGNED_BYTE`).
    UByte,
    /// String; string.
    Str,
    /// Identifier; string.
    Id,
    /// One NBT tag on the wire; the same tag.
    Tag,
    /// A text component: one NBT tag on the wire; the same tag, decoded and re-encoded by
    /// `ComponentSerialization.CODEC` when read from NBT (plain text collapses to a string,
    /// one-element lists to their element).
    Text,
    /// One NBT compound on the wire; the same compound.
    Compound,
    /// [`S::Compound`] whose persistent form may also be an SNBT string
    /// (`CustomData.COMPOUND_TAG_CODEC`).
    CustomData,
    /// 16 bytes; int array of 4 (`UUIDUtil.CODEC`).
    Uuid,
    /// Packed long; int array `[x, y, z]` (`BlockPos.CODEC`).
    BlockPos,
    /// Enum id `0..n`; its name.
    Enum(&'static [&'static str]),
    /// Enum with sparse ids; its name.
    Sparse(&'static [(i32, &'static str)]),
    /// Registry id; entry name.
    Reg(&'static str),
    /// Holder: VarInt 0 and an inline value, or id + 1; inline value or name.
    Holder(&'static str, Option<&'static S>),
    /// Holder set: VarInt 0 and a tag, or count + 1 and ids; `#tag`, a name or a list of names.
    HolderSet(&'static str),
    /// VarInt count and elements; a list.
    List(&'static S),
    /// VarInt count and elements; one element alone or a list (`compactListCodec`).
    Compact(&'static S),
    /// `n` elements; a list.
    Fixed(usize, &'static S),
    /// VarInt count and key–value pairs; a compound by key (keys are `Str` or `Reg`).
    Map(&'static S, &'static S),
    /// Fields in wire order; a compound.
    Record(&'static [F]),
    /// Boolean (true = left) and a value; the value (left tried first).
    Either(&'static S, &'static S),
    /// A record with a fallback: a bare (non-compound) value is the given field alone.
    OrBare(&'static str, &'static [F]),
    /// Type (registry id or enum id `0..n` if no registry) and its fields; a compound with
    /// `type`.
    Dispatch(
        Option<&'static str>,
        &'static [(&'static str, &'static [F])],
    ),
    /// `Filterable`: a value and an optional filtered one; `{raw, filtered}` or a bare value.
    Filterable(&'static S),
    /// `ItemStackTemplate`.
    Template,
    /// `TypedEntityData` of a registry: type id and compound; compound with `id`.
    Typed(&'static str),
    /// `ResolvableProfile`.
    Profile,
    /// `MobEffectInstance` with its hidden effects.
    Effect,
    /// `DataComponentExactPredicate`: typed component values; a compound by type.
    Exact,
    /// `DataComponentPredicate` map: predicate type or component type with an NBT value.
    Predicates,
    /// `ItemContainerContents`: optional templates by slot; `[{slot, item}]`.
    Container,
    /// `NbtPredicate`: a compound; SNBT text.
    NbtPredicate,
}

/// How the persistent codec treats a missing field.
#[derive(Clone, Copy, Debug)]
enum M {
    /// `fieldOf`: always there.
    Req,
    /// `optionalFieldOf` without a default: a wire `optional`.
    Opt,
    /// `optionalFieldOf(name, default)`: omitted when equal to the default.
    Def(D),
    /// `optionalAlwaysPresentFieldOf`: always written, the default when missing.
    Always(D),
    /// A map codec merged into the enclosing record (the field name is unused).
    Inline,
}

/// A default value in its NBT form.
#[derive(Clone, Copy, Debug)]
enum D {
    Bool(bool),
    Int(i32),
    Byte(i8),
    Float(f32),
    Str(&'static str),
    EmptyList,
    EmptyCompound,
    Fn(fn() -> Tag),
}

impl D {
    fn tag(self) -> Tag {
        match self {
            D::Bool(v) => Tag::Byte(i8::from(v)),
            D::Int(v) => Tag::Int(v),
            D::Byte(v) => Tag::Byte(v),
            D::Float(v) => Tag::Float(v),
            D::Str(v) => Tag::String(v.to_owned()),
            D::EmptyList => Tag::List(List::new()),
            D::EmptyCompound => Tag::Compound(Compound::new()),
            D::Fn(f) => f(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct F {
    name: &'static str,
    s: S,
    m: M,
}

const fn req(name: &'static str, s: S) -> F {
    F { name, s, m: M::Req }
}

const fn opt(name: &'static str, s: S) -> F {
    F { name, s, m: M::Opt }
}

const fn def(name: &'static str, s: S, d: D) -> F {
    F {
        name,
        s,
        m: M::Def(d),
    }
}

const fn always(name: &'static str, s: S, d: D) -> F {
    F {
        name,
        s,
        m: M::Always(d),
    }
}

const fn inline(fields: &'static [F]) -> F {
    F {
        name: "",
        s: S::Record(fields),
        m: M::Inline,
    }
}

// ---- enums ----------------------------------------------------------------------------------

const DYES: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];
const RARITY: [&str; 4] = ["common", "uncommon", "rare", "epic"];
const ANIMATIONS: [&str; 12] = [
    "none",
    "eat",
    "drink",
    "block",
    "bow",
    "trident",
    "crossbow",
    "spyglass",
    "toot_horn",
    "brush",
    "bundle",
    "spear",
];
const SWINGS: [&str; 3] = ["none", "whack", "stab"];
const SHAPES: [&str; 5] = ["small_ball", "large_ball", "star", "creeper", "burst"];
const OPERATIONS: [&str; 3] = ["add_value", "add_multiplied_base", "add_multiplied_total"];
/// `EquipmentSlotGroup` by id.
const SLOT_GROUPS: [&str; 11] = [
    "any", "mainhand", "offhand", "hand", "feet", "legs", "chest", "head", "armor", "body",
    "saddle",
];
/// `EquipmentSlot` by its network id.
const SLOTS: [&str; 8] = [
    "mainhand", "feet", "legs", "chest", "head", "offhand", "body", "saddle",
];
const FOX: [&str; 2] = ["red", "snow"];
const SALMON: [&str; 3] = ["small", "medium", "large"];
const PARROT: [&str; 5] = ["red_blue", "blue", "green", "yellow_blue", "gray"];
const MOOSHROOM: [&str; 2] = ["red", "brown"];
const HORSE: [&str; 7] = [
    "white",
    "creamy",
    "chestnut",
    "brown",
    "black",
    "gray",
    "dark_brown",
];
const LLAMA: [&str; 4] = ["creamy", "white", "brown", "gray"];
const AXOLOTL: [&str; 5] = ["lucy", "wild", "gold", "cyan", "blue"];
const RABBIT: [(i32, &str); 7] = [
    (0, "brown"),
    (1, "white"),
    (2, "black"),
    (3, "white_splotched"),
    (4, "gold"),
    (5, "salt"),
    (99, "evil"),
];
const TROPICAL_FISH: [(i32, &str); 12] = [
    (0, "kob"),
    (0x100, "sunstreak"),
    (0x200, "snooper"),
    (0x300, "dasher"),
    (0x400, "brinely"),
    (0x500, "spotty"),
    (1, "flopper"),
    (0x101, "stripey"),
    (0x201, "glitter"),
    (0x301, "blockfish"),
    (0x401, "betty"),
    (0x501, "clayfish"),
];

// ---- shared shapes --------------------------------------------------------------------------

const DYE: S = S::Enum(&DYES);
const SOUND: S = S::Holder(
    names::registry::SOUND_EVENT,
    Some(&S::Record(&[
        req("sound_id", S::Id),
        opt("range", S::Float),
    ])),
);
const CONSUME_EFFECT: S = S::Dispatch(
    Some(names::registry::CONSUME_EFFECT_TYPE),
    &[
        (
            names::consume_effect_type::APPLY_EFFECTS,
            &[
                req("effects", S::List(&S::Effect)),
                def("probability", S::Float, D::Float(1.0)),
            ],
        ),
        (
            names::consume_effect_type::REMOVE_EFFECTS,
            &[req("effects", S::HolderSet(names::registry::MOB_EFFECT))],
        ),
        (names::consume_effect_type::CLEAR_ALL_EFFECTS, &[]),
        (
            names::consume_effect_type::TELEPORT_RANDOMLY,
            &[
                def("diameter", S::Float, D::Float(16.0)),
                def("directional_particles", S::Bool, D::Bool(true)),
            ],
        ),
        (
            names::consume_effect_type::PLAY_SOUND,
            &[req("sound", SOUND)],
        ),
    ],
);
const CONSUME_EFFECTS: S = S::List(&CONSUME_EFFECT);
const BLOCK_PREDICATE: S = S::Record(&[
    opt("blocks", S::HolderSet(names::registry::BLOCK)),
    opt(
        "state",
        S::Map(
            &S::Str,
            &S::Either(
                &S::Str,
                &S::Record(&[opt("min", S::Str), opt("max", S::Str)]),
            ),
        ),
    ),
    opt("nbt", S::NbtPredicate),
    def("components", S::Exact, D::EmptyCompound),
    def("predicates", S::Predicates, D::EmptyCompound),
]);
const ADVENTURE: S = S::Compact(&BLOCK_PREDICATE);
const ATTRIBUTE_MODIFIER: S = S::Record(&[
    req(
        "type",
        S::Reg(names::enchantment_location_based_effect_type::ATTRIBUTE),
    ),
    inline(&[
        req("id", S::Id),
        req("amount", S::Double),
        req("operation", S::Enum(&OPERATIONS)),
    ]),
    def("slot", S::Enum(&SLOT_GROUPS), D::Str("any")),
    def(
        "display",
        S::Dispatch(
            None,
            &[
                ("default", &[]),
                ("hidden", &[]),
                ("override", &[req("value", S::Text)]),
            ],
        ),
        D::Fn(display_default),
    ),
]);
const DAMAGE_REDUCTION: S = S::Record(&[
    def("horizontal_blocking_angle", S::Float, D::Float(90.0)),
    opt("type", S::HolderSet(names::registry::DAMAGE_TYPE)),
    req("base", S::Float),
    req("factor", S::Float),
]);
const KINETIC_CONDITION: S = S::Record(&[
    req("max_duration_ticks", S::VarInt),
    def("min_speed", S::Float, D::Float(0.0)),
    def("min_relative_speed", S::Float, D::Float(0.0)),
]);
const FIREWORK_EXPLOSION: S = S::Record(&[
    req("shape", S::Enum(&SHAPES)),
    def("colors", S::List(&S::Int), D::EmptyList),
    def("fade_colors", S::List(&S::Int), D::EmptyList),
    def("has_trail", S::Bool, D::Bool(false)),
    def("has_twinkle", S::Bool, D::Bool(false)),
]);
const TRIM_MATERIAL: S = S::Holder(
    names::registry::TRIM_MATERIAL,
    Some(&S::Record(&[
        req("palette_id", S::Id),
        req("description", S::Text),
    ])),
);
const RESOLVABLE_INT: S = S::Either(&S::Int, &S::Id);
const RESOLVABLE_FLOAT: S = S::Either(&S::Float, &S::Id);
const SIGN_TEXT: S = S::Record(&[
    req("messages", S::Fixed(4, &S::Text)),
    opt("filtered_messages", S::Fixed(4, &S::Text)),
    always("color", DYE, D::Str("black")),
    always("has_glowing_text", S::Bool, D::Bool(false)),
]);

const TOOL_RULE: S = S::Record(&[
    req("blocks", S::HolderSet(names::registry::BLOCK)),
    opt("speed", S::Float),
    opt("correct_for_drops", S::Bool),
]);
const ITEM_DAMAGE: S = S::Record(&[
    req("threshold", S::Float),
    req("base", S::Float),
    req("factor", S::Float),
]);
const TRIM_PATTERN: S = S::Holder(
    names::registry::TRIM_PATTERN,
    Some(&S::Record(&[
        req("asset_id", S::Id),
        req("description", S::Text),
        always("decal", S::Bool, D::Bool(false)),
    ])),
);
const GLOBAL_POS: S = S::Record(&[req("dimension", S::Id), req("pos", S::BlockPos)]);
const BANNER_PATTERN: S = S::Holder(
    names::registry::BANNER_PATTERN,
    Some(&S::Record(&[
        req("asset_id", S::Id),
        req("translation_key", S::Str),
    ])),
);

fn display_default() -> Tag {
    let mut c = Compound::new();
    c.insert("type", "default");
    Tag::Compound(c)
}

fn damage_reductions_default() -> Tag {
    let mut c = Compound::new();
    c.insert("base", 0.0f32);
    c.insert("factor", 1.0f32);
    Tag::List(List(vec![Tag::Compound(c)]))
}

fn item_damage_default() -> Tag {
    let mut c = Compound::new();
    c.insert("threshold", 1.0f32);
    c.insert("base", 0.0f32);
    c.insert("factor", 1.0f32);
    Tag::Compound(c)
}

/// The shape of a component type (name without `minecraft:`); `None` for transient types.
fn schema(name: &str) -> Option<S> {
    Some(match name {
        "unbreakable" | "glider" | "waxed" => const { S::Unit },
        "max_stack_size" => const { S::StackSize },
        "max_damage" | "damage" | "repair_cost" | "map_id" | "ominous_bottle_amplifier" => {
            const { S::VarInt }
        }
        "villager_food" => const { S::Record(&[req("nutrition", S::VarInt)]) },
        "enchantable" => const { S::Record(&[req("value", S::VarInt)]) },
        "enchantment_glint_override" => const { S::Bool },
        "minimum_attack_charge" | "potion_duration_scale" => const { S::Float },
        "dyed_color" => const { S::Rgb },
        "custom_name" | "item_name" => const { S::Text },
        "item_model" | "tooltip_style" | "note_block_sound" => const { S::Id },
        "lore" => const { S::List(&S::Text) },
        "rarity" => const { S::Enum(&RARITY) },
        "enchantments" | "stored_enchantments" => {
            const { S::Map(&S::Reg(names::menu::ENCHANTMENT), &S::VarInt) }
        }
        "can_place_on" | "can_break" => const { ADVENTURE },
        "attribute_modifiers" => const { S::List(&ATTRIBUTE_MODIFIER) },
        "custom_model_data" => {
            const {
                S::Record(&[
                    def("floats", S::List(&S::Float), D::EmptyList),
                    def("flags", S::List(&S::Bool), D::EmptyList),
                    def("strings", S::List(&S::Str), D::EmptyList),
                    def("colors", S::List(&S::Rgb), D::EmptyList),
                ])
            }
        }
        "tooltip_display" => {
            const {
                S::Record(&[
                    def("split_lines", S::Bool, D::Bool(true)),
                    def("hide_tooltip", S::Bool, D::Bool(false)),
                    def(
                        "hidden_components",
                        S::List(&S::Reg(names::registry::DATA_COMPONENT_TYPE)),
                        D::EmptyList,
                    ),
                ])
            }
        }
        "use_effects" => {
            const {
                S::Record(&[
                    def("can_sprint", S::Bool, D::Bool(false)),
                    def("interact_vibrations", S::Bool, D::Bool(true)),
                    def("speed_multiplier", S::Float, D::Float(0.2)),
                ])
            }
        }
        "damage_type" => const { S::Reg(names::data_component_type::DAMAGE_TYPE) },
        "food" => {
            const {
                S::Record(&[
                    req("nutrition", S::VarInt),
                    req("saturation", S::Float),
                    def("can_always_eat", S::Bool, D::Bool(false)),
                ])
            }
        }
        "consumable" => {
            const {
                S::Record(&[
                    def("consume_seconds", S::Float, D::Float(1.6)),
                    def("animation", S::Enum(&ANIMATIONS), D::Str("eat")),
                    opt("sound", SOUND),
                    def("has_consume_particles", S::Bool, D::Bool(true)),
                    def("on_consume_effects", CONSUME_EFFECTS, D::EmptyList),
                ])
            }
        }
        "use_remainder" | "sulfur_cube_content" => const { S::Template },
        "use_cooldown" => {
            const { S::Record(&[req("seconds", S::Float), opt("cooldown_group", S::Id)]) }
        }
        "damage_resistant" => {
            const { S::Record(&[req("types", S::HolderSet(names::registry::DAMAGE_TYPE))]) }
        }
        "tool" => {
            const {
                S::Record(&[
                    req("rules", S::List(&TOOL_RULE)),
                    def("default_mining_speed", S::Float, D::Float(1.0)),
                    def("damage_per_block", S::VarInt, D::Int(1)),
                    def("can_destroy_blocks_in_creative", S::Bool, D::Bool(true)),
                ])
            }
        }
        "weapon" => {
            const {
                S::Record(&[
                    def("item_damage_per_attack", S::VarInt, D::Int(1)),
                    def("disable_blocking_for_seconds", S::Float, D::Float(0.0)),
                ])
            }
        }
        "attack_range" => {
            const {
                S::Record(&[
                    def("min_reach", S::Float, D::Float(0.0)),
                    def("max_reach", S::Float, D::Float(3.0)),
                    def("min_creative_reach", S::Float, D::Float(0.0)),
                    def("max_creative_reach", S::Float, D::Float(5.0)),
                    def("hitbox_margin", S::Float, D::Float(0.3)),
                    def("mob_factor", S::Float, D::Float(1.0)),
                ])
            }
        }
        _ => return schema_more(name),
    })
}

/// [`schema`] for the component types from `equippable` to `written_book_content`.
#[inline]
fn schema_more(name: &str) -> Option<S> {
    Some(match name {
        "equippable" => {
            const {
                S::Record(&[
                    req("slot", S::Enum(&SLOTS)),
                    opt("equip_sound", SOUND),
                    opt("asset_id", S::Id),
                    opt("camera_overlay", S::Id),
                    opt(
                        "allowed_entities",
                        S::HolderSet(names::registry::ENTITY_TYPE),
                    ),
                    def("dispensable", S::Bool, D::Bool(true)),
                    def("swappable", S::Bool, D::Bool(true)),
                    def("damage_on_hurt", S::Bool, D::Bool(true)),
                    def("equip_on_interact", S::Bool, D::Bool(false)),
                    def("can_be_sheared", S::Bool, D::Bool(false)),
                    opt("shearing_sound", SOUND),
                ])
            }
        }
        "repairable" => const { S::Record(&[req("items", S::HolderSet(names::registry::ITEM))]) },
        "death_protection" => {
            const { S::Record(&[def("death_effects", CONSUME_EFFECTS, D::EmptyList)]) }
        }
        "blocks_attacks" => {
            const {
                S::Record(&[
                    def("block_delay_seconds", S::Float, D::Float(0.0)),
                    def("disable_cooldown_scale", S::Float, D::Float(1.0)),
                    def(
                        "damage_reductions",
                        S::List(&DAMAGE_REDUCTION),
                        D::Fn(damage_reductions_default),
                    ),
                    def("item_damage", ITEM_DAMAGE, D::Fn(item_damage_default)),
                    opt("bypassed_by", S::HolderSet(names::registry::DAMAGE_TYPE)),
                    opt("block_sound", SOUND),
                    opt("disabled_sound", SOUND),
                ])
            }
        }
        "piercing_weapon" => {
            const {
                S::Record(&[
                    def("deals_knockback", S::Bool, D::Bool(true)),
                    def("dismounts", S::Bool, D::Bool(false)),
                    opt("sound", SOUND),
                    opt("hit_sound", SOUND),
                ])
            }
        }
        "kinetic_weapon" => {
            const {
                S::Record(&[
                    def("contact_cooldown_ticks", S::VarInt, D::Int(10)),
                    def("delay_ticks", S::VarInt, D::Int(0)),
                    opt("dismount_conditions", KINETIC_CONDITION),
                    opt("knockback_conditions", KINETIC_CONDITION),
                    opt("damage_conditions", KINETIC_CONDITION),
                    def("forward_movement", S::Float, D::Float(0.0)),
                    def("damage_multiplier", S::Float, D::Float(1.0)),
                    opt("sound", SOUND),
                    opt("hit_sound", SOUND),
                ])
            }
        }
        "attack_animation" | "interact_animation" => {
            const {
                S::Record(&[
                    def("type", S::Enum(&SWINGS), D::Str("whack")),
                    def("duration", S::VarInt, D::Int(6)),
                ])
            }
        }
        "block_transformer" => const { S::Reg(names::data_component_type::BLOCK_TRANSFORMER) },
        "dye"
        | "base_color"
        | "wolf/collar"
        | "tropical_fish/base_color"
        | "tropical_fish/pattern_color"
        | "cat/collar"
        | "sheep/color"
        | "shulker/color"
        | "cushion/color" => const { DYE },
        "charged_projectiles" | "bundle_contents" => const { S::List(&S::Template) },
        "potion_contents" => {
            const {
                S::OrBare(
                    "potion",
                    &[
                        opt("potion", S::Reg(names::item::POTION)),
                        opt("custom_color", S::Int),
                        def("custom_effects", S::List(&S::Effect), D::EmptyList),
                        opt("custom_name", S::Str),
                    ],
                )
            }
        }
        "suspicious_stew_effects" => {
            const {
                S::List(&S::Record(&[
                    req("id", S::Reg(names::registry::MOB_EFFECT)),
                    def("duration", S::VarInt, D::Int(160)),
                ]))
            }
        }
        "writable_book_content" => {
            const { S::Record(&[def("pages", S::List(&S::Filterable(&S::Str)), D::EmptyList)]) }
        }
        "written_book_content" => {
            const {
                S::Record(&[
                    req("title", S::Filterable(&S::Str)),
                    req("author", S::Str),
                    def("generation", S::VarInt, D::Int(0)),
                    def("pages", S::List(&S::Filterable(&S::Text)), D::EmptyList),
                    def("resolved", S::Bool, D::Bool(false)),
                ])
            }
        }
        "trim" => {
            const { S::Record(&[req("material", TRIM_MATERIAL), req("pattern", TRIM_PATTERN)]) }
        }
        "provides_trim_material" => const { TRIM_MATERIAL },
        _ => return schema_rest(name),
    })
}

/// [`schema`] for the component types from `entity_data` on.
#[inline]
fn schema_rest(name: &str) -> Option<S> {
    Some(match name {
        "entity_data" => const { S::Typed(names::entity_sub_predicate_type::ENTITY_TYPE) },
        "block_entity_data" => const { S::Typed(names::registry::BLOCK_ENTITY_TYPE) },
        "instrument" => {
            const {
                S::Holder(
                    names::registry::INSTRUMENT,
                    Some(&S::Record(&[
                        req("sound_event", SOUND),
                        req("use_duration", S::Float),
                        req("range", S::Float),
                        def("durability_damage", S::VarInt, D::Int(0)),
                        req("description", S::Text),
                    ])),
                )
            }
        }
        "jukebox_playable" => const { S::Holder(names::registry::JUKEBOX_SONG, None) },
        "provides_banner_patterns" => const { S::HolderSet(names::registry::BANNER_PATTERN) },
        "lodestone_tracker" => {
            const {
                S::Record(&[
                    opt("target", GLOBAL_POS),
                    def("tracked", S::Bool, D::Bool(true)),
                ])
            }
        }
        "firework_explosion" => const { FIREWORK_EXPLOSION },
        "fireworks" => {
            const {
                S::Record(&[
                    def("flight_duration", S::UByte, D::Byte(0)),
                    def("explosions", S::List(&FIREWORK_EXPLOSION), D::EmptyList),
                ])
            }
        }
        "profile" => const { S::Profile },
        "banner_patterns" => {
            const {
                S::List(&S::Record(&[
                    req("pattern", BANNER_PATTERN),
                    req("color", DYE),
                ]))
            }
        }
        "pot_decorations" => {
            const {
                S::Record(&[
                    opt("back", S::Template),
                    opt("left", S::Template),
                    opt("right", S::Template),
                    opt("front", S::Template),
                ])
            }
        }
        "container" => const { S::Container },
        "block_state" => const { S::Map(&S::Str, &S::Str) },
        "bees" => {
            const {
                S::List(&S::Record(&[
                    req(
                        "entity_data",
                        S::Typed(names::entity_sub_predicate_type::ENTITY_TYPE),
                    ),
                    req("ticks_in_hive", S::VarInt),
                    req("min_ticks_in_hive", S::VarInt),
                ]))
            }
        }
        "break_sound" => const { SOUND },
        "compostable" => const { S::Record(&[req("layers", RESOLVABLE_INT)]) },
        "cooking_fuel" => {
            const {
                S::Record(&[
                    req("burn_time", RESOLVABLE_INT),
                    req("speed_multiplier", RESOLVABLE_FLOAT),
                ])
            }
        }
        "brewing_fuel" => {
            const {
                S::Record(&[
                    req("uses", RESOLVABLE_INT),
                    req("speed_multiplier", RESOLVABLE_FLOAT),
                ])
            }
        }
        "mob_visibility" => {
            const {
                S::Record(&[
                    req(
                        "targeting_entity_types",
                        S::HolderSet(names::registry::ENTITY_TYPE),
                    ),
                    req("visibility", S::Float),
                ])
            }
        }
        "villager/variant" => const { S::Reg(names::registry::VILLAGER_TYPE) },
        "wolf/variant" => const { S::Reg(names::registry::WOLF_VARIANT) },
        "wolf/sound_variant" => const { S::Reg(names::registry::WOLF_SOUND_VARIANT) },
        "pig/variant" => const { S::Reg(names::registry::PIG_VARIANT) },
        "pig/sound_variant" => const { S::Reg(names::registry::PIG_SOUND_VARIANT) },
        "cow/variant" => const { S::Reg(names::registry::COW_VARIANT) },
        "cow/sound_variant" => const { S::Reg(names::registry::COW_SOUND_VARIANT) },
        "chicken/variant" => const { S::Reg(names::registry::CHICKEN_VARIANT) },
        "chicken/sound_variant" => const { S::Reg(names::registry::CHICKEN_SOUND_VARIANT) },
        "zombie_nautilus/variant" => const { S::Reg(names::registry::ZOMBIE_NAUTILUS_VARIANT) },
        "frog/variant" => const { S::Reg(names::registry::FROG_VARIANT) },
        "cat/variant" => const { S::Reg(names::registry::CAT_VARIANT) },
        "cat/sound_variant" => const { S::Reg(names::registry::CAT_SOUND_VARIANT) },
        "provides_pottery_pattern" => const { S::Reg(names::registry::DECORATED_POT_PATTERN) },
        "painting/variant" => const { S::Holder(names::registry::PAINTING_VARIANT, None) },
        "fox/variant" => const { S::Enum(&FOX) },
        "salmon/size" => const { S::Enum(&SALMON) },
        "parrot/variant" => const { S::Enum(&PARROT) },
        "tropical_fish/pattern" => const { S::Sparse(&TROPICAL_FISH) },
        "mooshroom/variant" => const { S::Enum(&MOOSHROOM) },
        "rabbit/variant" => const { S::Sparse(&RABBIT) },
        "horse/variant" => const { S::Enum(&HORSE) },
        "llama/variant" => const { S::Enum(&LLAMA) },
        "axolotl/variant" => const { S::Enum(&AXOLOTL) },
        "sign_text_front" | "sign_text_back" => const { SIGN_TEXT },
        // No stream codec: the persistent tag itself goes on the wire.
        "custom_data" | "bucket_entity_data" => const { S::CustomData },
        "intangible_projectile" | "lock" => const { S::Compound },
        "map_decorations" | "debug_stick_state" | "recipes" | "container_loot"
        | "dispense_behavior" => const { S::Tag },
        _ => return None,
    })
}

// ---- helpers --------------------------------------------------------------------------------

fn string(tag: &Tag) -> Result<&str> {
    tag.as_str().ok_or(Error::Invalid("expected string"))
}

fn int(tag: &Tag) -> Result<i32> {
    tag.as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .ok_or(Error::Invalid("expected int"))
}

/// `ExtraCodecs.RGB_COLOR_CODEC`: an int, or `[r, g, b]` channels from 0 to 1 made an opaque
/// colour (`ARGB.colorFromFloat(1, r, g, b)`).
#[allow(
    clippy::as_conversions,
    reason = "Java's `ARGB.colorFromFloat`: float to int like Java's cast"
)]
fn rgb(tag: &Tag) -> Result<i32> {
    if let Ok(v) = int(tag) {
        return Ok(v);
    }
    let channels = elements(tag)?;
    let [r, g, b] = &*channels else {
        return Err(Error::Invalid("expected int or 3 floats"));
    };
    // `ARGB.as8BitChannel`: `Mth.floor(v * 255)`, then the low 8 bits.
    let channel = |t: &Tag| float(t).map(|v| (v * 255.0).floor() as i32 as u8);
    Ok(i32::from_be_bytes([
        0xFF,
        channel(r)?,
        channel(g)?,
        channel(b)?,
    ]))
}

fn long(tag: &Tag) -> Result<i64> {
    tag.as_i64().ok_or(Error::Invalid("expected long"))
}

/// A numeric tag as a double (`Number.doubleValue()`).
#[allow(clippy::as_conversions, reason = "Java's `Number.doubleValue()`")]
fn double(tag: &Tag) -> Result<f64> {
    // Widening integers to f64 is exact up to 2^53 and rounds like Java's conversion beyond.
    match *tag {
        Tag::Float(v) => Ok(f64::from(v)),
        Tag::Double(v) => Ok(v),
        Tag::Byte(v) => Ok(f64::from(v)),
        Tag::Short(v) => Ok(f64::from(v)),
        Tag::Int(v) => Ok(f64::from(v)),
        Tag::Long(v) => Ok(jcast::l2d(v)),
        _ => Err(Error::Invalid("expected number")),
    }
}

/// A numeric tag as a float (`Number.floatValue()`).
#[allow(clippy::as_conversions, reason = "Java's `Number.floatValue()`")]
fn float(tag: &Tag) -> Result<f32> {
    match *tag {
        Tag::Float(v) => Ok(v),
        // Narrowing rounds to nearest like Java's (float) cast.
        _ => double(tag).map(jcast::d2f),
    }
}

fn compound(tag: &Tag) -> Result<&Compound> {
    tag.as_compound().ok_or(Error::Invalid("expected compound"))
}

/// The elements of a list-like tag (`NbtOps.getStream`).
fn elements(tag: &Tag) -> Result<Cow<'_, [Tag]>> {
    Ok(match tag {
        Tag::List(l) => Cow::Borrowed(l.0.as_slice()),
        Tag::ByteArray(a) => a.iter().map(|v| Tag::Byte(*v)).collect(),
        Tag::IntArray(a) => a.iter().map(|v| Tag::Int(*v)).collect(),
        Tag::LongArray(a) => a.iter().map(|v| Tag::Long(*v)).collect(),
        _ => return Err(Error::Invalid("expected list")),
    })
}

/// A list as `NbtOps` encodes a codec's list (`mergeToList` on an empty prefix: a list tag;
/// only the int stream codecs, [`S::Uuid`] and [`S::BlockPos`], make arrays).
fn make_list(items: Vec<Tag>) -> Tag {
    Tag::List(List(items))
}

/// Equality as `Objects.equals` on the decoded values: floats by their bits.
fn same(a: &Tag, b: &Tag) -> bool {
    match (a, b) {
        (Tag::Float(x), Tag::Float(y)) => x.to_bits() == y.to_bits(),
        (Tag::Double(x), Tag::Double(y)) => x.to_bits() == y.to_bits(),
        (Tag::List(x), Tag::List(y)) => {
            x.0.len() == y.0.len() && x.0.iter().zip(&y.0).all(|(a, b)| same(a, b))
        }
        (Tag::Compound(x), Tag::Compound(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

fn write_bool(out: &mut Vec<u8>, v: bool) {
    out.push(u8::from(v));
}

fn write_tag(tag: &Tag, out: &mut Vec<u8>) -> Result<()> {
    hybrid_nbt::write::write_network(tag, out).map_err(Error::from)
}

fn read_tag(r: &mut Reader<'_>) -> Result<Tag> {
    let mut input = r.rest();
    let before = input.len();
    let mut budget = Budget::input(before);
    let tag = hybrid_nbt::read::read_network(&mut input, &mut budget)?;
    r.skip(before.saturating_sub(input.len()))?;
    tag.ok_or(Error::Invalid("expected non-empty tag"))
}

fn list_len(r: &mut Reader<'_>) -> Result<usize> {
    r.len_prefix("list", MAX_ELEMENTS, 1)
}

// ---- conversion -----------------------------------------------------------------------------

struct Conv<'n> {
    names: &'n dyn RegistryNames,
    at: At<'n>,
    /// Whether a stack size out of range is an error; stored data gets the nearest one, so
    /// the item (and the container it is in) is not lost.
    strict: bool,
    /// The codec message of the first unknown entry of a static registry
    /// (`Registry.byNameCodec`), for [`from_nbt_message`].
    unknown: std::cell::RefCell<Option<String>>,
}

impl<'n> Conv<'n> {
    fn new(names: &'n dyn RegistryNames, at: At<'n>) -> Self {
        Self {
            names,
            at,
            strict: at.check_only,
            unknown: std::cell::RefCell::new(None),
        }
    }

    /// The wire form of a value from its persistent form, checked like a value from a client.
    /// Its texts are decoded once, by the conversion.
    fn checked(&mut self, type_id: u16, tag: &Tag) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.value_to_wire(type_id, tag, &mut out)?;
        crate::components::validate_converted(type_id, &out, self.names, self.at)?;
        Ok(out)
    }

    /// Runs `f` one level of component values deeper.
    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let outer = self.at;
        self.at = outer.deeper()?;
        let result = f(self);
        self.at = outer;
        result
    }

    fn entry_name(&self, registry: &str, id: usize) -> Result<String> {
        let name = match Registry::by_name(registry) {
            Some(r) => u16::try_from(id)
                .ok()
                .and_then(|id| r.name(id))
                .map(Into::into),
            None => self.names.entry_name(registry, id),
        };
        name.map(Cow::into_owned)
            .ok_or(Error::Invalid("unknown registry entry id"))
    }

    fn entry_id(&self, registry: &str, name: &str) -> Result<usize> {
        let name = qualify(name);
        let id = match Registry::by_name(registry) {
            Some(r) => {
                let id = r.id(&name).map(usize::from);
                if id.is_none() {
                    self.unknown.borrow_mut().get_or_insert_with(|| {
                        format!("Unknown registry key in ResourceKey[minecraft:root / {registry}]: {name}")
                    });
                }
                id
            }
            None => self.names.entry_id(registry, &name),
        };
        id.ok_or(Error::Invalid("unknown registry entry name"))
    }

    fn write_entry_id(&self, registry: &str, name: &str, out: &mut Vec<u8>) -> Result<()> {
        let id = self.entry_id(registry, name)?;
        write_varint(
            out,
            i32::try_from(id).map_err(|_| Error::Invalid("registry id"))?,
        );
        Ok(())
    }

    fn read_entry_id(r: &mut Reader<'_>) -> Result<usize> {
        usize::try_from(r.varint()?).map_err(|_| Error::Invalid("registry id"))
    }

    // ---- wire → NBT ---------------------------------------------------------------------
}

/// A game profile property.
const PROPERTY: S = S::Record(&[
    req("name", S::Str),
    req("value", S::Str),
    opt("signature", S::Str),
]);

/// `PlayerSkin.Patch`.
const SKIN_PATCH: &[F] = &[
    opt("texture", S::Id),
    opt("cape", S::Id),
    opt("elytra", S::Id),
    // `PlayerModelType`: a boolean (slim) on the wire.
    opt("model", S::Enum(&["wide", "slim"])),
];

/// A data component type id on the wire.
fn component_type(r: &mut Reader<'_>) -> Result<u16> {
    u16::try_from(r.varint()?)
        .ok()
        .filter(|&t| usize::from(t) < crate::components::TYPE_COUNT)
        .ok_or(Error::Invalid("component type"))
}

mod uuid;

#[cfg(test)]
mod tests;
