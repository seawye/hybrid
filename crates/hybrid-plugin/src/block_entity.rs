//! Typed views of block entities on [`BlockEntityMut`]: signs, containers, spawners, skulls
//! and banners, read from the block entity's NBT and written by merging SNBT into it as
//! `/data merge block` does. The generated properties and actions of a block position
//! ([`abi::blocks::block_prop`], [`abi::blocks::block_action`]) are methods of the same type.

use std::fmt::Write as _;

use hybrid_abi::{self as abi, Uuid};

use crate::data_holder::BlockEntityMut;
use crate::error::Result;
use crate::item::ItemStack;
use crate::nbt::{Compound, Nbt};
use crate::props::{BlockAction, Props};
use crate::raw;
use crate::text::Text;
use crate::value::Value;

/// One side of a sign: its four lines, dye colour and glow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignSide {
    /// The lines, top first.
    pub lines: [Text; 4],
    /// The dye colour (`"black"` by default, the names of `DyeColor`).
    pub color: String,
    /// Whether the text glows (a glow ink sac).
    pub glowing: bool,
}

impl Default for SignSide {
    fn default() -> SignSide {
        SignSide {
            lines: Default::default(),
            color: "black".to_owned(),
            glowing: false,
        }
    }
}

/// The settings of a monster spawner (`BaseSpawner`), in ticks and blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnerSettings {
    /// Ticks until the next spawn.
    pub delay: i16,
    /// The least ticks between two spawns (200 by default).
    pub min_spawn_delay: i16,
    /// The most ticks between two spawns (800 by default).
    pub max_spawn_delay: i16,
    /// How many entities it tries to spawn at once (4 by default).
    pub spawn_count: i16,
    /// How many entities of its type may be near before it stops (6 by default).
    pub max_nearby_entities: i16,
    /// How near a player must be for it to spawn (16 by default).
    pub required_player_range: i16,
    /// How far from it entities spawn (4 by default).
    pub spawn_range: i16,
}

impl Default for SpawnerSettings {
    fn default() -> SpawnerSettings {
        SpawnerSettings {
            delay: 20,
            min_spawn_delay: 200,
            max_spawn_delay: 800,
            spawn_count: 4,
            max_nearby_entities: 6,
            required_player_range: 16,
            spawn_range: 4,
        }
    }
}

/// The NBT names of [`SpawnerSettings`], in field order.
const SPAWNER_KEYS: [&str; 7] = [
    "Delay",
    "MinSpawnDelay",
    "MaxSpawnDelay",
    "SpawnCount",
    "MaxNearbyEntities",
    "RequiredPlayerRange",
    "SpawnRange",
];

impl SpawnerSettings {
    fn fields(&self) -> [i16; 7] {
        [
            self.delay,
            self.min_spawn_delay,
            self.max_spawn_delay,
            self.spawn_count,
            self.max_nearby_entities,
            self.required_player_range,
            self.spawn_range,
        ]
    }
}

/// A property of a game profile (the skin's `textures`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileProperty {
    /// Its name.
    pub name: String,
    /// Its value.
    pub value: String,
    /// Mojang's signature, if signed.
    pub signature: Option<String>,
}

/// The profile of a player head (`ResolvableProfile`): a name, an id or both, with the skin
/// properties.
#[derive(Clone, Debug, Default)]
pub struct SkullProfile {
    /// The player's name.
    pub name: Option<String>,
    /// The player's UUID.
    pub id: Option<Uuid>,
    /// The properties (the skin).
    pub properties: Vec<ProfileProperty>,
}

/// A pattern layer of a banner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BannerPattern {
    /// The pattern (`minecraft:stripe_top`); an inline pattern by its asset id.
    pub pattern: String,
    /// The dye colour (`"red"`).
    pub color: String,
}

impl Props for BlockEntityMut<'_> {
    fn prop(&self, prop: u32) -> Result<Value> {
        raw::blocks::prop(self.ctx, self.world, self.pos, prop).map(|v| Value::from_raw(&v))
    }

    fn set_prop(&self, prop: u32, value: &Value) -> Result<()> {
        raw::blocks::set_prop(self.ctx, self.world, self.pos, prop, &value.to_raw())
    }
}

