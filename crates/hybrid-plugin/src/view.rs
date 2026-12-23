//! What single players see without changing the world: [`PlayerView`] for fake blocks, signs,
//! equipment, animations, a border of their own and hidden entities, [`FakeEntity`] for
//! entities only viewers see, [`TabEntry`] for player list entries.
//!
//! Kept views (fake entities, tab entries, borders, hidden entities) are sent again by the host
//! when a client loses them; one-shot views (blocks, signs, equipment, animations, the display)
//! last until the game sends its own state.

use std::fmt::Write as _;

use hybrid_abi::client::{
    self as raw_client, AnimationSpec, ClientBorder, FakeEntitySpec, LevelEventSpec, LookSpec,
    ShownEffect,
};
use hybrid_abi::players::{BlockChange, EquipmentItem, SignSpec, equipment_slot, sign_flag};
use hybrid_abi::{self as abi, BlockPos, Location, Uuid, Vec3, WorldHandle};

use crate::ctx::Ctx;
use crate::error::Result;
use crate::item::ItemStack;
use crate::key::Key;
use crate::player::Player;
use crate::raw;
use crate::text::Text;
use crate::world::BlockState;

/// The most block changes the host takes in one call.
const BLOCKS_PER_CALL: usize = 4096;

/// The players a view is shown to: one or several. Every call goes to each of them; a viewer
/// that is offline is skipped (one alone: `NOT_FOUND`). A view of nobody does nothing.
#[derive(Clone, Copy, Debug)]
pub struct PlayerView<'a> {
    viewers: Viewers<'a>,
}

#[derive(Clone, Copy, Debug)]
enum Viewers<'a> {
    One(Uuid),
    Many(&'a [Uuid]),
}

impl PlayerView<'static> {
    /// The view of one player.
    pub const fn of(player: Uuid) -> PlayerView<'static> {
        PlayerView {
            viewers: Viewers::One(player),
        }
    }

    /// The players whose entity is hidden from every other player by default
    /// ([`crate::prop::VISIBLE_BY_DEFAULT`] off), before the hiding of single viewers.
    pub fn hidden_by_default() -> Result<Vec<Uuid>> {
        raw::values(raw::players::hidden_by_default)
    }
}

