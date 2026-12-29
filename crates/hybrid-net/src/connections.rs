//! Connections by their number (the packet tap's `connection`), for plugins that talk to a
//! connection in any state: protocol translators that answer in the server's place before the
//! login, configuration tasks that keep a client in configuration, and identity plugins that
//! give a logging-in connection its profile (Floodgate).

use crate::outbound::Outbound;
use crate::player::Injector;
use hybrid_protocol::packets::configuration as cfg;
use hybrid_protocol::text::Component;
use hybrid_protocol::types::{GameProfile, Identifier, RawBytes};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::Notify;

/// Why a call on a connection failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionError {
    /// No open connection has this number.
    NotFound,
    /// The body is empty or too long.
    Invalid,
    /// Too many fed packets wait.
    Limit,
    /// The connection has left configuration.
    WrongPhase,
}

/// The longest body a plugin sends or feeds (Vanilla's limit of an uncompressed packet).
const MAX_BODY: usize = 1 << 23;
/// The longest clientbound plugin message in bytes (1 MiB).
const MAX_PLUGIN_MESSAGE: usize = 1 << 20;

pub(crate) const PHASE_OTHER: u8 = 0;
pub(crate) const PHASE_CONFIGURATION: u8 = 1;
pub(crate) const PHASE_PLAY: u8 = 2;

/// A pending plugin-initiated disconnect on a connection.
#[derive(Debug, Default)]
pub(crate) struct DisconnectSlot {
    reason: Mutex<Option<Component>>,
    pub(crate) notify: Notify,
}

impl DisconnectSlot {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub(crate) fn set(&self, reason: Component) {
        *self.reason.lock().unwrap_or_else(PoisonError::into_inner) = Some(reason);
        self.notify.notify_one();
    }

    pub(crate) fn take(&self) -> Option<Component> {
        self.reason
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

/// The plugins that keep one connection in configuration.
#[derive(Debug, Default)]
pub(crate) struct Holds {
    /// The holding plugins; `None` once the connection has left configuration.
    plugins: Mutex<Option<Vec<u32>>>,
    /// Wakes the read loop when the last hold is released.
    pub(crate) released: Notify,
}

impl Holds {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            plugins: Mutex::new(Some(Vec::new())),
            released: Notify::new(),
        })
    }

    /// No plugin holds the connection.
    pub(crate) fn is_free(&self) -> bool {
        self.plugins
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_none_or(Vec::is_empty)
    }

    /// The connection leaves configuration: later holds are refused.
    pub(crate) fn close(&self) {
        *self.plugins.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// The connection enters configuration again: ensures holds are open.
    pub(crate) fn open(&self) {
        let mut plugins = self.plugins.lock().unwrap_or_else(PoisonError::into_inner);
        if plugins.is_none() {
            *plugins = Some(Vec::new());
        }
    }

    /// The connection goes back to configuration: `plugin` holds it there.
    pub(crate) fn reopen(&self, plugin: u32) {
        let mut plugins = self.plugins.lock().unwrap_or_else(PoisonError::into_inner);
        let plugins = plugins.get_or_insert_with(Vec::new);
        if !plugins.contains(&plugin) {
            plugins.push(plugin);
        }
    }

    pub(crate) fn hold(&self, plugin: u32) -> Result<(), ConnectionError> {
        let mut plugins = self.plugins.lock().unwrap_or_else(PoisonError::into_inner);
        let plugins = plugins.as_mut().ok_or(ConnectionError::WrongPhase)?;
        if !plugins.contains(&plugin) {
            plugins.push(plugin);
        }
        Ok(())
    }

    fn release(&self, plugin: u32) {
        let mut plugins = self.plugins.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(p) = plugins.as_mut()
            && let Some(i) = p.iter().position(|&x| x == plugin)
        {
            p.swap_remove(i);
            if p.is_empty() {
                self.released.notify_one();
            }
        }
    }
}

