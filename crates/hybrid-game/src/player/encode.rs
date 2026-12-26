//! Encoding of the entity tracker's updates into play packets: each update is encoded once and
//! the same packets go to all its viewers ([`TrackerOutput::fan_out`]).
//!
//! [`TrackerOutput::fan_out`]: hybrid_world::tracking::TrackerOutput::fan_out

use hybrid_data::names;
use std::sync::Arc;

use hybrid_base::Vec3;
use hybrid_base::math::pack_degrees;
use hybrid_data::entity::ids;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::codec::write_varint;
use hybrid_protocol::packets::play::clientbound::{
    AddEntity, BundleDelimiter, EntityPositionSync, MinecartStep, MoveEntityPos, MoveEntityPosRot,
    MoveEntityRot, MoveMinecartAlongTrack, PositionPath, ProjectilePower, RemoveEntities,
    RotateHead, SetEntityData, SetEntityMotion, SetEquipment, VecDelta,
};
use hybrid_protocol::types::{self, LpVec3, RawBytes, Uuid, VarIntList};
use hybrid_world::entity::{EntityId, EntityRef, Pose};
use hybrid_world::tracking::{EntityUpdate, Message};

use super::MainHand;
use crate::entity_data::item;
pub(crate) use crate::entity_data::serializer;
pub use crate::entity_data::{DataWriter, EQUIPMENT_SLOTS};
use crate::item::ItemStack;
use crate::state::Entities;
use hybrid_protocol::codec::Encode;

/// The packets of one update, shared by all its viewers.
pub type Encoded = Vec<Arc<SharedPacket>>;

/// Entity data ids (`EntityDataAccessor` ids of 26.3).
mod data_id {
    pub const SHARED_FLAGS: u8 = 0;
    pub const CUSTOM_NAME: u8 = 2;
    pub const AIR_SUPPLY: u8 = 1;
    pub const POSE: u8 = 6;
    pub const TICKS_FROZEN: u8 = 7;
    pub const ITEM_ENTITY_ITEM: u8 = 8;
    pub const HEALTH: u8 = 9;
    pub const EFFECT_PARTICLES: u8 = 10;
    pub const EFFECT_AMBIENCE: u8 = 11;
    pub const PLAYER_MAIN_HAND: u8 = 15;
    pub const TNT_FUSE: u8 = 8;
    pub const TNT_BLOCK_STATE: u8 = 9;
    pub const PLAYER_MODE_CUSTOMISATION: u8 = 16;
    pub const PLAYER_ABSORPTION: u8 = 17;
    pub const PLAYER_SCORE: u8 = 18;
    pub const PLAYER_SHOULDER_LEFT: u8 = 19;
    pub const PLAYER_SHOULDER_RIGHT: u8 = 20;
    pub const LIVING_FLAGS: u8 = 8;
    pub const MOB_FLAGS: u8 = 15;
    pub const KIND_16: u8 = 16;
    pub const KIND_17: u8 = 17;
    pub const KIND_18: u8 = 18;
    pub const KIND_19: u8 = 19;
    pub const KIND_20: u8 = 20;
    pub const ORB_VALUE: u8 = 8;
    pub const ARROW_FLAGS: u8 = 8;
    pub const ARROW_PIERCE_LEVEL: u8 = 9;
    pub const ARROW_IN_GROUND: u8 = 10;
}

fn wire_vec(v: Vec3) -> types::Vec3 {
    types::Vec3 {
        x: v.x,
        y: v.y,
        z: v.z,
    }
}

/// `Pose.id()`.
pub fn pose_id(pose: Pose) -> i32 {
    #[allow(
        clippy::as_conversions,
        reason = "`Pose` is `repr(u8)` in protocol order"
    )]
    let id = pose as u8;
    i32::from(id)
}

/// The synched data of a minecart (`VehicleEntity`, `AbstractMinecart` and the kinds).
fn minecart_data(out: &mut Vec<u8>, m: &crate::minecart::MinecartData, all: bool) {
    use crate::minecart::MinecartKind;
    if all || m.hurt_time != 0 {
        item(out, 8, serializer::INT, |o| write_varint(o, m.hurt_time));
    }
    if all || m.hurt_dir != 1 {
        item(out, 9, serializer::INT, |o| write_varint(o, m.hurt_dir));
    }
    if all || m.damage != 0.0 {
        item(out, 10, serializer::FLOAT, |o| {
            o.extend_from_slice(&m.damage.to_be_bytes());
        });
    }
    if all || m.display_state.is_some() {
        item(out, 11, serializer::OPTIONAL_BLOCK_STATE, |o| {
            write_varint(o, m.display_state.map_or(0, |s| i32::from(s.0)));
        });
    }
    if all || m.display_offset != m.kind.default_display_offset() {
        item(out, 12, serializer::INT, |o| {
            write_varint(o, m.display_offset);
        });
    }
    match m.kind {
        MinecartKind::Furnace => {
            if all || m.has_fuel {
                item(out, 13, serializer::BOOLEAN, |o| {
                    o.push(u8::from(m.has_fuel));
                });
            }
        }
        MinecartKind::CommandBlock => {
            let command = &m.command.command;
            if all || !command.is_empty() {
                item(out, 13, serializer::STRING, |o| {
                    write_varint(o, i32::try_from(command.len()).unwrap_or(0));
                    o.extend_from_slice(command.as_bytes());
                });
            }
            let output = m
                .command
                .last_output
                .as_ref()
                .and_then(|c| crate::mob::nbt::tag_component(&c.to_nbt()));
            if all || output.is_some() {
                item(out, 14, serializer::COMPONENT, |o| {
                    if let Some(c) = &output {
                        o.extend_from_slice(c);
                    } else {
                        // `CommonComponents.EMPTY`: an empty literal.
                        let empty = hybrid_nbt::Tag::String(String::new());
                        let _ = hybrid_nbt::write::write_network(&empty, o);
                    }
                });
            }
        }
        _ => {}
    }
}

