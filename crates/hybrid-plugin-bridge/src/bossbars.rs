//! `hybrid.bossbars` for plugins: custom boss bars, as `/bossbar` changes them,
//! saved with the world.

use hybrid_abi::bossbars::{
    BossBarInfo, BossBarState, EntityBarInfo, EntityBarState, bossbar_color, bossbar_flag,
    bossbar_style,
};
use hybrid_abi::{Items, Str, Uuid as AbiUuid, status};
use hybrid_game::boss_bar::BossBar;
use hybrid_plugin_host::Text;
use hybrid_plugin_host::api::{
    BossBarsGlobal, BossBarsRead, BossBarsWrite, Caller, Error, Result,
};
use hybrid_protocol::packets::play::clientbound::BossBarFlags;
use hybrid_protocol::text::Component;
use hybrid_world::entity::EntityId;

use super::{LevelView, PluginWorld, Services, component};
use crate::PluginFrame;
use crate::player_list::Uuid;
use hybrid_command_exec::bossbars::{CustomBossEvent, Outbox};

/// The longest boss bar key.
const MAX_KEY: usize = 256;

/// A boss bar key of a plugin: `namespace:path`, without a namespace the plugin's id.
pub(super) fn plugin_key(caller: Caller<'_>, key: &str) -> Result<String> {
    let (namespace, path) = key.split_once(':').unwrap_or((caller.id(), key));
    let valid = |s: &str, slash: bool| {
        !s.is_empty()
            && s.bytes().all(|b| {
                b.is_ascii_lowercase()
                    || b.is_ascii_digit()
                    || matches!(b, b'_' | b'-' | b'.')
                    || (slash && b == b'/')
            })
    };
    let full = format!("{namespace}:{path}");
    if valid(namespace, false) && valid(path, true) && full.len() <= MAX_KEY {
        Ok(full)
    } else {
        Err(Error::invalid("the key is no resource location"))
    }
}

/// `/bossbar add <key> <name>`.
pub(super) fn create(global: &dyn PluginFrame, key: &str, name: Component) -> Result<()> {
    let mut bars = global.parts().systems.game.bossbars();
    if bars.get(key).is_some() {
        return Err(Error::invalid("a boss bar with that key exists"));
    }
    bars.create(crate::client_views::new_uuid(), key.to_owned(), name);
    Ok(())
}

/// `/bossbar remove <key>`.
pub(super) fn remove(global: &dyn PluginFrame, key: &str) -> Result<()> {
    let mut out = Vec::new();
    {
        let mut bars = global.parts().systems.game.bossbars();
        if bars.get(key).is_none() {
            return Err(Error::not_found("no such boss bar"));
        }
        bars.remove(key, &mut out);
    }
    hybrid_command_exec::bossbars::send(&global.parts(), out);
    Ok(())
}

/// Changes a boss bar with `f` and sends the change.
pub(super) fn update(
    global: &dyn PluginFrame,
    key: &str,
    f: impl FnOnce(&mut CustomBossEvent, &mut Outbox) -> Result<()>,
) -> Result<()> {
    let mut out = Vec::new();
    let result = global
        .parts()
        .systems
        .game
        .bossbars()
        .get_mut(key)
        .ok_or_else(|| Error::not_found("no such boss bar"))
        .and_then(|bar| f(bar, &mut out));
    hybrid_command_exec::bossbars::send(&global.parts(), out);
    result
}

/// `/bossbar set <key> players`, one player.
pub(super) fn show(global: &dyn PluginFrame, key: &str, player: u128, shown: bool) -> Result<()> {
    if shown && !global.parts().roster.players.contains(Uuid(player)) {
        return Err(Error::not_found("the player is not online"));
    }
    update(global, key, |bar, out| {
        bar.set_player(player, shown, out);
        Ok(())
    })
}

/// The command-order id of a colour or overlay as `u32`.
fn id(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(0)
}

/// A bar's state.
fn state(bar: &CustomBossEvent) -> BossBarState {
    BossBarState {
        size: hybrid_abi::size_of::<BossBarState>(),
        value: bar.value(),
        max: bar.max(),
        color: id(hybrid_command_exec::bossbars::color_id(bar.color())),
        style: id(hybrid_command_exec::bossbars::overlay_id(bar.overlay())),
        visible: u32::from(bar.visible()),
    }
}

impl BossBarsGlobal for Services {
    fn create(&self, caller: &Caller<'_>, key: &str, name: Text<'_>) -> Result<()> {
        create(&*self.live()?, &plugin_key(*caller, key)?, component(name))
    }

    fn remove(&self, caller: &Caller<'_>, key: &str) -> Result<()> {
        remove(&*self.live()?, &plugin_key(*caller, key)?)
    }

