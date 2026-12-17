//! Boss bars of plugins: Vanilla's `boss_event` bars with a handle, shown to the players a
//! plugin names, again after a reconfiguration.

use std::collections::HashSet;
use std::sync::Arc;

use hybrid_game::player::PacketSink;
use hybrid_plugin_host::api::{Error, Result};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{
    BossBarColor, BossBarFlags, BossBarOverlay, BossEvent, BossEventOperation,
};
use hybrid_protocol::text::Component;
use hybrid_protocol::types::Uuid as WireUuid;

use super::{Locked, Owned, State, owned, send_to, viewers};
use crate::PluginFrame;

/// What a bar shows.
#[derive(Debug, Clone, PartialEq)]
pub struct BarState {
    pub name: Component,
    pub progress: f32,
    pub color: BossBarColor,
    pub overlay: BossBarOverlay,
    pub flags: BossBarFlags,
}

/// A bar of a plugin with its viewers.
#[derive(Debug)]
pub(super) struct Bar {
    pub(super) owner: String,
    /// The bar's id on the clients.
    id: u128,
    state: BarState,
    pub(super) viewers: HashSet<u128>,
}

impl Owned for Bar {
    fn owner(&self) -> &str {
        &self.owner
    }
}

impl Bar {
    pub(super) fn new(owner: &str, state: BarState) -> Bar {
        Bar {
            owner: owner.to_owned(),
            id: super::new_uuid(),
            state,
            viewers: HashSet::new(),
        }
    }

    fn packet(&self, operation: BossEventOperation) -> Arc<SharedPacket> {
        SharedPacket::of(&BossEvent {
            id: WireUuid(self.id),
            operation,
        })
    }

    fn add(&self) -> Arc<SharedPacket> {
        let s = &self.state;
        self.packet(BossEventOperation::Add {
            name: s.name.clone(),
            progress: s.progress,
            color: s.color,
            overlay: s.overlay,
            flags: s.flags,
        })
    }
}

/// `bar_set`: only what changed goes to the viewers.
pub(super) fn set(
    state: &mut Locked<'_>,
    global: &dyn PluginFrame,
    owner: &str,
    handle: u64,
    new: &BarState,
) -> Result<()> {
    let bar = owned(&mut state.bars, owner, handle)?;
    let old = std::mem::replace(&mut bar.state, new.clone());
    let mut packets = Vec::new();
    if old.name != new.name {
        packets.push(bar.packet(BossEventOperation::UpdateName(new.name.clone())));
    }
    #[allow(clippy::float_cmp, reason = "a change of the value as set")]
    if old.progress != new.progress {
        packets.push(bar.packet(BossEventOperation::UpdateProgress(new.progress)));
    }
    if (old.color, old.overlay) != (new.color, new.overlay) {
        packets.push(bar.packet(BossEventOperation::UpdateStyle {
            color: new.color,
            overlay: new.overlay,
        }));
    }
    if old.flags != new.flags {
        packets.push(bar.packet(BossEventOperation::UpdateProperties(new.flags)));
    }
    send_to(global, &bar.viewers, &packets);
    Ok(())
}

/// `bar_show`.
pub(super) fn show(
    state: &mut Locked<'_>,
    global: &dyn PluginFrame,
    owner: &str,
    handle: u64,
    named: &[u128],
    shown: bool,
) -> Result<()> {
    owned(&mut state.bars, owner, handle)?;
    let online = if shown {
        viewers(global, named)?
    } else {
        named.to_vec()
    };
    let bar = owned(&mut state.bars, owner, handle)?;
    let changed: HashSet<u128> = online
        .into_iter()
        .filter(|&v| {
            if shown {
                bar.viewers.insert(v)
            } else {
                bar.viewers.remove(&v)
            }
        })
        .collect();
    let packet = if shown {
        bar.add()
    } else {
        bar.packet(BossEventOperation::Remove)
    };
    send_to(global, &changed, &[packet]);
    Ok(())
}

/// `bar_release`, also of a disabled plugin's bars.
pub(super) fn release(
    state: &mut Locked<'_>,
    global: &dyn PluginFrame,
    owner: &str,
    handle: u64,
) -> Result<()> {
    owned(&mut state.bars, owner, handle)?;
    if let Some(bar) = state.bars.remove(&handle) {
        send_to(
            global,
            &bar.viewers,
            &[bar.packet(BossEventOperation::Remove)],
        );
    }
    Ok(())
}

/// The bars of a joining player (after a reconfiguration).
pub(super) fn joined(state: &State, sink: &dyn PacketSink, player: u128) {
    for bar in state.bars.values().filter(|b| b.viewers.contains(&player)) {
        sink.send_shared(&bar.add());
    }
}

/// A progress between 0 and 1.
pub fn check_progress(progress: f32) -> Result<f32> {
    if (0.0..=1.0).contains(&progress) {
        Ok(progress)
    } else {
        Err(Error::invalid("the progress is not between 0 and 1"))
    }
}
