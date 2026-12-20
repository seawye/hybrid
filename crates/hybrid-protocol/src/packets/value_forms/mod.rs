//! Value forms ([`crate::value`]) of packets with hand-written codecs and of the types in
//! packets that `#[derive(Packet)]` cannot see into.

use hybrid_nbt::{Compound, List, Tag};

use super::play::clientbound::NumberFormat;
use super::play::clientbound::{
    ContainerSetContent, ContainerSetSlot, GameMode, ObjectiveAction, ObjectiveParameters,
    PlayerInfoEntry, PlayerInfoUpdate, PositionMoveRotation, SetCursorItem, SetEquipment,
    SetPlayerInventory, SoundEvent, TeamAction, TeamParameters, info_action,
};
use super::play::serverbound::{Hand, MoveFlags};
use crate::codec::{Error, Result};
use crate::text::{Component, Style};
use crate::value::{Names, PacketFields, PacketValue, get, int, put, variant_of, variant_tag};

mod chat;
mod commands;
mod config;
mod play;
mod recipes;
mod world;

crate::value_enum!(Hand { MainHand, OffHand });
crate::value_enum!(GameMode {
    Survival,
    Creative,
    Adventure,
    Spectator
});
crate::value_struct!(MoveFlags {
    on_ground,
    horizontal_collision
});
crate::value_struct!(PositionMoveRotation {
    position,
    delta,
    y_rot,
    x_rot
});
crate::value_packet!(ContainerSetContent {
    container_id,
    state_id,
    items,
    carried
});
crate::value_packet!(ContainerSetSlot {
    container_id,
    state_id,
    slot,
    item
});
crate::value_packet!(SetCursorItem { item });
crate::value_packet!(SetPlayerInventory { slot, item });

fn compound(tag: &Tag) -> Result<&Compound> {
    tag.as_compound()
        .ok_or(Error::Invalid("expected a compound"))
}

/// A compound of an enum variant with data: `{type: name, ..}`.
fn typed(name: &str) -> Compound {
    Compound::new().with("type", name)
}

/// The variant name of a [`typed`] compound.
fn kind(c: &Compound) -> Result<&str> {
    c.get("type")
        .and_then(Tag::as_str)
        .ok_or(Error::Invalid("missing field type"))
}

/// A field that may be left out, with its default.
fn get_or<T: PacketValue>(c: &Compound, name: &str, default: T, names: Names<'_>) -> Result<T> {
    c.get(name).map_or(Ok(default), |t| T::from_tag(t, names))
}

impl PacketValue for SoundEvent {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        crate::value::registry_to_tag(
            hybrid_data::names::registry::SOUND_EVENT,
            i64::from(self.0),
            names,
        )
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let id = crate::value::registry_from_tag(
            hybrid_data::names::registry::SOUND_EVENT,
            tag,
            names,
        )?;
        i32::try_from(id)
            .map(SoundEvent)
            .map_err(|_| Error::Invalid("sound event"))
    }
}

/// `EquipmentSlot` in wire order.
const EQUIPMENT_SLOTS: &[&str] = &[
    "MainHand", "OffHand", "Feet", "Legs", "Chest", "Head", "Body", "Saddle",
];

impl PacketFields for SetEquipment {
    fn to_value(&self, names: Names<'_>) -> Compound {
        let mut c = Compound::new();
        c.insert("entity_id", Tag::Int(self.entity_id));
        let slots = self.slots.iter().map(|(slot, item)| {
            Tag::Compound(
                Compound::new()
                    .with("slot", variant_tag(EQUIPMENT_SLOTS, i32::from(*slot)))
                    .with("item", item.to_tag(names)),
            )
        });
        c.insert("slots", List(slots.collect()));
        c
    }