/// The synched data of an entity: all values (`all`) or only those that differ from their
/// defaults (`getNonDefaultValues`, for pairing). Ends with the `0xFF` terminator; `None` when
/// nothing is to be sent.
pub(crate) fn entity_data(
    entity: &EntityRef<'_>,
    entities: &Entities,
    all: bool,
) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(16);
    entity_items(&mut out, entity, entities, all);
    if out.is_empty() {
        return None;
    }
    out.push(0xFF);
    Some(out)
}

/// The items of [`entity_data`] without the terminator.
pub(super) fn entity_items(
    out: &mut Vec<u8>,
    entity: &EntityRef<'_>,
    entities: &Entities,
    all: bool,
) {
    // `setSharedFlagOnFire`: clients also see the fire of `HasVisualFire`.
    let visual_fire = entity
        .flags()
        .contains(hybrid_world::entity::EntityFlags::VISUAL_FIRE);
    let flags = entity.flags().shared_byte() | u8::from(visual_fire);
    if all || flags != 0 {
        item(out, data_id::SHARED_FLAGS, serializer::BYTE, |o| {
            o.push(flags);
        });
    }
    let player = if entity.kind() == ids::PLAYER {
        entities.player(entity.id())
    } else {
        None
    };
    if let Some(player) = player {
        let air = player.survival.air;
        if all || air != crate::survival::player::MAX_AIR {
            item(out, data_id::AIR_SUPPLY, serializer::INT, |o| {
                write_varint(o, air);
            });
        }
    }
    let name = custom_name(entities, entity);
    if all || name.is_some() {
        item(
            out,
            data_id::CUSTOM_NAME,
            serializer::OPTIONAL_COMPONENT,
            |o| {
                o.push(u8::from(name.is_some()));
                if let Some(n) = name {
                    o.extend_from_slice(n);
                }
            },
        );
    }
    let name_visible = crate::decoration::name_visible(entities, entity.id())
        || entity
            .flags()
            .contains(hybrid_world::entity::EntityFlags::NAME_VISIBLE);
    if all || name_visible {
        item(out, 3, serializer::BOOLEAN, |o| {
            o.push(u8::from(name_visible));
        });
    }
    let silent = entities
        .decor(entity.id())
        .map(|d| d.silent)
        .or_else(|| entities.mob(entity.id()).map(|m| m.silent))
        .or_else(|| entities.player(entity.id()).map(|p| p.survival.silent))
        .unwrap_or(false);
    if all || silent {
        item(out, 4, serializer::BOOLEAN, |o| {
            o.push(u8::from(silent));
        });
    }
    let no_gravity = entity
        .flags()
        .contains(hybrid_world::entity::EntityFlags::NO_GRAVITY);
    if all || no_gravity {
        item(out, 5, serializer::BOOLEAN, |o| {
            o.push(u8::from(no_gravity));
        });
    }
    let pose = entity.pose();
    if all || pose != Pose::Standing {
        item(out, data_id::POSE, serializer::POSE, |o| {
            write_varint(o, pose_id(pose));
        });
    }
    let frozen = match player {
        Some(p) => p.survival.ticks_frozen,
        None => entities.mob(entity.id()).map_or(0, |m| m.ticks_frozen),
    };
    if all || frozen != 0 {
        item(out, data_id::TICKS_FROZEN, serializer::INT, |o| {
            write_varint(o, frozen);
        });
    }
    if let Some(player) = player {
        player_entity_data(out, player, entity, entities, all);
    }
    if let Some(mob) = entities.mob(entity.id()) {
        mob_entity_data(out, mob, entity, entities, all);
    }
    if let Some(special) = entities.special(entity.id()) {
        crate::mob::boss::special::entity_data(out, special, all);
    }
    if let Some(d) = entities.decor(entity.id()) {
        crate::decoration::entity_data(&mut DataWriter::new(out, all), d);
    }
    if let Some(b) = entities.boat(entity.id()) {
        boat_data(out, b, all);
    }
    if let Some(m) = entities.minecart(entity.id()) {
        minecart_data(out, m, all);
    }
    if let Some(orb) = entities.experience_orb(entity.id())
        && (all || orb.value != 0)
    {
        item(out, data_id::ORB_VALUE, serializer::INT, |o| {
            write_varint(o, orb.value);
        });
    }
    if let Some(d) = entities.missile(entity.id()) {
        crate::mob::fam::missile_encode(&mut DataWriter::new(out, all), d);
    }
    if let Some(arrow) = entities.arrow(entity.id()) {
        arrow_data(out, arrow, entity, all);
    }
    if let Some(cloud) = entities.cloud(entity.id()) {
        cloud_data(out, cloud, all);
    }
    if entity.kind() == ids::TNT
        && let Some(tnt) = entities.primed_tnt(entity.id())
    {
        tnt_data(out, tnt, all);
    }
    if entity.kind() == ids::ITEM
        && let Some(data) = entities.item(entity.id())
        && (all || !data.stack.is_empty())
    {
        item(
            out,
            data_id::ITEM_ENTITY_ITEM,
            serializer::ITEM_STACK,
            |o| {
                entities.item_obfuscation.apply(&data.stack).encode(o);
            },
        );
    }
}

