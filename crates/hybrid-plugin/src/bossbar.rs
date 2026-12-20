//! Boss bars: the plugin's own [`BossBar`]s shown to chosen players (Bukkit's
//! `Server.createBossBar`), the saved [`KeyedBossBar`]s of `/bossbar`, and the bars of
//! entities ([`EntityBar`]: the wither's, the ender dragon's).

use hybrid_abi::bossbars::{EntityBarInfo, EntityBarState, bossbar_color, bossbar_style};
use hybrid_abi::client::{BarSpec, bar_flag};
use hybrid_abi::{self as abi, Uuid};

use crate::ctx::Ctx;
use crate::error::{Error, ErrorCode, Result};
use crate::raw;
use crate::text::Text;

/// The colour of a boss bar.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum BarColor {
    /// Pink.
    Pink,
    /// Blue.
    Blue,
    /// Red.
    Red,
    /// Green.
    Green,
    /// Yellow.
    Yellow,
    /// Purple.
    #[default]
    Purple,
    /// White.
    White,
}

impl BarColor {
    /// The ABI's value ([`abi::bossbars::bossbar_color`]).
    pub fn to_raw(self) -> u32 {
        match self {
            BarColor::Pink => bossbar_color::PINK,
            BarColor::Blue => bossbar_color::BLUE,
            BarColor::Red => bossbar_color::RED,
            BarColor::Green => bossbar_color::GREEN,
            BarColor::Yellow => bossbar_color::YELLOW,
            BarColor::Purple => bossbar_color::PURPLE,
            BarColor::White => bossbar_color::WHITE,
        }
    }

    /// The colour of an ABI value; white for an unknown one.
    pub fn from_raw(raw: u32) -> BarColor {
        match raw {
            bossbar_color::PINK => BarColor::Pink,
            bossbar_color::BLUE => BarColor::Blue,
            bossbar_color::RED => BarColor::Red,
            bossbar_color::GREEN => BarColor::Green,
            bossbar_color::YELLOW => BarColor::Yellow,
            bossbar_color::PURPLE => BarColor::Purple,
            _ => BarColor::White,
        }
    }
}

/// The style of a boss bar: one bar or notches.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum BarStyle {
    /// One bar.
    #[default]
    Progress,
    /// 6 notches.
    Notched6,
    /// 10 notches.
    Notched10,
    /// 12 notches.
    Notched12,
    /// 20 notches.
    Notched20,
}

impl BarStyle {
    /// The ABI's value ([`abi::bossbars::bossbar_style`]).
    pub fn to_raw(self) -> u32 {
        match self {
            BarStyle::Progress => bossbar_style::PROGRESS,
            BarStyle::Notched6 => bossbar_style::NOTCHED_6,
            BarStyle::Notched10 => bossbar_style::NOTCHED_10,
            BarStyle::Notched12 => bossbar_style::NOTCHED_12,
            BarStyle::Notched20 => bossbar_style::NOTCHED_20,
        }
    }

    /// The style of an ABI value; one bar for an unknown one.
    pub fn from_raw(raw: u32) -> BarStyle {
        match raw {
            bossbar_style::NOTCHED_6 => BarStyle::Notched6,
            bossbar_style::NOTCHED_10 => BarStyle::Notched10,
            bossbar_style::NOTCHED_12 => BarStyle::Notched12,
            bossbar_style::NOTCHED_20 => BarStyle::Notched20,
            _ => BarStyle::Progress,
        }
    }
}

/// The flags of a boss bar.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct BarFlags {
    /// Darkens the sky (the wither's bar).
    pub darken_screen: bool,
    /// Plays the boss music (the ender dragon's bar).
    pub play_music: bool,
    /// Creates fog (the ender dragon's bar).
    pub create_fog: bool,
}

impl BarFlags {
    /// The ABI's bits ([`abi::client::bar_flag`], the same as
    /// [`abi::bossbars::bossbar_flag`]).
    pub fn to_raw(self) -> u32 {
        (u32::from(self.darken_screen) * bar_flag::DARKEN_SCREEN)
            | (u32::from(self.play_music) * bar_flag::PLAY_MUSIC)
            | (u32::from(self.create_fog) * bar_flag::CREATE_FOG)
    }

    /// The flags of ABI bits.
    pub fn from_raw(raw: u32) -> BarFlags {
        BarFlags {
            darken_screen: raw & bar_flag::DARKEN_SCREEN != 0,
            play_music: raw & bar_flag::PLAY_MUSIC != 0,
            create_fog: raw & bar_flag::CREATE_FOG != 0,
        }
    }
}

/// A boss bar of the plugin, shown to the players it chooses (`hybrid.client`): not saved,
/// freed when dropped (its viewers lose it). The host shows it again after a
/// reconfiguration.
///
/// ```no_run
/// # use hybrid_plugin::prelude::*;
/// # use hybrid_plugin::bossbar::{BarColor, BarStyle, BossBar};
/// # fn f(player: Uuid) -> Result<()> {
/// let mut bar = BossBar::new(text!("<red>Boss"), 1.0, BarColor::Red, BarStyle::Progress)?;
/// bar.show(&[player])?;
/// bar.set_progress(0.5)?;
/// # Ok(()) }
/// ```
#[derive(Debug)]
pub struct BossBar {
    handle: u64,
    name: Text,
    progress: f32,
    color: BarColor,
    style: BarStyle,
    flags: BarFlags,
}