    fn from_value(c: &Compound, names: Names<'_>) -> Result<Self> {
        let entity_id = get(c, "entity_id", "missing field entity_id", names)?;
        let Some(Tag::List(list)) = c.get("slots") else {
            return Err(Error::Invalid("missing field slots"));
        };
        if list.0.is_empty() || list.0.len() > EQUIPMENT_SLOTS.len() {
            return Err(Error::Invalid("equipment slot count"));
        }
        let mut slots = Vec::with_capacity(list.0.len());
        for entry in &list.0 {
            let e = compound(entry)?;
            let slot = e
                .get("slot")
                .and_then(|t| variant_of(t, EQUIPMENT_SLOTS))
                .and_then(|i| u8::try_from(i).ok())
                .ok_or(Error::Invalid("equipment slot"))?;
            slots.push((slot, get(e, "item", "missing field item", names)?));
        }
        Ok(SetEquipment { entity_id, slots })
    }

    fn wire_fields() -> Vec<&'static str> {
        Vec::new()
    }
}

/// The [`info_action`] bits by name, in bit order.
const INFO_ACTIONS: &[&str] = &[
    "AddPlayer",
    "InitializeChat",
    "UpdateGameMode",
    "UpdateListed",
    "UpdateLatency",
    "UpdateDisplayName",
    "UpdateListOrder",
    "UpdateHat",
];

fn info_entry_to_tag(e: &PlayerInfoEntry, actions: u8, names: Names<'_>) -> Tag {
    let mut c = Compound::new();
    put(&mut c, "id", &e.id, names);
    let has = |bit: u8| actions & bit != 0;
    if has(info_action::ADD_PLAYER) {
        let profile = e.profile.clone().unwrap_or_default();
        put(&mut c, "name", &profile.name, names);
        put(&mut c, "properties", &profile.properties, names);
    }
    if has(info_action::INITIALIZE_CHAT)
        && let Some(s) = &e.chat_session
    {
        let session = Compound::new()
            .with("session_id", s.session_id.to_tag(names))
            .with("expires_at", Tag::Long(s.expires_at))
            .with("public_key", s.public_key.to_tag(names))
            .with("key_signature", s.key_signature.to_tag(names));
        c.insert("chat_session", session);
    }
    if has(info_action::UPDATE_GAME_MODE) {
        put(&mut c, "game_mode", &e.game_mode, names);
    }
    if has(info_action::UPDATE_LISTED) {
        put(&mut c, "listed", &e.listed, names);
    }
    if has(info_action::UPDATE_LATENCY) {
        put(&mut c, "latency", &e.latency, names);
    }
    if has(info_action::UPDATE_DISPLAY_NAME) {
        put(&mut c, "display_name", &e.display_name, names);
    }
    if has(info_action::UPDATE_LIST_ORDER) {
        put(&mut c, "list_order", &e.list_order, names);
    }
    if has(info_action::UPDATE_HAT) {
        put(&mut c, "show_hat", &e.show_hat, names);
    }
    Tag::Compound(c)
}

fn info_entry_from_tag(tag: &Tag, names: Names<'_>) -> Result<PlayerInfoEntry> {
    let c = compound(tag)?;
    let id = get(c, "id", "missing field id", names)?;
    let profile = match c.get("name") {
        Some(name) => Some(crate::types::GameProfile {
            id,
            name: String::from_tag(name, names)?,
            properties: get_or(c, "properties", Vec::new(), names)?,
        }),
        None => None,
    };
    let chat_session = match c.get("chat_session") {
        Some(t) => {
            let s = compound(t)?;
            Some(super::play::clientbound::ChatSession {
                session_id: get(s, "session_id", "missing field session_id", names)?,
                expires_at: get(s, "expires_at", "missing field expires_at", names)?,
                public_key: get(s, "public_key", "missing field public_key", names)?,
                key_signature: get(s, "key_signature", "missing field key_signature", names)?,
            })
        }
        None => None,
    };
    Ok(PlayerInfoEntry {
        id,
        profile,
        chat_session,
        game_mode: get_or(c, "game_mode", GameMode::Survival, names)?,
        listed: get_or(c, "listed", false, names)?,
        latency: get_or(c, "latency", 0, names)?,
        display_name: get(c, "display_name", "", names)?,
        list_order: get_or(c, "list_order", 0, names)?,
        show_hat: get_or(c, "show_hat", false, names)?,
    })
}

