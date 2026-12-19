//! The hook points of the events of events 1.30 that carry more than the generic record holds:
//! the server list ping, tab completion, ticks, plugins enabled and disabled, reloads, cookies,
//! permission changes and the entities of a chunk. Each returns after one mask test while no
//! plugin listens.

use std::fmt::Write as _;

use hybrid_abi::events::{self as ev, event};
use hybrid_abi::{self as abi};

use super::bus::{self, record};
use super::{NewText, TextSlot, id};
use crate::PluginHost;
use crate::api::events::convert::Conv;

/// What the server answers a server list ping with; handlers change it in place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PingStatus {
    /// The client's address.
    pub address: String,
    /// The host name and port the client connected to.
    pub hostname: String,
    /// The client's protocol version.
    pub client_protocol: i32,
    /// The message of the day as JSON.
    pub motd: String,
    /// Players shown online.
    pub online: i32,
    /// The player limit shown.
    pub max: i32,
    /// Whether no player numbers and names are shown.
    pub hide_players: bool,
    /// The players shown, a JSON array of `{"name", "id"}`.
    pub sample: String,
    /// The icon as a data URL; empty for none.
    pub favicon: String,
    /// The version name.
    pub version: String,
    /// The protocol version.
    pub protocol: i32,
}

/// The text of a replacement, JSON or plain as the handler gave it.
fn text_of(text: NewText) -> String {
    match text {
        NewText::Plain(s) | NewText::Json(s) => s,
    }
}

/// A message of the day a handler set: plain text becomes a text component.
fn motd_of(text: NewText) -> String {
    match text {
        NewText::Json(s) => s,
        NewText::Plain(s) => {
            let mut json = String::from("{\"text\":\"");
            for ch in s.chars() {
                match ch {
                    '"' => json.push_str("\\\""),
                    '\\' => json.push_str("\\\\"),
                    c if u32::from(c) < 0x20 => {
                        let _ = write!(json, "\\u{:04x}", u32::from(c));
                    }
                    c => json.push(c),
                }
            }
            json.push_str("\"}");
            json
        }
    }
}