impl<'a> PlayerView<'a> {
    /// The view of several players.
    pub const fn for_all(players: &'a [Uuid]) -> PlayerView<'a> {
        PlayerView {
            viewers: Viewers::Many(players),
        }
    }

    /// Its viewers.
    pub fn viewers(&self) -> &[Uuid] {
        match &self.viewers {
            Viewers::One(uuid) => std::slice::from_ref(uuid),
            Viewers::Many(uuids) => uuids,
        }
    }

    /// Calls `f` with the viewers, unless there are none (an empty list means "everyone" or
    /// "nearby" to the host).
    fn with_viewers(&self, f: impl FnOnce(&[Uuid]) -> Result<()>) -> Result<()> {
        let viewers = self.viewers();
        if viewers.is_empty() {
            return Ok(());
        }
        f(viewers)
    }

    /// Calls `f` for each viewer.
    fn each(&self, mut f: impl FnMut(Uuid) -> Result<()>) -> Result<()> {
        self.viewers().iter().try_for_each(|viewer| f(*viewer))
    }

    /// Shows a block state at a position instead of the world's (`sendBlockChange`).
    pub fn block(&self, pos: BlockPos, state: BlockState) -> Result<()> {
        self.blocks(&[(pos, state)])
    }

    /// Shows block states instead of the world's (`sendBlockChanges`); the next real change
    /// of a block, or its chunk sent again, shows the world's again.
    pub fn blocks(&self, changes: &[(BlockPos, BlockState)]) -> Result<()> {
        let changes: Vec<BlockChange> = changes
            .iter()
            .map(|(pos, state)| BlockChange {
                pos: *pos,
                state: state.0,
            })
            .collect();
        self.each(|viewer| {
            changes
                .chunks(BLOCKS_PER_CALL)
                .try_for_each(|part| raw::players::send_block_changes(viewer, part))
        })
    }

    /// Shows a sign's text at a block (`sendSignChange`); the client shows it only where it
    /// sees a sign of that kind.
    pub fn sign(&self, pos: BlockPos, sign: &Sign) -> Result<()> {
        let front: Vec<abi::Text> = sign.front.iter().map(Text::raw).collect();
        let back: Vec<abi::Text> = sign.back.iter().map(Text::raw).collect();
        let spec = SignSpec {
            size: abi::size_of::<SignSpec>(),
            front: abi::Items::new(&front),
            back: abi::Items::new(&back),
            color: abi::Str::new(&sign.color),
            flags: sign.flags(),
        };
        self.each(|viewer| raw::players::send_sign(viewer, pos, &spec))
    }

    /// Shows the data of a block entity (a banner's patterns, a skull's profile, ...): `kind`
    /// a block entity type, `nbt` its saved data as binary NBT, until the block changes.
    pub fn block_entity(&self, pos: BlockPos, kind: Key, nbt: &[u8]) -> Result<()> {
        self.each(|viewer| raw::client::show_block_entity(viewer, pos, kind.raw(), nbt))
    }

    /// Shows the breaking progress of a block (stage 0 to 9; `None` removes it) as seen from
    /// the entity with network id `source` (one progress per source).
    pub fn block_damage(
        &self,
        world: WorldHandle,
        pos: BlockPos,
        source: i32,
        stage: Option<u8>,
    ) -> Result<()> {
        let stage = stage.map_or(-1, i32::from);
        self.with_viewers(|v| raw::client::block_damage(world, pos, source, stage, v))
    }

    /// Plays a level event (Vanilla's `LevelEvent` id and data: a block's break particles, a
    /// door's sound, ...); `global` lets the viewers hear it wherever they are.
    pub fn level_event(
        &self,
        world: WorldHandle,
        pos: BlockPos,
        event: i32,
        data: i32,
        global: bool,
    ) -> Result<()> {
        let spec = LevelEventSpec {
            size: abi::size_of::<LevelEventSpec>(),
            pos,
            event,
            data,
            flags: if global {
                raw_client::level_event_flag::GLOBAL
            } else {
                0
            },
        };
        self.with_viewers(|v| raw::client::level_event(world, &spec, v))
    }

    /// Shows other equipment of an entity by its network id (`sendEquipmentChange`), until
    /// its equipment changes or it comes into view again.
    pub fn equipment(&self, entity: i32, equipment: &Equipment<'_>) -> Result<()> {
        let items = equipment.raw();
        self.each(|viewer| raw::players::send_equipment(viewer, entity, &items))
    }

    /// Plays an animation of the entity with network id `entity` (a fake entity's too).
    pub fn animate(&self, entity: i32, animation: Animation) -> Result<()> {
        let spec = animation.spec();
        self.with_viewers(|v| raw::client::animate(entity, &spec, v))
    }

    /// The hurt tilt of an entity, hit from `yaw` degrees relative to its view (0 = from the
    /// front; `sendHurtAnimation`).
    pub fn hurt(&self, entity: i32, yaw: f32) -> Result<()> {
        self.animate(entity, Animation::Hurt { yaw })
    }

    /// Shows an effect on the entity with network id `entity` (the viewer's own: in its HUD)
    /// for `duration` ticks (-1: infinite); `flags` are bits of `entities::effect_flag`.
    pub fn show_effect(
        &self,
        entity: i32,
        effect: Key,
        amplifier: u8,
        duration: i32,
        flags: u32,
    ) -> Result<()> {
        let spec = ShownEffect {
            size: abi::size_of::<ShownEffect>(),
            effect: effect.raw(),
            amplifier: i32::from(amplifier),
            duration,
            flags,
        };
        self.each(|viewer| raw::client::show_effect(viewer, entity, &spec))
    }

    /// No longer shows an effect on an entity.
    pub fn hide_effect(&self, entity: i32, effect: Key) -> Result<()> {
        self.each(|viewer| raw::client::hide_effect(viewer, entity, effect.raw()))
    }

    /// Hides an entity from the viewers (`hideEntity`), kept while they are online and until the
    /// entity leaves its world (a player: the server); a hidden player also leaves their player
    /// list. `ctx` must own each viewer.
    pub fn hide_entity(&self, ctx: &Ctx<'_>, entity: Uuid) -> Result<()> {
        self.each(|viewer| raw::players::set_entity_hidden(ctx, viewer, entity, true))
    }

    /// Shows an entity hidden with [`PlayerView::hide_entity`] or hidden by default again
    /// (`showEntity`). `ctx` must own each viewer.
    pub fn show_entity(&self, ctx: &Ctx<'_>, entity: Uuid) -> Result<()> {
        self.each(|viewer| raw::players::set_entity_hidden(ctx, viewer, entity, false))
    }

    /// Shows the viewers a world border of their own (`setWorldBorder`), kept over world
    /// changes and respawns; `None` shows their world's border again. It only shows: the
    /// world's border still applies.
    pub fn border(&self, border: Option<&Border>) -> Result<()> {
        let raw = border.map(Border::raw);
        self.each(|viewer| raw::client::set_border(viewer, raw.as_ref()))
    }

    /// Shows health, food and saturation until the game sends its own (`sendHealthUpdate`).
    pub fn health(&self, health: f32, food: i32, saturation: f32) -> Result<()> {
        self.each(|viewer| raw::client::show_health(viewer, health, food, saturation))
    }

    /// Shows the experience bar (progress 0 to 1), level and total until the game sends its
    /// own (`sendExperienceChange`).
    pub fn experience(&self, progress: f32, level: i32, total: i32) -> Result<()> {
        self.each(|viewer| raw::client::show_experience(viewer, progress, level, total))
    }

    /// The viewers see through the eyes of the entity with network id `entity`; their own id
    /// gives them their own eyes again.
    pub fn camera(&self, entity: i32) -> Result<()> {
        self.each(|viewer| raw::client::camera(viewer, entity))
    }

    /// Turns the viewers' eyes (`anchor`) towards a point (`lookAt`).
    pub fn look_at(&self, pos: Vec3, anchor: LookAnchor) -> Result<()> {
        self.look(LookSpec {
            size: abi::size_of::<LookSpec>(),
            flags: 0,
            anchor: anchor.raw(),
            pos,
            entity: 0,
            entity_anchor: 0,
        })
    }

    /// Turns the viewers' eyes (`anchor`) towards a point of an entity by its network id; the
    /// client follows it.
    pub fn look_at_entity(&self, anchor: LookAnchor, entity: i32, at: LookAnchor) -> Result<()> {
        self.look(LookSpec {
            size: abi::size_of::<LookSpec>(),
            flags: raw_client::look_flag::AT_ENTITY,
            anchor: anchor.raw(),
            pos: Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            entity,
            entity_anchor: at.raw(),
        })
    }

    fn look(&self, spec: LookSpec) -> Result<()> {
        self.each(|viewer| raw::client::look_at(viewer, &spec))
    }

    /// Clears the title; `reset` also its times.
    pub fn clear_title(&self, reset: bool) -> Result<()> {
        self.each(|viewer| raw::client::clear_title(viewer, reset))
    }

    /// Shows a screen over the whole view (`client::screen`: credits, demo, the elder
    /// guardian's curse).
    pub fn screen(&self, screen: u32) -> Result<()> {
        self.each(|viewer| raw::client::show_screen(viewer, screen))
    }

    /// Adds a tab list entry or changes the one with its UUID; kept over reconfigurations
    /// until removed.
    pub fn tab_entry(&self, entry: &TabEntry) -> Result<()> {
        let raw = entry.raw();
        self.with_viewers(|v| raw::client::tab_entry(&raw, v))
    }

    /// Removes a tab list entry of the plugin from the viewers.
    pub fn remove_tab_entry(&self, uuid: Uuid) -> Result<()> {
        self.with_viewers(|v| raw::client::tab_remove(uuid, v))
    }

    /// Lists or unlists an online player in the viewers' player list (`listPlayer` /
    /// `unlistPlayer`), kept while they are online.
    pub fn list_player(&self, player: Uuid, listed: bool) -> Result<()> {
        self.each(|viewer| raw::client::tab_listed(viewer, player, listed))
    }
}

impl Player {
    /// The view of this player only.
    pub fn view(&self) -> PlayerView<'static> {
        PlayerView::of(self.uuid())
    }