/// The custom name of an entity for [`entity_data`].
#[inline]
fn custom_name<'a>(entities: &'a Entities, entity: &EntityRef<'_>) -> Option<&'a [u8]> {
    entities
        .mob(entity.id())
        .and_then(|m| m.custom_name.as_deref())
        .or_else(|| {
            entities
                .boat(entity.id())
                .and_then(|b| b.custom_name.as_deref())
        })
        .or_else(|| {
            entities
                .minecart(entity.id())
                .and_then(|m| m.custom_name.as_deref())
        })
        .or_else(|| crate::decoration::custom_name(entities, entity.id()))
        .or_else(|| {
            entities
                .cloud(entity.id())
                .and_then(|c| c.custom_name.as_deref())
        })
        .or_else(|| {
            entities
                .item(entity.id())
                .and_then(|i| i.custom_name.as_deref())
        })
}

/// The mob items of [`entity_data`].
#[inline]
fn mob_entity_data(
    out: &mut Vec<u8>,
    mob: &crate::state::MobData,
    entity: &EntityRef<'_>,
    entities: &Entities,
    all: bool,
) {
    let arrows = entities
        .kinds_of(entity.id())
        .and_then(|p| p.stuck_arrows.get(&entity.id()))
        .copied()
        .unwrap_or_default();
    let as_player = entities.npc_player(entity.id()).is_some();
    let riptide = entities.plugin_riptide(entity.id());
    mob_data(out, mob, arrows, all, (as_player, riptide));
}

/// The player items of [`entity_data`].
#[inline]
fn player_entity_data(
    out: &mut Vec<u8>,
    player: &super::PlayerData,
    entity: &EntityRef<'_>,
    entities: &Entities,
    all: bool,
) {
    let living = crate::player::using::living_flags(player.survival.using_item)
        | if entities.plugin_riptide(entity.id()) {
            4
        } else {
            0
        };
    if all || living != 0 {
        item(out, data_id::LIVING_FLAGS, serializer::BYTE, |o| {
            o.push(living);
        });
    }
    // `LivingEntity` defines the health as 1.0 and sets it to the maximum afterwards.
    let health = player.survival.health;
    if all || health != 1.0 {
        item(out, data_id::HEALTH, serializer::FLOAT, |o| {
            o.extend_from_slice(&health.to_be_bytes());
        });
    }
    effect_data(out, &player.survival.effects, all);
    arrow_count(out, player.survival.arrows, all);
    DataWriter::new(out, all).optional_block_pos(14, player.survival.sleeping_pos);
    let hand = player.client.main_hand;
    if all || hand != MainHand::Right {
        item(
            out,
            data_id::PLAYER_MAIN_HAND,
            serializer::HUMANOID_ARM,
            |o| {
                write_varint(o, i32::from(hand == MainHand::Right));
            },
        );
    }
    let parts = player.client.model_customisation;
    if all || parts != 0 {
        item(
            out,
            data_id::PLAYER_MODE_CUSTOMISATION,
            serializer::BYTE,
            |o| o.push(parts),
        );
    }
    let absorption = player.survival.absorption;
    if all || absorption != 0.0 {
        item(out, data_id::PLAYER_ABSORPTION, serializer::FLOAT, |o| {
            o.extend_from_slice(&absorption.to_be_bytes());
        });
    }
    let score = player.survival.score;
    if all || score != 0 {
        item(out, data_id::PLAYER_SCORE, serializer::INT, |o| {
            write_varint(o, score);
        });
    }
    let shoulders = &player.survival.shoulders;
    for (id, variant) in [
        (data_id::PLAYER_SHOULDER_LEFT, shoulders.parrot_left()),
        (data_id::PLAYER_SHOULDER_RIGHT, shoulders.parrot_right()),
    ] {
        if all || variant.is_some() {
            item(out, id, serializer::OPTIONAL_UNSIGNED_INT, |o| {
                write_varint(o, variant.map_or(0, |v| v.saturating_add(1)));
            });
        }
    }
}

/// The boat items of [`entity_data`].
#[inline]
fn boat_data(out: &mut Vec<u8>, b: &crate::vehicle::BoatData, all: bool) {
    if all || b.hurt_time != 0 {
        item(out, 8, serializer::INT, |o| {
            write_varint(o, b.hurt_time);
        });
    }
    if all || b.hurt_dir != 1 {
        item(out, 9, serializer::INT, |o| {
            write_varint(o, b.hurt_dir);
        });
    }
    if all || b.damage != 0.0 {
        item(out, 10, serializer::FLOAT, |o| {
            o.extend_from_slice(&b.damage.to_be_bytes());
        });
    }
    if all || b.paddles.0 {
        item(out, 11, serializer::BOOLEAN, |o| {
            o.push(u8::from(b.paddles.0));
        });
    }
    if all || b.paddles.1 {
        item(out, 12, serializer::BOOLEAN, |o| {
            o.push(u8::from(b.paddles.1));
        });
    }
    if all || b.bubble_time != 0 {
        item(out, 13, serializer::INT, |o| {
            write_varint(o, b.bubble_time);
        });
    }
}

