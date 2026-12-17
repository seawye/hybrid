//! `hybrid.network`: the host side of [`hybrid_abi::network`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the types of the definition"
)]
use hybrid_abi::network::*;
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

hybrid_abi::hybrid_network!(crate::api::generate::host_interface {
    global NetworkGlobal, read NetworkRead, write NetworkWrite, host NetworkHost;
});

use std::sync::PoisonError;

use hybrid_abi::status;

use crate::api::{Error, HostCall, Result};
use crate::{Inner, Plugin};

/// Whether `channel` is a valid plugin channel (`namespace:path`).
pub(crate) fn valid_channel(channel: &str) -> bool {
    let valid = |s: &str, extra: &[u8]| {
        !s.is_empty()
            && s.bytes().all(|b| {
                b.is_ascii_lowercase()
                    || b.is_ascii_digit()
                    || b"_-.".contains(&b)
                    || extra.contains(&b)
            })
    };
    channel.len() <= 256
        && channel
            .split_once(':')
            .is_some_and(|(ns, path)| valid(ns, b"") && valid(path, b"/"))
}

impl Inner {
    /// Registers a plugin channel of `plugin` (any phase).
    pub(crate) fn register_channel(&self, plugin: &Plugin, channel: &str) -> Result<()> {
        if !valid_channel(channel) {
            return Err(Error::invalid(format!("{channel:?} is no channel name")));
        }
        let mut channels = self
            .channels
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let mine = channels.iter().filter(|(p, _)| *p == plugin.local).count();
        if mine >= network_limits::MAX_CHANNELS as usize {
            return Err(Error::new(status::INVALID_ARGUMENT, "too many channels"));
        }
        if !channels
            .iter()
            .any(|(p, c)| *p == plugin.local && c == channel)
        {
            channels.push((plugin.local, channel.to_owned()));
        }
        Ok(())
    }

    /// Opens a transaction of `plugin` with a player and sends its ping; its id.
    pub(crate) fn send_transaction(&self, plugin: &Plugin, player: u128) -> Result<i32> {
        let server = self.server().ok_or_else(Error::wrong_phase)?;
        let transactions = &self.packets.transactions;
        let tx = transactions
            .open(plugin.local, player)
            .ok_or_else(|| Error::new(status::WRONG_PHASE, "no open transactions here"))?;
        let Some(body) = self.packets.transaction_body(tx) else {
            transactions.cancel(player, tx);
            return Err(Error::new(
                status::UNSUPPORTED,
                "the server has no ping packet",
            ));
        };
        let sent = <dyn crate::api::Server as NetworkGlobal>::send(
            server.api(),
            &crate::api::Caller::new(plugin),
            Uuid::from_u128(player),
            &body,
            0,
        );
        if let Err(e) = sent {
            transactions.cancel(player, tx);
            return Err(e);
        }
        Ok(tx)
    }
}

impl NetworkHost for HostCall<'_> {
    fn subscribe(&self, spec: &PacketSpec) -> Result<u64> {
        if (spec.size as usize) < size_of::<PacketSpec>() {
            Err(Error::invalid("the packet spec is too small"))
        } else {
            self.inner
                .packets
                .add(self.plugin, spec)
                .map_err(Error::from)
        }
    }

    fn unsubscribe(&self, listener: u64) -> Result<()> {
        match self.inner.packets.remove(self.plugin.local, Some(listener)) {
            status::OK => Ok(()),
            s => Err(Error::code(s)),
        }
    }

    fn packet_id(&self, state: u32, direction: u32, name: &str) -> Result<i32> {
        self.inner
            .packets
            .id_of(direction, state, name)
            .map_err(Error::from)
    }

    fn packet_name(&self, state: u32, direction: u32, id: i32) -> Result<String> {
        self.inner
            .packets
            .name_of(direction, state, id)
            .map(str::to_owned)
            .map_err(Error::from)
    }

    fn protocol_version(&self) -> Result<i32> {
        self.inner.packets.protocol_version().map_err(Error::from)
    }

    fn register_channel(&self, channel: &str) -> Result<()> {
        self.inner.register_channel(self.plugin, channel)
    }

    fn subscribe_transactions(&self, spec: &TransactionSpec) -> Result<u64> {
        if (spec.size as usize) < size_of::<TransactionSpec>() {
            Err(Error::invalid("the transaction spec is too small"))
        } else {
            self.inner
                .packets
                .add_transactions(self.plugin, spec)
                .map_err(Error::from)
        }
    }

    fn unsubscribe_transactions(&self, handler: u64) -> Result<()> {
        match self
            .inner
            .packets
            .remove_transactions(self.plugin.local, Some(handler))
        {
            status::OK => Ok(()),
            s => Err(Error::code(s)),
        }
    }

    fn send_transaction(&self, player: Uuid) -> Result<i32> {
        self.inner.send_transaction(self.plugin, player.to_u128())
    }
}
