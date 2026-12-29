//! Players: [`Player`] for what any thread may do, [`PlayerMut`] on the player's owner.

use hybrid_abi::players::{
    ClientInfo, ParticleSpec, PlayerInfo, PlayerPosition, PlayerState, SoundSpec, TitleSpec,
};
use hybrid_abi::{self as abi, Location, Uuid, Vec3};

use crate::ctx::Ctx;
use crate::entity::EntityMut;
use crate::entity_view::EntityView;
use crate::error::Result;
use crate::item::ItemStack;
use crate::props::Props;
use crate::raw;
use crate::text::Text;

/// An online player by UUID: messages, titles, sounds, kicks; usable from any thread and
/// cheap to keep. What it does on the player's owner is on [`PlayerMut`].
#[derive(Clone, Copy, Debug)]
pub struct Player(Uuid);

impl PartialEq for Player {
    fn eq(&self, other: &Player) -> bool {
        self.0.to_u128() == other.0.to_u128()
    }
}

impl Eq for Player {}

impl std::hash::Hash for Player {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.to_u128().hash(state);
    }
}

impl Player {
    /// The player of a UUID.
    pub const fn new(uuid: Uuid) -> Player {
        Player(uuid)
    }

    /// Every online player.
    pub fn online() -> Result<Vec<Player>> {
        Ok(raw::values(raw::players::online)?
            .into_iter()
            .map(Player)
            .collect())
    }

    /// The online player with a name.
    pub fn find(name: &str) -> Result<Player> {
        raw::players::find(name).map(Player)
    }

    /// Its UUID.
    pub fn uuid(&self) -> Uuid {
        self.0
    }

    /// Its name.
    pub fn name(&self) -> Result<String> {
        raw::players::name(self.0)
    }

    /// Its world, game mode, operator level and ping.
    pub fn info(&self) -> Result<PlayerInfo> {
        raw::players::info(self.0)
    }

    /// The hand currently using an item (one of `hand`), or none while idle.
    pub fn item_use_hand(&self) -> Result<Option<u32>> {
        raw::players::item_use_hand(self.0).map(|hand| u32::try_from(hand).ok())
    }

    /// Its client: edition, protocol, version, brand, address (copied out).
    pub fn client(&self, f: impl FnOnce(&ClientInfo)) -> Result<()> {
        let mut f = Some(f);
        raw::players::client(self.0, &mut |info| {
            if let Some(f) = f.take() {
                f(info);
            }
        })
    }

    /// Sends a chat message.
    pub fn send(&self, message: impl Into<Text>) -> Result<()> {
        raw::players::send_message(self.0, &message.into())
    }

    /// Shows a text above the hotbar.
    pub fn action_bar(&self, text: impl Into<Text>) -> Result<()> {
        raw::players::send_action_bar(self.0, &text.into())
    }

    /// Shows a title (fades in ticks).
    pub fn title(
        &self,
        title: &Text,
        subtitle: &Text,
        fade_in: i32,
        stay: i32,
        fade_out: i32,
    ) -> Result<()> {
        let spec = TitleSpec {
            size: hybrid_abi::size_of::<TitleSpec>(),
            title: title.raw(),
            subtitle: subtitle.raw(),
            fade_in_ticks: fade_in,
            stay_ticks: stay,
            fade_out_ticks: fade_out,
        };
        raw::players::send_title(self.0, &spec)
    }

    /// Sets the header and footer of its tab list.
    pub fn tab_list(&self, header: &Text, footer: &Text) -> Result<()> {
        raw::players::set_tab_list(self.0, header, footer)
    }

    /// Plays a sound for it (`source` from [`abi::players::sound_source`]).
    pub fn sound(
        &self,
        sound: &str,
        source: u32,
        pos: Vec3,
        volume: f32,
        pitch: f32,
    ) -> Result<()> {
        let spec = SoundSpec {
            size: hybrid_abi::size_of::<SoundSpec>(),
            sound: abi::Str::new(sound),
            source,
            pos,
            volume,
            pitch,
            seed: 0,
        };
        raw::players::play_sound(self.0, &spec)
    }

    /// Stops sounds (empty name: all of the source).
    pub fn stop_sound(&self, sound: &str, source: u32) -> Result<()> {
        raw::players::stop_sound(self.0, sound, source)
    }