impl BlockEntityMut<'_> {
    /// Does an action of the block ([`BlockAction`]'s constructors); what it writes.
    pub fn act(&self, action: &BlockAction) -> Result<Value> {
        raw::blocks::act(self.ctx, self.world, self.pos, &action.to_raw())
            .map(|v| Value::from_raw(&v))
    }

    /// Its data as an NBT tree.
    fn tree(&self) -> Result<Compound> {
        let bytes = raw::blocks::entity_nbt_bytes(self.ctx, self.world, self.pos)?;
        if bytes.is_empty() {
            return Ok(Compound::new());
        }
        Compound::from_bytes(&bytes)
    }

    /// Its custom name (`CustomName`), as a JSON text component.
    pub fn custom_name(&self) -> Result<Option<Text>> {
        Ok(self.tree()?.get("CustomName").map(text_of))
    }

    /// Names it (`CustomName`); [`set_clear_custom_name`](Self::set_clear_custom_name)
    /// removes the name.
    pub fn set_custom_name(&self, name: &Text) -> Result<()> {
        self.merge_nbt(&format!("{{CustomName:{}}}", snbt_text(name)))
    }

    /// One side of a sign or hanging sign (`front_text`, `back_text`); the lines as JSON
    /// text components.
    pub fn sign_side(&self, front: bool) -> Result<SignSide> {
        let tree = self.tree()?;
        let mut side = SignSide::default();
        let Some(text) = tree.get(side_key(front)) else {
            return Ok(side);
        };
        for (line, tag) in side
            .lines
            .iter_mut()
            .zip(text.get("messages").map(Field::list).unwrap_or_default())
        {
            *line = text_of(tag);
        }
        if let Some(color) = text.get("color").and_then(Nbt::as_str) {
            color.clone_into(&mut side.color);
        }
        side.glowing = text.get("has_glowing_text").and_then(Nbt::as_i64) == Some(1);
        Ok(side)
    }

    /// Sets one side of a sign or hanging sign; players near it see the new text.
    pub fn set_sign_side(&self, front: bool, side: &SignSide) -> Result<()> {
        let mut snbt = format!("{{{}:{{messages:[", side_key(front));
        for (i, line) in side.lines.iter().enumerate() {
            if i > 0 {
                snbt.push(',');
            }
            snbt.push_str(&snbt_text(line));
        }
        snbt.push_str("],color:");
        json_string(&mut snbt, &side.color);
        let _ = write!(snbt, ",has_glowing_text:{}}}}}", u8::from(side.glowing));
        self.merge_nbt(&snbt)
    }

    /// Whether a sign is waxed (no player can edit it).
    pub fn sign_waxed(&self) -> Result<bool> {
        Ok(self.tree()?.get("is_waxed").and_then(Nbt::as_i64) == Some(1))
    }

    /// Waxes a sign or takes its wax off.
    pub fn set_sign_waxed(&self, waxed: bool) -> Result<()> {
        self.merge_nbt(&format!("{{is_waxed:{}}}", u8::from(waxed)))
    }

    fn holder(&self) -> abi::inventories::Holder {
        abi::inventories::Holder {
            size: abi::size_of::<abi::inventories::Holder>(),
            kind: abi::inventories::holder::BLOCK_ENTITY,
            entity: Uuid::NIL,
            pos: self.pos,
            world: self.world,
            container: 0,
        }
    }

    /// The number of slots of a container (one half of a double chest);
    /// [`ErrorCode::NotFound`](crate::ErrorCode::NotFound) for a block that holds no items.
    pub fn container_size(&self) -> Result<u32> {
        raw::inventories::holder_size(self.ctx, &self.holder())
    }

    /// Copies of the stacks of a container (Bukkit's `getBlockInventory().getContents()`),
    /// empty stacks for empty slots. A chest whose loot was not rolled yet reads empty.
    pub fn contents(&self) -> Result<Vec<ItemStack>> {
        let holder = self.holder();
        let size = raw::inventories::holder_size(self.ctx, &holder)?;
        let mut out = vec![abi::item_stack::EMPTY; usize::try_from(size).unwrap_or(0)];
        raw::inventories::slots(self.ctx, &holder, 0, &mut out)?;
        Ok(out.into_iter().map(ItemStack::from_handle).collect())
    }

    /// Puts copies of `stacks` into the slots of a container from `first` on, as a hopper
    /// does (the loot rolls first, comparators update). No events.
    pub fn set_contents(&self, first: u32, stacks: &[ItemStack]) -> Result<()> {
        let handles: Vec<abi::ItemStack> = stacks.iter().map(ItemStack::handle).collect();
        raw::inventories::set_slots(self.ctx, &self.holder(), first, &handles)
    }

    /// The entity type a monster spawner spawns next (`SpawnData`), if it has one.
    pub fn spawned_type(&self) -> Result<Option<String>> {
        let tree = self.tree()?;
        let id = tree
            .get("SpawnData")
            .and_then(|d| d.get("entity"))
            .and_then(|e| e.get("id"))
            .and_then(Nbt::as_str);
        Ok(id.map(str::to_owned))
    }

    /// Sets the entity type a monster spawner spawns (Vanilla's `setEntityId`: the type of
    /// its next spawn; spawn potentials stay).
    pub fn set_spawned_type(&self, kind: &str) -> Result<()> {
        let mut snbt = String::from("{SpawnData:{entity:{id:");
        json_string(&mut snbt, kind);
        snbt.push_str("}}}");
        self.merge_nbt(&snbt)
    }

    /// The settings of a monster spawner; Vanilla's defaults for those it lacks.
    pub fn spawner(&self) -> Result<SpawnerSettings> {
        let tree = self.tree()?;
        let mut values = SpawnerSettings::default().fields();
        for (value, key) in values.iter_mut().zip(SPAWNER_KEYS) {
            if let Some(v) = tree.get(key).and_then(Nbt::as_i64) {
                *value = i16::try_from(v).unwrap_or(*value);
            }
        }
        let [
            delay,
            min_spawn_delay,
            max_spawn_delay,
            spawn_count,
            max_nearby_entities,
            required_player_range,
            spawn_range,
        ] = values;
        Ok(SpawnerSettings {
            delay,
            min_spawn_delay,
            max_spawn_delay,
            spawn_count,
            max_nearby_entities,
            required_player_range,
            spawn_range,
        })
    }

    /// Sets the settings of a monster spawner.
    pub fn set_spawner(&self, settings: &SpawnerSettings) -> Result<()> {
        let mut snbt = String::from("{");
        for (i, (key, value)) in SPAWNER_KEYS.iter().zip(settings.fields()).enumerate() {
            if i > 0 {
                snbt.push(',');
            }
            let _ = write!(snbt, "{key}:{value}s");
        }
        snbt.push('}');
        self.merge_nbt(&snbt)
    }

    /// The profile of a player head (`profile`), if it has one.
    pub fn skull_profile(&self) -> Result<Option<SkullProfile>> {
        let tree = self.tree()?;
        Ok(tree.get("profile").map(profile_of))
    }

    /// Sets the profile of a player head, replacing the old one;
    /// [`set_clear_profile`](Self::set_clear_profile) removes it.
    pub fn set_skull_profile(&self, profile: &SkullProfile) -> Result<()> {
        let mut snbt = String::from("{profile:{");
        let mut sep = "";
        if let Some(name) = &profile.name {
            snbt.push_str("name:");
            json_string(&mut snbt, name);
            sep = ",";
        }
        if let Some(id) = profile.id {
            let words = id.to_u128().to_be_bytes();
            let int =
                |i: usize| i32::from_be_bytes([words[i], words[i + 1], words[i + 2], words[i + 3]]);
            let _ = write!(
                snbt,
                "{sep}id:[I;{},{},{},{}]",
                int(0),
                int(4),
                int(8),
                int(12)
            );
            sep = ",";
        }
        let _ = write!(snbt, "{sep}properties:[");
        for (i, p) in profile.properties.iter().enumerate() {
            snbt.push_str(if i > 0 { ",{name:" } else { "{name:" });
            json_string(&mut snbt, &p.name);
            snbt.push_str(",value:");
            json_string(&mut snbt, &p.value);
            if let Some(signature) = &p.signature {
                snbt.push_str(",signature:");
                json_string(&mut snbt, signature);
            }
            snbt.push('}');
        }
        snbt.push_str("]}}");
        crate::props::set(self, abi::blocks::block_prop::CLEAR_PROFILE, true)?;
        self.merge_nbt(&snbt)
    }

    /// The pattern layers of a banner, bottom first.
    pub fn banner_patterns(&self) -> Result<Vec<BannerPattern>> {
        let tree = self.tree()?;
        let layers = tree.get("patterns").map(Field::list).unwrap_or_default();
        Ok(layers
            .iter()
            .filter_map(|layer| {
                let pattern = layer.get("pattern")?;
                let pattern = pattern
                    .as_str()
                    .or_else(|| pattern.get("asset_id").and_then(Nbt::as_str))?;
                Some(BannerPattern {
                    pattern: pattern.to_owned(),
                    color: layer.get("color").and_then(Nbt::as_str)?.to_owned(),
                })
            })
            .collect())
    }

    /// Replaces the pattern layers of a banner, bottom first.
    pub fn set_banner_patterns(&self, patterns: &[BannerPattern]) -> Result<()> {
        let mut snbt = String::from("{patterns:[");
        for (i, p) in patterns.iter().enumerate() {
            snbt.push_str(if i > 0 { ",{pattern:" } else { "{pattern:" });
            json_string(&mut snbt, &p.pattern);
            snbt.push_str(",color:");
            json_string(&mut snbt, &p.color);
            snbt.push('}');
        }
        snbt.push_str("]}");
        self.merge_nbt(&snbt)
    }
}

