//! Client-view parity (#196): what a scenario player's client receives, normalized per tick.
//!
//! Both sides deliver the raw clientbound play packets (packet id + body) a player got during a
//! tick: the Java recorder from the player's connection (`"packets"` in its frames, hex), the
//! scenario world from the player's packet sink. One [`ClientView`] per player turns them into
//! the events the player's client shows, so both go through the same normalization:
//!
//! - `add <type> <x> <y> <z>`: an entity appears (position rounded to 1/100 block);
//!   `remove <type>`: it goes away (`?` for an entity the client never got).
//! - `login <dimension>`, `respawn <dimension> <game mode> keep=<flags>`: the client's level
//!   (both forget every entity, a respawn only in another dimension).
//! - `block <x> <y> <z> <state>`: a block change in view (`block_update` and
//!   `section_blocks_update` alike; the last state per position and tick).
//! - `game_event <id> <param>`, `level_event <id> <x> <y> <z> <data>`, `entity_event <type>
//!   <event>`.
//! - `boss#<n> <name> <progress> <color> <overlay> <flags>` or `boss#<n> removed`: a boss bar
//!   that changed during the tick, numbered in the order the client got them (their UUIDs are
//!   random).
//! - `abilities <flags> <flying speed> <walking speed>`, `held <slot>`, `slot <slot> <item>
//!   <count>` (`inv:<i>` of `set_player_inventory`, `<container>:<i>` of the container
//!   packets), `attr <attribute> <value>` (the player's own attributes from
//!   `update_attributes`: the value the client computes from base and modifiers, 4 decimals,
//!   once it differs from the type's default; `attr <type> <attribute> <value>` for another
//!   entity's, both with `client_attributes`): the state after the tick where it changed.
//! - `<packet> <body hex>`: the scoreboard and team packets as sent (`set_objective`,
//!   `set_display_objective`, `set_score`, `reset_score`, `set_player_team`);
//!   `map_item_data <bytes> <hash>`: a map update by its size and FNV-1a hash of its body.
//!
//! - With `client_combat`: `motion <entity> <x> <y> <z>` (`set_entity_motion`, 4 decimals),
//!   `hurt_animation <entity> <yaw>`, `damage_event <entity> <type> <cause> <direct> <pos>`,
//!   `animate <entity> <action>`, `teleport <x> <y> <z> <y_rot> <x_rot> <relatives>`
//!   (`player_position`, ` riding` appended while the client still rides a vehicle after
//!   `set_passengers`: it ignores the position then) and `rotation <y_rot> <relative> <x_rot> <relative>`
//!   (`player_rotation`); the entity is `self`, the type of another entity, or `-` for none.
//! - With `client_effects`: `sound <name> <x> <y> <z> <source> <volume> <pitch>` (`sound`,
//!   registered or direct, the position in eighths, without the seed) and `swing <entity>
//!   <hand>` (`swing_animation`).
//! - With `client_particles`: `particles <type> <options hex or -> <x> <y> <z> <dx> <dy> <dz>
//!   <speed x> <speed y> <speed z> <count> <randomization> <override limiter> <always show>`
//!   (`level_particles`, the position rounded to 1/100 block, deltas and speeds to 4
//!   decimals) and `block_event <x> <y> <z> <block> <a> <b>` (`block_event`: chest and
//!   shulker lids, note blocks, bells, pot wobbles, pistons).
//!
//! - With `client_recipes`: `<packet> <body hex>`: the recipe book packets as sent
//!   (`recipe_book_add`, `recipe_book_remove`, `recipe_book_settings`, `place_ghost_recipe`):
//!   the display ids, the displays and the flags of every recipe a player learns.
//! - With `client_waypoints`: `waypoint <op> <source> <style> <color> <target>` (`waypoint`,
//!   the locator bar): the source is the type of the entity of that UUID the client got
//!   (`?` for another), the target `pos <x> <y> <z>`, `chunk <x> <z>`, `azimuth <radians>` (3
//!   decimals) or `-`.
//!
//! Entity ids, packet order and batching within a tick, chunk data, light, keep-alives and
//! everything else are left out. So is the game mode the player joins in: the Java recorder
//! joins players in the world's creative mode and then sets the scenario's (a `game_event 3`
//! in the join tick, the previous game mode of later respawns), Hybrid's harness joins them
//! in it; the game mode after the join tick is compared (abilities, game events, respawns). A frame's view lists the events of every player as
//! `<player> <event>`, sorted.

