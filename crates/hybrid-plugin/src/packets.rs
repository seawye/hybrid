//! Builders for the play packets plugins send most, on top of [`network::encode`]: the fields
//! are named, items, texts, entity types and block states go by name, so a plugin built once
//! keeps working when the server moves to a newer Minecraft version.
//!
//! ```no_run
//! # use hybrid_plugin::prelude::*;
//! # use hybrid_plugin::packets;
//! # fn f(player: Uuid) -> Result<()> {
//! packets::title(&Text::mini("<gold>Hello"))?.send(player)?;
//! packets::entity_data(42).glowing(true).custom_name(Some(&Text::plain("Bob")))?.build().send(player)?;
//! # Ok(())
//! # }
//! ```
//!
//! Entity data items go by their index in the server's entity data layout; [`EntityData`]
//! names the indices of all entities and of display entities.

use hybrid_abi::network::packet_state;
use hybrid_abi::{Uuid, Vec3};

use crate::error::Result;
use crate::item::ItemStack;
use crate::nbt::{Compound, Nbt};
use crate::network;
use crate::text::Text;

/// A clientbound play packet as its value, ready to encode or send.
#[derive(Clone, Debug, PartialEq)]
pub struct OutPacket {
    name: &'static str,
    value: Compound,
}

impl OutPacket {
    /// A packet by its name (`minecraft:system_chat`) and value (the form of
    /// [`network::decode`]).
    pub fn new(name: &'static str, value: Compound) -> OutPacket {
        OutPacket { name, value }
    }

    /// Its name.
    pub fn name(&self) -> &str {
        self.name
    }

    /// Its value.
    pub fn value(&self) -> &Compound {
        &self.value
    }

    /// Its value, to change fields the builder does not cover.
    pub fn value_mut(&mut self) -> &mut Compound {
        &mut self.value
    }

    /// The body (`id` + fields) for [`network::send`] or a listener's `set_body`/`insert`.
    pub fn encode(&self) -> Result<Vec<u8>> {
        network::encode(packet_state::PLAY, true, self.name, &self.value)
    }

    /// Sends it to a player, past the packet listeners of other plugins unless `flags` say
    /// otherwise (see [`network::send`]).
    pub fn send(&self, player: Uuid) -> Result<()> {
        network::send(player, &self.encode()?, 0)
    }
}

/// The NBT form of a text.
pub fn text_value(text: &Text) -> Result<Nbt> {
    if text.is_json() {
        Nbt::from_json(text.as_str())
    } else {
        Ok(Nbt::String(text.as_str().to_owned()))
    }
}

/// The NBT form of an item stack (as Vanilla saves it).
pub fn item_value(item: &ItemStack) -> Result<Nbt> {
    Compound::from_bytes(&item.to_nbt()?).map(Nbt::Compound)
}

fn vec3(v: Vec3) -> Nbt {
    Nbt::List(vec![Nbt::Double(v.x), Nbt::Double(v.y), Nbt::Double(v.z)])
}

fn pos(x: i32, y: i32, z: i32) -> Nbt {
    Nbt::IntArray(vec![x, y, z])
}

/// A system message in chat, or above the hotbar with `overlay`.
pub fn system_chat(text: &Text, overlay: bool) -> Result<OutPacket> {
    let value = Compound::new()
        .with("content", text_value(text)?)
        .with("overlay", overlay);
    Ok(OutPacket::new("minecraft:system_chat", value))
}

/// The title.
pub fn title(text: &Text) -> Result<OutPacket> {
    let value = Compound::new().with("text", text_value(text)?);
    Ok(OutPacket::new("minecraft:set_title_text", value))
}

/// The subtitle (shown with the next title).
pub fn subtitle(text: &Text) -> Result<OutPacket> {
    let value = Compound::new().with("text", text_value(text)?);
    Ok(OutPacket::new("minecraft:set_subtitle_text", value))
}

/// The text above the hotbar.
pub fn action_bar(text: &Text) -> Result<OutPacket> {
    let value = Compound::new().with("text", text_value(text)?);
    Ok(OutPacket::new("minecraft:set_action_bar_text", value))
}

