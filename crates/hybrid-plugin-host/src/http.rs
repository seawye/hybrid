//! HTTP handlers of the game port (`hybrid.network` 1.5): plugins that answer HTTP requests
//! on the Minecraft port, as Paper plugins do with a Netty handler (a resource pack server).
//!
//! The network layer owns the connections (socket, buffers, timeouts); the host owns the
//! handlers. The server hands an [`HttpPort`] to [`crate::Settings::http_port`]: the host tells
//! it whether any handler is there ([`HttpPort::set_wanted`], only when a handler comes or
//! goes) and passes the plugins' writes and closes on. The network layer offers a request with
//! [`PluginHost::http_request`] and reports what follows with [`PluginHost::http_event`].
//! Without a port plugins get [`status::UNSUPPORTED`].

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError};

use hybrid_abi::network as net;
use hybrid_abi::{self as abi, Status, status};

use crate::context::CallCtx;
use crate::lockcheck::CheckedRwLock;
use crate::user::UserData;
use crate::{Inner, PluginHost};

/// Handlers of all plugins at most.
const MAX_HANDLERS: usize = 256;

/// The network layer's side of the plugins' HTTP connections.
pub trait HttpPort: Send + Sync {
    /// Whether the game port tells HTTP apart from Minecraft (a handler is there). Called only
    /// when a handler is added or removed.
    fn set_wanted(&self, wanted: bool);
    /// Writes `data` to a connection `plugin` took or is asked about: [`status::OK`],
    /// [`status::LIMIT`], [`status::NOT_FOUND`] or [`status::INVALID_ARGUMENT`] as
    /// `http_write` documents.
    fn write(&self, plugin: u32, connection: u64, data: &[u8]) -> Status;
    /// Closes a connection `plugin` took once what was written is sent.
    fn close(&self, plugin: u32, connection: u64) -> Status;
    /// Closes every connection of `plugin` at once, without further events (it is unloaded).
    fn drop_plugin(&self, plugin: u32);
}

/// The server's [`HttpPort`] in [`crate::Settings`].
#[derive(Clone)]
pub struct HttpPortRef(pub Arc<dyn HttpPort>);

impl std::fmt::Debug for HttpPortRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HttpPort")
    }
}

/// Who took a connection: the plugin and its handler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HttpTaker {
    /// The plugin (its local number); its connections close when it is unloaded.
    pub plugin: u32,
    /// The handler that gets the connection's events.
    pub handler: u64,
}

/// One HTTP handler of a plugin.
struct Handler {
    handle: u64,
    plugin: u32,
    run: net::HttpFn,
    /// Freed once the handler is removed and the last call that saw it has finished.
    user: UserData,
}

type List = Arc<[Arc<Handler>]>;

/// The HTTP handlers of a host.
pub(crate) struct HttpHandlers {
    /// In subscription order; a dispatch takes the list out of the lock.
    list: CheckedRwLock<List>,
    port: Option<Arc<dyn HttpPort>>,
    next: AtomicU64,
}

impl HttpHandlers {
    pub(crate) fn new(port: Option<Arc<dyn HttpPort>>) -> Self {
        Self {
            list: CheckedRwLock::new("http.handlers", Arc::from([])),
            port,
            next: AtomicU64::new(0),
        }
    }

    /// The network layer, or [`status::UNSUPPORTED`] without one.
    pub(crate) fn port(&self) -> Result<&dyn HttpPort, Status> {
        self.port.as_deref().ok_or(status::UNSUPPORTED)
    }

    /// Adds a handler of `plugin`; its handle.
    pub(crate) fn add(&self, plugin: &crate::Plugin, spec: &net::HttpSpec) -> Result<u64, Status> {
        let port = self.port()?;
        let mut list = self.list.write().unwrap_or_else(PoisonError::into_inner);
        if list.len() >= MAX_HANDLERS {
            return Err(status::LIMIT);
        }
        let handle = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let mut handlers = list.to_vec();
        handlers.push(Arc::new(Handler {
            handle,
            plugin: plugin.local,
            run: spec.run,
            user: UserData::contained(plugin, spec.user, spec.drop),
        }));
        *list = handlers.into();
        port.set_wanted(true);
        Ok(handle)
    }