    /// The name chat messages show for the player (Bukkit's display name): what a plugin set
    /// with [`set_display_name`](Self::set_display_name), else its name as plain text without
    /// its team's format. From any thread, like [`info`](Self::info).
    pub fn display_name(&self) -> Result<Text> {
        raw::players::display_name(self.uuid()).map(Text::json)
    }

    /// Sets the name chat messages show for the player (Bukkit's `Player.displayName`) until it
    /// leaves; an empty text shows its name again. The player list keeps its own name
    /// ([`set_list_name`](Self::set_list_name)).
    pub fn set_display_name(&self, name: &Text) -> Result<()> {
        raw::players::set_display_name(self.uuid(), name)
    }

    /// The name everyone's player list shows for the player (`playerListName`): what a plugin
    /// set with [`set_list_name`](Self::set_list_name), else its name as plain text without its
    /// team's format. From any thread, like [`info`](Self::info).
    pub fn list_name(&self) -> Result<Text> {
        raw::players::list_name(self.uuid()).map(Text::json)
    }

    /// The name everyone's player list shows for the player, also for players that join
    /// later (`setPlayerListName`); an empty text shows its name again.
    pub fn set_list_name(&self, name: &Text) -> Result<()> {
        raw::players::set_list_name(self.uuid(), name)
    }

