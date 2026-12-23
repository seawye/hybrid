//! Effects queued by the simulation and delivered by the world.

use hybrid_base::Vec3;
use hybrid_data::block::BlockState;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{DamageEvent, Sound, SoundEvent, SoundSource};
use hybrid_protocol::text::Component;
use hybrid_world::entity::EntityId;
use std::sync::Arc;

/// `GameEvent.Context`: who caused an event and the block state it affected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameEventContext {
    /// The entity that caused it.
    pub source: Option<EntityId>,
    /// The block state it affected.
    pub affected: Option<BlockState>,
    /// `Projectile.getOwner()` of the source when the event was posted: Vanilla's context
    /// holds the entity itself, so its owner stays known after the projectile is removed.
    pub owner: Option<EntityId>,
}

impl GameEventContext {
    /// `Context.of(sourceEntity)`.
    pub fn of(source: Option<EntityId>) -> Self {
        GameEventContext {
            source,
            affected: None,
            owner: None,
        }
    }

    /// `Context.of(sourceEntity, affectedState)`.
    pub fn with_state(source: Option<EntityId>, affected: BlockState) -> Self {
        GameEventContext {
            source,
            affected: Some(affected),
            owner: None,
        }
    }
}

/// Why an experience orb was added (`crate::hooks::codes::xp_orb_reason`) and the
/// UUIDs of the entities it comes from (`source`) and that made it drop (`trigger`), 0 for
/// none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OrbCause {
    pub reason: u32,
    pub source: u128,
    pub trigger: u128,
}

/// Something a world sends to other players after its player loop.
#[derive(Clone, Debug)]
pub enum Effect {
    /// To the players that track `entity`, and to `entity` itself when `with_self` is set
    /// (`sendToTrackingPlayersAndSelf`).
    Tracking {
        entity: EntityId,
        with_self: bool,
        packet: Arc<SharedPacket>,
    },
    /// A hit's `damage_event` (`broadcastDamageEvent`) as an [`Effect::Tracking`] at the same
    /// place in the order: encoded at the delivery, and only when someone receives it. The
    /// fields are the hit's.
    Damage {
        entity: EntityId,
        with_self: bool,
        packet: DamageEvent,
    },
    /// [`Effect::Tracking`] of an entity that leaves the world before the delivery (the break
    /// particles of a thrown item right before its discard): to the players that track it at
    /// `pos`.
    TrackingAt {
        entity: EntityId,
        pos: Vec3,
        packet: Arc<SharedPacket>,
    },
    /// To the players of this world within `range` blocks of `pos`, except `except`
    /// (`PlayerList.broadcast`).
    Nearby {
        pos: Vec3,
        range: f64,
        except: Option<EntityId>,
        packet: Arc<SharedPacket>,
    },
    /// A system message to every player of the server.
    Broadcast(Box<Component>),
    /// `ServerPlayer.die`'s scoreboard part: the death message for the players the victim's
    /// team allows, the death count and the kill scores of the killer (`getKillCredit`).
    Died {
        victim: EntityId,
        /// Identity for kill credit if a death listener already discarded the mob.
        removed_victim: Option<(u128, hybrid_data::entity::EntityTypeId)>,
        killer: Option<EntityId>,
        /// The killer's type when the killer may be gone before the effect is delivered (a
        /// creeper that exploded): `ENTITY_KILLED_BY`.
        killer_kind: Option<hybrid_data::entity::EntityTypeId>,
        message: Option<Box<Component>>,
    },
    /// To one player.
    To {
        player: EntityId,
        packet: Arc<SharedPacket>,
    },
    /// A new item entity (a dropped stack): its UUID, position, motion, yaw, pickup delay and
    /// the state of its own random. `dropper` is the entity that drops it on its own (its
    /// UUID and type; Bukkit's `EntityDropItemEvent`, a living player's `PlayerDropItemEvent`),
    /// `None` for other drops.
    DropItem {
        dropper: Option<(u128, hybrid_data::entity::EntityTypeId)>,
        uuid: u128,
        random: i64,
        pos: Vec3,
        velocity: Vec3,
        y_rot: f32,
        pickup_delay: i16,
        stack: crate::item::ItemStack,
    },
    /// Experience orbs (`ExperienceOrb.award`) and why they drop (Paper's spawn reason, source
    /// and trigger).
    Experience {
        pos: Vec3,
        amount: i32,
        cause: OrbCause,
    },
    /// A mob an effect releases (`EntityType.create(level, TRIGGERED)` + `addFreshEntity`):
    /// silverfish of Infested, slimes of Oozing. Kinds the mob system does not simulate yet
    /// are skipped.
    SpawnMob {
        kind: hybrid_data::entity::EntityTypeId,
        pos: Vec3,
        y_rot: f32,
        velocity: Vec3,
    },
    /// `gameEvent(event, pos, context)`: posted to the world's vibration listeners once the
    /// world handles its effects.
    GameEvent {
        event: u16,
        pos: Vec3,
        context: GameEventContext,
    },
    /// The player with this UUID died: with `ender_pearls_vanish_on_death` its ender pearls in
    /// the other worlds vanish (the pearls of its own world see it themselves).
    PearlsVanish(u128),
    /// An entity from a player's shoulder back in the world (`respawnEntityOnShoulder`): its
    /// NBT, the position and the player that becomes its owner.
    RespawnShoulder {
        tag: Box<hybrid_nbt::Compound>,
        pos: Vec3,
        owner: u128,
    },
    /// The plugins' pose change of a mob that died (`setPose(DYING)` at the end of `die`),
    /// told after its drops entered the world as on Paper.
    DyingPose(EntityId),
    /// The statistic events of a player's death (`awardStat(DEATHS)` in `ServerPlayer.die`),
    /// fired after its drops entered the world as on Paper.
    DeathStats(EntityId),
    /// Bukkit's `PlayerVelocityEvent` of a player a hit brought to death (or to its totem),
    /// fired after the death's drops and statistics, where Paper's tracker sends the motion:
    /// the velocity the event shows.
    DyingVelocity { player: EntityId, velocity: Vec3 },
    /// A rocket attached to a player that went to another world boosts or hurts it there.
    RocketElsewhere(Box<RocketElsewhere>),
}