impl BossBar {
    /// A boss bar, shown to nobody yet.
    pub fn new(
        name: impl Into<Text>,
        progress: f32,
        color: BarColor,
        style: BarStyle,
    ) -> Result<BossBar> {
        let mut bar = BossBar {
            handle: 0,
            name: name.into(),
            progress,
            color,
            style,
            flags: BarFlags::default(),
        };
        bar.handle = raw::client::bar_create(&bar.spec())?;
        Ok(bar)
    }

    fn spec(&self) -> BarSpec {
        BarSpec {
            size: abi::size_of::<BarSpec>(),
            name: self.name.raw(),
            progress: self.progress,
            color: self.color.to_raw(),
            style: self.style.to_raw(),
            flags: self.flags.to_raw(),
        }
    }

    fn update(&mut self, change: impl FnOnce(&mut BossBar)) -> Result<()> {
        change(self);
        raw::client::bar_set(self.handle, &self.spec())
    }

    /// The handle the host knows it by.
    pub fn handle(&self) -> u64 {
        self.handle
    }

    /// Its name.
    pub fn name(&self) -> &Text {
        &self.name
    }

    /// Its progress, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.progress
    }

    /// Its colour.
    pub fn color(&self) -> BarColor {
        self.color
    }

    /// Its style.
    pub fn style(&self) -> BarStyle {
        self.style
    }

    /// Its flags.
    pub fn flags(&self) -> BarFlags {
        self.flags
    }

    /// Renames it.
    pub fn set_name(&mut self, name: impl Into<Text>) -> Result<()> {
        let name = name.into();
        self.update(|b| b.name = name)
    }

    /// Sets its progress, 0 to 1.
    pub fn set_progress(&mut self, progress: f32) -> Result<()> {
        self.update(|b| b.progress = progress)
    }

    /// Sets its colour.
    pub fn set_color(&mut self, color: BarColor) -> Result<()> {
        self.update(|b| b.color = color)
    }

    /// Sets its style.
    pub fn set_style(&mut self, style: BarStyle) -> Result<()> {
        self.update(|b| b.style = style)
    }

    /// Sets its flags.
    pub fn set_flags(&mut self, flags: BarFlags) -> Result<()> {
        self.update(|b| b.flags = flags)
    }

    /// Shows it to players.
    pub fn show(&self, players: &[Uuid]) -> Result<()> {
        raw::client::bar_show(self.handle, players, true)
    }

    /// Takes it from players.
    pub fn hide(&self, players: &[Uuid]) -> Result<()> {
        raw::client::bar_show(self.handle, players, false)
    }
}

impl Drop for BossBar {
    fn drop(&mut self) {
        let _ = raw::client::bar_release(self.handle);
    }
}

/// The state of a saved boss bar ([`KeyedBossBar`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyedBarState {
    /// The value, 0 to `max`.
    pub value: i32,
    /// The maximum, at least 1.
    pub max: i32,
    /// Its colour.
    pub color: BarColor,
    /// Its style.
    pub style: BarStyle,
    /// Visible.
    pub visible: bool,
}

/// A saved boss bar of `/bossbar` by its key (`namespace:path`; without a namespace the
/// plugin's id), usable from any thread: saved with the world, shared with commands and other
/// plugins (Bukkit's `KeyedBossBar`).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct KeyedBossBar {
    key: String,
}

impl KeyedBossBar {
    /// Creates a boss bar.
    pub fn create(key: &str, name: impl Into<Text>) -> Result<KeyedBossBar> {
        raw::bossbars::create(key, &name.into())?;
        Ok(KeyedBossBar::of(key))
    }

    /// The boss bar of a key (whether it exists or not).
    pub fn of(key: &str) -> KeyedBossBar {
        KeyedBossBar {
            key: key.to_owned(),
        }
    }

    /// Every saved boss bar (also those of `/bossbar` and of other plugins).
    pub fn all() -> Result<Vec<KeyedBossBar>> {
        Ok(raw::strings(raw::bossbars::list)?
            .into_iter()
            .map(|key| KeyedBossBar { key })
            .collect())
    }

    /// Its key as given.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Removes it.
    pub fn remove(&self) -> Result<()> {
        raw::bossbars::remove(&self.key)
    }

    /// Its state.
    pub fn state(&self) -> Result<KeyedBarState> {
        let s = raw::bossbars::get(&self.key)?;
        Ok(KeyedBarState {
            value: s.value,
            max: s.max,
            color: BarColor::from_raw(s.color),
            style: BarStyle::from_raw(s.style),
            visible: s.visible != 0,
        })
    }