    fn get(&self, caller: &Caller<'_>, key: &str) -> Result<BossBarState> {
        let global = self.live()?;
        let key = plugin_key(*caller, key)?;
        let bars = global.parts().systems.game.bossbars();
        bars.get(&key)
            .map(state)
            .ok_or_else(|| Error::not_found("no such boss bar"))
    }

    fn set(&self, caller: &Caller<'_>, key: &str, new: &BossBarState) -> Result<()> {
        let color = u8::try_from(new.color)
            .ok()
            .filter(|&c| u32::from(c) <= bossbar_color::WHITE);
        let style = u8::try_from(new.style)
            .ok()
            .filter(|&s| u32::from(s) <= bossbar_style::NOTCHED_20);
        let (Some(color), Some(style)) = (color, style) else {
            return Err(Error::invalid("unknown colour or style"));
        };
        if new.value < 0 || new.max < 1 {
            return Err(Error::invalid(
                "the value is negative or the maximum below 1",
            ));
        }
        update(&*self.live()?, &plugin_key(*caller, key)?, |bar, out| {
            let old = state(bar);
            if old.max != new.max {
                bar.set_max(new.max, out);
            }
            if old.value != new.value {
                bar.set_value(new.value, out);
            }
            if old.color != new.color {
                bar.set_color(hybrid_command_exec::bossbars::color_of(color), out);
            }
            if old.style != new.style {
                bar.set_overlay(hybrid_command_exec::bossbars::overlay_of(style), out);
            }
            if old.visible != u32::from(new.visible != 0) {
                bar.set_visible(new.visible != 0, out);
            }
            Ok(())
        })
    }

    fn set_name(&self, caller: &Caller<'_>, key: &str, name: Text<'_>) -> Result<()> {
        update(&*self.live()?, &plugin_key(*caller, key)?, |bar, out| {
            bar.set_name(component(name), out);
            Ok(())
        })
    }

    fn show(&self, caller: &Caller<'_>, key: &str, player: AbiUuid, shown: bool) -> Result<()> {
        show(
            &*self.live()?,
            &plugin_key(*caller, key)?,
            player.to_u128(),
            shown,
        )
    }

    fn list(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&Str)) -> Result<()> {
        let global = self.live()?;
        // Copied before the plugin's sink runs: it may call back into the boss bars.
        let ids: Vec<String> = global
            .parts()
            .systems
            .game
            .bossbars()
            .events()
            .map(|bar| bar.custom_id.clone())
            .collect();
        for id in &ids {
            out(&Str::new(id));
        }
        Ok(())
    }

    fn info(
        &self,
        caller: &Caller<'_>,
        key: &str,
        out: &mut dyn FnMut(&BossBarInfo),
    ) -> Result<()> {
        let global = self.live()?;
        let key = plugin_key(*caller, key)?;
        // Copied before the plugin's sink runs: it may call back into the boss bars.
        let (id, name, bar_state, players) = {
            let bars = global.parts().systems.game.bossbars();
            let bar = bars
                .get(&key)
                .ok_or_else(|| Error::not_found("no such boss bar"))?;
            let name = bar.name().to_json().to_string();
            let players: Vec<AbiUuid> =
                bar.shown().iter().map(|&p| AbiUuid::from_u128(p)).collect();
            (bar.custom_id.clone(), name, state(bar), players)
        };
        out(&BossBarInfo {
            size: hybrid_abi::size_of::<BossBarInfo>(),
            key: Str::new(&id),
            name: Str::new(&name),
            state: bar_state,
            players: Items::new(&players),
        });
        Ok(())
    }
}

// --- Boss bars of entities ------------------------------------------------------------------

/// A colour id a plugin passes.
fn color(id: u32) -> Result<u8> {
    u8::try_from(id)
        .ok()
        .filter(|&c| u32::from(c) <= bossbar_color::WHITE)
        .ok_or_else(|| Error::invalid("unknown colour"))
}

/// A style id a plugin passes.
fn style(id: u32) -> Result<u8> {
    u8::try_from(id)
        .ok()
        .filter(|&s| u32::from(s) <= bossbar_style::NOTCHED_20)
        .ok_or_else(|| Error::invalid("unknown style"))
}

fn entity_state(bar: &BossBar) -> EntityBarState {
    let f = bar.flags();
    let flags = [
        (f.darken_screen, bossbar_flag::DARKEN_SCREEN),
        (f.play_music, bossbar_flag::PLAY_MUSIC),
        (f.create_fog, bossbar_flag::CREATE_FOG),
    ]
    .into_iter()
    .filter(|&(on, _)| on)
    .fold(0, |all, (_, bit)| all | bit);
    EntityBarState {
        size: hybrid_abi::size_of::<EntityBarState>(),
        progress: bar.progress(),
        color: id(hybrid_command_exec::bossbars::color_id(bar.color())),
        style: id(hybrid_command_exec::bossbars::overlay_id(bar.overlay())),
        flags,
        visible: u32::from(bar.is_visible()),
    }
}