/// The arrow items of [`entity_data`].
#[inline]
fn arrow_data(
    out: &mut Vec<u8>,
    arrow: &crate::mob::projectile::ArrowData,
    entity: &EntityRef<'_>,
    all: bool,
) {
    if all || arrow.crit {
        item(out, data_id::ARROW_FLAGS, serializer::BYTE, |o| {
            o.push(u8::from(arrow.crit));
        });
    }
    if all || arrow.pierce_level != 0 {
        item(out, data_id::ARROW_PIERCE_LEVEL, serializer::BYTE, |o| {
            o.push(arrow.pierce_level);
        });
    }
    if all || arrow.in_ground {
        item(out, data_id::ARROW_IN_GROUND, serializer::BOOLEAN, |o| {
            o.push(u8::from(arrow.in_ground));
        });
    }
    // `Arrow.ID_EFFECT_COLOR` (11); after 600 ticks in the ground it goes back to -1.
    if entity.kind() == ids::ARROW {
        let color = arrow.color();
        if all || color != -1 || arrow.in_ground_time >= 600 {
            item(out, 11, serializer::INT, |o| write_varint(o, color));
        }
    }
}

/// The area effect cloud items of [`entity_data`].
#[inline]
fn cloud_data(out: &mut Vec<u8>, cloud: &crate::effect::cloud::CloudData, all: bool) {
    if all || cloud.radius != 3.0 {
        item(out, 8, serializer::FLOAT, |o| {
            o.extend_from_slice(&cloud.radius.to_be_bytes());
        });
    }
    if all || cloud.waiting {
        item(out, 9, serializer::BOOLEAN, |o| {
            o.push(u8::from(cloud.waiting));
        });
    }
    let particle_id = |name: &str| {
        hybrid_data::registry::PARTICLE_TYPE
            .id(name)
            .map_or(0, i32::from)
    };
    // `PowerParticleOption` of `dragon_breath`, else `ColorParticleOption` of
    // `entity_effect`; the default is white.
    let color = cloud.particle_color();
    if cloud.dragon_breath {
        item(out, 10, serializer::PARTICLE, |o| {
            write_varint(o, particle_id(names::particle_type::DRAGON_BREATH));
            o.extend_from_slice(&1.0_f32.to_be_bytes());
        });
    } else if all || color != -1 {
        item(out, 10, serializer::PARTICLE, |o| {
            write_varint(o, particle_id(names::particle_type::ENTITY_EFFECT));
            o.extend_from_slice(&color.to_be_bytes());
        });
    }
}

/// The primed TNT items of [`entity_data`].
#[inline]
fn tnt_data(out: &mut Vec<u8>, tnt: &crate::state::entities::PrimedTntData, all: bool) {
    if all || tnt.fuse != 80 {
        item(out, data_id::TNT_FUSE, serializer::INT, |o| {
            write_varint(o, tnt.fuse);
        });
    }
    let default = hybrid_data::block::ids::TNT.default_state();
    if all || tnt.state != default {
        item(
            out,
            data_id::TNT_BLOCK_STATE,
            serializer::BLOCK_STATE,
            |o| {
                write_varint(o, i32::from(tnt.state.0));
            },
        );
    }
}

/// Every synched data item of an entity, as a `set_entity_data` of all values sends them
/// (ending with the `0xFF` terminator); `None` for an unknown entity.
pub fn all_entity_data(entities: &Entities, id: hybrid_world::entity::EntityId) -> Option<Vec<u8>> {
    entity_data(&entities.store.get(id)?, entities, true)
}

/// `DATA_ARROW_COUNT_ID` and `DATA_STINGER_COUNT_ID` of a living entity.
fn arrow_count(out: &mut Vec<u8>, stuck: crate::mob::projectile::StuckArrows, all: bool) {
    if all || stuck.count != 0 {
        item(out, 12, serializer::INT, |o| {
            write_varint(o, stuck.count);
        });
    }
    if all || stuck.stingers != 0 {
        item(out, 13, serializer::INT, |o| {
            write_varint(o, stuck.stingers);
        });
    }
}

/// `DATA_EFFECT_PARTICLES` and `DATA_EFFECT_AMBIENCE_ID` of a living entity.
fn effect_data(out: &mut Vec<u8>, fx: &crate::effect::ActiveEffects, all: bool) {
    let any_visible = fx.iter().any(|e| e.visible);
    if all || any_visible {
        item(out, data_id::EFFECT_PARTICLES, serializer::PARTICLES, |o| {
            fx.encode_particles(o);
        });
    }
    // `areAllEffectsAmbient` of no effects is true, but the data starts false and is only set
    // while effects are active.
    let ambient = !fx.is_empty() && fx.all_ambient();
    if all || ambient {
        item(out, data_id::EFFECT_AMBIENCE, serializer::BOOLEAN, |o| {
            o.push(u8::from(ambient));
        });
    }
}

