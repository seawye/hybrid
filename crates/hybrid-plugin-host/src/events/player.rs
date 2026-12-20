//! Hook points of logins, deaths, world changes, game modes and interactions.

use std::cell::Cell;

use hybrid_abi::events::{self as ev, event};
use hybrid_abi::{self as abi};

use super::bus::{self, record};
use super::{InteractTarget, LoginOutcome, PlayerDeath, TextSlot, block_pos, id, uuid};
use crate::PluginHost;
use crate::api::events::convert::Conv;

impl PluginHost {
    /// A voice chat event (`VOICE_CONNECTED`, `VOICE_DISCONNECTED`, `VOICE_SPEAK`), as the voice
    /// chat plugin fires it (`events.fire_voice`): whether a handler cancelled it.
    pub fn voice_event(&self, kind: u32, player: u128, whispering: bool) -> bool {
        self.inner.voice_event(kind, player, whispering)
    }
}

impl crate::Inner {
    /// A voice chat event of the voice chat plugin (`VOICE_CONNECTED`, `VOICE_DISCONNECTED`,
    /// `VOICE_SPEAK`): whether a handler cancelled it (only `VOICE_SPEAK` may be). Runs on the
    /// calling voice thread, on no owner; no plugin listening costs one mask check.
    pub(crate) fn voice_event(&self, kind: u32, player: u128, whispering: bool) -> bool {
        if !matches!(
            kind,
            event::VOICE_CONNECTED | event::VOICE_DISCONNECTED | event::VOICE_SPEAK
        ) || !self.events.wants(kind)
        {
            return false;
        }
        let cancelled = self.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::VoiceEvent {
                        player: abi::Uuid::from_u128(player),
                        whispering: u32::from(whispering),
                    }
                );
            },
        );
        cancelled && kind == event::VOICE_SPEAK
    }
}