fn side_key(front: bool) -> &'static str {
    if front { "front_text" } else { "back_text" }
}

/// A text component of NBT as JSON.
fn text_of(tag: &Nbt) -> Text {
    let mut json = String::new();
    to_json(tag, &mut json);
    Text::json(json)
}

/// A text as SNBT: a JSON component is SNBT as it is, plain text a string.
fn snbt_text(text: &Text) -> String {
    if text.is_json() {
        return text.as_str().to_owned();
    }
    let mut out = String::new();
    json_string(&mut out, text.as_str());
    out
}

/// A `ResolvableProfile` of NBT: a name alone or a compound.
fn profile_of(tag: &Nbt) -> SkullProfile {
    if let Some(name) = tag.as_str() {
        return SkullProfile {
            name: Some(name.to_owned()),
            ..SkullProfile::default()
        };
    }
    let id = tag.get("id").and_then(Nbt::as_uuid);
    let properties = tag
        .get("properties")
        .map(Field::list)
        .unwrap_or_default()
        .iter()
        .filter_map(|p| {
            Some(ProfileProperty {
                name: p.get("name")?.as_str()?.to_owned(),
                value: p.get("value")?.as_str()?.to_owned(),
                signature: p.get("signature").and_then(Nbt::as_str).map(str::to_owned),
            })
        })
        .collect();
    SkullProfile {
        name: tag.get("name").and_then(Nbt::as_str).map(str::to_owned),
        id,
        properties,
    }
}