/// The synched data of a mob after the entity's own: health, mob flags and the kind's values.
fn mob_data(
    out: &mut Vec<u8>,
    mob: &crate::state::MobData,
    arrows: crate::mob::projectile::StuckArrows,
    all: bool,
    (as_player, riptide): (bool, bool),
) {
    use crate::mob::Kind;
    let living = crate::mob::kinds::living_flags(mob) | if riptide { 4 } else { 0 };
    if all || living != 0 {
        item(out, data_id::LIVING_FLAGS, serializer::BYTE, |o| {
            o.push(living);
        });
    }
    if all || mob.health != 1.0 {
        item(out, data_id::HEALTH, serializer::FLOAT, |o| {
            o.extend_from_slice(&mob.health.to_be_bytes());
        });
    }
    effect_data(out, &mob.effects, all);
    arrow_count(out, arrows, all);
    let flags =
        u8::from(mob.no_ai) | (u8::from(mob.left_handed) << 1) | (u8::from(mob.aggressive) << 2);
    // Armor stands and mannequins are no `Mob`: their own data starts at 15.
    if (all || flags != 0) && mob.kind.family() != crate::mob::Family::Decor {
        item(out, data_id::MOB_FLAGS, serializer::BYTE, |o| o.push(flags));
    }
    let boolean = |out: &mut Vec<u8>, id: u8, v: bool| {
        if all || v {
            item(out, id, serializer::BOOLEAN, |o| o.push(u8::from(v)));
        }
    };
    let variant = |out: &mut Vec<u8>, id: u8, serializer: i32, v: i32| {
        // The default variant is `temperate` (id 1 of `cold`, `temperate`, `warm`).
        if all || v != 1 {
            item(out, id, serializer, |o| write_varint(o, v));
        }
    };
    // `DATA_SOUND_VARIANT_ID` of pigs, cows and chickens; the default is `classic`.
    let sound = |out: &mut Vec<u8>, id: u8, serializer: i32| {
        let v = mob.sound_variant;
        if all || v != crate::mob::kinds::classic_sound_variant(mob.kind) {
            item(out, id, serializer, |o| write_varint(o, i32::from(v)));
        }
    };
    if mob.kind.family() != crate::mob::Family::Classic {
        crate::mob::fam::encode_data(
            &mut DataWriter {
                out,
                all,
                as_player,
            },
            mob,
        );
        return;
    }
    match mob.kind {
        Kind::Zombie => {
            boolean(out, data_id::KIND_16, mob.baby);
            let z = crate::mob::fam::undead::zombies::zs(mob);
            boolean(
                out,
                data_id::KIND_18,
                z.is_some_and(|z| z.drowning.converting),
            );
            boolean(
                out,
                data_id::KIND_19,
                z.is_some_and(|z| z.freezing.converting),
            );
        }
        Kind::Creeper => {
            let c = crate::mob::fam::classic::creeper(mob);
            if all || c.swell_dir != -1 {
                item(out, data_id::KIND_16, serializer::INT, |o| {
                    write_varint(o, c.swell_dir);
                });
            }
            boolean(out, data_id::KIND_17, c.powered);
            boolean(out, data_id::KIND_18, c.ignited);
        }
        Kind::Spider => {
            let f = u8::from(mob.climbing);
            if all || f != 0 {
                item(out, data_id::KIND_16, serializer::BYTE, |o| o.push(f));
            }
        }
        Kind::Enderman => {
            let e = crate::mob::fam::classic::enderman(mob);
            if all || e.carried.is_some() {
                item(
                    out,
                    data_id::KIND_16,
                    serializer::OPTIONAL_BLOCK_STATE,
                    |o| {
                        write_varint(o, e.carried.map_or(0, |s| i32::from(s.0)));
                    },
                );
            }
            boolean(out, data_id::KIND_17, e.creepy);
            boolean(out, data_id::KIND_18, e.stared_at);
        }
        Kind::Skeleton => boolean(
            out,
            data_id::KIND_16,
            crate::mob::fam::undead::skeletons::is_converting(mob),
        ),
        Kind::Cow | Kind::Pig | Kind::Sheep | Kind::Chicken => {
            boolean(out, data_id::KIND_16, mob.baby);
            match mob.kind {
                Kind::Sheep => {
                    let color = crate::mob::fam::classic::sheep(mob).color;
                    let wool = (color & 0x0F) | if *mob.sheared { 0x10 } else { 0 };
                    if all || wool != 0 {
                        item(out, data_id::KIND_18, serializer::BYTE, |o| o.push(wool));
                    }
                }
                Kind::Pig => {
                    if all || mob.boost_total != 0 {
                        item(out, data_id::KIND_18, serializer::INT, |o| {
                            write_varint(o, mob.boost_total);
                        });
                    }
                    variant(out, data_id::KIND_19, serializer::PIG_VARIANT, mob.variant);
                    sound(out, data_id::KIND_20, serializer::PIG_SOUND_VARIANT);
                }
                Kind::Cow => {
                    variant(out, data_id::KIND_18, serializer::COW_VARIANT, mob.variant);
                    sound(out, data_id::KIND_19, serializer::COW_SOUND_VARIANT);
                }
                _ => {
                    variant(
                        out,
                        data_id::KIND_18,
                        serializer::CHICKEN_VARIANT,
                        mob.variant,
                    );
                    sound(out, data_id::KIND_19, serializer::CHICKEN_SOUND_VARIANT);
                }
            }
        }
        _ => {}
    }
}

