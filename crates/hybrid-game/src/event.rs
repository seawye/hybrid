//! Event payloads and their wire values, independent of the live world.

use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;
use hybrid_protocol::packets::play::clientbound::SoundSource;
use hybrid_protocol::text::Component;
mod kinds;
pub use kinds::EventKind;

/// The sound of a death, which hooks may change.
#[derive(Clone, Debug, PartialEq)]
pub struct DeathSound {
    /// The sound event; empty for none.
    pub name: String,
    /// Its category.
    pub source: SoundSource,
    /// Its volume.
    pub volume: f32,
    /// Its pitch.
    pub pitch: f32,
    /// Whether it plays.
    pub plays: bool,
}

impl DeathSound {
    /// Whether it is heard: it plays and is a sound event of the registry.
    pub fn audible(&self) -> bool {
        self.plays && hybrid_data::registry::SOUND_EVENT.id(&self.name).is_some()
    }
}

/// What becomes of a dead player's level and experience at its respawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LevelFate {
    /// They stay with the inventory.
    #[default]
    WithInventory,
    /// They stay (Bukkit's `setKeepLevel`).
    Keep,
    /// The player starts with these.
    Reset {
        /// The level.
        level: i32,
        /// The total experience.
        total: i32,
        /// Points given on top of both.
        points: i32,
    },
}

/// What a player's death does that hooks may change.
#[derive(Clone, Debug, PartialEq)]
pub struct Death {
    /// The player lives on: nothing of the death happens.
    pub cancelled: bool,
    /// The death message; `None` shows none.
    pub message: Option<Component>,
    /// The death message where the game rule shows none.
    pub hidden_message: Option<Component>,
    /// The text of the death screen in place of the death message.
    pub screen_message: Option<Component>,
    /// The player keeps its inventory (and its experience, see `levels`).
    pub keep_inventory: bool,
    /// What becomes of its level and experience.
    pub levels: LevelFate,
    /// What drops, for the hooks to read; empty while none listens.
    pub drops: Vec<crate::item::ItemStack>,
    /// Out: the stacks that drop in place of the inventory's.
    pub drops_out: Option<Vec<crate::item::ItemStack>>,
    /// The experience that drops, for the hooks to read.
    pub experience: i32,
    /// Out: the experience that drops in its place.
    pub experience_out: Option<i32>,
    /// The sound of the death.
    pub sound: DeathSound,
    /// The health of a player that lives on.
    pub revive_health: f64,
}

/// The death of a mob or armor stand, before anything of it happens.
#[derive(Clone, Debug, PartialEq)]
pub struct Dying {
    /// It lives on.
    pub cancelled: bool,
    /// The entity.
    pub entity: u128,
    /// Its type, e.g. `minecraft:zombie`.
    pub entity_type: &'static str,
    /// The entity responsible (0 for none).
    pub killer: u128,
    /// The damage type that kills it.
    pub damage_type: String,
    /// What it drops; a hook may replace it.
    pub drops: Vec<crate::item::ItemStack>,
    /// Whether a hook replaced the drops.
    pub drops_changed: bool,
    /// The experience it drops.
    pub experience: i32,
    /// The sound of the death.
    pub sound: DeathSound,
    /// The health it lives on with when cancelled.
    pub revive_health: f64,
}

/// A place in a world for [`Event::from`] and [`Event::to`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    /// The world index; `None` for the hooks' own world.
    pub world: Option<u32>,
    /// The position.
    pub pos: [f64; 3],
    /// Yaw in degrees.
    pub yaw: f32,
    /// Pitch in degrees.
    pub pitch: f32,
}

impl Place {
    /// A position in the hooks' own world.
    pub fn at(pos: hybrid_base::Vec3) -> Place {
        Place {
            world: None,
            pos: [pos.x, pos.y, pos.z],
            yaw: 0.0,
            pitch: 0.0,
        }
    }

    /// A position with a rotation in the hooks' own world.
    pub fn looking(pos: hybrid_base::Vec3, yaw: f32, pitch: f32) -> Place {
        Place {
            yaw,
            pitch,
            ..Place::at(pos)
        }
    }

    /// The position.
    pub fn vec(&self) -> hybrid_base::Vec3 {
        hybrid_base::Vec3::new(self.pos[0], self.pos[1], self.pos[2])
    }
}

/// A text a handler put in place of the event's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewText {
    /// Plain text.
    Plain(String),
    /// A JSON text component.
    Json(String),
}

impl NewText {
    /// As a text component (bad JSON becomes plain text).
    pub fn component(&self) -> Component {
        match self {
            NewText::Plain(s) => Component::text(s),
            NewText::Json(s) => serde_json::from_str::<serde_json::Value>(s)
                .map_or_else(|_| Component::text(s), |v| Component::from_json(&v)),
        }
    }

