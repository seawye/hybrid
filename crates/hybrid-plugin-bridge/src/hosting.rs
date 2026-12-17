//! `hybrid.hosting` for plugins, the `[global]` part: what plugin hosts such as the
//! Open Bukkit Layer need from the server.

use hybrid_plugin_host::api::{Caller, Error, HostingGlobal, Result};

use std::sync::Arc;

use super::Services;

/// Most ids one `reserve_entity_ids` call reserves.
const MAX_RESERVED_IDS: u32 = 1 << 20;

impl HostingGlobal for Services {
    fn reserve_entity_ids(&self, _caller: &Caller<'_>, count: u32) -> Result<i32> {
        if count == 0 || count > MAX_RESERVED_IDS {
            return Err(Error::invalid("reserve 1 to 2^20 ids"));
        }
        let count = i32::try_from(count).map_err(|_| Error::invalid("too many ids"))?;
        Ok(self.live()?.parts().roster.network_ids.next_block(count).0)
    }
}

/// Where plugins get Mojang's server jar from.
#[derive(Clone, Copy, Debug)]
pub enum VanillaJar<'a> {
    /// Not at all: the server runs without Vanilla data.
    None,
    /// Downloaded into `<server dir>/cache`.
    Download,
    /// The local copy the server was started with.
    Local(&'a std::path::Path),
}

/// Provides Mojang's server jar to plugins (`vanilla_server_jar`): the local copy the server
/// was started with, or one kept in `<server dir>/cache`.
pub(super) fn server_jar(
    dir: &std::path::Path,
    vanilla_jar: VanillaJar<'_>,
) -> Option<hybrid_plugin_host::ServerJar> {
    let local = match vanilla_jar {
        VanillaJar::None => return None,
        VanillaJar::Local(jar) => Some(jar.to_path_buf()),
        VanillaJar::Download => None,
    };
    let cache = dir.join("cache");
    Some(hybrid_plugin_host::ServerJar(Arc::new(move || {
        hybrid_datapack::vanilla::ensure_server_jar(&cache, local.as_deref())
            .map_err(|e| e.to_string())
    })))
}
