//! `hybrid.events`: the host side of [`hybrid_abi::events`].

use std::sync::atomic::Ordering;

use hybrid_abi::events::{Events, SubscribeSpec, event};
#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::{
    Aabb, BlockBox, BlockPos, BlockState, Bool, Bytes, Ctx, DataValue, Each, In, InOut, ItemStack,
    Items, ItemsMut, Key, Location, Opt, Owner, PluginId, Ptr, Str, Text, Uuid, Value, Vec3,
    WorldHandle,
};

hybrid_abi::hybrid_events!(crate::api::generate::host_interface {
    global EventsGlobal, read EventsRead, write EventsWrite, host EventsHost;
});

mod client;
mod containers;
pub(crate) mod convert;
mod extra;
pub(crate) mod game;
mod gameplay;
mod player_items;
pub(crate) mod systems;
mod text;

/// The longest plugin event name in bytes.
const MAX_NAME: usize = 256;

impl EventsHost for crate::api::HostCall<'_> {
    fn subscribe(&self, spec: &SubscribeSpec) -> crate::api::Result<u64> {
        // Since 1.14 also after `load`: the subscriptions are a snapshot replaced under the
        // bus's writer lock, so a dispatch takes no lock either way.
        let late = !self.inner.may_register(self.plugin);
        if late && (!self.inner.is_running() || !self.plugin.enabled.load(Ordering::Acquire)) {
            return Err(crate::api::Error::new(
                hybrid_abi::status::WRONG_PHASE,
                "handlers are added in load or while the plugin is enabled",
            ));
        }
        if (spec.size as usize) < size_of::<SubscribeSpec>() {
            return Err(crate::api::Error::invalid("the spec is too small"));
        }
        if spec.kind < event::FIRST_CUSTOM && !self.inner.fires(spec.kind) {
            return Err(crate::api::Error::new(
                hybrid_abi::status::UNSUPPORTED,
                "this server never fires that event",
            ));
        }
        self.inner.events.add(self.plugin, spec)
    }

    fn unsubscribe(&self, handler: u64) -> crate::api::Result<()> {
        if self.inner.events.remove_id(self.plugin.local, handler) {
            Ok(())
        } else {
            Err(crate::api::Error::not_found(
                "no handler of this plugin with that handle",
            ))
        }
    }

    fn kind_of(&self, name: &str) -> crate::api::Result<u32> {
        if name.is_empty() || name.len() > MAX_NAME {
            return Err(crate::api::Error::invalid(
                "an event name has 1 to 256 bytes",
            ));
        }
        self.inner.events.custom_kind(name).ok_or_else(|| {
            crate::api::Error::new(hybrid_abi::status::LIMIT, "too many plugin events")
        })
    }

    fn fire(&self, ctx: Ctx, kind: u32, data: &[u8]) -> crate::api::Result<bool> {
        let index = kind
            .checked_sub(event::FIRST_CUSTOM)
            .and_then(|i| usize::try_from(i).ok())
            .ok_or_else(|| {
                crate::api::Error::invalid("not a plugin event kind (events.kind_of)")
            })?;
        // SAFETY: checked against the contexts of this thread's running callbacks.
        let mut held = (!ctx.is_null())
            .then(|| unsafe { crate::context::ctx(ctx) })
            .map(|held| held.ok_or_else(crate::api::Error::wrong_phase))
            .transpose()?;
        let world = held
            .as_mut()
            .and_then(|c| crate::context::reborrow(&mut c.world));
        let source = (self.plugin.local, self.plugin.id());
        self.inner
            .fire_custom(index, source, data, world, false)
            .map_err(crate::api::Error::from)
    }

    fn fired_kinds(&self, out: &mut dyn FnMut(&u32)) -> crate::api::Result<()> {
        let mut kinds: Vec<u32> = hybrid_abi::meta::EVENT_RECORDS
            .iter()
            .map(|r| r.kind)
            .filter(|&kind| self.inner.fires(kind))
            .collect();
        kinds.sort_unstable();
        kinds.dedup();
        for kind in &kinds {
            out(kind);
        }
        Ok(())
    }

    fn take_stages(&self, ctx: Ctx) -> crate::api::Result<bool> {
        Ok(crate::events::bus::take_stages(ctx))
    }

    fn set_armed(&self, handler: u64, armed: bool) -> crate::api::Result<()> {
        if self
            .inner
            .events
            .set_armed(self.plugin.local, handler, armed)
        {
            Ok(())
        } else {
            Err(crate::api::Error::not_found(
                "no handler of this plugin with that handle",
            ))
        }
    }

    fn fire_voice(&self, kind: u32, player: Uuid, whispering: bool) -> crate::api::Result<bool> {
        if !matches!(
            kind,
            event::VOICE_CONNECTED | event::VOICE_DISCONNECTED | event::VOICE_SPEAK
        ) {
            return Err(crate::api::Error::invalid("not a voice chat event kind"));
        }
        Ok(self.inner.voice_event(kind, player.to_u128(), whispering))
    }
}
