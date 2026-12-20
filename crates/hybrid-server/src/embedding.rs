//! Process policy for a single embedded run. The guard outlives the server, including
//! failed construction. No world data or host callback can survive its worker group.

use hybrid_config::Config;
use hybrid_platform::thread::group::Group;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

#[derive(Debug)]
pub struct Options {
    pub cache: PathBuf,
    pub workers: u16,
    pub memory_mib: u32,
    pub port: u16,
    pub hang: fn(&str),
}
static ACTIVE: Mutex<Option<Options>> = Mutex::new(None);

#[derive(Debug)]
pub struct Session(Option<Group>);
impl Session {
    /// The caller has obtained EULA acceptance and owns this copy of the server.
    pub fn begin(options: Options, inherit: bool, values: Vec<(String, String)>) -> Option<Self> {
        let mut active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
        if active.is_some() {
            return None;
        }
        let group = Group::begin(options.hang)?;
        let mut vars = std::collections::BTreeMap::new();
        if inherit {
            vars.extend(
                hybrid_platform::env::vars().filter(|(k, _)| k.starts_with("HYBRID_")),
            );
        }
        vars.extend(values);
        hybrid_config::host_variables(Some(vars));
        *active = Some(options);
        Some(Self(Some(group)))
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        drop(self.0.take());
        hybrid_game::map::retire();
        hybrid_game::mob::retire();
        hybrid_game::player::retire();
        hybrid_block::retire();
        hybrid_chunk::facts::retire();
        hybrid_protocol::item::retire();
        hybrid_datapack::files::retire();
        hybrid_config::host_variables(None);
        *ACTIVE.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

pub(crate) fn embedded() -> bool {
    ACTIVE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some()
}
pub(crate) fn vanilla_cache(dir: &Path) -> PathBuf {
    ACTIVE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map_or_else(|| dir.join("cache"), |o| o.cache.clone())
}
pub(crate) fn hung(details: &str) -> bool {
    let handler = ACTIVE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .map(|o| o.hang);
    if let Some(handler) = handler {
        handler(details);
        true
    } else {
        false
    }
}
pub(crate) fn embedded_config(config: &mut Config) {
    let active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(o) = active.as_ref() else { return };
    config.server.plugins.enabled = false;
    config.server.bedrock.enabled = false;
    config.server.tunnel.enabled = false;
    config.properties.enable_query = false;
    config.properties.enable_rcon = false;
    if o.port != 0 {
        config.properties.server_port = o.port;
    }
    if o.memory_mib != 0 {
        config.server.budget.memory = o.memory_mib;
    }
    if o.workers != 0 {
        config.server.threads.compute = o.workers;
        config.server.threads.tick_phases = o.workers;
    }
}
