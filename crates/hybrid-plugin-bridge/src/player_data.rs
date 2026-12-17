//! The `player-data` slot filled by a plugin: its store ([`PlayerDataProvider`]) as the
//! server's [`PlayerDataStoreProvider`]. Records cross as bytes: data as uncompressed named
//! NBT, statistics and advancements as UTF-8 JSON. Bytes that do not decode are an error, not
//! a damaged record: the store keeps no copy the server knows of, so nothing is written over
//! them and the player's join is refused.

use std::io;
use std::sync::Arc;

use hybrid_nbt::Compound;
use hybrid_plugin_host::{PlayerDataProvider, PlayerRecord, PluginHost};
use hybrid_storage::player_data::{
    JsonFile, PlayerDataStoreProvider, PlayerDataWorld, PlayerRecordStore,
};

/// The plugin store that fills the `player-data` slot, if any, with its plugin's id.
pub fn take(host: &PluginHost) -> Option<(String, Box<dyn PlayerDataStoreProvider>)> {
    let provider = host.take_player_data()?;
    Some((
        provider.plugin().to_owned(),
        Box::new(PluginPlayerData(Arc::new(provider))),
    ))
}

struct PluginPlayerData(Arc<PlayerDataProvider>);

impl PlayerDataStoreProvider for PluginPlayerData {
    fn open(&self, world: &PlayerDataWorld<'_>) -> io::Result<Arc<dyn PlayerRecordStore>> {
        self.0
            .open(world.level_name, &world.level_dir.to_string_lossy())
            .map_err(io::Error::other)?;
        Ok(Arc::new(PluginRecords(Arc::clone(&self.0))))
    }
}

struct PluginRecords(Arc<PlayerDataProvider>);

fn json_record(kind: JsonFile) -> PlayerRecord {
    match kind {
        JsonFile::Stats => PlayerRecord::Stats,
        JsonFile::Advancements => PlayerRecord::Advancements,
    }
}

impl PluginRecords {
    fn invalid(&self, what: &str, e: impl std::fmt::Debug) -> io::Error {
        io::Error::other(format!(
            "plugin {} returned {what} that cannot be read: {e:?}",
            self.0.plugin()
        ))
    }
}

impl PlayerRecordStore for PluginRecords {
    fn read_data(&self, uuid: u128) -> io::Result<Option<Compound>> {
        let Some(bytes) = self
            .0
            .read(uuid, PlayerRecord::Data)
            .map_err(io::Error::other)?
        else {
            return Ok(None);
        };
        hybrid_nbt::read::read_named(
            &mut bytes.as_slice(),
            &mut hybrid_nbt::read::Budget::record(bytes.len()),
        )
        .map(Some)
        .map_err(|e| self.invalid("player data", e))
    }

    fn write_data(&self, uuid: u128, data: &Compound) -> io::Result<()> {
        let mut bytes = Vec::with_capacity(4096);
        hybrid_nbt::write::write_named("", data, &mut bytes).map_err(io::Error::other)?;
        self.0
            .write(uuid, PlayerRecord::Data, &bytes)
            .map_err(io::Error::other)
    }

    fn read_json(&self, kind: JsonFile, uuid: u128) -> io::Result<Option<String>> {
        let Some(bytes) = self
            .0
            .read(uuid, json_record(kind))
            .map_err(io::Error::other)?
        else {
            return Ok(None);
        };
        String::from_utf8(bytes)
            .map(Some)
            .map_err(|e| self.invalid("JSON", e))
    }

    fn write_json(&self, kind: JsonFile, uuid: u128, text: &str) -> io::Result<()> {
        self.0
            .write(uuid, json_record(kind), text.as_bytes())
            .map_err(io::Error::other)
    }

    fn known(&self) -> io::Result<Vec<u128>> {
        self.0.known().map_err(io::Error::other)
    }

    fn close(&self) {
        self.0.close();
    }
}