/// The title's fade in, stay and fade out in ticks.
pub fn title_times(fade_in: i32, stay: i32, fade_out: i32) -> OutPacket {
    let value = Compound::new()
        .with("fade_in", fade_in)
        .with("stay", stay)
        .with("fade_out", fade_out);
    OutPacket::new("minecraft:set_titles_animation", value)
}

/// Hides the title; `reset` also resets its times.
pub fn clear_titles(reset: bool) -> OutPacket {
    OutPacket::new(
        "minecraft:clear_titles",
        Compound::new().with("reset", reset),
    )
}

/// An entity for the client (`kind` like `minecraft:zombie`) at a place; its rotation and the
/// rest default to zero.
pub fn add_entity(id: i32, uuid: Uuid, kind: &str, at: Vec3) -> AddEntity {
    AddEntity(
        Compound::new()
            .with("entity_id", id)
            .with("uuid", Nbt::uuid(uuid))
            .with("entity_type", kind)
            .with("position", vec3(at))
            .with(
                "movement",
                vec3(Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                }),
            )
            .with("x_rot", 0i8)
            .with("y_rot", 0i8)
            .with("y_head_rot", 0i8)
            .with("data", 0i32),
    )
}

/// The angle of a rotation in degrees as the protocol's byte (256 steps per turn).
#[allow(
    clippy::cast_possible_truncation,
    reason = "Mth.packDegrees: the angle wraps"
)]
pub fn angle(degrees: f32) -> i8 {
    ((degrees * 256.0 / 360.0).floor() as i32) as i8
}

/// [`add_entity`] being built.
#[derive(Clone, Debug)]
#[must_use]
pub struct AddEntity(Compound);

impl AddEntity {
    /// Yaw and pitch in degrees (the head turns with the yaw).
    pub fn rotation(mut self, yaw: f32, pitch: f32) -> AddEntity {
        self.0.insert("y_rot", angle(yaw));
        self.0.insert("y_head_rot", angle(yaw));
        self.0.insert("x_rot", angle(pitch));
        self
    }

    /// The head's yaw in degrees.
    pub fn head_yaw(mut self, yaw: f32) -> AddEntity {
        self.0.insert("y_head_rot", angle(yaw));
        self
    }

    /// Velocity in blocks per tick.
    pub fn velocity(mut self, v: Vec3) -> AddEntity {
        self.0.insert("movement", vec3(v));
        self
    }

    /// The type's extra data (a falling block's state id, an item frame's facing, …).
    pub fn data(mut self, data: i32) -> AddEntity {
        self.0.insert("data", data);
        self
    }

    /// The packet.
    pub fn build(self) -> OutPacket {
        OutPacket::new("minecraft:add_entity", self.0)
    }
}

/// Removes entities from the client.
pub fn remove_entities(ids: &[i32]) -> OutPacket {
    OutPacket::new(
        "minecraft:remove_entities",
        Compound::new().with("ids", ids.to_vec()),
    )
}