use hybrid_base::{BlockPos, jcast};
use std::collections::{BTreeMap, HashMap};

use hybrid_protocol::Packet;
use hybrid_protocol::codec::Reader;
use hybrid_protocol::ids::play::clientbound::BLOCK_EVENT;
use hybrid_protocol::packets::play::clientbound as cb;

/// The optional packet groups a client view shows; a golden holds each group only when its
/// scenario asked for it.
#[derive(Clone, Copy, Debug, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent switches, one per optional packet group of a scenario"
)]
struct Shown {
    /// Whether `update_attributes` counts (`client_attributes`).
    attributes: bool,
    /// Whether the combat packets count (`client_combat`).
    combat: bool,
    /// Whether the sound and hand swing packets count (`client_effects`).
    effects: bool,
    /// Whether the locator bar packets count (`client_waypoints`).
    waypoints: bool,
    /// Whether the particle and block event packets count (`client_particles`).
    particles: bool,
    /// Whether the recipe book packets count (`client_recipes`).
    recipes: bool,
}

/// The client of one scenario player.
#[derive(Clone, Debug, Default)]
pub struct ClientView {
    /// Entity type by network id.
    entities: HashMap<i32, String>,
    /// Boss bars by UUID: ordinal and state (`None` once removed).
    bosses: Vec<(u128, Option<String>)>,
    abilities: Option<String>,
    held: Option<i32>,
    slots: BTreeMap<String, String>,
    /// The optional packet groups that count.
    shown: Shown,
    /// Entity type by UUID of the entities the client got.
    kinds_by_uuid: HashMap<u128, String>,
    /// The dimension of the client's level (`login`, `respawn`).
    dimension: Option<String>,
    /// The player's own network id (`login`).
    own_id: Option<i32>,
    /// The player's own attribute values by attribute name.
    attributes: BTreeMap<String, String>,
    /// Whether the client got its join tick.
    joined: bool,
    /// The vehicle the player's client thinks it rides (`set_passengers`, with
    /// `client_combat`).
    riding: Option<i32>,
}

/// The state a tick's changes are compared with.
#[derive(Default)]
struct Before {
    bosses: Vec<Option<String>>,
    abilities: Option<String>,
    held: Option<i32>,
    slots: BTreeMap<String, String>,
    attributes: BTreeMap<String, String>,
}

fn round(v: f64) -> String {
    format!("{:.2}", (v * 100.0).round() / 100.0 + 0.0)
}

fn item(stack: &hybrid_protocol::item::ItemStack) -> String {
    if stack.count <= 0 || stack.item == 0 {
        return "empty".to_owned();
    }
    let name = hybrid_data::registry::ITEM
        .name(stack.item)
        .unwrap_or("?");
    format!("{name} {}", stack.count)
}

fn game_mode(m: cb::GameMode) -> &'static str {
    match m {
        cb::GameMode::Survival => "survival",
        cb::GameMode::Creative => "creative",
        cb::GameMode::Adventure => "adventure",
        cb::GameMode::Spectator => "spectator",
    }
}

fn decode<P: Packet>(r: &mut Reader<'_>) -> Result<P, String> {
    let p = P::decode(r).map_err(|e| format!("{}: {e}", P::NAME))?;
    r.finish(P::ID).map_err(|e| format!("{}: {e}", P::NAME))?;
    Ok(p)
}

