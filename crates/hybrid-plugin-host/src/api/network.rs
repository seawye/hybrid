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
        // Before 1.6 the record ends before `filter`.
        if (spec.size as usize) < std::mem::offset_of!(PacketSpec, filter) {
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

    fn decode(&self, state: u32, direction: u32, body: &[u8], flags: u32) -> Result<Vec<u8>> {
        let protocol = self.inner.packets.protocol().map_err(Error::code)?;
        let value = protocol
            .decode_value(state, direction, body)
            .map_err(|(s, m)| Error::new(s, m))?;
        if flags & packet_value::SNBT != 0 {
            let text = hybrid_nbt::snbt::to_string(&hybrid_nbt::Tag::Compound(value));
            return Ok(text.into_bytes());
        }
        let mut out = Vec::new();
        hybrid_nbt::write::write_named("", &value, &mut out)
            .map_err(|e| Error::new(status::ERROR, format!("NBT: {e}")))?;
        Ok(out)
    }

    fn encode(
        &self,
        state: u32,
        direction: u32,
        id: i32,
        value: &[u8],
        flags: u32,
    ) -> Result<Vec<u8>> {
        let protocol = self.inner.packets.protocol().map_err(Error::code)?;
        let value = if flags & packet_value::SNBT != 0 {
            let text =
                std::str::from_utf8(value).map_err(|_| Error::invalid("the SNBT is not UTF-8"))?;
            hybrid_nbt::snbt::parse_compound(text)
                .map_err(|e| Error::invalid(format!("SNBT: {e}")))?
        } else {
            let mut input = value;
            let mut budget = hybrid_nbt::Budget::new(
                u64::from(network_limits::MAX_BODY),
                hybrid_nbt::read::MAX_DEPTH,
            );
            hybrid_nbt::read::read_named(&mut input, &mut budget)
                .map_err(|e| Error::invalid(format!("NBT: {e}")))?
        };
        protocol
            .encode_value(state, direction, id, &value)
            .map_err(|(s, m)| Error::new(s, m))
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

    fn subscribe_http(&self, spec: &HttpSpec) -> Result<u64> {
        if (spec.size as usize) < size_of::<HttpSpec>() {
            Err(Error::invalid("the HTTP spec is too small"))
        } else {
            self.inner
                .packets
                .http
                .add(self.plugin, spec)
                .map_err(Error::from)
        }
    }

    fn unsubscribe_http(&self, handler: u64) -> Result<()> {
        match self
            .inner
            .packets
            .http
            .remove(self.plugin.local, Some(handler))
        {
            status::OK => Ok(()),
            s => Err(Error::code(s)),
        }
    }

    fn http_write(&self, connection: u64, data: &[u8]) -> Result<()> {
        let port = self.inner.packets.http.port().map_err(Error::code)?;
        match port.write(self.plugin.local, connection, data) {
            status::OK => Ok(()),
            s => Err(Error::code(s)),
        }
    }

    fn http_close(&self, connection: u64) -> Result<()> {
        let port = self.inner.packets.http.port().map_err(Error::code)?;
        match port.close(self.plugin.local, connection) {
            status::OK => Ok(()),
            s => Err(Error::code(s)),
        }
    }
}