/// What a rocket here does to the player it is attached to in another world: the player's
/// world applies it between its ticks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RocketElsewhere {
    /// The player's UUID, network id and `Presence::lives`.
    pub player: u128,
    pub network_id: i32,
    pub lives: u32,
    /// `None`: the boost of a gliding player; else the explosion damage.
    pub hurt: Option<RocketHurt>,
}

/// The direct damage of `dealExplosionDamage` to the attached player in another world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RocketHurt {
    pub amount: f32,
    /// The rocket's position (the source position).
    pub pos: Vec3,
    /// The rocket's owner (`getOwner()` finds it in any dimension).
    pub owner: Option<u128>,
}

/// Queues `gameEvent(event, pos, Context.of(source))`.
pub fn game_event(out: &mut Vec<Effect>, event: u16, pos: Vec3, source: Option<EntityId>) {
    out.push(Effect::GameEvent {
        event,
        pos,
        context: GameEventContext::of(source),
    });
}

/// The seed of a sound (`Level.soundSeedGenerator`, a random of its own that Vanilla never
/// seeds): sounds draw nothing from the level's or an entity's random.
pub fn sound_seed(seeds: &crate::seeds::Seeds) -> i64 {
    seeds.sound_seed()
}

/// The registry id of a sound event, `0` if unknown.
pub fn sound_event(name: &str) -> SoundEvent {
    SoundEvent(
        hybrid_data::registry::SOUND_EVENT
            .id(name)
            .map_or(0, i32::from),
    )
}

/// `Level.playSound(except, x, y, z, sound, source, volume, pitch)`: heard within 16 blocks, or
/// `16 * volume` for louder sounds.
#[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
pub fn play_sound(
    out: &mut Vec<Effect>,
    except: Option<EntityId>,
    pos: Vec3,
    sound: &str,
    source: SoundSource,
    volume: f32,
    pitch: f32,
    seed: i64,
) {
    play_sound_event(
        out,
        except,
        pos,
        sound_event(sound),
        source,
        volume,
        pitch,
        seed,
    );
}

/// [`play_sound`] of a sound event id.
#[allow(clippy::too_many_arguments, reason = "Vanilla's method parameters")]
pub fn play_sound_event(
    out: &mut Vec<Effect>,
    except: Option<EntityId>,
    pos: Vec3,
    sound: SoundEvent,
    source: SoundSource,
    volume: f32,
    pitch: f32,
    seed: i64,
) {
    let packet = SharedPacket::of(&Sound::at(
        sound, source, pos.x, pos.y, pos.z, volume, pitch, seed,
    ));
    out.push(Effect::Nearby {
        pos,
        range: f64::from(if volume > 1.0 { 16.0 * volume } else { 16.0 }),
        except,
        packet,
    });
}

/// `SoundSource.BLOCKS`.
pub const SOUND_BLOCKS: u8 = 4;
/// `SoundSource.PLAYERS`.
pub const SOUND_PLAYERS: u8 = 7;
/// `SoundSource.HOSTILE`.
pub const SOUND_HOSTILE: u8 = 5;
/// `SoundSource.NEUTRAL`.
pub const SOUND_NEUTRAL: u8 = 6;
/// `SoundSource.RECORDS`.
pub const SOUND_RECORDS: u8 = 2;
/// `SoundSource.AMBIENT` (items and experience orbs).
pub const SOUND_AMBIENT: u8 = 8;

/// The `minecraft:sound_event` id of `name` (without namespace, e.g. `block.lever.click`, or
/// with `minecraft:`); 0 for unknown names.
pub fn sound_id(name: &str) -> u16 {
    if name.starts_with("minecraft:") {
        return hybrid_data::registry::SOUND_EVENT.id(name).unwrap_or(0);
    }
    let mut full = [0u8; 96];
    let prefix = b"minecraft:";
    let len = prefix.len() + name.len();
    if len > full.len() {
        return 0;
    }
    full[..prefix.len()].copy_from_slice(prefix);
    full[prefix.len()..len].copy_from_slice(name.as_bytes());
    let full = std::str::from_utf8(&full[..len]).unwrap_or_default();
    hybrid_data::registry::SOUND_EVENT.id(full).unwrap_or(0)
}

/// The cause of orbs the player `trigger` gets for `reason`, from `source` (0: none).
pub fn orb_cause(reason: u32, source: u128, trigger: u128) -> OrbCause {
    OrbCause {
        reason,
        source,
        trigger,
    }
}

/// A destroyed chest minecart or chest boat whose loot table was never rolled: the world
/// rolls it, then drops what `destroy` drops ([`destroy_with_loot`]).
#[derive(Clone, Debug, PartialEq)]
pub struct LootVehicleDrop {
    pub pos: Vec3,
    pub table: String,
    pub seed: i64,
    /// The container's size.
    pub slots: usize,
    /// The vehicle's own item.
    pub drop: Option<crate::item::ItemStack>,
    /// The `entity_drops` game rule.
    pub entity_drops: bool,
}

pub const SPAWN_POOF: i8 = 20;