/// Entries and items of NBT values as the views read them.
trait Field {
    /// The entry of a compound.
    fn get(&self, name: &str) -> Option<&Nbt>;
    /// The items of a list (none for another value).
    fn list(&self) -> &[Nbt];
}

impl Field for Nbt {
    fn get(&self, name: &str) -> Option<&Nbt> {
        self.as_compound()?.get(name)
    }

    fn list(&self) -> &[Nbt] {
        self.as_list().unwrap_or_default()
    }
}

/// NBT as JSON, as a text component reads: bytes 0 and 1 (the flags) as booleans.
fn to_json(tag: &Nbt, out: &mut String) {
    fn list<T: ToString>(out: &mut String, items: &[T]) {
        let items: Vec<String> = items.iter().map(T::to_string).collect();
        out.push('[');
        out.push_str(&items.join(","));
        out.push(']');
    }
    match tag {
        Nbt::Byte(0) => out.push_str("false"),
        Nbt::Byte(1) => out.push_str("true"),
        Nbt::Byte(v) => out.push_str(&v.to_string()),
        Nbt::Short(v) => out.push_str(&v.to_string()),
        Nbt::Int(v) => out.push_str(&v.to_string()),
        Nbt::Long(v) => out.push_str(&v.to_string()),
        Nbt::Float(v) => out.push_str(&finite(f64::from(*v))),
        Nbt::Double(v) => out.push_str(&finite(*v)),
        Nbt::ByteArray(v) => list(out, v),
        Nbt::IntArray(v) => list(out, v),
        Nbt::LongArray(v) => list(out, v),
        Nbt::String(v) => json_string(out, v),
        Nbt::List(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                to_json(item, out);
            }
            out.push(']');
        }
        Nbt::Compound(entries) => {
            out.push('{');
            for (i, (name, value)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json_string(out, name);
                out.push(':');
                to_json(value, out);
            }
            out.push('}');
        }
    }
}

/// A number JSON can hold (0 for infinities and NaN).
fn finite(v: f64) -> String {
    if v.is_finite() {
        v.to_string()
    } else {
        "0".to_owned()
    }
}

/// A JSON (and SNBT) string literal.
fn json_string(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_components_of_nbt_turn_into_json() {
        let line = Compound::new()
            .with("text", "a\"")
            .with("bold", true)
            .with("ids", vec![1, -1]);
        let tag = Nbt::List(vec![Nbt::Compound(line), Nbt::from("b")]);
        assert_eq!(
            text_of(&tag).as_str(),
            r#"[{"text":"a\"","bold":true,"ids":[1,-1]},"b"]"#
        );
    }
}