impl PluginHost {
    /// A player who authenticated is about to log in, before the server's checks
    /// (`PLAYER_PRE_LOGIN`, Bukkit's `AsyncPlayerPreLoginEvent`); `properties` are its
    /// profile's properties as the session server's JSON array. Runs on the calling login
    /// thread; handlers may block. `None` when no plugin listens.
    pub fn player_pre_login(
        &self,
        player: u128,
        name: &str,
        (address, hostname): (&str, &str),
        properties: &str,
    ) -> Option<LoginOutcome> {
        let kind = event::PLAYER_PRE_LOGIN;
        if !self.wants(kind) {
            return None;
        }
        let (message, profile) = (TextSlot::new(), TextSlot::new());
        let refused = self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::LoginEvent {
                        player: id(player),
                        name: abi::Str::new(name),
                        address: abi::Str::new(address),
                        reason: ev::login_reason::ALLOWED,
                        message: abi::Str::new(""),
                        message_out: message.out(),
                        hostname: abi::Str::new(hostname),
                        properties: abi::Str::new(properties),
                        profile_out: profile.out(),
                    }
                );
            },
        );
        Some(LoginOutcome {
            refused,
            message: message.take(),
            profile: profile.take().map(|t| match t {
                super::NewText::Plain(t) | super::NewText::Json(t) => t,
            }),
        })
    }

    /// A player logs in after the server's checks: `reason` is one of
    /// [`ev::login_reason`], `message` the refusal as JSON (empty when allowed). Runs on the
    /// global owner. `None` when no plugin listens.
    pub fn player_login(
        &self,
        player: u128,
        name: &str,
        (address, hostname): (&str, &str),
        reason: u32,
        message: &str,
    ) -> Option<LoginOutcome> {
        let kind = event::PLAYER_LOGIN;
        if !self.wants(kind) {
            return None;
        }
        let slot = TextSlot::display();
        let (name, address, message) = (
            abi::Str::new(name),
            abi::Str::new(address),
            abi::Str::new(message),
        );
        let refused = self.inner.fire_kind(
            kind,
            None,
            reason != ev::login_reason::ALLOWED,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    event::PLAYER_LOGIN,
                    ev::LoginEvent {
                        player: id(player),
                        name,
                        address,
                        reason,
                        message,
                        message_out: slot.out(),
                        hostname: abi::Str::new(hostname),
                        properties: abi::Str::new(""),
                        profile_out: std::ptr::null(),
                    }
                );
            },
        );
        Some(LoginOutcome {
            refused,
            message: slot.take(),
            profile: None,
        })
    }

    /// A player died; `message` is its death message as JSON (empty when none is shown) and
    /// `access` its world as far as the hook site lends it. `None` when no plugin listens.
    #[allow(clippy::too_many_arguments, reason = "one parameter per field")]
    pub fn player_death(
        &self,
        access: Option<&mut dyn crate::api::World>,
        world: u32,
        player: u128,
        damage_type: &str,
        killer: Option<u128>,
        message: &str,
        keep_inventory: bool,
    ) -> Option<PlayerDeath> {
        let kind = event::PLAYER_DEATH;
        if !self.wants(kind) {
            return None;
        }
        let slot = TextSlot::display();
        let keep = Cell::new(keep_inventory);
        let message = abi::Str::new(message);
        self.inner.fire_kind(
            kind,
            access,
            false,
            &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                let r = record!(
                    h,
                    c,
                    event::PLAYER_DEATH,
                    ev::PlayerDeathEvent {
                        world: conv.world(world),
                        player: id(player),
                        damage_type: Conv::key(damage_type),
                        killer: uuid(killer),
                        message,
                        message_out: slot.out(),
                        keep_inventory: u32::from(keep.get()),
                    }
                );
                keep.set(r.keep_inventory != 0);
            },
        );
        Some(PlayerDeath {
            message: slot.take(),
            keep_inventory: keep.get(),
        })
    }

    /// A mob died; `access` is its world as far as the hook site lends it.
    pub fn entity_death(
        &self,
        access: Option<&mut dyn crate::api::World>,
        world: u32,
        entity: u128,
        entity_type: &str,
        damage_type: &str,
        killer: Option<u128>,
    ) {
        let kind = event::ENTITY_DEATH;
        if !self.wants(kind) {
            return;
        }
        self.inner.fire_kind(
            kind,
            access,
            false,
            &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    event::ENTITY_DEATH,
                    ev::EntityDeathEvent {
                        world: conv.world(world),
                        entity: id(entity),
                        kind: Conv::key(entity_type),
                        damage_type: Conv::key(damage_type),
                        killer: uuid(killer),
                    }
                );
            },
        );
    }

    /// A player respawned (`respawn`) or arrived from another world, now in `world` at `pos`
    /// turned to `[yaw, pitch]`.
    pub fn player_world(
        &self,
        respawn: bool,
        world: &mut dyn crate::api::World,
        player: u128,
        from: u32,
        pos: [f64; 3],
        [yaw, pitch]: [f32; 2],
    ) {
        let kind = if respawn {
            event::PLAYER_RESPAWN
        } else {
            event::PLAYER_CHANGE_WORLD
        };
        if !self.wants(kind) {
            return;
        }
        let index = world.handle().index;
        self.inner.fire_kind(
            kind,
            Some(world),
            false,
            &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                let to = conv.location(crate::Location {
                    world: index,
                    pos,
                    yaw,
                    pitch,
                });
                record!(
                    h,
                    c,
                    kind,
                    ev::PlayerWorldEvent {
                        player: id(player),
                        from: conv.world(from),
                        to,
                    }
                );
            },
        );
    }

    /// A player's game mode is about to change (modes from [`abi::game_mode`]). Returns
    /// `false` when a plugin cancelled it.
    pub fn game_mode_change(
        &self,
        world: Option<&mut dyn crate::api::World>,
        player: u128,
        from: u32,
        to: u32,
    ) -> bool {
        self.dispatch_mode_change(bus::Scope::Local(world), player, from, to)
    }

    /// A change from a global plugin call, before borrowing either world.
    pub fn global_mode_change(
        &self,
        worlds: &mut dyn crate::GlobalWorlds,
        player: u128,
        from: u32,
        to: u32,
    ) -> bool {
        self.dispatch_mode_change(bus::Scope::Global(worlds), player, from, to)
    }

    fn dispatch_mode_change(
        &self,
        scope: bus::Scope<'_>,
        player: u128,
        from: u32,
        to: u32,
    ) -> bool {
        let kind = event::PLAYER_GAME_MODE_CHANGE;
        let Some(list) = bus::Slot::of(kind).and_then(|slot| self.inner.events.list(slot)) else {
            return true;
        };
        let mut fire = |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
            record!(
                h,
                c,
                kind,
                ev::GameModeEvent {
                    player: id(player),
                    from,
                    to
                }
            );
        };
        !self
            .inner
            .fire_list(&list, kind, scope, None, false, &mut fire)
    }

    /// A player uses `item` in `hand` (from [`abi::hand`]) on a block or in the air, hits a
    /// block or the air, or steps on a block; `action` is one of [`abi::interact`]. `stack` is
    /// the whole stack as SNBT (empty: one of `item`). Returns `false` when a plugin cancelled
    /// it.
    #[allow(clippy::too_many_arguments, reason = "one parameter per field")]
    pub fn player_interact(
        &self,
        access: Option<&mut dyn crate::api::World>,
        world: u32,
        player: u128,
        action: u32,
        hand: u32,
        item: &str,
        stack: &str,
        block: Option<InteractTarget<'_>>,
    ) -> bool {
        let kind = event::PLAYER_INTERACT;
        if !self.wants(kind) {
            return true;
        }
        let pos = block_pos(block.map_or([0; 3], |b| b.pos));
        let face = block.map_or(0, |b| b.face);
        let state = block.map_or("", |b| b.state);
        let cursor = block.and_then(|b| b.cursor);
        let [cx, cy, cz] = cursor.unwrap_or([0.0; 3]);
        !self.inner.fire_kind(
            kind,
            access,
            false,
            &mut |c: &mut bool, conv: &mut Conv, h: bus::Handlers<'_>| {
                let item = if stack.is_empty() {
                    conv.item_of(item)
                } else {
                    conv.item(stack)
                };
                record!(
                    h,
                    c,
                    event::PLAYER_INTERACT,
                    ev::InteractEvent {
                        world: conv.world(world),
                        player: id(player),
                        action,
                        hand,
                        item,
                        pos,
                        face,
                        state: conv.state(state),
                        cursor: hybrid_abi::Vec3 {
                            x: cx,
                            y: cy,
                            z: cz
                        },
                        has_cursor: u32::from(cursor.is_some())
                    }
                );
            },
        )
    }
}