/// The entity and, for a wither, what its bar is made of.
fn boss(w: &PluginWorld<'_>, entity: AbiUuid) -> Result<(EntityId, Option<(u128, i32)>)> {
    let ents = w.0.entities();
    let id = ents
        .store
        .by_uuid(entity.to_u128())
        .ok_or_else(|| Error::not_found("no such entity"))?;
    let seed = ents.mob(id).and_then(hybrid_game::mob::bar_seed);
    Ok((id, seed))
}

/// Changes the boss bar of an entity with `f`; what the players see goes out with the world's
/// next effects.
fn change(
    w: &mut PluginWorld<'_>,
    entity: AbiUuid,
    f: impl FnOnce(&mut BossBar, &mut Vec<hybrid_game::survival::Effect>),
) -> Result<()> {
    let (id, seed) = boss(w, entity)?;
    let (bar, effects) =
        w.0.boss_bar_mut(id, entity.to_u128(), seed)
            .ok_or_else(|| Error::not_found("the entity has no boss bar"))?;
    f(bar, effects);
    Ok(())
}

impl BossBarsRead for PluginWorld<'_> {
    fn entity_bar(&self, entity: AbiUuid, out: &mut dyn FnMut(&EntityBarInfo)) -> Result<()> {
        let (id, seed) = boss(self, entity)?;
        let made;
        let bar = match (self.0.mobs().boss_bar(id, entity.to_u128()), seed) {
            (Some(bar), _) => bar,
            (None, Some(seed)) => {
                let mut cx = hybrid_game::mob::MobContext::default();
                made = hybrid_game::mob::plugin_bar(&mut cx, id, seed).clone();
                &made
            }
            (None, None) => return Err(Error::not_found("the entity has no boss bar")),
        };
        let ents = self.0.entities();
        let players: Vec<AbiUuid> = bar
            .players()
            .iter()
            .filter_map(|&p| ents.store.get(p).map(|e| AbiUuid::from_u128(e.uuid())))
            .collect();
        let name = bar.name().to_json().to_string();
        out(&EntityBarInfo {
            size: hybrid_abi::size_of::<EntityBarInfo>(),
            name: Str::new(&name),
            state: entity_state(bar),
            players: Items::new(&players),
        });
        Ok(())
    }
}

impl BossBarsWrite for PluginWorld<'_> {
    fn set_entity_bar(&mut self, entity: AbiUuid, new: &EntityBarState) -> Result<()> {
        if (new.size as usize) < size_of::<EntityBarState>() || !(0.0..=1.0).contains(&new.progress)
        {
            return Err(Error::invalid("a progress outside 0 to 1"));
        }
        let (color, overlay) = (
            hybrid_command_exec::bossbars::color_of(color(new.color)?),
            hybrid_command_exec::bossbars::overlay_of(style(new.style)?),
        );
        let flags = BossBarFlags {
            darken_screen: new.flags & bossbar_flag::DARKEN_SCREEN != 0,
            play_music: new.flags & bossbar_flag::PLAY_MUSIC != 0,
            create_fog: new.flags & bossbar_flag::CREATE_FOG != 0,
        };
        change(self, entity, |bar, out| {
            bar.set_progress(new.progress, out);
            bar.set_style(color, overlay, out);
            bar.set_flags(flags, out);
            bar.set_visible(new.visible != 0, out);
        })
    }

    fn set_entity_bar_name(&mut self, entity: AbiUuid, name: Text<'_>) -> Result<()> {
        let name = component(name);
        change(self, entity, |bar, out| bar.set_name(name, out))
    }

    fn show_entity_bar(&mut self, entity: AbiUuid, player: AbiUuid, shown: bool) -> Result<()> {
        let ents = self.0.entities();
        let player = ents
            .store
            .by_uuid(player.to_u128())
            .filter(|&p| ents.player(p).is_some())
            .ok_or_else(|| Error::not_found("the player is not in the entity's world"))?;
        change(self, entity, |bar, out| {
            bar.set_plugin_player(player, shown, out);
        })
    }
}

impl BossBarsRead for LevelView<'_> {
    fn entity_bar(&self, _entity: AbiUuid, _out: &mut dyn FnMut(&EntityBarInfo)) -> Result<()> {
        Err(Error::code(status::WRONG_OWNER))
    }
}

impl BossBarsWrite for LevelView<'_> {}
