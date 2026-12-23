//! `PLAYER_CONFIGURE` for plugins: the network asks which resource packs a client in its
//! configuration gets (Paper's `AsyncPlayerConnectionConfigureEvent`). The event runs on
//! threads of its own, so handlers that wait never hold up a network thread or a tick; the
//! connection waits with a time limit. Without a listener a join costs one mask test.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use hybrid_net::{ConfigureHook, ConfigureRequest, ResourcePackInfo};
use hybrid_plugin_host::{ConfiguringPlayer, OfferedPack};
use hybrid_protocol::types::Uuid;

use crate::PluginFrame;
use crate::player_events::new_component;

/// Threads that run the event at once: a slow handler holds up only the clients behind it, and
/// those join without packs once their time is over.
const THREADS: usize = 4;

/// The hook the network asks.
#[derive(Debug)]
struct Hook {
    frame: Weak<dyn PluginFrame>,
    /// To the threads, started with the first client a plugin listens to; they end with the
    /// hook. `None` when they could not start.
    clients: OnceLock<Option<Sender<ConfigureRequest>>>,
}

/// The plugins' configuration hook of the server's network.
pub fn hook(global: &Arc<dyn PluginFrame>) -> Arc<dyn ConfigureHook> {
    Arc::new(Hook {
        frame: Arc::downgrade(global),
        clients: OnceLock::new(),
    })
}

impl ConfigureHook for Hook {
    fn wants(&self) -> bool {
        self.frame.upgrade().is_some_and(|g| {
            g.plugin()
                .plugins
                .wants(hybrid_abi::events::event::PLAYER_CONFIGURE)
        })
    }

    fn ask(&self, request: ConfigureRequest) {
        if let Some(clients) = self.clients.get_or_init(|| start(&self.frame)) {
            let _ = clients.send(request);
        }
    }
}

fn start(frame: &Weak<dyn PluginFrame>) -> Option<Sender<ConfigureRequest>> {
    let (clients, waiting) = channel();
    let waiting = Arc::new(Mutex::new(waiting));
    for i in 0..THREADS {
        let (waiting, frame) = (Arc::clone(&waiting), Weak::clone(frame));
        let spawned = hybrid_platform::thread::named(format!("hybrid-configure-{i}"))
            .spawn(move || run(&waiting, &frame));
        if let Err(e) = spawned {
            log::error!("Couldn't start a thread for joining players' resource packs: {e}");
            return None;
        }
    }
    Some(clients)
}

/// One thread: the event of each client that still waits.
fn run(waiting: &Mutex<Receiver<ConfigureRequest>>, frame: &Weak<dyn PluginFrame>) {
    loop {
        let next = waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .recv();
        let Ok(request) = next else {
            return;
        };
        if request.answer.is_closed() {
            continue;
        }
        let Some(plugins) = frame.upgrade().map(|g| g.plugin().plugins.clone()) else {
            return;
        };
        let packs = plugins.player_configure(&ConfiguringPlayer {
            player: request.player.0,
            name: &request.name,
            address: &request.address.ip().to_string(),
            hostname: &request.host,
            locale: &request.locale,
            protocol: request.protocol,
            connection: request.connection,
        });
        let _ = request.answer.send(packs.into_iter().map(info).collect());
    }
}

fn info(pack: OfferedPack) -> ResourcePackInfo {
    ResourcePackInfo {
        id: Uuid(pack.id),
        url: pack.url,
        hash: pack.hash,
        required: pack.required,
        prompt: pack.prompt.as_ref().map(new_component),
    }
}