impl PluginHost {
    /// Whether a plugin listens to dialog custom clicks (check before decoding a payload).
    pub fn wants_custom_click(&self) -> bool {
        self.wants(event::PLAYER_CUSTOM_CLICK)
    }

    /// A player clicked a dialog button or link with a custom action (`custom_click_action`):
    /// `payload` is its payload as SNBT, empty without one; `world` is the player's world,
    /// read-only for the handlers.
    pub fn player_custom_click(
        &self,
        world: Option<&mut dyn crate::api::World>,
        player: u128,
        action: &str,
        payload: &str,
    ) {
        let kind = event::PLAYER_CUSTOM_CLICK;
        if !self.wants(kind) {
            return;
        }
        self.inner.fire_kind(
            kind,
            world,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    kind,
                    ev::CustomClickEvent {
                        player: id(player),
                        id: abi::Str::new(action),
                        payload: abi::Str::new(payload),
                    }
                );
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use hybrid_abi::events::event;

    #[test]
    fn voice_events_cost_a_mask_check_without_listeners() {
        let host = crate::PluginHost::empty();
        assert!(!host.wants(event::VOICE_SPEAK));
        assert!(!host.voice_event(event::VOICE_SPEAK, 1, true));
        assert!(!host.voice_event(event::PLAYER_JOIN, 1, false));
    }
}