    /// Changes its state.
    pub fn set_state(&self, state: &KeyedBarState) -> Result<()> {
        let raw_state = abi::bossbars::BossBarState {
            size: abi::size_of::<abi::bossbars::BossBarState>(),
            value: state.value,
            max: state.max,
            color: state.color.to_raw(),
            style: state.style.to_raw(),
            visible: abi::Bool::from(state.visible),
        };
        raw::bossbars::set(&self.key, &raw_state)
    }

    /// Changes its state with a function.
    pub fn update(&self, change: impl FnOnce(&mut KeyedBarState)) -> Result<()> {
        let mut state = self.state()?;
        change(&mut state);
        self.set_state(&state)
    }

    /// Its name.
    pub fn name(&self) -> Result<Text> {
        let mut name = None;
        raw::bossbars::info(&self.key, &mut |info: &abi::bossbars::BossBarInfo| {
            // SAFETY: the host's strings are valid during the push.
            name = Some(Text::json(unsafe { crate::text::str(info.name) }));
        })?;
        name.ok_or_else(|| Error::new(ErrorCode::NotFound, "no such boss bar"))
    }

    /// Renames it.
    pub fn set_name(&self, name: impl Into<Text>) -> Result<()> {
        raw::bossbars::set_name(&self.key, &name.into())
    }

    /// The players it is shown to.
    pub fn players(&self) -> Result<Vec<Uuid>> {
        let mut players = Vec::new();
        raw::bossbars::info(&self.key, &mut |info: &abi::bossbars::BossBarInfo| {
            // SAFETY: the host's list is valid during the push.
            players = unsafe { info.players.as_slice() }.to_vec();
        })?;
        Ok(players)
    }

    /// Shows it to a player.
    pub fn show(&self, player: Uuid) -> Result<()> {
        raw::bossbars::show(&self.key, player, true)
    }

    /// Hides it from a player.
    pub fn hide(&self, player: Uuid) -> Result<()> {
        raw::bossbars::show(&self.key, player, false)
    }
}

/// The state of an entity's boss bar ([`EntityBar`]).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EntityBarSettings {
    /// Its progress, 0 to 1.
    pub progress: f32,
    /// Its colour.
    pub color: BarColor,
    /// Its style.
    pub style: BarStyle,
    /// Its flags.
    pub flags: BarFlags,
    /// Visible.
    pub visible: bool,
}

/// The boss bar of an entity (a wither's, the ender dragon's of its fight) on the owner of
/// the context ([`EntityMut::boss_bar`](crate::EntityMut::boss_bar)). The game changes it on as
/// Vanilla does: the progress follows the entity's health, the players those near it.
#[derive(Clone, Copy, Debug)]
pub struct EntityBar<'c> {
    ctx: &'c Ctx<'c>,
    entity: Uuid,
}

impl<'c> EntityBar<'c> {
    pub(crate) fn new(ctx: &'c Ctx<'c>, entity: Uuid) -> Self {
        EntityBar { ctx, entity }
    }

    fn info<R>(&self, f: impl FnOnce(&EntityBarInfo) -> R) -> Result<R> {
        let mut f = Some(f);
        let mut out = None;
        raw::bossbars::entity_bar(self.ctx, self.entity, &mut |info| {
            if let Some(f) = f.take() {
                out = Some(f(info));
            }
        })?;
        out.ok_or_else(|| Error::new(ErrorCode::NotFound, "the entity has no boss bar"))
    }

    /// Its state.
    pub fn settings(&self) -> Result<EntityBarSettings> {
        self.info(|info| {
            let s = &info.state;
            EntityBarSettings {
                progress: s.progress,
                color: BarColor::from_raw(s.color),
                style: BarStyle::from_raw(s.style),
                flags: BarFlags::from_raw(s.flags),
                visible: s.visible != 0,
            }
        })
    }

    /// Changes its state.
    pub fn set_settings(&self, settings: &EntityBarSettings) -> Result<()> {
        let state = EntityBarState {
            size: abi::size_of::<EntityBarState>(),
            progress: settings.progress,
            color: settings.color.to_raw(),
            style: settings.style.to_raw(),
            flags: settings.flags.to_raw(),
            visible: abi::Bool::from(settings.visible),
        };
        raw::bossbars::set_entity_bar(self.ctx, self.entity, &state)
    }

    /// Its name.
    pub fn name(&self) -> Result<Text> {
        // SAFETY: the host's strings are valid during the push.
        self.info(|info| Text::json(unsafe { crate::text::str(info.name) }))
    }

    /// Renames it (until the entity is renamed).
    pub fn set_name(&self, name: impl Into<Text>) -> Result<()> {
        raw::bossbars::set_entity_bar_name(self.ctx, self.entity, &name.into())
    }

    /// The players it is shown to.
    pub fn players(&self) -> Result<Vec<Uuid>> {
        // SAFETY: the host's list is valid during the push.
        self.info(|info| unsafe { info.players.as_slice() }.to_vec())
    }

    /// Shows it to a player or hides it.
    pub fn show(&self, player: Uuid, shown: bool) -> Result<()> {
        raw::bossbars::show_entity_bar(self.ctx, self.entity, player, shown)
    }
}