impl ClientView {
    /// The events of one tick from the packets (id + body each) the client got in it.
    pub fn tick<'a>(&mut self, packets: impl IntoIterator<Item = &'a [u8]>) -> Vec<String> {
        let before = Before {
            bosses: self.bosses.iter().map(|(_, s)| s.clone()).collect(),
            abilities: self.abilities.clone(),
            held: self.held,
            slots: self.slots.clone(),
            attributes: self.attributes.clone(),
        };
        let mut events = Vec::new();
        let mut blocks: BTreeMap<(i32, i32, i32), String> = BTreeMap::new();
        for body in packets {
            if let Err(e) = self.packet(body, &mut events, &mut blocks) {
                events.push(format!("undecodable {e}"));
            }
        }
        for ((x, y, z), state) in blocks {
            events.push(format!("block {x} {y} {z} {state}"));
        }
        for (i, (_, now)) in self.bosses.iter().enumerate() {
            let was = before.bosses.get(i).cloned().flatten();
            if *now != was {
                match now {
                    Some(s) => events.push(format!("boss#{i} {s}")),
                    None => events.push(format!("boss#{i} removed")),
                }
            }
        }
        if self.abilities != before.abilities
            && let Some(a) = &self.abilities
        {
            events.push(format!("abilities {a}"));
        }
        if self.held != before.held
            && let Some(h) = self.held
        {
            events.push(format!("held {h}"));
        }
        for (slot, stack) in &self.slots {
            if before.slots.get(slot) != Some(stack) {
                events.push(format!("slot {slot} {stack}"));
            }
        }
        for (name, value) in &self.attributes {
            if before.attributes.get(name) != Some(value) {
                events.push(format!("attr {name} {value}"));
            }
        }
        if !std::mem::replace(&mut self.joined, true) {
            // The join's teleports (spawn search, then the scenario position) differ by run.
            events.retain(|e| !e.starts_with("game_event 3 ") && !e.starts_with("teleport "));
        }
        events.sort();
        events
    }

    fn packet(
        &mut self,
        body: &[u8],
        events: &mut Vec<String>,
        blocks: &mut BTreeMap<(i32, i32, i32), String>,
    ) -> Result<(), String> {
        let mut r = Reader::new(body);
        let id = r.varint().map_err(|e| e.to_string())?;
        let r = &mut r;
        match id {
            cb::AddEntity::ID => {
                let p: cb::AddEntity = decode(r)?;
                let kind = u16::try_from(p.entity_type)
                    .ok()
                    .and_then(|t| hybrid_data::registry::ENTITY_TYPE.name(t))
                    .unwrap_or("?")
                    .to_owned();
                events.push(format!(
                    "add {kind} {} {} {}",
                    round(p.position.x),
                    round(p.position.y),
                    round(p.position.z)
                ));
                if self.shown.waypoints {
                    self.kinds_by_uuid.insert(p.uuid.0, kind.clone());
                }
                self.entities.insert(p.entity_id, kind);
            }
            cb::Waypoint::ID if self.shown.waypoints => {
                let p: cb::Waypoint = decode(r)?;
                let source =
                    p.id.as_ref()
                        .ok()
                        .and_then(|u| self.kinds_by_uuid.get(&u.0))
                        .map_or("?", String::as_str);
                let color = p
                    .color
                    .map_or_else(|| "-".to_owned(), |c| format!("{c:06x}"));
                let target = match p.target {
                    cb::WaypointTarget::Empty => "-".to_owned(),
                    cb::WaypointTarget::Position { x, y, z } => format!("pos {x} {y} {z}"),
                    cb::WaypointTarget::Chunk { x, z } => format!("chunk {x} {z}"),
                    cb::WaypointTarget::Azimuth(a) => format!("azimuth {a:.3}"),
                };
                events.push(format!(
                    "waypoint {:?} {source} {} {color} {target}",
                    p.operation, p.style
                ));
            }
            cb::RemoveEntities::ID => {
                let p: cb::RemoveEntities = decode(r)?;
                for id in p.ids.0 {
                    let kind = self.entities.remove(&id);
                    events.push(format!("remove {}", kind.as_deref().unwrap_or("?")));
                }
            }
            cb::Login::ID => {
                let p: cb::Login = decode(r)?;
                self.entities.clear();
                self.dimension = Some(p.spawn.dimension.to_string());
                self.own_id = Some(p.entity_id);
                self.attributes.clear();
                events.push(format!("login {}", p.spawn.dimension));
            }
            cb::Respawn::ID => {
                let p: cb::Respawn = decode(r)?;
                // `ClientPacketListener.handleRespawn` makes a new level (without entities)
                // only for another dimension.
                let dimension = p.spawn.dimension.to_string();
                if self.dimension.as_ref() != Some(&dimension) {
                    self.entities.clear();
                }
                self.dimension = Some(dimension);
                // `KEEP_ATTRIBUTE_MODIFIERS` (bit 0) keeps the attributes.
                if p.data_to_keep & 1 == 0 {
                    self.attributes.clear();
                }
                events.push(format!(
                    "respawn {} {} keep={}",
                    p.spawn.dimension,
                    game_mode(p.spawn.game_mode),
                    p.data_to_keep
                ));
            }
            cb::BlockUpdate::ID => {
                let p: cb::BlockUpdate = decode(r)?;
                blocks.insert((p.pos.x, p.pos.y, p.pos.z), state(p.state));
            }
            cb::SectionBlocksUpdate::ID => {
                let p: cb::SectionBlocksUpdate = decode(r)?;
                // `SectionPos.asLong`: x 22 bits, z 22 bits, y 20 bits.
                let sx = (p.section >> 42) as i32;
                let sy = (p.section << 44 >> 44) as i32;
                let sz = (p.section << 22 >> 42) as i32;
                for c in p.changes {
                    let (x, z, y) = ((c >> 8) & 15, (c >> 4) & 15, c & 15);
                    let pos = (
                        sx * 16 + jcast::l2i(x),
                        sy * 16 + jcast::l2i(y),
                        sz * 16 + jcast::l2i(z),
                    );
                    blocks.insert(pos, state(jcast::l2i(c >> 12)));
                }
            }
            _ => self.packet_events(id, r, events)?,
        }
        Ok(())
    }

    /// [`Self::packet`] for game, level and entity events, boss bars and abilities and the
    /// combat packets.
    fn packet_events(
        &mut self,
        id: i32,
        r: &mut Reader<'_>,
        events: &mut Vec<String>,
    ) -> Result<(), String> {
        match id {
            cb::GameEvent::ID => {
                let p: cb::GameEvent = decode(r)?;
                events.push(format!("game_event {} {}", p.event, p.param));
            }
            cb::LevelEvent::ID => {
                let p: cb::LevelEvent = decode(r)?;
                events.push(format!(
                    "level_event {} {} {} {} {}",
                    p.event, p.pos.x, p.pos.y, p.pos.z, p.data
                ));
            }
            cb::EntityEvent::ID => {
                let p: cb::EntityEvent = decode(r)?;
                // Events of the player itself (permission levels) are left out.
                if let Some(kind) = self.entities.get(&p.entity_id) {
                    events.push(format!("entity_event {kind} {}", p.event));
                }
            }
            cb::BossEvent::ID => {
                let p: cb::BossEvent = decode(r)?;
                self.boss(p);
            }
            cb::PlayerAbilities::ID => {
                let p: cb::PlayerAbilities = decode(r)?;
                self.abilities = Some(format!(
                    "{} {} {}",
                    p.flags, p.flying_speed, p.walking_speed
                ));
            }
            cb::SetEntityMotion::ID if self.shown.combat => {
                let p: cb::SetEntityMotion = decode(r)?;
                let v = p.movement.0;
                let f = |v: f64| format!("{:.4}", (v * 10_000.0).round() / 10_000.0 + 0.0);
                events.push(format!(
                    "motion {} {} {} {}",
                    self.who(p.entity_id),
                    f(v.x),
                    f(v.y),
                    f(v.z)
                ));
            }
            cb::HurtAnimation::ID if self.shown.combat => {
                let p: cb::HurtAnimation = decode(r)?;
                events.push(format!(
                    "hurt_animation {} {}",
                    self.who(p.entity_id),
                    round(f64::from(p.yaw))
                ));
            }
            cb::DamageEvent::ID if self.shown.combat => {
                let p: cb::DamageEvent = decode(r)?;
                let pos = p.source_position.map_or_else(
                    || "-".to_owned(),
                    |v| format!("{},{},{}", round(v.x), round(v.y), round(v.z)),
                );
                events.push(format!(
                    "damage_event {} {} {} {} {pos}",
                    self.who(p.entity_id),
                    p.source_type,
                    self.who(p.source_cause_id),
                    self.who(p.source_direct_id)
                ));
            }
            _ => self.packet_effects(id, r, events)?,
        }
        Ok(())
    }

    /// [`Self::packet`] for sounds, particles and block events.
    fn packet_effects(
        &mut self,
        id: i32,
        r: &mut Reader<'_>,
        events: &mut Vec<String>,
    ) -> Result<(), String> {
        match id {
            cb::Sound::ID if self.shown.effects => {
                let direct = r.clone().varint().is_ok_and(|holder| holder == 0);
                let (name, source, x, y, z, volume, pitch) = if direct {
                    let p: cb::SoundDirect = decode(r)?;
                    let name = p.sound.as_str().to_owned();
                    (name, p.source, p.x, p.y, p.z, p.volume, p.pitch)
                } else {
                    let p: cb::Sound = decode(r)?;
                    let name = u16::try_from(p.sound.0)
                        .ok()
                        .and_then(|id| hybrid_data::registry::SOUND_EVENT.name(id))
                        .map_or_else(|| format!("#{}", p.sound.0), std::borrow::ToOwned::to_owned);
                    (name, p.source, p.x, p.y, p.z, p.volume, p.pitch)
                };
                events.push(format!(
                    "sound {name} {x} {y} {z} {source:?} {volume} {pitch}"
                ));
            }
            cb::LevelParticles::ID if self.shown.particles => {
                let p: cb::LevelParticles = decode(r)?;
                let name = u16::try_from(p.particle.kind)
                    .ok()
                    .and_then(|id| hybrid_data::registry::PARTICLE_TYPE.name(id))
                    .map_or_else(|| format!("#{}", p.particle.kind), str::to_owned);
                let options = if p.particle.options.is_empty() {
                    "-".to_owned()
                } else {
                    crate::scenario::to_hex(&p.particle.options)
                };
                let f =
                    |v: f32| format!("{:.4}", (f64::from(v) * 10_000.0).round() / 10_000.0 + 0.0);
                events.push(format!(
                    "particles {name} {options} {} {} {} {} {} {} {} {} {} {} {} {} {}",
                    round(p.x),
                    round(p.y),
                    round(p.z),
                    f(p.x_dist),
                    f(p.y_dist),
                    f(p.z_dist),
                    f(p.x_max_speed),
                    f(p.y_max_speed),
                    f(p.z_max_speed),
                    p.count,
                    p.randomization,
                    p.override_limiter,
                    p.always_show
                ));
            }
            BLOCK_EVENT if self.shown.particles => {
                let e = |e: hybrid_protocol::codec::Error| format!("block_event: {e}");
                let pos = i64::from_be_bytes(
                    r.take(8)
                        .map_err(e)?
                        .try_into()
                        .map_err(|_| "block_event: pos")?,
                );
                let ab = r.take(2).map_err(e)?;
                let (a, b) = (ab[0], ab[1]);
                let block = r.varint().map_err(e)?;
                r.finish(BLOCK_EVENT).map_err(e)?;
                let BlockPos { x, y, z } = BlockPos::from_long(pos);
                let block = u16::try_from(block)
                    .ok()
                    .and_then(|id| hybrid_data::registry::BLOCK.name(id))
                    .map_or_else(|| format!("#{block}"), str::to_owned);
                events.push(format!("block_event {x} {y} {z} {block} {a} {b}"));
            }
            _ => self.packet_state(id, r, events)?,
        }
        Ok(())
    }

    /// [`Self::packet`] for swings, rides, teleports, attributes, slots, scores and maps.
    fn packet_state(
        &mut self,
        id: i32,
        r: &mut Reader<'_>,
        events: &mut Vec<String>,
    ) -> Result<(), String> {
        match id {
            cb::SwingAnimation::ID if self.shown.effects => {
                let p: cb::SwingAnimation = decode(r)?;
                events.push(format!("swing {} {:?}", self.who(p.entity_id), p.hand));
            }
            cb::Animate::ID if self.shown.combat => {
                let p: cb::Animate = decode(r)?;
                events.push(format!("animate {} {}", self.who(p.entity_id), p.action));
            }
            cb::SetPassengers::ID if self.shown.combat => {
                let p: cb::SetPassengers = decode(r)?;
                if self.own_id.is_some_and(|own| p.passengers.0.contains(&own)) {
                    self.riding = Some(p.vehicle);
                } else if self.riding == Some(p.vehicle) {
                    self.riding = None;
                }
            }
            cb::PlayerPosition::ID if self.shown.combat => {
                let p: cb::PlayerPosition = decode(r)?;
                let c = &p.change;
                // `handleMovePlayer`: a client that rides keeps its seat and ignores the
                // position.
                let ignored = if self.riding.is_some() { " riding" } else { "" };
                events.push(format!(
                    "teleport {} {} {} {} {} {}{ignored}",
                    round(c.position.x),
                    round(c.position.y),
                    round(c.position.z),
                    round(f64::from(c.y_rot)),
                    round(f64::from(c.x_rot)),
                    p.relatives
                ));
            }
            cb::PlayerRotation::ID if self.shown.combat => {
                let p: cb::PlayerRotation = decode(r)?;
                events.push(format!(
                    "rotation {} {} {} {}",
                    round(f64::from(p.y_rot)),
                    p.relative_y,
                    round(f64::from(p.x_rot)),
                    p.relative_x
                ));
            }
            cb::UpdateAttributes::ID if self.shown.attributes => {
                let p: cb::UpdateAttributes = decode(r)?;
                self.update_attributes(&p.body)
                    .map_err(|e| format!("update_attributes: {e}"))?;
            }
            cb::SetHeldSlot::ID => {
                let p: cb::SetHeldSlot = decode(r)?;
                self.held = Some(p.slot);
            }
            cb::SetPlayerInventory::ID => {
                let p: cb::SetPlayerInventory = decode(r)?;
                self.slots.insert(format!("inv:{}", p.slot), item(&p.item));
            }
            cb::ContainerSetSlot::ID => {
                let p: cb::ContainerSetSlot = decode(r)?;
                self.slots
                    .insert(format!("{}:{}", p.container_id, p.slot), item(&p.item));
            }
            cb::ContainerSetContent::ID => {
                let p: cb::ContainerSetContent = decode(r)?;
                for (i, stack) in p.items.iter().enumerate() {
                    self.slots
                        .insert(format!("{}:{i}", p.container_id), item(stack));
                }
            }
            cb::SetObjective::ID
            | cb::SetDisplayObjective::ID
            | cb::SetScore::ID
            | cb::ResetScore::ID
            | cb::SetPlayerTeam::ID => {
                let name = match id {
                    cb::SetObjective::ID => "set_objective",
                    cb::SetDisplayObjective::ID => "set_display_objective",
                    cb::SetScore::ID => "set_score",
                    cb::ResetScore::ID => "reset_score",
                    _ => "set_player_team",
                };
                events.push(format!("{name} {}", crate::scenario::to_hex(r.take_rest())));
            }
            cb::RecipeBookAdd::ID
            | cb::RecipeBookRemove::ID
            | cb::RecipeBookSettings::ID
            | cb::PlaceGhostRecipe::ID
                if self.shown.recipes =>
            {
                let name = match id {
                    cb::RecipeBookAdd::ID => "recipe_book_add",
                    cb::RecipeBookRemove::ID => "recipe_book_remove",
                    cb::RecipeBookSettings::ID => "recipe_book_settings",
                    _ => "place_ghost_recipe",
                };
                events.push(format!("{name} {}", crate::scenario::to_hex(r.take_rest())));
            }
            cb::MapItemData::ID => {
                let rest = r.take_rest();
                let hash = rest.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
                    (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
                });
                events.push(format!("map_item_data {} {hash:016x}", rest.len()));
            }
            _ => {}
        }
        Ok(())
    }

    /// An entity of a combat event: `self`, the type of a known entity, `?` for an unknown
    /// one, `-` for none.
    fn who(&self, id: i32) -> String {
        if id < 0 {
            "-".to_owned()
        } else if Some(id) == self.own_id {
            "self".to_owned()
        } else {
            self.entities
                .get(&id)
                .cloned()
                .unwrap_or_else(|| "?".to_owned())
        }
    }

    /// `update_attributes` of the player itself: per attribute the value the client computes
    /// (`AttributeInstance.calculateValue` without the attribute's range).
    fn update_attributes(&mut self, body: &[u8]) -> Result<(), String> {
        let mut r = Reader::new(body);
        let e = |e: hybrid_protocol::codec::Error| e.to_string();
        let f64_of = |r: &mut Reader<'_>| -> Result<f64, String> {
            let b = r.take(8).map_err(e)?;
            Ok(f64::from_be_bytes(b.try_into().map_err(|_| "f64")?))
        };
        let entity = r.varint().map_err(e)?;
        // An attribute counts once it differs from the type's default the client starts with
        // (Vanilla flushes the defaults dirty since creation with the first entity data);
        // another entity's as `<type> <attribute>`.
        let (kind, other) = if Some(entity) == self.own_id {
            ("minecraft:player".to_owned(), false)
        } else {
            let Some(kind) = self.entities.get(&entity) else {
                return Ok(());
            };
            (kind.clone(), true)
        };
        let count = r.varint().map_err(e)?;
        for _ in 0..count {
            let id = r.varint().map_err(e)?;
            let base = f64_of(&mut r)?;
            let mods = r.varint().map_err(e)?;
            let mut list = Vec::new();
            for _ in 0..mods {
                r.string(32767).map_err(e)?;
                let amount = f64_of(&mut r)?;
                let op = r.take(1).map_err(e)?[0];
                list.push((op, amount));
            }
            let mut v = base;
            for &(op, a) in &list {
                if op == 0 {
                    v += a;
                }
            }
            let mut result = v;
            for &(op, a) in &list {
                if op == 1 {
                    result += v * a;
                }
            }
            for &(op, a) in &list {
                if op == 2 {
                    result *= 1.0 + a;
                }
            }
            let name = usize::try_from(id)
                .ok()
                .and_then(|i| hybrid_data::entity::ATTRIBUTES.get(i))
                .map_or_else(|| format!("?{id}"), |a| a.name.to_owned());
            let key = if other {
                format!("{kind} {name}")
            } else {
                name
            };
            let default = hybrid_data::registry::ENTITY_TYPE
                .id(&kind)
                .zip(u8::try_from(id).ok())
                .map(|(t, a)| {
                    hybrid_game::effect::attribute::Attribute(a)
                        .base_of(hybrid_data::entity::EntityTypeId(t))
                });
            if list.is_empty() && default == Some(base) && !self.attributes.contains_key(&key) {
                continue;
            }
            self.attributes.insert(key, format!("{:.4}", result + 0.0));
        }
        Ok(())
    }

    fn boss(&mut self, p: cb::BossEvent) {
        use cb::BossEventOperation as Op;
        let index = if let Some(i) = self.bosses.iter().position(|(u, _)| *u == p.id.0) {
            i
        } else {
            self.bosses.push((p.id.0, None));
            self.bosses.len() - 1
        };
        let state = &mut self.bosses[index].1;
        // The fields of a bar: name, progress, color, overlay, flags.
        let mut fields: Vec<String> = state
            .as_deref()
            .map(|s| s.split('\t').map(str::to_owned).collect())
            .unwrap_or_default();
        let flags = |f: cb::BossBarFlags| {
            format!(
                "darken={} music={} fog={}",
                f.darken_screen, f.play_music, f.create_fog
            )
        };
        match p.operation {
            Op::Add {
                name,
                progress,
                color,
                overlay,
                flags: f,
            } => {
                fields = vec![
                    name.to_json().to_string(),
                    progress.to_string(),
                    format!("{color:?}"),
                    format!("{overlay:?}"),
                    flags(f),
                ];
            }
            Op::Remove => {
                *state = None;
                return;
            }
            _ if fields.len() != 5 => return,
            Op::UpdateProgress(v) => fields[1] = v.to_string(),
            Op::UpdateName(name) => fields[0] = name.to_json().to_string(),
            Op::UpdateStyle { color, overlay } => {
                fields[2] = format!("{color:?}");
                fields[3] = format!("{overlay:?}");
            }
            Op::UpdateProperties(f) => fields[4] = flags(f),
        }
        *state = Some(fields.join("\t"));
    }
}