impl PacketFields for PlayerInfoUpdate {
    fn to_value(&self, names: Names<'_>) -> Compound {
        let actions = INFO_ACTIONS
            .iter()
            .zip(0u8..)
            .filter(|&(_, bit)| self.actions & (1 << bit) != 0)
            .map(|(name, _)| Tag::String(crate::value::snake_name(name)));
        let entries = self
            .entries
            .iter()
            .map(|e| info_entry_to_tag(e, self.actions, names));
        Compound::new()
            .with("actions", List(actions.collect()))
            .with("entries", List(entries.collect()))
    }

    fn from_value(c: &Compound, names: Names<'_>) -> Result<Self> {
        let Some(Tag::List(list)) = c.get("actions") else {
            return Err(Error::Invalid("missing field actions"));
        };
        let mut actions = 0u8;
        for a in &list.0 {
            let bit = variant_of(a, INFO_ACTIONS)
                .and_then(|i| u32::try_from(i).ok())
                .ok_or(Error::Invalid("player info action"))?;
            actions |= 1u8.checked_shl(bit).unwrap_or(0);
        }
        let Some(Tag::List(entries)) = c.get("entries") else {
            return Err(Error::Invalid("missing field entries"));
        };
        let entries = entries
            .0
            .iter()
            .map(|t| info_entry_from_tag(t, names))
            .collect::<Result<_>>()?;
        Ok(PlayerInfoUpdate { actions, entries })
    }

    fn wire_fields() -> Vec<&'static str> {
        Vec::new()
    }
}

impl PacketValue for NumberFormat {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let c = match self {
            Self::Blank => Compound::new().with("type", "blank"),
            Self::Styled(style) => Compound::new()
                .with("type", "styled")
                .with("style", style.to_nbt()),
            Self::Fixed(text) => Compound::new()
                .with("type", "fixed")
                .with("value", text.to_tag(names)),
        };
        Tag::Compound(c)
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        match c.get("type").and_then(Tag::as_str) {
            Some("blank") => Ok(Self::Blank),
            Some("styled") => {
                let style = c
                    .get("style")
                    .ok_or(Error::Invalid("missing field style"))?;
                Style::try_from_nbt(style)
                    .map(|s| Self::Styled(Box::new(s)))
                    .map_err(|_| Error::Invalid("number format style"))
            }
            Some("fixed") => Ok(Self::Fixed(Box::new(get(
                c,
                "value",
                "missing field value",
                names,
            )?))),
            _ => Err(Error::Invalid("number format type")),
        }
    }
}

const RENDER_TYPES: &[&str] = &["Integer", "Hearts"];

fn objective_parameters(c: &mut Compound, p: &ObjectiveParameters, names: Names<'_>) {
    put(c, "display_name", &p.display_name, names);
    c.insert("render_type", variant_tag(RENDER_TYPES, p.render_type));
    put(c, "number_format", &p.number_format, names);
}

fn objective_parameters_from(c: &Compound, names: Names<'_>) -> Result<ObjectiveParameters> {
    let render_type = match c.get("render_type") {
        Some(t) => variant_of(t, RENDER_TYPES)
            .and_then(|i| i32::try_from(i).ok())
            .ok_or(Error::Invalid("render type"))?,
        None => 0,
    };
    Ok(ObjectiveParameters {
        display_name: get(c, "display_name", "missing field display_name", names)?,
        render_type,
        number_format: get(c, "number_format", "", names)?,
    })
}

impl PacketValue for ObjectiveAction {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let mut c = Compound::new();
        match self {
            Self::Add(p) => {
                c.insert("method", "add");
                objective_parameters(&mut c, p, names);
            }
            Self::Remove => c.insert("method", "remove"),
            Self::Change(p) => {
                c.insert("method", "change");
                objective_parameters(&mut c, p, names);
            }
        }
        Tag::Compound(c)
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        match c.get("method").and_then(Tag::as_str) {
            Some("add") => Ok(Self::Add(Box::new(objective_parameters_from(c, names)?))),
            Some("remove") => Ok(Self::Remove),
            Some("change") => Ok(Self::Change(Box::new(objective_parameters_from(c, names)?))),
            _ => Err(Error::Invalid("objective method")),
        }
    }
}

