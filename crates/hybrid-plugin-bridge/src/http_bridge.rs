//! The plugins' HTTP handlers of the game port (`hybrid.network` 1.5) between the plugin
//! host, which owns the handlers, and the network, which owns the connections.

use std::net::SocketAddr;
use std::sync::Arc;

use hybrid_abi::network as net;
use hybrid_abi::{Status, status};
use hybrid_net::http::{HttpError, HttpEvent, HttpHandlers, HttpPlugins, HttpTaker};
use hybrid_plugin_host::WeakPluginHost;
use hybrid_plugin_host::http::HttpPort;

/// The network's side for the host: writes, closes and whether a handler is there.
pub(crate) struct Port(pub(crate) Arc<HttpPlugins>);

fn status_of(result: Result<(), HttpError>) -> Status {
    match result {
        Ok(()) => status::OK,
        Err(HttpError::NotFound) => status::NOT_FOUND,
        Err(HttpError::Limit) => status::LIMIT,
        Err(HttpError::TooLong) => status::INVALID_ARGUMENT,
    }
}

impl HttpPort for Port {
    fn set_wanted(&self, wanted: bool) {
        self.0.set_wanted(wanted);
    }

    fn write(&self, plugin: u32, connection: u64, data: &[u8]) -> Status {
        status_of(self.0.write(plugin, connection, data))
    }

    fn close(&self, plugin: u32, connection: u64) -> Status {
        status_of(self.0.close(plugin, connection))
    }

    fn drop_plugin(&self, plugin: u32) {
        self.0.drop_plugin(plugin);
    }
}

/// The host's side for the network: the handlers.
pub(crate) struct Handlers(pub(crate) WeakPluginHost);

impl HttpHandlers for Handlers {
    fn request(
        &self,
        connection: u64,
        address: SocketAddr,
        head: &[u8],
        ask: &mut dyn FnMut(u32),
    ) -> Option<HttpTaker> {
        let taker = self
            .0
            .upgrade()?
            .http_request(connection, address, head, ask)?;
        Some(HttpTaker {
            plugin: taker.plugin,
            handler: taker.handler,
        })
    }

    fn event(
        &self,
        taker: HttpTaker,
        event: HttpEvent,
        connection: u64,
        address: SocketAddr,
        data: &[u8],
    ) {
        let Some(host) = self.0.upgrade() else {
            return;
        };
        let kind = match event {
            HttpEvent::Data => net::http_event::DATA,
            HttpEvent::Writable => net::http_event::WRITABLE,
            HttpEvent::Closed => net::http_event::CLOSED,
        };
        let taker = hybrid_plugin_host::http::HttpTaker {
            plugin: taker.plugin,
            handler: taker.handler,
        };
        host.http_event(taker, kind, connection, address, data);
    }
}