    /// The text as given.
    pub fn as_str(&self) -> &str {
        match self {
            NewText::Plain(s) | NewText::Json(s) => s,
        }
    }
}

/// Block positions as an event text (`x,y,z;x,y,z`; explosions and pistons).
pub fn positions_text<'a>(positions: impl Iterator<Item = &'a BlockPos>) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for p in positions {
        if !out.is_empty() {
            out.push(';');
        }
        let _ = write!(out, "{},{},{}", p.x, p.y, p.z);
    }
    out
}

/// Entity ids as an event text (`hex;hex`; bell raiders, raid waves).
pub fn ids_text(ids: impl Iterator<Item = u128>) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for id in ids {
        if !out.is_empty() {
            out.push(';');
        }
        let _ = write!(out, "{id:032x}");
    }
    out
}

/// The entity ids of an event text written as [`ids_text`] does.
pub fn parse_ids(text: &str) -> impl Iterator<Item = u128> + '_ {
    text.split(';')
        .filter_map(|p| u128::from_str_radix(p.trim(), 16).ok())
}

/// The block positions of an event text written as [`positions_text`] does; malformed entries
/// are skipped.
pub fn parse_positions(text: &str) -> impl Iterator<Item = BlockPos> + '_ {
    text.split(';').filter_map(|p| {
        let mut it = p.split(',').map(|n| n.trim().parse::<i32>());
        match (it.next(), it.next(), it.next(), it.next()) {
            (Some(Ok(x)), Some(Ok(y)), Some(Ok(z)), None) => Some(BlockPos::new(x, y, z)),
            _ => None,
        }
    })
}

/// A plugin event of a kind without its own hook method ([`EventKind`]).
/// The hook site fills what the kind documents; after [`crate::hooks::GameHooks::event`] the fields hold the
/// handlers' changes (`cancelled`, `to`, `amount`, `value`, `extra`, `flags`, `item_out`,
/// `text_out`) and the site applies what the kind allows.
#[derive(Clone, Debug)]
pub struct Event {
    /// The kind.
    pub kind: EventKind,
    /// Cancelled.
    pub cancelled: bool,
    /// The entity the event is about (0 for none).
    pub entity: u128,
    /// Its type, e.g. `minecraft:zombie`.
    pub entity_type: String,
    /// A second entity (0 for none).
    pub other: u128,
    /// Its type.
    pub other_type: String,
    /// A third entity (0 for none).
    pub source: u128,
    /// The player behind it (0 for none).
    pub player: u128,
    /// A code of the kind.
    pub cause: u32,
    /// An identifier of the kind.
    pub key: String,
    /// A second block state of the kinds that take one in `key`, in place of its text there
    /// (no text to build and parse again on hot paths).
    pub key_state: Option<BlockState>,
    /// A block.
    pub pos: BlockPos,
    /// A block state.
    pub state: Option<BlockState>,
    /// Where from.
    pub from: Place,
    /// Where to.
    pub to: Place,
    /// An item or a list of items as SNBT ([`item_snbt`], [`items_snbt`]).
    pub item: String,
    /// A second item as SNBT.
    pub other_item: String,
    /// A text.
    pub text: String,
    /// A number.
    pub amount: f64,
    /// An integer.
    pub value: i64,
    /// A second integer.
    pub extra: i64,
    /// Flags.
    pub flags: u32,
    /// Out: the item SNBT a handler put in place of `item` ([`parse_item`], [`parse_items`]).
    pub item_out: Option<String>,
    /// Out: the text a handler put in place of `text`.
    pub text_out: Option<NewText>,
    /// A list of entities (UUIDs), for the kinds about many.
    pub entities: Vec<u128>,
}

impl Event {
    /// An event of `kind` with everything else empty.
    pub fn new(kind: EventKind) -> Event {
        Event {
            kind,
            cancelled: false,
            entity: 0,
            entity_type: String::new(),
            other: 0,
            other_type: String::new(),
            source: 0,
            player: 0,
            cause: 0,
            key: String::new(),
            key_state: None,
            pos: BlockPos::new(0, 0, 0),
            state: None,
            from: Place::default(),
            to: Place::default(),
            item: String::new(),
            other_item: String::new(),
            text: String::new(),
            amount: 0.0,
            value: 0,
            extra: 0,
            flags: 0,
            item_out: None,
            text_out: None,
            entities: Vec::new(),
        }
    }
}

/// An item stack as SNBT (`{id:"minecraft:stone",count:3}`; `{}` for none).
pub fn item_snbt(stack: &crate::item::ItemStack) -> String {
    if stack.is_empty() {
        return "{}".to_owned();
    }
    hybrid_nbt::snbt::to_string(&hybrid_nbt::Tag::Compound(
        hybrid_item::item_nbt::stack_to_nbt(stack),
    ))
}