    /// Shows particles to it.
    pub fn particles(
        &self,
        particle: &str,
        pos: Vec3,
        delta: Vec3,
        speed: f32,
        count: i32,
    ) -> Result<()> {
        let spec = ParticleSpec {
            size: hybrid_abi::size_of::<ParticleSpec>(),
            particle: abi::Str::new(particle),
            pos,
            delta,
            speed,
            count,
            force: 0,
        };
        raw::players::spawn_particle(self.0, &spec)
    }

    /// Kicks it.
    pub fn kick(&self, reason: impl Into<Text>) -> Result<()> {
        raw::players::kick(self.0, &reason.into())
    }

    /// Sends it to another server.
    pub fn transfer(&self, host: &str, port: u32) -> Result<()> {
        raw::players::transfer(self.0, host, port)
    }

    /// Moves it to a location, in any world (it changes owner).
    pub fn move_to(&self, to: &Location) -> Result<()> {
        raw::players::move_to(self.0, to)
    }

    /// Whether it has a permission node.
    pub fn has_permission(&self, node: &str) -> Result<bool> {
        raw::commands::has_permission(self.0, node)
    }

    /// Sends it a message on a plugin channel.
    pub fn plugin_message(&self, channel: &str, data: &[u8]) -> Result<()> {
        raw::network::send_plugin_message(self.0, channel, data)
    }

    /// Tells its client the channels the plugin receives on (a `minecraft:register` plugin
    /// message), as Bukkit servers do when a player joins: mod clients such as Fabric's send
    /// on a channel only once the server announced it. Call it in
    /// [`PlayerJoin`](crate::event::PlayerJoin) with the channels of
    /// [`Load::channel`](crate::Load::channel).
    pub fn announce_channels(&self, channels: &[&str]) -> Result<()> {
        let names = channels.join("\0");
        raw::network::send_plugin_message(self.0, "minecraft:register", names.as_bytes())
    }

    /// Where it is (world, position, eye, rotation, alive, spectator): what its world
    /// published at the end of its last tick. From any thread and without waiting for the
    /// world, so cheap enough for a voice chat's audio threads.
    pub fn position(&self) -> Result<PlayerPosition> {
        raw::players::position(self.0)
    }

    /// Eye position and look orientation as a [`Location`].
    pub fn eye_location(&self) -> Result<Location> {
        let p = self.position()?;
        Ok(Location {
            world: p.world,
            pos: p.eye,
            yaw: p.yaw,
            pitch: p.pitch,
        })
    }

    /// Ray traces along the player's current look vector up to `max_distance` blocks
    /// (`flags` from [`abi::worlds::raytrace_flag`]), ignoring the player itself.
    pub fn looking_at(
        &self,
        world: &crate::WorldMut<'_>,
        max_distance: f64,
        flags: u32,
    ) -> Result<abi::worlds::RayHit> {
        let p = self.position()?;
        let x_rot = f64::from(p.pitch).to_radians();
        let y_rot = f64::from(-p.yaw).to_radians();
        let cos_x = x_rot.cos();
        let dir = Vec3 {
            x: y_rot.sin() * cos_x,
            y: -x_rot.sin(),
            z: y_rot.cos() * cos_x,
        };
        let to = Vec3 {
            x: p.eye.x + dir.x * max_distance,
            y: p.eye.y + dir.y * max_distance,
            z: p.eye.z + dir.z * max_distance,
        };
        world.raytrace(p.eye, to, flags, self.0)
    }

    /// [`Player::position`] of every online player in a world, in one call.
    pub fn positions() -> Result<Vec<PlayerPosition>> {
        raw::values(raw::players::positions)
    }

    /// Sends it a packet body (id as `VarInt`, then the fields).
    pub fn send_packet(&self, body: &[u8]) -> Result<()> {
        raw::network::send(self.0, body, 0)
    }

    /// Shows it the real entity with network id `entity` ([`crate::prop::NETWORK_ID`]) as
    /// `view` says; [`EntityView::default`] shows it as it is again. A new view of this plugin
    /// replaces its old one.
    pub fn entity_view(&self, entity: i32, view: &EntityView) -> Result<()> {
        raw::client::entity_view(self.0, entity, &view.nbt()?)
    }
}

