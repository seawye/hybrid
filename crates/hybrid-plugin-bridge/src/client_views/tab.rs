//! Tab list entries of plugins (fake players' profiles, extra lines) and players a viewer
//! unlisted (Paper's `unlistPlayer`). Entries stay with their viewers over reconfigurations;
//! the listing stays while the viewer is online, also when the unlisted player joins again.

use std::collections::{HashMap, HashSet};

use hybrid_game::player::PacketSink;
use hybrid_plugin_host::api::{Error, Result};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{
    GameMode, PlayerInfoEntry, PlayerInfoRemove, PlayerInfoUpdate, info_action,
};
use hybrid_protocol::text::Component;
use hybrid_protocol::types::{GameProfile, Property, Uuid as WireUuid};

use super::{check_limit, require, send_to, sink_of, viewers};
use crate::PluginFrame;
use crate::player_list::Uuid;

/// A tab list entry as a plugin set it.
#[derive(Debug, Clone, PartialEq)]
pub struct TabItem {
    pub uuid: u128,
    pub name: String,
    pub properties: Vec<Property>,
    pub listed: bool,
    pub show_hat: bool,
    pub latency: i32,
    pub game_mode: GameMode,
    pub display_name: Option<Component>,
    pub order: i32,
}

impl TabItem {
    fn add(&self) -> PlayerInfoUpdate {
        use info_action::{
            ADD_PLAYER, UPDATE_DISPLAY_NAME, UPDATE_GAME_MODE, UPDATE_HAT, UPDATE_LATENCY,
            UPDATE_LIST_ORDER, UPDATE_LISTED,
        };
        PlayerInfoUpdate {
            actions: ADD_PLAYER
                | UPDATE_GAME_MODE
                | UPDATE_LISTED
                | UPDATE_LATENCY
                | UPDATE_DISPLAY_NAME
                | UPDATE_LIST_ORDER
                | UPDATE_HAT,
            entries: vec![PlayerInfoEntry {
                id: WireUuid(self.uuid),
                profile: Some(GameProfile {
                    id: WireUuid(self.uuid),
                    name: self.name.clone(),
                    properties: self.properties.clone(),
                }),
                chat_session: None,
                game_mode: self.game_mode,
                listed: self.listed,
                latency: self.latency,
                display_name: self.display_name.clone(),
                list_order: self.order,
                show_hat: self.show_hat,
            }],
        }
    }

    fn remove(&self) -> PlayerInfoRemove {
        PlayerInfoRemove {
            ids: vec![WireUuid(self.uuid)],
        }
    }
}

/// Who sees an entry.
#[derive(Debug)]
enum Audience {
    /// Every player, also those that join later, but these.
    All { except: HashSet<u128> },
    /// These players.
    Only(HashSet<u128>),
}

impl Audience {
    fn sees(&self, viewer: u128) -> bool {
        match self {
            Audience::All { except } => !except.contains(&viewer),
            Audience::Only(only) => only.contains(&viewer),
        }
    }
}

#[derive(Debug)]
struct Entry {
    owner: String,
    item: TabItem,
    audience: Audience,
}

/// The tab list state of the server.
#[derive(Debug, Default)]
pub(super) struct Tab {
    entries: HashMap<u128, Entry>,
    /// The players each viewer unlisted.
    unlisted: HashMap<u128, HashSet<u128>>,
}

impl Tab {
    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.unlisted.is_empty()
    }

    pub(super) fn forget_viewer(&mut self, viewer: u128) {
        self.unlisted.remove(&viewer);
        for entry in self.entries.values_mut() {
            match &mut entry.audience {
                Audience::All { except } => except.remove(&viewer),
                Audience::Only(only) => only.remove(&viewer),
            };
        }
    }
}

/// Sends a packet to the players that see an entry.
fn send_audience(
    global: &dyn PluginFrame,
    audience: &Audience,
    packet: &std::sync::Arc<SharedPacket>,
) {
    global
        .parts()
        .roster
        .players
        .broadcast_all_to(std::slice::from_ref(packet), |p| audience.sees(p.0));
}