/// Moves an entity to a place, rotation in degrees.
pub fn teleport_entity(id: i32, to: Vec3, yaw: f32, pitch: f32, on_ground: bool) -> OutPacket {
    let change = Compound::new()
        .with("position", vec3(to))
        .with(
            "delta",
            vec3(Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
        )
        .with("y_rot", yaw)
        .with("x_rot", pitch);
    let value = Compound::new()
        .with("entity_id", id)
        .with("change", change)
        .with("relatives", 0i32)
        .with("on_ground", on_ground);
    OutPacket::new("minecraft:teleport_entity", value)
}

/// Shows a block (`minecraft:oak_stairs[facing=east]`; properties not given keep the block's
/// default) at a position.
pub fn block_update(x: i32, y: i32, z: i32, state: &str) -> OutPacket {
    let value = Compound::new()
        .with("pos", pos(x, y, z))
        .with("state", state);
    OutPacket::new("minecraft:block_update", value)
}

/// Equipment slots of [`equipment`].
pub mod slot {
    pub const MAIN_HAND: &str = "main_hand";
    pub const OFF_HAND: &str = "off_hand";
    pub const FEET: &str = "feet";
    pub const LEGS: &str = "legs";
    pub const CHEST: &str = "chest";
    pub const HEAD: &str = "head";
    pub const BODY: &str = "body";
    pub const SADDLE: &str = "saddle";
}

/// What an entity wears and holds, by [`slot`] (one to eight slots).
pub fn equipment(id: i32, items: &[(&str, &ItemStack)]) -> Result<OutPacket> {
    let mut slots = Vec::with_capacity(items.len());
    for (slot, item) in items {
        let entry = Compound::new()
            .with("slot", *slot)
            .with("item", item_value(item)?);
        slots.push(Nbt::Compound(entry));
    }
    let value = Compound::new().with("entity_id", id).with("slots", slots);
    Ok(OutPacket::new("minecraft:set_equipment", value))
}

/// One slot of an open container (`container_id` 0 is the player's inventory).
pub fn container_slot(
    container_id: i32,
    state_id: i32,
    slot: i16,
    item: &ItemStack,
) -> Result<OutPacket> {
    let value = Compound::new()
        .with("container_id", container_id)
        .with("state_id", state_id)
        .with("slot", slot)
        .with("item", item_value(item)?);
    Ok(OutPacket::new("minecraft:container_set_slot", value))
}

/// All slots of an open container and the stack on the cursor.
pub fn container_content(
    container_id: i32,
    state_id: i32,
    items: &[ItemStack],
    carried: &ItemStack,
) -> Result<OutPacket> {
    let items = items.iter().map(item_value).collect::<Result<Vec<_>>>()?;
    let value = Compound::new()
        .with("container_id", container_id)
        .with("state_id", state_id)
        .with("items", items)
        .with("carried", item_value(carried)?);
    Ok(OutPacket::new("minecraft:container_set_content", value))
}

/// Player list (tab list) entries: [`PlayerInfo::add`] for new players (with name and skin),
/// then what to change of every entry.
pub fn player_info() -> PlayerInfo {
    PlayerInfo {
        actions: Vec::new(),
        entries: Vec::new(),
    }
}

/// [`player_info`] being built.
#[derive(Clone, Debug, Default)]
#[must_use]
pub struct PlayerInfo {
    actions: Vec<&'static str>,
    entries: Vec<Compound>,
}

impl PlayerInfo {
    fn action(&mut self, action: &'static str) {
        if !self.actions.contains(&action) {
            self.actions.push(action);
        }
    }

    fn entry(&mut self, id: Uuid) -> &mut Compound {
        let uuid = Nbt::uuid(id);
        let i = self.entries.iter().position(|e| e.get("id") == Some(&uuid));
        let i = i.unwrap_or_else(|| {
            self.entries.push(Compound::new().with("id", uuid));
            self.entries.len() - 1
        });
        &mut self.entries[i]
    }

    /// A new entry with a name and skin properties (`textures`; empty for the default skin).
    pub fn add(
        mut self,
        id: Uuid,
        name: &str,
        properties: &[(&str, &str, Option<&str>)],
    ) -> PlayerInfo {
        self.action("add_player");
        let properties = properties
            .iter()
            .map(|(n, v, s)| {
                let mut p = Compound::new().with("name", *n).with("value", *v);
                if let Some(s) = s {
                    p.insert("signature", *s);
                }
                Nbt::Compound(p)
            })
            .collect::<Vec<_>>();
        let e = self.entry(id);
        e.insert("name", name);
        e.insert("properties", properties);
        self
    }

    /// Whether the entry is shown in the list.
    pub fn listed(mut self, id: Uuid, listed: bool) -> PlayerInfo {
        self.action("update_listed");
        self.entry(id).insert("listed", listed);
        self
    }

    /// The entry's game mode (`survival`, `creative`, `adventure`, `spectator`).
    pub fn game_mode(mut self, id: Uuid, mode: &str) -> PlayerInfo {
        self.action("update_game_mode");
        self.entry(id).insert("game_mode", mode);
        self
    }

    /// The entry's latency in milliseconds (its bars).
    pub fn latency(mut self, id: Uuid, millis: i32) -> PlayerInfo {
        self.action("update_latency");
        self.entry(id).insert("latency", millis);
        self
    }

    /// The name shown in the list; `None` shows the profile name.
    pub fn display_name(mut self, id: Uuid, name: Option<&Text>) -> Result<PlayerInfo> {
        self.action("update_display_name");
        let name = name.map(text_value).transpose()?;
        let e = self.entry(id);
        e.remove("display_name");
        if let Some(n) = name {
            e.insert("display_name", n);
        }
        Ok(self)
    }

    /// The entry's place in the list (higher first).
    pub fn list_order(mut self, id: Uuid, order: i32) -> PlayerInfo {
        self.action("update_list_order");
        self.entry(id).insert("list_order", order);
        self
    }

    /// The packet.
    pub fn build(self) -> OutPacket {
        let actions = self.actions.into_iter().map(Nbt::from).collect::<Vec<_>>();
        let entries = self
            .entries
            .into_iter()
            .map(Nbt::Compound)
            .collect::<Vec<_>>();
        let value = Compound::new()
            .with("actions", actions)
            .with("entries", entries);
        OutPacket::new("minecraft:player_info_update", value)
    }
}

/// Removes player list entries.
pub fn player_info_remove(ids: &[Uuid]) -> OutPacket {
    let ids = ids.iter().map(|id| Nbt::uuid(*id)).collect::<Vec<_>>();
    OutPacket::new(
        "minecraft:player_info_remove",
        Compound::new().with("ids", ids),
    )
}

/// A new scoreboard objective (or a change of one with `change`); `hearts` shows scores as
/// hearts in the player list.
pub fn objective(name: &str, display_name: &Text, hearts: bool, change: bool) -> Result<OutPacket> {
    let action = Compound::new()
        .with("method", if change { "change" } else { "add" })
        .with("display_name", text_value(display_name)?)
        .with("render_type", if hearts { "hearts" } else { "integer" });
    let value = Compound::new().with("name", name).with("action", action);
    Ok(OutPacket::new("minecraft:set_objective", value))
}

/// Removes a scoreboard objective.
pub fn objective_remove(name: &str) -> OutPacket {
    let value = Compound::new()
        .with("name", name)
        .with("action", Compound::new().with("method", "remove"));
    OutPacket::new("minecraft:set_objective", value)
}

/// Shows an objective in a display slot (0 list, 1 sidebar, 2 below name, 3.. team colours);
/// an empty name clears the slot.
pub fn display_objective(slot: i32, objective: &str) -> OutPacket {
    let value = Compound::new()
        .with("slot", slot)
        .with("objective", objective);
    OutPacket::new("minecraft:set_display_objective", value)
}

/// The score of `owner` in an objective, shown as `display` instead of the number when given.
pub fn score(
    owner: &str,
    objective: &str,
    score: i32,
    display: Option<&Text>,
) -> Result<OutPacket> {
    let mut value = Compound::new()
        .with("owner", owner)
        .with("objective", objective)
        .with("score", score);
    if let Some(d) = display {
        value.insert("display", text_value(d)?);
    }
    Ok(OutPacket::new("minecraft:set_score", value))
}

/// Removes the score of `owner` in an objective, or in all with `None`.
pub fn reset_score(owner: &str, objective: Option<&str>) -> OutPacket {
    let mut value = Compound::new().with("owner", owner);
    if let Some(o) = objective {
        value.insert("objective", o);
    }
    OutPacket::new("minecraft:reset_score", value)
}

/// Entity data (metadata) of an entity, item by item.
pub fn entity_data(id: i32) -> EntityData {
    EntityData {
        id,
        items: Vec::new(),
    }
}

/// [`entity_data`] being built. Items go by index and serializer type (`byte`, `int`, `float`,
/// `component`, `item_stack`, `block_state`, `pose`, `vector3`, `quaternion`, …); the named
/// setters know the index of all entities' and display entities' items.
#[derive(Clone, Debug)]
#[must_use]
pub struct EntityData {
    id: i32,
    items: Vec<Compound>,
}

impl EntityData {
    /// An item (replacing one of the same index); `None` writes an absent optional value.
    pub fn item(mut self, index: u8, kind: &str, value: Option<Nbt>) -> EntityData {
        let mut c = Compound::new()
            .with("index", i16::from(index))
            .with("type", kind);
        if let Some(v) = value {
            c.insert("value", v);
        }
        let index = Nbt::Short(i16::from(index));
        match self
            .items
            .iter_mut()
            .find(|i| i.get("index") == Some(&index))
        {
            Some(old) => *old = c,
            None => self.items.push(c),
        }
        self
    }

    /// The flags of all entities (index 0): 1 on fire, 2 crouching, 8 sprinting, 16 swimming,
    /// 32 invisible, 64 glowing, 128 gliding. Replaces [`Self::glowing`] and
    /// [`Self::invisible`] set before.
    pub fn flags(self, flags: u8) -> EntityData {
        self.item(0, "byte", Some(Nbt::Byte(flags.cast_signed())))
    }

    fn flag(self, bit: u8, on: bool) -> EntityData {
        let index = Nbt::Short(0);
        let old = self
            .items
            .iter()
            .find(|i| i.get("index") == Some(&index))
            .and_then(|i| i.get("value")?.as_i64())
            .and_then(|v| i8::try_from(v).ok())
            .map_or(0, i8::cast_unsigned);
        self.flags(if on { old | bit } else { old & !bit })
    }

    /// Glowing outline (a flag of index 0; the other flags stay as set here, else off).
    pub fn glowing(self, on: bool) -> EntityData {
        self.flag(0x40, on)
    }

    /// Invisible (a flag of index 0, like [`Self::glowing`]).
    pub fn invisible(self, on: bool) -> EntityData {
        self.flag(0x20, on)
    }

    /// The custom name; `None` removes it.
    pub fn custom_name(self, name: Option<&Text>) -> Result<EntityData> {
        let value = name.map(text_value).transpose()?;
        Ok(self.item(2, "optional_component", value))
    }

    /// Whether the custom name is always shown.
    pub fn custom_name_visible(self, on: bool) -> EntityData {
        self.item(3, "boolean", Some(on.into()))
    }

    /// Silent.
    pub fn silent(self, on: bool) -> EntityData {
        self.item(4, "boolean", Some(on.into()))
    }

    /// Without gravity.
    pub fn no_gravity(self, on: bool) -> EntityData {
        self.item(5, "boolean", Some(on.into()))
    }

    /// The pose (`standing`, `crouching`, `sleeping`, `swimming`, `sitting`, …).
    pub fn pose(self, pose: &str) -> EntityData {
        self.item(6, "pose", Some(pose.into()))
    }

    /// Display entities: ticks until the interpolation starts.
    pub fn display_interpolation_delay(self, ticks: i32) -> EntityData {
        self.item(8, "int", Some(ticks.into()))
    }

    /// Display entities: the transformation's interpolation in ticks.
    pub fn display_interpolation_duration(self, ticks: i32) -> EntityData {
        self.item(9, "int", Some(ticks.into()))
    }

    /// Display entities: the teleport interpolation in ticks.
    pub fn display_teleport_duration(self, ticks: i32) -> EntityData {
        self.item(10, "int", Some(ticks.into()))
    }

    /// Display entities: translation.
    pub fn display_translation(self, v: [f32; 3]) -> EntityData {
        self.item(
            11,
            "vector3",
            Some(Nbt::List(v.iter().map(|f| Nbt::Float(*f)).collect())),
        )
    }

    /// Display entities: scale.
    pub fn display_scale(self, v: [f32; 3]) -> EntityData {
        self.item(
            12,
            "vector3",
            Some(Nbt::List(v.iter().map(|f| Nbt::Float(*f)).collect())),
        )
    }

    /// Display entities: the left rotation as a quaternion `[x, y, z, w]`.
    pub fn display_left_rotation(self, q: [f32; 4]) -> EntityData {
        self.item(
            13,
            "quaternion",
            Some(Nbt::List(q.iter().map(|f| Nbt::Float(*f)).collect())),
        )
    }

    /// Display entities: the right rotation as a quaternion `[x, y, z, w]`.
    pub fn display_right_rotation(self, q: [f32; 4]) -> EntityData {
        self.item(
            14,
            "quaternion",
            Some(Nbt::List(q.iter().map(|f| Nbt::Float(*f)).collect())),
        )
    }

    /// Display entities: billboard (0 fixed, 1 vertical, 2 horizontal, 3 center).
    pub fn display_billboard(self, billboard: u8) -> EntityData {
        self.item(15, "byte", Some(Nbt::Byte(billboard.cast_signed())))
    }

    /// Display entities: brightness override (`block << 4 | sky << 20`, -1 for none).
    pub fn display_brightness(self, packed: i32) -> EntityData {
        self.item(16, "int", Some(packed.into()))
    }

    /// Display entities: view range.
    pub fn display_view_range(self, range: f32) -> EntityData {
        self.item(17, "float", Some(range.into()))
    }

    /// Display entities: shadow radius and strength.
    pub fn display_shadow(self, radius: f32, strength: f32) -> EntityData {
        self.item(18, "float", Some(radius.into()))
            .item(19, "float", Some(strength.into()))
    }

    /// Display entities: culling width and height.
    pub fn display_size(self, width: f32, height: f32) -> EntityData {
        self.item(20, "float", Some(width.into()))
            .item(21, "float", Some(height.into()))
    }

    /// Display entities: the glow colour (RGB, -1 for the team colour).
    pub fn display_glow_color(self, rgb: i32) -> EntityData {
        self.item(22, "int", Some(rgb.into()))
    }

    /// Text displays: the text.
    pub fn display_text(self, text: &Text) -> Result<EntityData> {
        Ok(self.item(23, "component", Some(text_value(text)?)))
    }

    /// Text displays: the line width.
    pub fn display_line_width(self, width: i32) -> EntityData {
        self.item(24, "int", Some(width.into()))
    }

    /// Text displays: the background colour (ARGB).
    pub fn display_background(self, argb: i32) -> EntityData {
        self.item(25, "int", Some(argb.into()))
    }

    /// Text displays: the text's opacity.
    pub fn display_text_opacity(self, opacity: u8) -> EntityData {
        self.item(26, "byte", Some(Nbt::Byte(opacity.cast_signed())))
    }

    /// Text displays: 1 shadow, 2 see through, 4 default background, 8 left, 16 right.
    pub fn display_text_flags(self, flags: u8) -> EntityData {
        self.item(27, "byte", Some(Nbt::Byte(flags.cast_signed())))
    }

    /// Item displays: the item.
    pub fn display_item(self, item: &ItemStack) -> Result<EntityData> {
        Ok(self.item(23, "item_stack", Some(item_value(item)?)))
    }

    /// Item displays: the display context (0 none, 1 third person left hand, … 8 fixed).
    pub fn display_item_context(self, context: u8) -> EntityData {
        self.item(24, "byte", Some(Nbt::Byte(context.cast_signed())))
    }

    /// Block displays: the block state (`minecraft:oak_stairs[facing=east]`).
    pub fn display_block(self, state: &str) -> EntityData {
        self.item(23, "block_state", Some(state.into()))
    }

    /// The packet.
    pub fn build(self) -> OutPacket {
        let items = self
            .items
            .into_iter()
            .map(Nbt::Compound)
            .collect::<Vec<_>>();
        let value = Compound::new()
            .with("entity_id", self.id)
            .with("items", items);
        OutPacket::new("minecraft:set_entity_data", value)
    }
}