/// `set_equipment` with every non-empty equipment slot of a player (pairing data).
fn equipment(entity: &EntityRef<'_>, entities: &Entities) -> Option<SetEquipment> {
    if let Some(mob) = entities.mob(entity.id()) {
        let slots = crate::mob::equipment::visible(mob);
        return (!slots.is_empty()).then(|| SetEquipment {
            entity_id: entity.network_id().0,
            slots,
        });
    }
    let player = entities.player(entity.id())?;
    let hide = entities.item_obfuscation;
    let slots: Vec<(u8, ItemStack)> = EQUIPMENT_SLOTS
        .iter()
        .map(|&slot| {
            let stack = hide.apply(player.inventory.equipment(slot)).into_owned();
            (slot.ordinal(), stack)
        })
        .filter(|(_, stack)| !stack.is_empty())
        .collect();
    (!slots.is_empty()).then(|| SetEquipment {
        entity_id: entity.network_id().0,
        slots,
    })
}

/// A move's `VecDelta`: one step for a living entity's path, else linear.
fn vec_delta(d: [i16; 3], step: Option<hybrid_world::tracking::PathStep>) -> VecDelta {
    match step {
        Some(s) => VecDelta::OneStep(s.ticks, d, s.start_immediately),
        None => VecDelta::Linear(d),
    }
}

/// `ServerEntity.sendChanges` motion: hurting projectiles bundle their acceleration power.
fn tracked_motion(message: &Message, entities: &Entities, velocity: Vec3) -> Encoded {
    let id = message.network_id.0;
    let motion = SharedPacket::of(&SetEntityMotion {
        entity_id: id,
        movement: LpVec3(wire_vec(velocity)),
    });
    match hurting_projectile_power(entities, message.entity) {
        Some(power) => vec![
            SharedPacket::of(&BundleDelimiter),
            motion,
            SharedPacket::of(&ProjectilePower {
                entity_id: id,
                power,
            }),
            SharedPacket::of(&BundleDelimiter),
        ],
        None => vec![motion],
    }
}

/// `AbstractHurtingProjectile.accelerationPower` of fireballs, wither skulls, dragon fireballs
/// and wind charges; `None` for other entities.
fn hurting_projectile_power(entities: &Entities, entity: EntityId) -> Option<f64> {
    use crate::mob::boss::special::SpecialData;
    use crate::mob::missile::MissileKind;
    if let Some(m) = entities.missile(entity) {
        return matches!(
            m.kind,
            MissileKind::SmallFireball
                | MissileKind::Fireball
                | MissileKind::WindCharge
                | MissileKind::BreezeWindCharge
        )
        .then_some(m.acceleration);
    }
    match entities.special(entity)? {
        SpecialData::WitherSkull(s) => Some(s.acceleration_power),
        SpecialData::DragonFireball(f) => Some(f.acceleration_power),
        _ => None,
    }
}

/// The `add_entity` data of a spawning entity (`getAddEntityPacket`).
#[inline]
fn add_entity_data(entities: &Entities, message: &Message, hanging: Option<(i32, Vec3)>) -> i32 {
    hanging
        .map(|(d, _)| d)
        .or_else(|| {
            entities
                .falling_block(message.entity)
                .map(|f| i32::from(f.state.0))
        })
        .or_else(|| {
            let owner = entities.arrow(message.entity)?.owner?;
            Some(entities.store.get(owner)?.network_id().0)
        })
        .or_else(|| {
            let owner = entities.missile(message.entity)?.owner?;
            Some(entities.store.get(owner)?.network_id().0)
        })
        .or_else(|| {
            let special = entities.special(message.entity)?;
            let owner = crate::mob::boss::special::spawn_owner(special)?;
            Some(entities.store.get(owner)?.network_id().0)
        })
        .unwrap_or(0)
}

/// The spawn packet of an entity with its pairing data (`sendPairingData`). `riding`: with
/// the passengers of the entity's vehicle (only for viewers that know the vehicle).
#[inline]
fn spawn_packets(
    message: &Message,
    entities: &Entities,
    (id, uuid): (i32, u128),
    npc_player: Option<&crate::npc::NpcPlayer>,
    add: Arc<SharedPacket>,
    riding: bool,
) -> Encoded {
    let entity = entities.store.get(message.entity);
    let data = entity
        .as_ref()
        .and_then(|e| entity_data(e, entities, false));
    let gear = entity.as_ref().and_then(|e| equipment(e, entities));
    // Passengers and the lead (`sendPairingData`).
    let passengers = crate::riding::passengers_packet(entities, message.entity);
    let riding = riding
        .then(|| entities.vehicle_of(message.entity))
        .flatten()
        .and_then(|v| crate::riding::passengers_packet(entities, v));
    let link = crate::mob::tame::link_pairing_packet(entities, message.entity);
    let attributes = match entities.mob(message.entity) {
        Some(m) => crate::effect::living::mob_pairing_attributes(
            id,
            m,
            entity.as_ref().is_some_and(|e| {
                e.flags()
                    .contains(hybrid_world::entity::EntityFlags::SPEED_INSTANCE)
            }),
            entities.extra(message.entity).map(|x| &x.attributes),
        ),
        None => entities
            .player(message.entity)
            .and_then(|p| crate::effect::living::player_pairing_attributes(id, p)),
    };
    let info = npc_player.map(|n| SharedPacket::of(&crate::npc::info_update(uuid, n)));
    if data.is_none()
        && attributes.is_none()
        && gear.is_none()
        && passengers.is_none()
        && riding.is_none()
        && link.is_none()
    {
        return info.into_iter().chain([add]).collect();
    }
    // `sendPairingData` bundles the spawn with its data and equipment.
    let mut packets: Vec<_> = info.into_iter().collect();
    packets.extend([SharedPacket::of(&BundleDelimiter), add]);
    if let Some(items) = data {
        packets.push(SharedPacket::of(&SetEntityData {
            entity_id: id,
            items: RawBytes(items),
        }));
    }
    if let Some(attributes) = attributes {
        packets.push(SharedPacket::of(&attributes));
    }
    if let Some(gear) = gear {
        packets.push(SharedPacket::of(&gear));
    }
    for p in [passengers, riding].into_iter().flatten() {
        packets.push(SharedPacket::of(&p));
    }
    if let Some(link) = link {
        packets.push(SharedPacket::of(&link));
    }
    packets.push(SharedPacket::of(&BundleDelimiter));
    packets
}