fn state(id: i32) -> String {
    u16::try_from(id)
        .ok()
        .filter(|&i| usize::from(i) < hybrid_data::block::STATE_COUNT)
        .map_or_else(
            || format!("?{id}"),
            |i| crate::world::state_name(hybrid_data::block::BlockState(i)),
        )
}

/// The client views of a scenario's players, by name.
#[derive(Clone, Debug, Default)]
pub struct ClientViews(BTreeMap<String, ClientView>, Shown);

impl ClientViews {
    /// Views that also show the players' own attributes (`client_attributes`); a golden holds
    /// `update_attributes` only when its scenario asked for them.
    pub fn with_attributes(attributes: bool) -> Self {
        Self(
            BTreeMap::new(),
            Shown {
                attributes,
                ..Shown::default()
            },
        )
    }

    /// Views that also show the locator bar packets (`client_waypoints`); a golden holds them
    /// only when its scenario asked for them.
    #[must_use]
    pub fn with_waypoints(mut self, waypoints: bool) -> Self {
        self.1.waypoints = waypoints;
        self
    }

    /// Views that also show the recipe book packets (`client_recipes`); a golden holds them
    /// only when its scenario asked for them.
    #[must_use]
    pub fn with_recipes(mut self, recipes: bool) -> Self {
        self.1.recipes = recipes;
        self
    }