/// A player on the owner of the context: its movement state, statistics, advancements,
/// inventory and menus; as an entity through [`PlayerMut::entity`], whose methods it has too
/// (`ctx.player(p).health()`).
#[derive(Clone, Copy, Debug)]
pub struct PlayerMut<'c> {
    ctx: &'c Ctx<'c>,
    uuid: Uuid,
    entity: EntityMut<'c>,
}

impl<'c> std::ops::Deref for PlayerMut<'c> {
    type Target = EntityMut<'c>;

    fn deref(&self) -> &EntityMut<'c> {
        &self.entity
    }
}

impl Props for PlayerMut<'_> {
    fn prop(&self, prop: u32) -> Result<crate::Value> {
        self.entity.get(prop)
    }

    fn set_prop(&self, prop: u32, value: &crate::Value) -> Result<()> {
        self.entity.set(prop, value)
    }
}

impl<'c> PlayerMut<'c> {
    pub(crate) fn new(ctx: &'c Ctx<'c>, uuid: Uuid) -> Self {
        PlayerMut {
            ctx,
            uuid,
            entity: EntityMut::new(ctx, uuid),
        }
    }

    /// The player for calls from any thread.
    pub fn player(&self) -> Player {
        Player(self.uuid)
    }

    /// The player as an entity.
    pub fn entity(&self) -> EntityMut<'c> {
        self.entity
    }

    /// Its movement state as the server sees it.
    pub fn state(&self) -> Result<PlayerState> {
        raw::players::state(self.ctx, self.uuid)
    }

    /// Resends the player's current menu to its client.
    pub fn resend_inventory(&self) -> Result<()> {
        raw::players::resend_inventory(self.ctx, self.uuid)
    }

    /// Requests a respawn as the client would after death.
    pub fn request_respawn(&self) -> Result<()> {
        raw::players::request_respawn(self.ctx, self.uuid)
    }

    /// Moves to another loaded world synchronously in an exclusive task.
    pub fn move_now(&self, to: &Location) -> Result<()> {
        raw::players::move_now(self.ctx, self.uuid, to)
    }

    /// The entity the player spectates.
    pub fn spectator_target(&self) -> Result<Uuid> {
        raw::players::spectator_target(self.ctx, self.uuid)
    }

    /// A statistic (`minecraft:custom:minecraft:jump`).
    pub fn statistic(&self, name: &str) -> Result<i32> {
        raw::players::statistic(self.ctx, self.uuid, name)
    }

    /// Sets a statistic.
    pub fn set_statistic(&self, name: &str, value: i32) -> Result<()> {
        raw::players::set_statistic(self.ctx, self.uuid, name, value)
    }

    /// Whether it has an advancement.
    pub fn advancement_done(&self, advancement: &str) -> Result<bool> {
        raw::players::advancement_done(self.ctx, self.uuid, advancement)
    }

    /// Grants or revokes a criterion of an advancement (empty: all).
    pub fn set_advancement(&self, advancement: &str, criterion: &str, granted: bool) -> Result<()> {
        raw::players::set_advancement(self.ctx, self.uuid, advancement, criterion, granted)
    }

    /// Gives it a copy of a stack (dropped when the inventory is full).
    pub fn give(&self, stack: &ItemStack) -> Result<()> {
        raw::inventories::give(self.ctx, self.uuid, stack.handle())
    }

    /// Opens a menu ([`crate::Menu`]); its container id.
    pub fn open(&self, menu: &crate::Menu) -> Result<u32> {
        menu.open(self.ctx, self.uuid)
    }

    /// The stack in a slot of its open menu.
    pub fn menu_slot(&self, slot: u32) -> Result<ItemStack> {
        raw::inventories::menu_slot(self.ctx, self.uuid, slot).map(ItemStack::from_handle)
    }

    /// Puts a copy of a stack into a slot of its open menu.
    pub fn set_menu_slot(&self, slot: u32, stack: &ItemStack) -> Result<()> {
        raw::inventories::set_menu_slot(self.ctx, self.uuid, slot, stack.handle())
    }

    /// Closes its menu.
    pub fn close_menu(&self) -> Result<()> {
        raw::inventories::close_menu(self.ctx, self.uuid)
    }

    /// Its open menu: cursor, title, data slots, anvil and merchant.
    pub fn menu(&self) -> crate::menu::OpenMenu<'c> {
        crate::menu::OpenMenu::new(self.ctx, self.uuid)
    }
}