    /// Removes one handler of a plugin (`Some(handle)`) or all of them.
    pub(crate) fn remove(&self, plugin: u32, handle: Option<u64>) -> Status {
        let removed: Vec<Arc<Handler>>;
        {
            let mut list = self.list.write().unwrap_or_else(PoisonError::into_inner);
            let gone = |h: &Handler| h.plugin == plugin && handle.is_none_or(|x| x == h.handle);
            removed = list.iter().filter(|h| gone(h)).cloned().collect();
            if !removed.is_empty() {
                *list = list.iter().filter(|h| !gone(h)).cloned().collect();
                if let Some(port) = &self.port {
                    port.set_wanted(!list.is_empty());
                }
            }
        }
        // The user data is freed here, outside the lock, or by the last running call.
        if removed.is_empty() && handle.is_some() {
            status::NOT_FOUND
        } else {
            status::OK
        }
    }

    /// A plugin is unloaded: its handlers go and its connections close.
    pub(crate) fn forget_plugin(&self, plugin: u32) {
        self.remove(plugin, None);
        if let Some(port) = &self.port {
            port.drop_plugin(plugin);
        }
    }

    fn list(&self) -> List {
        Arc::clone(&self.list.read().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Inner {
    /// Calls one handler with an event; whether it answered [`status::OK`].
    fn http_call(&self, handler: &Handler, event: &net::HttpEvent) -> bool {
        let Some(plugin) = self.plugin(handler.plugin) else {
            return false;
        };
        let mut ctx = CallCtx::new(None, &plugin);
        // Without a serialized plugin's lock, as Netty's threads run on Paper: a request does
        // not wait for the plugin's calls on the server thread.
        let answer = plugin.call_unlocked("an HTTP handler", || {
            // SAFETY: the handler and its user data live as long as this call holds it; the
            // event and context are valid for the call.
            unsafe { (handler.run)(handler.user.ptr(), ctx.as_raw(), event) }
        });
        answer == status::OK
    }
}

/// An event record of `kind` for `connection`.
fn event(kind: u32, connection: u64, address: &str, data: &[u8]) -> net::HttpEvent {
    net::HttpEvent {
        size: abi::size_of::<net::HttpEvent>(),
        kind,
        connection,
        address: abi::Str::new(address),
        data: abi::Bytes {
            ptr: data.as_ptr(),
            len: data.len(),
        },
    }
}

impl PluginHost {
    /// Offers a connection that started with an HTTP request to the handlers in turn, with its
    /// head; the first that takes it. `ask` runs before each handler with its plugin: from then
    /// on that plugin may write to the connection, and what an earlier plugin wrote is dropped.
    pub fn http_request(
        &self,
        connection: u64,
        address: std::net::SocketAddr,
        head: &[u8],
        ask: &mut dyn FnMut(u32),
    ) -> Option<HttpTaker> {
        let inner = &self.inner;
        let mut text = [0u8; crate::packets::ADDRESS_MAX];
        let address = crate::packets::address_text(Some(address), &mut text);
        let event = event(net::http_event::REQUEST, connection, address, head);
        for handler in inner.packets.http.list().iter() {
            ask(handler.plugin);
            if inner.http_call(handler, &event) {
                return Some(HttpTaker {
                    plugin: handler.plugin,
                    handler: handler.handle,
                });
            }
        }
        None
    }

    /// Passes an event of a taken connection ([`net::http_event`]) to the handler that took
    /// it; nothing once that handler is removed.
    pub fn http_event(
        &self,
        taker: HttpTaker,
        kind: u32,
        connection: u64,
        address: std::net::SocketAddr,
        data: &[u8],
    ) {
        let inner = &self.inner;
        let list = inner.packets.http.list();
        let Some(handler) = list.iter().find(|h| h.handle == taker.handler) else {
            return;
        };
        let mut text = [0u8; crate::packets::ADDRESS_MAX];
        let address = crate::packets::address_text(Some(address), &mut text);
        inner.http_call(handler, &event(kind, connection, address, data));
    }
}