/// Encodes one tracker message. `None` skips it (the entity is gone and nothing is left to
/// send).
pub fn encode_update(message: &Message, entities: &Entities) -> Option<Encoded> {
    encode_update_with(message, entities, true)
}

/// [`encode_update`]; `riding`: a passenger's spawn carries the passengers of its vehicle
/// (`sendPairingData`). Without it for viewers that do not know the vehicle (yet): a client
/// warns about passengers of an unknown entity, and the vehicle's own spawn carries them.
pub fn encode_update_with(message: &Message, entities: &Entities, riding: bool) -> Option<Encoded> {
    let id = message.network_id.0;
    let one = |p: Arc<SharedPacket>| Some(vec![p]);
    match message.update {
        EntityUpdate::Spawn {
            kind,
            uuid,
            pos,
            velocity,
            y_rot,
            x_rot,
            y_head_rot,
        } => {
            // `HangingEntity.getAddEntityPacket`: the direction and the block position.
            let hanging = crate::decoration::add_entity_packet(entities, message.entity);
            let pos = hanging.map_or(pos, |(_, p)| p);
            // A player NPC (a mannequin): clients see a player, created from its profile.
            let npc_player = entities.npc_player(message.entity);
            let kind = if npc_player.is_some() {
                ids::PLAYER
            } else {
                kind
            };
            let add = SharedPacket::of(&AddEntity {
                entity_id: id,
                uuid: Uuid(uuid),
                entity_type: i32::from(kind.0),
                position: wire_vec(pos),
                movement: LpVec3(wire_vec(velocity)),
                x_rot,
                y_rot,
                y_head_rot,
                // `getAddEntityPacket` data: the block state of a falling block, the owner
                // of a projectile.
                data: add_entity_data(entities, message, hanging),
            });
            Some(spawn_packets(
                message,
                entities,
                (id, uuid),
                npc_player,
                add,
                riding,
            ))
        }
        EntityUpdate::Remove => one(SharedPacket::of(&RemoveEntities {
            ids: VarIntList(vec![id]),
        })),
        EntityUpdate::Sync {
            pos,
            velocity: _,
            y_rot,
            x_rot,
            y_head_rot,
            on_ground,
            step,
        } => one(SharedPacket::of(&EntityPositionSync {
            entity_id: id,
            path: match step {
                Some(s) => PositionPath::OneStep(wire_vec(pos), s.ticks, s.start_immediately),
                None => PositionPath::Linear(wire_vec(pos)),
            },
            y_rot,
            x_rot,
            y_head_rot,
            on_ground,
        })),
        EntityUpdate::Pos {
            dx,
            dy,
            dz,
            on_ground,
            step,
        } => one(SharedPacket::of(&MoveEntityPos {
            entity_id: id,
            delta: vec_delta([dx, dy, dz], step),
            on_ground,
        })),
        EntityUpdate::PosRot {
            dx,
            dy,
            dz,
            y_rot,
            x_rot,
            on_ground,
            step,
        } => one(SharedPacket::of(&MoveEntityPosRot {
            entity_id: id,
            delta: vec_delta([dx, dy, dz], step),
            y_rot,
            x_rot,
            on_ground,
        })),
        EntityUpdate::Rot {
            y_rot,
            x_rot,
            on_ground,
        } => one(SharedPacket::of(&MoveEntityRot {
            entity_id: id,
            on_ground,
            y_rot,
            x_rot,
        })),
        EntityUpdate::HeadRot(head) => one(SharedPacket::of(&RotateHead {
            entity_id: id,
            head_y_rot: head,
        })),
        EntityUpdate::Motion(velocity) => one(SharedPacket::of(&SetEntityMotion {
            entity_id: id,
            movement: LpVec3(wire_vec(velocity)),
        })),
        EntityUpdate::TrackedMotion(velocity) => Some(tracked_motion(message, entities, velocity)),
        // The world's fan-out sends the attribute changes it keeps.
        EntityUpdate::Attributes => None,
        EntityUpdate::Data => {
            let entity = entities.store.get(message.entity)?;
            let items = entity_data(&entity, entities, true)?;
            one(SharedPacket::of(&SetEntityData {
                entity_id: id,
                items: RawBytes(items),
            }))
        }
        EntityUpdate::MinecartMove {
            pos,
            velocity,
            y_rot,
            x_rot,
            pending,
        } => {
            let step = |pos, movement, y_rot, x_rot, weight| MinecartStep {
                position: wire_vec(pos),
                movement: wire_vec(movement),
                y_rot: pack_degrees(y_rot),
                x_rot: pack_degrees(x_rot),
                weight,
            };
            let steps = if pending {
                let m = entities.minecart(message.entity)?;
                m.lerp_steps
                    .iter()
                    .map(|s| step(s.pos, s.movement, s.y_rot, s.x_rot, s.weight))
                    .collect()
            } else {
                vec![step(pos, velocity, y_rot, x_rot, 1.0)]
            };
            one(SharedPacket::of(&MoveMinecartAlongTrack {
                entity_id: id,
                steps,
            }))
        }
    }
}