/// Item stacks as an SNBT list.
pub fn items_snbt<'a>(stacks: impl IntoIterator<Item = &'a crate::item::ItemStack>) -> String {
    let list = stacks
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|s| hybrid_nbt::Tag::Compound(hybrid_item::item_nbt::stack_to_nbt(s)))
        .collect();
    hybrid_nbt::snbt::to_string(&hybrid_nbt::Tag::List(hybrid_nbt::List(list)))
}

/// An item stack from SNBT (`{}` and unknown items: empty); `None` for bad SNBT.
pub fn parse_item(snbt: &str) -> Option<crate::item::ItemStack> {
    if snbt.trim().is_empty() {
        return Some(crate::item::ItemStack::EMPTY);
    }
    let c = hybrid_nbt::snbt::parse_compound(snbt).ok()?;
    if c.is_empty() {
        return Some(crate::item::ItemStack::EMPTY);
    }
    Some(hybrid_item::item_nbt::stack_from_nbt(&c))
}

/// Item stacks from an SNBT list (empty stacks dropped); `None` for bad SNBT.
pub fn parse_items(snbt: &str) -> Option<Vec<crate::item::ItemStack>> {
    if snbt.trim().is_empty() {
        return Some(Vec::new());
    }
    match hybrid_nbt::snbt::parse(snbt).ok()? {
        hybrid_nbt::Tag::List(list) => Some(
            list.0
                .iter()
                .filter_map(|t| match t {
                    hybrid_nbt::Tag::Compound(c) => Some(hybrid_item::item_nbt::stack_from_nbt(c)),
                    _ => None,
                })
                .filter(|s| !s.is_empty())
                .collect(),
        ),
        _ => None,
    }
}

/// The most experience a handler may set (`value` of [`EventKind::EntityDrops`]
/// and [`EventKind::EntityBreed`]): a few hundred orbs at most.
pub const MAX_EXPERIENCE: i64 = 1_000_000;

/// The most stacks a handler may put in place of drops (`item_out`).
pub const MAX_DROPS: usize = 256;

/// The most an explosion's radius may become by a handler (`amount` of
/// [`EventKind::EntityExplode`]); Vanilla's fireballs reach 127.
pub const MAX_EXPLOSION_RADIUS: f64 = 128.0;

/// A handler's experience (`value`), clamped to `0..=`[`MAX_EXPERIENCE`].
pub fn experience_value(value: i64) -> i32 {
    i32::try_from(value.clamp(0, MAX_EXPERIENCE)).unwrap_or(0)
}

/// The drops a handler put in place of an event's (`item_out`, an SNBT list): `None` when
/// it changed nothing or sent bad SNBT, else at most [`MAX_DROPS`] stacks.
pub fn drops_out(event: &Event) -> Option<Vec<crate::item::ItemStack>> {
    let mut items = parse_items(event.item_out.as_deref()?)?;
    items.truncate(MAX_DROPS);
    Some(items)
}

/// The details of a fishing rod action ([`crate::hooks::GameHooks::player_fish`]).
#[derive(Clone, Debug, Default)]
pub struct FishCatch {
    /// The bobber (0 before the cast).
    pub hook: u128,
    /// The entity hooked or the item caught (0 for none).
    pub caught: u128,
    /// The hand holding the rod (`hand`: 0 main, 1 off).
    pub hand: u32,
    /// The experience of a fish; changeable.
    pub experience: i32,
    /// The item caught.
    pub item: Option<crate::item::ItemStack>,
}

/// What a plugin goal sees of its mob.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GoalMob {
    /// The mob.
    pub mob: u128,
    /// Its position.
    pub pos: [f64; 3],
    /// Its yaw.
    pub yaw: f32,
    /// Its pitch.
    pub pitch: f32,
    /// Its health.
    pub health: f32,
    /// On the ground.
    pub on_ground: bool,
    /// Its navigation follows a path.
    pub navigating: bool,
    /// Its target (0 for none).
    pub target: u128,
    /// The target's position.
    pub target_pos: [f64; 3],
    /// The world's game time.
    pub game_time: i64,
}

/// What a plugin goal's tick makes its mob do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GoalAction {
    /// [`codes::goal_action`] bits.
    pub actions: u32,
    /// Where to walk.
    pub move_to: [f64; 3],
    /// Speed modifier.
    pub speed: f64,
    /// Where to look.
    pub look_at: [f64; 3],
    /// The new target (0 forgets it).
    pub target: u128,
}

/// One `BLOCK_PHYSICS` event of a batch ([`crate::hooks::GameHooks::physics_batch`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysicsEntry {
    /// The block that reacts.
    pub pos: BlockPos,
    /// Its state.
    pub state: BlockState,
    /// Out: a plugin cancelled it (the block keeps its state).
    pub cancelled: bool,
}

pub mod codes;