    /// The player's place in everyone's player list (`setPlayerListOrder`): higher first, 0
    /// by default.
    pub fn set_list_order(&self, order: i32) -> Result<()> {
        raw::players::set_list_order(self.uuid(), order)
    }
}

/// A sign's text as one player sees it ([`PlayerView::sign`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sign {
    front: Vec<Text>,
    back: Vec<Text>,
    color: String,
    glowing: bool,
    hanging: bool,
}

impl Sign {
    /// A sign with these lines on the front (up to four; missing ones are empty).
    pub fn front(lines: impl IntoIterator<Item = Text>) -> Sign {
        Sign {
            front: lines.into_iter().collect(),
            ..Sign::default()
        }
    }

    /// The lines of the back (up to four).
    #[must_use]
    pub fn back(mut self, lines: impl IntoIterator<Item = Text>) -> Sign {
        self.back = lines.into_iter().collect();
        self
    }

    /// The dye colour of the text of both sides (`red`, ...); black by default.
    #[must_use]
    pub fn color(mut self, dye: &str) -> Sign {
        dye.clone_into(&mut self.color);
        self
    }

    /// Whether the text glows.
    #[must_use]
    pub fn glowing(mut self, glowing: bool) -> Sign {
        self.glowing = glowing;
        self
    }

    /// Whether the client shows it on a hanging sign.
    #[must_use]
    pub fn hanging(mut self, hanging: bool) -> Sign {
        self.hanging = hanging;
        self
    }

    fn flags(&self) -> u32 {
        let mut flags = 0;
        if self.glowing {
            flags |= sign_flag::GLOWING;
        }
        if self.hanging {
            flags |= sign_flag::HANGING;
        }
        flags
    }
}

/// An equipment slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EquipmentSlot {
    /// The main hand.
    MainHand,
    /// The off hand.
    OffHand,
    /// Boots.
    Feet,
    /// Leggings.
    Legs,
    /// The chestplate.
    Chest,
    /// The helmet.
    Head,
    /// The body (horse and wolf armour, llama carpets).
    Body,
    /// The saddle.
    Saddle,
}

impl EquipmentSlot {
    /// The ABI value (`players::equipment_slot`).
    pub const fn raw(self) -> u32 {
        match self {
            EquipmentSlot::MainHand => equipment_slot::MAINHAND,
            EquipmentSlot::OffHand => equipment_slot::OFFHAND,
            EquipmentSlot::Feet => equipment_slot::FEET,
            EquipmentSlot::Legs => equipment_slot::LEGS,
            EquipmentSlot::Chest => equipment_slot::CHEST,
            EquipmentSlot::Head => equipment_slot::HEAD,
            EquipmentSlot::Body => equipment_slot::BODY,
            EquipmentSlot::Saddle => equipment_slot::SADDLE,
        }
    }
}

/// Stacks shown in equipment slots ([`PlayerView::equipment`], [`FakeEntity::equipment`]); the
/// host copies them. Slots left out keep what they show.
#[derive(Clone, Debug, Default)]
pub struct Equipment<'s> {
    items: Vec<(EquipmentSlot, &'s ItemStack)>,
}

impl<'s> Equipment<'s> {
    /// No slots.
    pub fn new() -> Equipment<'s> {
        Equipment::default()
    }

    /// Shows a stack in a slot (an empty stack: nothing).
    #[must_use]
    pub fn set(mut self, slot: EquipmentSlot, stack: &'s ItemStack) -> Equipment<'s> {
        self.items.retain(|(s, _)| *s != slot);
        self.items.push((slot, stack));
        self
    }

    fn raw(&self) -> Vec<EquipmentItem> {
        self.items
            .iter()
            .map(|(slot, stack)| EquipmentItem {
                slot: slot.raw(),
                stack: stack.handle(),
            })
            .collect()
    }
}