#[cfg(test)]
pub(crate) mod layout_tests {
    #![allow(clippy::indexing_slicing, reason = "tests build input by hand")]

    use std::cell::RefCell;

    use serde_json::Value;

    thread_local! {
        static WRITTEN: RefCell<Vec<(u8, i32)>> = const { RefCell::new(Vec::new()) };
    }

    pub(crate) fn record(id: u8, serializer: i32) {
        WRITTEN.with_borrow_mut(|w| w.push((id, serializer)));
    }

    /// Every synched data item a mob writes has the serializer Vanilla declares at its index:
    /// the client disconnects on any other.
    #[test]
    fn mob_data_matches_vanilla_layout() {
        let json = hybrid_platform::fs::read_to_string(format!(
            "{}/entity_data.json",
            hybrid_data::VANILLA_DATA_DIR
        ))
        .expect("entity_data.json");
        let layout: Value = serde_json::from_str(&json).expect("entity_data.json");
        let mut wrong = Vec::new();
        for &kind in crate::mob::Kind::ALL {
            let name = kind.type_id().info().name;
            let fields = layout["types"][name].as_array().expect(name);
            WRITTEN.with_borrow_mut(Vec::clear);
            super::mob_data(
                &mut Vec::new(),
                &crate::state::MobData::new(kind, 1),
                crate::mob::projectile::StuckArrows::default(),
                true,
                (false, false),
            );
            for (id, serializer) in WRITTEN.take() {
                let expected = fields.iter().find(|f| f[0].as_u64() == Some(u64::from(id)));
                let actual = usize::try_from(serializer)
                    .ok()
                    .and_then(|i| layout["serializers"][i].as_str());
                if expected.and_then(|f| f[1].as_str()) != actual {
                    wrong.push(format!("{name} {id}: writes {actual:?}, is {expected:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Every entity type the server models, loaded from `{id}` like stored data: each data
    /// item of its full synched data (what pairing and `set_entity_data` send) has the index
    /// and serializer Vanilla declares for that type, once. A wrong one disconnects every
    /// client that tracks the entity.
    #[test]
    fn every_entity_type_data_matches_vanilla_layout() {
        let json = hybrid_platform::fs::read_to_string(format!(
            "{}/entity_data.json",
            hybrid_data::VANILLA_DATA_DIR
        ))
        .expect("entity_data.json");
        let layout: Value = serde_json::from_str(&json).expect("entity_data.json");
        let types = layout["types"].as_object().expect("types");
        let mut level = crate::level::tests::flat_level();
        let mut wrong = Vec::new();
        let mut checked = 0;
        for (i, (name, fields)) in types.iter().enumerate() {
            if name == "minecraft:player" {
                continue;
            }
            let fields = fields.as_array().expect(name);
            let x = f64::from(u32::try_from(i % 8).unwrap_or(0)) + 0.5;
            let z = f64::from(u32::try_from(i / 8).unwrap_or(0)) + 0.5;
            let mut nbt = hybrid_nbt::Compound::new();
            nbt.insert("id", hybrid_nbt::Tag::String(name.clone()));
            nbt.insert(
                "Pos",
                hybrid_nbt::Tag::List(hybrid_nbt::List(
                    [x, -60.0, z]
                        .into_iter()
                        .map(hybrid_nbt::Tag::Double)
                        .collect(),
                )),
            );
            // An item entity without an item is discarded at once.
            if name == "minecraft:item" {
                let mut stack = hybrid_nbt::Compound::new();
                stack.insert("id", hybrid_nbt::Tag::String("minecraft:stone".to_owned()));
                stack.insert("count", hybrid_nbt::Tag::Int(1));
                nbt.insert("Item", hybrid_nbt::Tag::Compound(stack));
            }
            let uuid = u32::try_from(i + 1).unwrap_or(0);
            nbt.insert(
                "UUID",
                hybrid_nbt::Tag::IntArray(vec![1, 0, 0, uuid.cast_signed()]),
            );
            if !level.load_entity(nbt) {
                continue;
            }
            let Some(id) = level
                .entities
                .store
                .by_uuid((1u128 << 96) | u128::from(uuid))
            else {
                continue;
            };
            checked += 1;
            WRITTEN.with_borrow_mut(Vec::clear);
            let data = super::all_entity_data(&level.entities, id);
            assert_eq!(data.as_ref().and_then(|d| d.last()), Some(&0xFF), "{name}");
            let mut seen = std::collections::HashSet::new();
            for (index, serializer) in WRITTEN.take() {
                if !seen.insert(index) {
                    wrong.push(format!("{name} {index}: written twice"));
                }
                let expected = fields
                    .iter()
                    .find(|f| f[0].as_u64() == Some(u64::from(index)))
                    .and_then(|f| f[1].as_str());
                let actual = usize::try_from(serializer)
                    .ok()
                    .and_then(|i| layout["serializers"][i].as_str());
                if expected != actual {
                    wrong.push(format!(
                        "{name} {index}: writes {actual:?}, is {expected:?}"
                    ));
                }
            }
        }
        assert!(checked > 100, "only {checked} entity types loaded");
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