/// `Team.Visibility` and `Team.CollisionRule` in wire order.
const VISIBILITY: &[&str] = &["Always", "Never", "HideForOtherTeams", "HideForOwnTeam"];
const COLLISION: &[&str] = &["Always", "Never", "PushOtherTeams", "PushOwnTeam"];
/// `ChatFormatting` colours in id order.
const COLORS: &[&str] = &[
    "Black",
    "DarkBlue",
    "DarkGreen",
    "DarkAqua",
    "DarkRed",
    "DarkPurple",
    "Gold",
    "Gray",
    "DarkGray",
    "Blue",
    "Green",
    "Aqua",
    "Red",
    "LightPurple",
    "Yellow",
    "White",
];

fn named(c: &Compound, name: &str, variants: &[&str], default: i32) -> Result<i32> {
    match c.get(name) {
        Some(t) => variant_of(t, variants)
            .and_then(|i| i32::try_from(i).ok())
            .ok_or(Error::Invalid("team option")),
        None => Ok(default),
    }
}

impl PacketValue for TeamParameters {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let mut c = Compound::new();
        put(&mut c, "display_name", &self.display_name, names);
        put(&mut c, "prefix", &self.prefix, names);
        put(&mut c, "suffix", &self.suffix, names);
        c.insert(
            "nametag_visibility",
            variant_tag(VISIBILITY, self.nametag_visibility),
        );
        c.insert(
            "collision_rule",
            variant_tag(COLLISION, self.collision_rule),
        );
        if let Some(color) = self.color {
            c.insert("color", variant_tag(COLORS, color));
        }
        c.insert("friendly_fire", Tag::Byte(i8::from(self.options & 1 != 0)));
        c.insert(
            "see_friendly_invisibles",
            Tag::Byte(i8::from(self.options & 2 != 0)),
        );
        Tag::Compound(c)
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        let flag = |name: &str| c.get(name).map_or(Ok(false), |t| int(t).map(|v| v != 0));
        let options =
            u8::from(flag("friendly_fire")?) | (u8::from(flag("see_friendly_invisibles")?) << 1);
        let color = match c.get("color") {
            Some(_) => Some(named(c, "color", COLORS, 0)?),
            None => None,
        };
        Ok(TeamParameters {
            display_name: get_or(c, "display_name", Component::text(String::new()), names)?,
            prefix: get_or(c, "prefix", Component::text(String::new()), names)?,
            suffix: get_or(c, "suffix", Component::text(String::new()), names)?,
            nametag_visibility: named(c, "nametag_visibility", VISIBILITY, 0)?,
            collision_rule: named(c, "collision_rule", COLLISION, 0)?,
            color,
            options,
        })
    }
}

impl PacketValue for TeamAction {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let mut c = Compound::new();
        let (method, parameters, players) = match self {
            Self::Add(p, players) => ("add", Some(p), Some(players)),
            Self::Remove => ("remove", None, None),
            Self::Change(p) => ("change", Some(p), None),
            Self::Join(players) => ("join", None, Some(players)),
            Self::Leave(players) => ("leave", None, Some(players)),
        };
        c.insert("method", method);
        if let Some(p) = parameters {
            c.insert("parameters", p.to_tag(names));
        }
        if let Some(players) = players {
            put(&mut c, "players", players, names);
        }
        Tag::Compound(c)
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        let parameters =
            || get::<Box<TeamParameters>>(c, "parameters", "missing field parameters", names);
        let players = || get_or(c, "players", Vec::new(), names);
        match c.get("method").and_then(Tag::as_str) {
            Some("add") => Ok(Self::Add(parameters()?, players()?)),
            Some("remove") => Ok(Self::Remove),
            Some("change") => Ok(Self::Change(parameters()?)),
            Some("join") => Ok(Self::Join(players()?)),
            Some("leave") => Ok(Self::Leave(players()?)),
            _ => Err(Error::Invalid("team method")),
        }
    }
}