/// An animation of an entity ([`PlayerView::animate`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Animation {
    /// Swings the main hand.
    SwingMainHand,
    /// Swings the off hand.
    SwingOffHand,
    /// Leaves the bed; only for players (other entities can disconnect clients).
    WakeUp,
    /// The particles of a critical hit.
    CriticalHit,
    /// The particles of an enchanted hit.
    MagicCriticalHit,
    /// The hurt tilt, hit from `yaw` degrees relative to the entity's view (0 = the front).
    Hurt {
        /// Where the hit comes from.
        yaw: f32,
    },
    /// The entity picks up `amount` items of the item, orb or arrow with network id `target`;
    /// the client removes the picked up entity.
    Pickup {
        /// The network id of the entity picked up.
        target: i32,
        /// The number of items.
        amount: i32,
    },
    /// Vanilla's `EntityEvent` (the totem, love hearts, a death, ...).
    EntityEvent(u8),
}

impl Animation {
    fn spec(self) -> AnimationSpec {
        use raw_client::animation;
        let mut spec = AnimationSpec {
            size: abi::size_of::<AnimationSpec>(),
            kind: 0,
            target: 0,
            amount: 0,
            yaw: 0.0,
            data: 0,
        };
        spec.kind = match self {
            Animation::SwingMainHand => animation::SWING_MAIN_HAND,
            Animation::SwingOffHand => animation::SWING_OFF_HAND,
            Animation::WakeUp => animation::WAKE_UP,
            Animation::CriticalHit => animation::CRITICAL_HIT,
            Animation::MagicCriticalHit => animation::MAGIC_CRITICAL_HIT,
            Animation::Hurt { yaw } => {
                spec.yaw = yaw;
                animation::HURT
            }
            Animation::Pickup { target, amount } => {
                spec.target = target;
                spec.amount = amount;
                animation::PICKUP
            }
            Animation::EntityEvent(event) => {
                spec.data = i32::from(event);
                animation::ENTITY_EVENT
            }
        };
        spec
    }
}

/// A point of an entity to look from or at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LookAnchor {
    /// Its feet.
    Feet,
    /// Its eyes.
    Eyes,
}

impl LookAnchor {
    const fn raw(self) -> u32 {
        match self {
            LookAnchor::Feet => raw_client::look_anchor::FEET,
            LookAnchor::Eyes => raw_client::look_anchor::EYES,
        }
    }
}

/// A world border only its viewers see ([`PlayerView::border`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    /// Centre X.
    pub center_x: f64,
    /// Centre Z.
    pub center_z: f64,
    /// The diameter now.
    pub diameter: f64,
    /// The diameter it grows or shrinks to.
    pub target: f64,
    /// Ticks until it reaches `target`.
    pub lerp_ticks: i64,
    /// Warning distance in blocks.
    pub warning_blocks: i32,
    /// Warning time in seconds.
    pub warning_time: i32,
}

impl Border {
    /// A still border around a centre, with Vanilla's warnings (5 blocks, 15 seconds).
    pub const fn new(center_x: f64, center_z: f64, diameter: f64) -> Border {
        Border {
            center_x,
            center_z,
            diameter,
            target: diameter,
            lerp_ticks: 0,
            warning_blocks: 5,
            warning_time: 15,
        }
    }

    /// Grows or shrinks it to `target` within `ticks`.
    #[must_use]
    pub const fn resize_to(mut self, target: f64, ticks: i64) -> Border {
        self.target = target;
        self.lerp_ticks = ticks;
        self
    }

    /// Its warning distance in blocks and time in seconds.
    #[must_use]
    pub const fn warning(mut self, blocks: i32, seconds: i32) -> Border {
        self.warning_blocks = blocks;
        self.warning_time = seconds;
        self
    }

    fn raw(&self) -> ClientBorder {
        ClientBorder {
            size: abi::size_of::<ClientBorder>(),
            center_x: self.center_x,
            center_z: self.center_z,
            diameter: self.diameter,
            target: self.target,
            lerp_ticks: self.lerp_ticks,
            warning_blocks: self.warning_blocks,
            warning_time: self.warning_time,
        }
    }
}

/// An entity only its viewers see (a hologram, a packet NPC): no ticks, collisions or
/// saving. Dropping it removes it from every viewer; [`FakeEntity::into_id`] keeps it until
/// the plugin is disabled.
#[derive(Debug, PartialEq, Eq)]
pub struct FakeEntity {
    id: i32,
}