/// `tab_entry`.
pub(super) fn entry(
    tab: &mut Tab,
    global: &dyn PluginFrame,
    owner: &str,
    item: TabItem,
    named: &[u128],
) -> Result<()> {
    if global.parts().roster.players.contains(Uuid(item.uuid)) {
        return Err(Error::invalid("the UUID is an online player's"));
    }
    if tab
        .entries
        .get(&item.uuid)
        .is_some_and(|e| e.owner != owner)
    {
        return Err(Error::invalid("another plugin has an entry of this UUID"));
    }
    if !tab.entries.contains_key(&item.uuid) {
        check_limit(tab.entries.values().map(|e| e.owner.as_str()), owner)?;
    }
    let added = viewers(global, named)?;
    let entry = tab.entries.entry(item.uuid).or_insert_with(|| Entry {
        owner: owner.to_owned(),
        item: item.clone(),
        audience: Audience::Only(HashSet::new()),
    });
    entry.item = item;
    match (&mut entry.audience, named.is_empty()) {
        (audience, true) => {
            *audience = Audience::All {
                except: HashSet::new(),
            };
        }
        (Audience::All { except }, false) => except.retain(|v| !added.contains(v)),
        (Audience::Only(only), false) => only.extend(added),
    }
    send_audience(
        global,
        &entry.audience,
        &SharedPacket::of(&entry.item.add()),
    );
    Ok(())
}

/// `tab_remove`.
pub(super) fn remove(
    tab: &mut Tab,
    global: &dyn PluginFrame,
    owner: &str,
    uuid: u128,
    named: &[u128],
) -> Result<()> {
    let entry = tab
        .entries
        .get_mut(&uuid)
        .filter(|e| e.owner == owner)
        .ok_or_else(|| Error::not_found("no tab list entry of the plugin with this UUID"))?;
    let packet = SharedPacket::of(&entry.item.remove());
    if named.is_empty() {
        send_audience(global, &entry.audience, &packet);
        tab.entries.remove(&uuid);
        return Ok(());
    }
    let gone: HashSet<u128> = named
        .iter()
        .copied()
        .filter(|&v| entry.audience.sees(v))
        .collect();
    match &mut entry.audience {
        Audience::All { except } => except.extend(gone.iter().copied()),
        Audience::Only(only) => only.retain(|v| !gone.contains(v)),
    }
    send_to(global, &gone, &[packet]);
    Ok(())
}

/// The listing of `player` for one viewer.
fn listing(player: u128, listed: bool) -> PlayerInfoUpdate {
    PlayerInfoUpdate {
        actions: info_action::UPDATE_LISTED,
        entries: vec![PlayerInfoEntry {
            id: WireUuid(player),
            listed,
            ..PlayerInfoEntry::default()
        }],
    }
}

/// `tab_listed`.
pub(super) fn listed(
    tab: &mut Tab,
    global: &dyn PluginFrame,
    viewer: u128,
    player: u128,
    listed: bool,
) -> Result<()> {
    let sink = require(global, viewer)?;
    if !global.parts().roster.players.contains(Uuid(player)) {
        return Err(Error::not_found("the listed player is not online"));
    }
    let set = tab.unlisted.entry(viewer).or_default();
    let changed = if listed {
        set.remove(&player)
    } else {
        set.insert(player)
    };
    if set.is_empty() {
        tab.unlisted.remove(&viewer);
    }
    if changed {
        sink.send(&listing(player, listed));
    }
    Ok(())
}

/// A player joined: the entries plugins show it.
pub(super) fn joined(tab: &Tab, sink: &dyn PacketSink, player: u128) {
    let entries: Vec<PlayerInfoUpdate> = tab
        .entries
        .values()
        .filter(|e| e.audience.sees(player))
        .map(|e| e.item.add())
        .collect();
    for update in &entries {
        sink.send(update);
    }
}

/// A player joined, after the tab list of all players: its unlisted players, and the viewers
/// that unlisted it unlist it again.
pub(super) fn unlisted(tab: &Tab, global: &dyn PluginFrame, sink: &dyn PacketSink, player: u128) {
    if let Some(unlisted) = tab.unlisted.get(&player) {
        for &other in unlisted {
            if global.parts().roster.players.contains(Uuid(other)) {
                sink.send(&listing(other, false));
            }
        }
    }
    let packet = listing(player, false);
    for (&viewer, unlisted) in &tab.unlisted {
        if viewer != player
            && unlisted.contains(&player)
            && let Some(sink) = sink_of(global, viewer)
        {
            sink.send(&packet);
        }
    }
}

/// A disabled plugin's entries go from their viewers.
pub(super) fn plugin_disabled(tab: &mut Tab, global: &dyn PluginFrame, plugin: &str) {
    tab.entries.retain(|_, e| {
        if e.owner != plugin {
            return true;
        }
        send_audience(global, &e.audience, &SharedPacket::of(&e.item.remove()));
        false
    });
}