    /// Views that also show the sounds and hand swings (`client_effects`); a golden holds
    /// them only when its scenario asked for them.
    #[must_use]
    pub fn with_effects(mut self, effects: bool) -> Self {
        self.1.effects = effects;
        self
    }

    /// Views that also show the particles and block events (`client_particles`); a golden
    /// holds them only when its scenario asked for them.
    #[must_use]
    pub fn with_particles(mut self, particles: bool) -> Self {
        self.1.particles = particles;
        self
    }

    /// Views that also show the combat packets (`client_combat`); like the attributes, a
    /// golden holds them only when its scenario asked for them.
    #[must_use]
    pub fn with_combat(mut self, combat: bool) -> Self {
        self.1.combat = combat;
        self
    }

    /// The frame's view of every player's packets (`(player, packets)`), `<player> <event>`
    /// sorted.
    pub fn frame<'a>(
        &mut self,
        players: impl IntoIterator<Item = (&'a str, Vec<&'a [u8]>)>,
    ) -> Vec<String> {
        let mut out = Vec::new();
        for (name, packets) in players {
            let shown = self.1;
            let view = self.0.entry(name.to_owned()).or_insert_with(|| ClientView {
                shown,
                ..ClientView::default()
            });
            out.extend(
                view.tick(packets)
                    .into_iter()
                    .map(|e| format!("{name} {e}")),
            );
        }
        out.sort();
        out
    }
}