impl FakeEntity {
    /// A fake entity of a type (`minecraft:text_display`) at a place, to spawn with
    /// [`FakeSpawn::spawn`].
    pub fn builder<'n>(kind: Key, at: Location) -> FakeSpawn<'n> {
        FakeSpawn {
            kind,
            at,
            uuid: Uuid::NIL,
            nbt: &[],
            range: 0.0,
        }
    }

    /// Its network id, for animations, equipment and cameras.
    pub fn id(&self) -> i32 {
        self.id
    }

    /// Lets players see it while they are in its world within its range.
    pub fn show(&self, view: &PlayerView<'_>) -> Result<()> {
        view.with_viewers(|v| raw::client::fake_show(self.id, v, true))
    }

    /// Takes it from players.
    pub fn hide(&self, view: &PlayerView<'_>) -> Result<()> {
        view.with_viewers(|v| raw::client::fake_show(self.id, v, false))
    }

    /// Moves it, also into another world.
    pub fn move_to(&self, to: &Location) -> Result<()> {
        raw::client::fake_move(self.id, to)
    }

    /// Merges binary NBT into its data (as `/data merge entity`); its viewers see the change.
    pub fn merge_data(&self, nbt: &[u8]) -> Result<()> {
        raw::client::fake_data(self.id, nbt)
    }

    /// The stacks it shows in its equipment slots.
    pub fn equipment(&self, equipment: &Equipment<'_>) -> Result<()> {
        raw::client::fake_equipment(self.id, &equipment.raw())
    }

    /// Removes it from every viewer.
    pub fn remove(self) -> Result<()> {
        raw::client::fake_remove(self.into_id())
    }

    /// Gives up ownership: the entity stays until [`raw::client::fake_remove`] or the plugin
    /// is disabled.
    pub fn into_id(self) -> i32 {
        let id = self.id;
        std::mem::forget(self);
        id
    }
}

impl Drop for FakeEntity {
    fn drop(&mut self) {
        let _ = raw::client::fake_remove(self.id);
    }
}

/// A fake entity before it spawns ([`FakeEntity::builder`]).
#[derive(Clone, Copy, Debug)]
pub struct FakeSpawn<'n> {
    kind: Key,
    at: Location,
    uuid: Uuid,
    nbt: &'n [u8],
    range: f64,
}

impl<'n> FakeSpawn<'n> {
    /// Its UUID (random by default); a fake player takes the profile of the tab entry with
    /// this UUID.
    #[must_use]
    pub fn uuid(mut self, uuid: Uuid) -> FakeSpawn<'n> {
        self.uuid = uuid;
        self
    }

    /// Its data as binary NBT, as `/summon` takes it (`text`, `CustomName`, `item`, ...).
    #[must_use]
    pub fn nbt(mut self, nbt: &'n [u8]) -> FakeSpawn<'n> {
        self.nbt = nbt;
        self
    }

    /// The distance in blocks within which viewers see it; 0 (default) for the server's
    /// entity view distance.
    #[must_use]
    pub fn range(mut self, range: f64) -> FakeSpawn<'n> {
        self.range = range;
        self
    }

    /// Spawns it, seen by nobody yet ([`FakeEntity::show`]).
    pub fn spawn(&self) -> Result<FakeEntity> {
        let spec = FakeEntitySpec {
            size: abi::size_of::<FakeEntitySpec>(),
            kind: self.kind.raw(),
            uuid: self.uuid,
            at: self.at,
            nbt: abi::Bytes::new(self.nbt),
            range: self.range,
        };
        raw::client::fake_spawn(&spec).map(|id| FakeEntity { id })
    }
}

/// A tab list entry of the plugin ([`PlayerView::tab_entry`], [`TabEntry::show_everyone`]):
/// a line of the player list, or the profile (name, skin) of a fake player with its UUID.
#[derive(Clone, Debug)]
pub struct TabEntry {
    uuid: Uuid,
    name: String,
    properties: String,
    listed: bool,
    show_hat: bool,
    latency: i32,
    game_mode: u32,
    display_name: Text,
    order: i32,
}