/// The profile a plugin gives a connection before the server handles its login hello.
#[derive(Debug)]
pub(crate) struct LoginProfile(Mutex<Slot>);

#[derive(Debug)]
enum Slot {
    /// The hello is not handled yet; the profile a plugin gave so far.
    Open(Option<GameProfile>),
    /// The hello is handled, or proxy forwarding gives the identities.
    Closed,
}

impl LoginProfile {
    /// Open while the hello is not handled; `closed` refuses every profile (proxy forwarding).
    pub(crate) fn new(closed: bool) -> Arc<Self> {
        Arc::new(Self(Mutex::new(if closed {
            Slot::Closed
        } else {
            Slot::Open(None)
        })))
    }

    fn set(&self, profile: GameProfile) -> Result<(), ConnectionError> {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match &mut *slot {
            Slot::Open(given) => {
                *given = Some(profile);
                Ok(())
            }
            Slot::Closed => Err(ConnectionError::WrongPhase),
        }
    }

    /// The server handles the hello: the profile a plugin gave, if any; later ones are refused.
    pub(crate) fn close(&self) -> Option<GameProfile> {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match std::mem::replace(&mut *slot, Slot::Closed) {
            Slot::Open(given) => given,
            Slot::Closed => None,
        }
    }
}

/// What a plugin reaches of one open connection.
struct Entry {
    out: Outbound,
    injector: Injector,
    holds: Arc<Holds>,
    login: Arc<LoginProfile>,
    phase: Arc<AtomicU8>,
    disconnect: Arc<DisconnectSlot>,
}

/// What the open connections hold in memory ([`Connections::memory`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NetMemory {
    pub connections: usize,
    /// Heap bytes of the receive and send buffers.
    pub buffers: usize,
    /// Bytes queued and not written yet.
    pub queued: usize,
}

/// The open connections by number. Cheap to clone.
#[derive(Clone, Default)]
pub struct Connections(Arc<Mutex<HashMap<u64, Entry>>>);

impl std::fmt::Debug for Connections {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connections").finish_non_exhaustive()
    }
}