impl PluginHost {
    /// A client asks for the server list status (`SERVER_LIST_PING`); runs on the calling
    /// thread, no owner. `None` when no plugin listens; else whether a handler cancelled it
    /// (no answer), with `status` changed in place.
    pub fn server_list_ping(&self, status: &mut PingStatus) -> Option<bool> {
        let kind = event::SERVER_LIST_PING;
        if !self.wants(kind) {
            return None;
        }
        let (motd, sample, favicon, version) = (
            TextSlot::display(),
            TextSlot::display(),
            TextSlot::display(),
            TextSlot::display(),
        );
        let mut out = (
            status.online,
            status.max,
            status.hide_players,
            status.protocol,
        );
        let cancelled = self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                let r = record!(
                    h,
                    c,
                    event::SERVER_LIST_PING,
                    ev::ServerListPingEvent {
                        address: abi::Str::new(&status.address),
                        hostname: abi::Str::new(&status.hostname),
                        client_protocol: status.client_protocol,
                        motd: abi::Str::new(&status.motd),
                        motd_out: motd.out(),
                        online: out.0,
                        max: out.1,
                        hide_players: u32::from(out.2),
                        sample: abi::Str::new(&status.sample),
                        sample_out: sample.out(),
                        favicon: abi::Str::new(&status.favicon),
                        favicon_out: favicon.out(),
                        version: abi::Str::new(&status.version),
                        version_out: version.out(),
                        protocol: out.3,
                    }
                );
                out = (r.online, r.max, r.hide_players != 0, r.protocol);
            },
        );
        (
            status.online,
            status.max,
            status.hide_players,
            status.protocol,
        ) = out;
        if let Some(t) = motd.take() {
            status.motd = motd_of(t);
        }
        if let Some(t) = sample.take() {
            status.sample = text_of(t);
        }
        if let Some(t) = favicon.take() {
            status.favicon = text_of(t);
        }
        if let Some(t) = version.take() {
            status.version = text_of(t);
        }
        Some(cancelled)
    }

    /// A player's client asks for suggestions of `line` (`TAB_COMPLETE`), after the server's
    /// command tree answered with `suggestions` replacing from byte `start`; runs on the
    /// calling thread, no owner. `None` when no plugin listens; else `Err(())` when a handler
    /// cancelled it, or the start and the suggestions as a JSON array a handler set.
    pub fn tab_complete(
        &self,
        player: u128,
        line: &str,
        start: &mut u32,
        suggestions: &[&str],
    ) -> Option<Result<Option<String>, ()>> {
        let kind = event::TAB_COMPLETE;
        if !self.wants(kind) {
            return None;
        }
        let texts: Vec<abi::Str> = suggestions.iter().map(|s| abi::Str::new(s)).collect();
        let slot = TextSlot::display();
        let mut at = *start;
        let cancelled = self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                let r = record!(
                    h,
                    c,
                    event::TAB_COMPLETE,
                    ev::TabCompleteEvent {
                        player: id(player),
                        line: abi::Str::new(line),
                        start: at,
                        suggestions: abi::Items::new(&texts),
                        suggestions_out: slot.out(),
                    }
                );
                at = r.start;
            },
        );
        if cancelled {
            return Some(Err(()));
        }
        *start = at;
        Some(Ok(slot.take().map(text_of)))
    }

    /// A player's client is about to receive Brigadier suggestions for `buffer`
    /// (`PAPER_ASYNC_PLAYER_SEND_SUGGESTIONS`), with `entries` as `(text, tooltip_json)` pairs
    /// replacing `[start, start + length)` (UTF-16 offsets).
    ///
    /// Returns `None` when no plugin listens; `Some(Err(()))` when cancelled;
    /// `Some(Ok(None))` when not replaced (though `start` / `length` may have changed);
    /// `Some(Ok(Some(json)))` when `suggestions_out` replaced the suggestions.
    pub fn async_player_send_suggestions(
        &self,
        player: u128,
        buffer: &str,
        start: &mut u32,
        length: &mut u32,
        entries: &[(&str, Option<&str>)],
    ) -> Option<Result<Option<String>, ()>> {
        let kind = event::PAPER_ASYNC_PLAYER_SEND_SUGGESTIONS;
        if !self.wants(kind) {
            return None;
        }
        let records: Vec<ev::SuggestionEntry> = entries
            .iter()
            .map(|(text, tooltip)| ev::SuggestionEntry {
                text: abi::Str::new(text),
                tooltip: match tooltip {
                    Some(json) if !json.is_empty() => abi::Text {
                        text: abi::Str::new(json),
                        format: abi::text_format::JSON,
                    },
                    _ => abi::Text {
                        text: abi::Str::new(""),
                        format: abi::text_format::PLAIN,
                    },
                },
            })
            .collect();
        let slot = TextSlot::display();
        let mut at = *start;
        let mut len = *length;
        let cancelled = self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                let r = record!(
                    h,
                    c,
                    kind,
                    ev::AsyncPlayerSendSuggestionsEvent {
                        player: id(player),
                        buffer: abi::Str::new(buffer),
                        start: at,
                        length: len,
                        entries: abi::Items::new(&records),
                        suggestions_out: slot.out(),
                    }
                );
                at = r.start;
                len = r.length;
            },
        );
        if cancelled {
            return Some(Err(()));
        }
        *start = at;
        *length = len;
        Some(Ok(slot.take().map(text_of)))
    }

    /// A command is being registered into the Brigadier command tree (`PAPER_COMMAND_REGISTERED`).
    ///
    /// Returns `None` when no plugin listens; `Some(Err(()))` when cancelled (omit from tree);
    /// `Some(Ok(Some(new_literal)))` when a handler replaced the root literal;
    /// `Some(Ok(None))` when accepted unchanged.
    #[allow(clippy::too_many_arguments, reason = "one parameter per event field")]
    pub fn command_registered(
        &self,
        command: &str,
        label: &str,
        aliases: &[&str],
        literal: &str,
        brigadier_json: &str,
        raw_args: bool,
    ) -> Option<Result<Option<String>, ()>> {
        let kind = event::PAPER_COMMAND_REGISTERED;
        if !self.wants(kind) {
            return None;
        }
        let aliases: Vec<abi::Str> = aliases.iter().map(|s| abi::Str::new(s)).collect();
        let slot = TextSlot::new();
        let cancelled = self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::CommandRegisteredEvent {
                        command: abi::Str::new(command),
                        label: abi::Str::new(label),
                        aliases: abi::Items::new(&aliases),
                        literal: abi::Str::new(literal),
                        literal_out: slot.out(),
                        brigadier_json: abi::Str::new(brigadier_json),
                        raw_args: u32::from(raw_args),
                    }
                );
            },
        );
        if cancelled {
            return Some(Err(()));
        }
        Some(Ok(slot.take().map(text_of)))
    }

    /// Whether a plugin listens to `TICK_START` or `TICK_END`: one mask test each.
    pub fn wants_ticks(&self) -> bool {
        self.wants(event::TICK_START) || self.wants(event::TICK_END)
    }

    /// A server tick starts (`TICK_START`) or ended (`TICK_END`, with its duration and the
    /// nanoseconds left until the next is due). Runs on the global owner.
    pub fn tick_event(&self, end: bool, tick: u64, duration: u64, remaining: i64) {
        let kind = if end {
            event::TICK_END
        } else {
            event::TICK_START
        };
        if !self.wants(kind) {
            return;
        }
        self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::TickEvent {
                        tick,
                        duration,
                        remaining
                    }
                );
            },
        );
    }

    /// The data packs were reloaded (`RESOURCES_RELOADED`, `cause` one of
    /// [`ev::reload_cause`]). Runs on the global owner.
    pub fn resources_reloaded(&self, cause: u32) {
        let kind = event::RESOURCES_RELOADED;
        if !self.wants(kind) {
            return;
        }
        self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(h, c, kind, ev::ReloadEvent { cause });
            },
        );
    }

    /// Notes a cookie request a plugin sent to `player`'s client; false when too many are
    /// open (the request is then not sent).
    pub fn cookie_requested(&self, player: u128, key: &str) -> bool {
        /// Open requests over all players; a client that never answers holds them until it
        /// leaves.
        const MAX_OPEN: usize = 4096;
        let Ok(mut open) = self.inner.cookie_requests.lock() else {
            return false;
        };
        if open.len() >= MAX_OPEN {
            return false;
        }
        open.push((player, key.to_owned()));
        true
    }

    /// A player's client answered a cookie request (`COOKIE_RESPONSE`; `value` `None` when it
    /// has no such cookie). Runs on the global owner. False when no plugin asked for it: the
    /// server then kicks like Vanilla (`handleCookieResponse`).
    pub fn cookie_response(&self, player: u128, key: &str, value: Option<&[u8]>) -> bool {
        let kind = event::COOKIE_RESPONSE;
        {
            let Ok(mut open) = self.inner.cookie_requests.lock() else {
                return false;
            };
            let Some(i) = open.iter().position(|(p, k)| *p == player && k == key) else {
                return false;
            };
            open.swap_remove(i);
        }
        if !self.wants(kind) {
            return true;
        }
        self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::CookieEvent {
                        player: id(player),
                        key: abi::Str::new(key),
                        present: u32::from(value.is_some()),
                        value: abi::Bytes::new(value.unwrap_or_default())
                    }
                );
            },
        );
        true
    }

    /// A player's permission `node` changed (`PERMISSIONS_CHANGED`, `change` one of
    /// [`ev::permission_change`]). Runs on the global owner.
    pub fn permissions_changed(&self, player: u128, node: &str, change: u32) {
        let kind = event::PERMISSIONS_CHANGED;
        if !self.wants(kind) {
            return;
        }
        self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::PermissionsEvent {
                        player: id(player),
                        node: abi::Str::new(node),
                        change
                    }
                );
            },
        );
    }
}

impl crate::Inner {
    /// A plugin was enabled or is about to be disabled (`PLUGIN_ENABLE`, `PLUGIN_DISABLE`), to
    /// every other plugin. Runs on the calling thread (the global owner).
    pub(crate) fn plugin_state(&self, plugin: &crate::Plugin, enabled: bool) {
        let kind = if enabled {
            event::PLUGIN_ENABLE
        } else {
            event::PLUGIN_DISABLE
        };
        let Some(slot) = bus::Slot::of(kind) else {
            return;
        };
        if !self.events.wants(kind) {
            return;
        }
        let version = plugin.manifest.version.as_str();
        self.fire(
            slot,
            kind,
            None,
            Some(plugin.local),
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::PluginStateEvent {
                        plugin: abi::Str::new(plugin.id()),
                        version: abi::Str::new(version)
                    }
                );
            },
        );
    }
}