impl TabEntry {
    /// A listed entry with a UUID (not an online player's) and a profile name (up to 16
    /// characters), no skin, survival, latency 0.
    pub fn new(uuid: Uuid, name: &str) -> TabEntry {
        TabEntry {
            uuid,
            name: name.to_owned(),
            properties: String::new(),
            listed: true,
            show_hat: true,
            latency: 0,
            game_mode: abi::game_mode::SURVIVAL,
            display_name: Text::default(),
            order: 0,
        }
    }

    /// Its UUID.
    pub fn uuid(&self) -> Uuid {
        self.uuid
    }

    /// The skin: the `textures` property's value and signature, as a profile lookup gives
    /// them.
    #[must_use]
    pub fn skin(mut self, value: &str, signature: Option<&str>) -> TabEntry {
        self.properties = textures_json(value, signature);
        self
    }

    /// The profile properties as a JSON array of `{"name", "value", "signature"}`.
    #[must_use]
    pub fn properties(mut self, json: &str) -> TabEntry {
        json.clone_into(&mut self.properties);
        self
    }

    /// Whether the list shows it (an unlisted entry still gives a fake player its skin).
    #[must_use]
    pub fn listed(mut self, listed: bool) -> TabEntry {
        self.listed = listed;
        self
    }

    /// Whether the skin's hat layer shows.
    #[must_use]
    pub fn show_hat(mut self, show: bool) -> TabEntry {
        self.show_hat = show;
        self
    }

    /// The latency in milliseconds (the bars).
    #[must_use]
    pub fn latency(mut self, millis: i32) -> TabEntry {
        self.latency = millis;
        self
    }

    /// The game mode (`abi::game_mode`; spectators are listed last and greyed).
    #[must_use]
    pub fn game_mode(mut self, mode: u32) -> TabEntry {
        self.game_mode = mode;
        self
    }

    /// The name the list shows instead of the profile name.
    #[must_use]
    pub fn display_name(mut self, name: Text) -> TabEntry {
        self.display_name = name;
        self
    }

    /// Its place in the list: higher first.
    #[must_use]
    pub fn order(mut self, order: i32) -> TabEntry {
        self.order = order;
        self
    }

    /// Shows it to every player, also to those that join later.
    pub fn show_everyone(&self) -> Result<()> {
        raw::client::tab_entry(&self.raw(), &[])
    }

    /// Removes the entry with a UUID from every player and frees it.
    pub fn remove_everywhere(uuid: Uuid) -> Result<()> {
        raw::client::tab_remove(uuid, &[])
    }

    fn raw(&self) -> raw_client::TabEntry {
        let mut flags = 0;
        if self.listed {
            flags |= raw_client::tab_flag::LISTED;
        }
        if self.show_hat {
            flags |= raw_client::tab_flag::SHOW_HAT;
        }
        raw_client::TabEntry {
            size: abi::size_of::<raw_client::TabEntry>(),
            uuid: self.uuid,
            name: abi::Str::new(&self.name),
            properties: abi::Str::new(&self.properties),
            flags,
            latency: self.latency,
            game_mode: self.game_mode,
            display_name: self.display_name.raw(),
            order: self.order,
        }
    }
}

/// The profile properties of a skin as JSON.
fn textures_json(value: &str, signature: Option<&str>) -> String {
    let mut out = String::from(r#"[{"name":"textures","value":"#);
    push_json(&mut out, value);
    if let Some(signature) = signature {
        out.push_str(r#","signature":"#);
        push_json(&mut out, signature);
    }
    out.push_str("}]");
    out
}

fn push_json(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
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
    fn skins_become_profile_properties() {
        assert_eq!(
            textures_json("ab=", Some("s\"g")),
            r#"[{"name":"textures","value":"ab=","signature":"s\"g"}]"#
        );
        assert_eq!(
            textures_json("ab", None),
            r#"[{"name":"textures","value":"ab"}]"#
        );
    }

    #[test]
    fn views_of_nobody_send_nothing() {
        let view = PlayerView::for_all(&[]);
        assert!(view.with_viewers(|_| panic!("sent to nobody")).is_ok());
        assert_eq!(PlayerView::of(Uuid::NIL).viewers().len(), 1);
    }

    #[test]
    fn animations_fill_their_fields() {
        let spec = Animation::Pickup {
            target: 7,
            amount: 3,
        }
        .spec();
        assert_eq!(
            (spec.kind, spec.target, spec.amount),
            (raw_client::animation::PICKUP, 7, 3)
        );
        assert_eq!(Animation::EntityEvent(35).spec().data, 35);
    }
}