impl Connections {
    pub(crate) fn add(
        &self,
        connection: u64,
        out: Outbound,
        injector: Injector,
        holds: Arc<Holds>,
        login: Arc<LoginProfile>,
        phase: Arc<AtomicU8>,
        disconnect: Arc<DisconnectSlot>,
    ) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                connection,
                Entry {
                    out,
                    injector,
                    holds,
                    login,
                    phase,
                    disconnect,
                },
            );
    }

    /// The open connections, the heap bytes of their receive and send buffers, and the bytes
    /// queued for them (`/hybrid memory`; shared packets in a queue count fully).
    pub fn memory(&self) -> NetMemory {
        let map = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut memory = NetMemory {
            connections: map.len(),
            ..NetMemory::default()
        };
        for entry in map.values() {
            memory.buffers = memory.buffers.saturating_add(entry.out.buffers().bytes());
            memory.queued = memory.queued.saturating_add(entry.out.queued_bytes());
        }
        memory
    }

    pub(crate) fn remove(&self, connection: u64) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&connection);
    }

    fn with<R>(
        &self,
        connection: u64,
        f: impl FnOnce(&Entry) -> Result<R, ConnectionError>,
    ) -> Result<R, ConnectionError> {
        let map = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        map.get(&connection)
            .map_or(Err(ConnectionError::NotFound), f)
    }

    /// Sends a body (`id` + fields of the connection's current state) to the connection, in
    /// order with its packets and past the packet tap.
    pub fn send(&self, connection: u64, body: Vec<u8>) -> Result<(), ConnectionError> {
        if body.is_empty() || body.len() > MAX_BODY {
            return Err(ConnectionError::Invalid);
        }
        self.with(connection, |e| {
            if e.out.send_untapped(body) {
                Ok(())
            } else {
                Err(ConnectionError::NotFound)
            }
        })
    }

    /// Feeds a serverbound body into the connection as if the client sent it, in its current
    /// state, past the packet tap.
    pub fn receive(&self, connection: u64, body: Vec<u8>) -> Result<(), ConnectionError> {
        if body.is_empty() || body.len() > MAX_BODY {
            return Err(ConnectionError::Invalid);
        }
        self.with(connection, |e| {
            if e.injector.inject(body, true) {
                Ok(())
            } else {
                Err(ConnectionError::Limit)
            }
        })
    }

    /// Keeps the connection in configuration until `plugin` releases it.
    pub fn hold_configuration(&self, plugin: u32, connection: u64) -> Result<(), ConnectionError> {
        self.with(connection, |e| e.holds.hold(plugin))
    }

    /// Gives the connection the profile it logs in with, past authentication; the last call
    /// before the server handles the login hello wins. [`ConnectionError::WrongPhase`] after
    /// the hello and while proxy forwarding gives identities.
    pub fn set_login_profile(
        &self,
        connection: u64,
        profile: GameProfile,
    ) -> Result<(), ConnectionError> {
        self.with(connection, |e| e.login.set(profile))
    }

    /// Releases `plugin`'s hold on the connection; nothing when it holds none.
    pub fn release_configuration(
        &self,
        plugin: u32,
        connection: u64,
    ) -> Result<(), ConnectionError> {
        self.with(connection, |e| {
            e.holds.release(plugin);
            Ok(())
        })
    }

    /// Sends a configuration-phase `custom_payload` on `channel` to `connection`.
    pub fn send_config_plugin_message(
        &self,
        connection: u64,
        channel: Identifier,
        data: Vec<u8>,
    ) -> Result<(), ConnectionError> {
        if data.len() > MAX_PLUGIN_MESSAGE {
            return Err(ConnectionError::Invalid);
        }
        self.with(connection, |e| {
            if e.phase.load(Ordering::Acquire) != PHASE_CONFIGURATION {
                return Err(ConnectionError::WrongPhase);
            }
            if e.out.send(&cfg::clientbound::CustomPayload {
                channel,
                data: RawBytes(data),
            }) {
                Ok(())
            } else {
                Err(ConnectionError::NotFound)
            }
        })
    }

    /// Cleanly disconnects `connection` with `reason`.
    pub fn disconnect(&self, connection: u64, reason: Component) -> Result<(), ConnectionError> {
        self.with(connection, |e| {
            e.disconnect.set(reason);
            Ok(())
        })
    }
}

/// Removes a connection's entry and closes its outbound when dropped, also when the
/// connection's task panics: its socket and slot never stay behind.
pub(crate) struct Cleanup {
    pub(crate) connections: Connections,
    pub(crate) connection: u64,
    pub(crate) out: crate::Outbound,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        self.connections.remove(self.connection);
        self.out.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_and_disconnect_handle_concurrent_release_race() {
        let holds = Arc::new(Holds::default());
        holds.open();
        assert!(holds.hold(1).is_ok());
        assert!(holds.hold(2).is_ok());
        assert!(!holds.is_free());

        let h1 = Arc::clone(&holds);
        let h2 = Arc::clone(&holds);
        let t1 = std::thread::spawn(move || h1.release(1));
        let t2 = std::thread::spawn(move || h2.release(2));
        assert!(t1.join().is_ok());
        assert!(t2.join().is_ok());
        assert!(holds.is_free());

        holds.close();
        assert_eq!(holds.hold(3), Err(ConnectionError::WrongPhase));

        let disconnect = Arc::new(DisconnectSlot::default());
        let d_other = Arc::clone(&disconnect);
        let t3 = std::thread::spawn(move || d_other.set(Component::text("rejected")));
        assert!(t3.join().is_ok());
        assert!(disconnect.take().is_some());
        assert!(disconnect.take().is_none());
    }
}
