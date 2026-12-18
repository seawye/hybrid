//! Static read-only server facade available during plugin `load` (before worlds exist).
//!
//! Bukkit/Paper plugins such as `BreweryX` call `Bukkit.createBlockData(...)` or query static
//! block/item/entity metadata and server rules during `onLoad`. Answering those stateless calls
//! here avoids `WRONG_PHASE` (status 7) failures while keeping all world- and runtime-dependent
//! calls gated until the full [`super::Services`] is installed.

use std::collections::HashMap;

use hybrid_abi::data::{
    AttributeInfo, BlockStateInfo, BlockTypeInfo, EntityTypeInfo, ItemTypeInfo,
};
use hybrid_abi::{Aabb, BlockPos, BlockState, Key, Str, WorldHandle};
use hybrid_config::Config;
use hybrid_plugin_host::api::{
    AdvancementsGlobal, BedrockGlobal, BlocksGlobal, BossBarsGlobal, Caller, ChunksGlobal,
    ClientGlobal, CommandsGlobal, DataGlobal, EntitiesGlobal, Error, HostingGlobal,
    InventoriesGlobal, ItemsGlobal, MapsGlobal, MenuStorageGlobal, NetworkGlobal, PlayersGlobal,
    RecipesGlobal, Result, SchedulerGlobal, ScoreboardGlobal, ServerGlobal, StructuresGlobal,
    TrimGlobal, WorldHandles, WorldsGlobal,
};
use hybrid_plugin_host::{ServerHost, WorldTask};

use super::{blocks, collect_rules, data};

/// Stateless `ServerHost` active only while plugins run their `load` entrypoint.
pub(super) struct PreServer {
    rules: HashMap<String, String>,
}

impl PreServer {
    pub(super) fn new(config: &Config) -> Self {
        Self {
            rules: collect_rules(config, "minecraft:overworld"),
        }
    }
}

impl BlocksGlobal for PreServer {
    fn parse_state(&self, _caller: &Caller<'_>, text: &str) -> Result<BlockState> {
        blocks::parse_state_id(text)
    }

    fn state_text(&self, _caller: &Caller<'_>, state: BlockState) -> Result<String> {
        blocks::state_text_of(state)
    }

    fn state_type(&self, _caller: &Caller<'_>, state: BlockState) -> Result<Key> {
        blocks::state_type_of(state)
    }

    fn face_sturdy(
        &self,
        _caller: &Caller<'_>,
        state: BlockState,
        face: u32,
        support: u32,
    ) -> Result<bool> {
        blocks::face_sturdy_of(state, face, support)
    }

    fn state_shape(
        &self,
        _caller: &Caller<'_>,
        state: BlockState,
        pos: BlockPos,
        out: &mut dyn FnMut(&Aabb),
    ) -> Result<()> {
        blocks::state_shape_of(state, pos, out)
    }
}

impl DataGlobal for PreServer {
    fn server_rule(&self, _caller: &Caller<'_>, name: &str) -> Result<String> {
        self.rules
            .get(name)
            .cloned()
            .ok_or_else(|| Error::not_found(format!("no rule {name}")))
    }

    fn registry_entries(
        &self,
        _caller: &Caller<'_>,
        registry: &str,
        out: &mut dyn FnMut(&Str),
    ) -> Result<()> {
        let r = hybrid_data::registry::Registry::by_name(registry)
            .ok_or_else(Error::wrong_phase)?;
        for e in r.entries {
            out(&Str::new(e));
        }
        Ok(())
    }

    fn block_type(&self, _caller: &Caller<'_>, block: Key) -> Result<BlockTypeInfo> {
        data::block_type_of(block)
    }

    fn item_type(&self, _caller: &Caller<'_>, item: Key) -> Result<ItemTypeInfo> {
        data::item_type_of(item)
    }

    fn block_state_info(&self, _caller: &Caller<'_>, state: BlockState) -> Result<BlockStateInfo> {
        data::block_state_info_of(state)
    }

    fn entity_type(&self, _caller: &Caller<'_>, kind: Key) -> Result<EntityTypeInfo> {
        data::entity_type_of(kind)
    }

    fn attribute(&self, _caller: &Caller<'_>, attribute: Key) -> Result<AttributeInfo> {
        data::attribute_of(attribute)
    }
}

impl AdvancementsGlobal for PreServer {}
impl BedrockGlobal for PreServer {}
impl BossBarsGlobal for PreServer {}
impl ChunksGlobal for PreServer {}
impl ClientGlobal for PreServer {}
impl CommandsGlobal for PreServer {}
impl EntitiesGlobal for PreServer {}
impl HostingGlobal for PreServer {}
impl InventoriesGlobal for PreServer {}
impl ItemsGlobal for PreServer {}
impl MapsGlobal for PreServer {}
impl MenuStorageGlobal for PreServer {}
impl NetworkGlobal for PreServer {}
impl PlayersGlobal for PreServer {}
impl RecipesGlobal for PreServer {}
impl SchedulerGlobal for PreServer {}
impl ScoreboardGlobal for PreServer {}
impl ServerGlobal for PreServer {}
impl StructuresGlobal for PreServer {}
impl TrimGlobal for PreServer {}
impl WorldsGlobal for PreServer {}

impl WorldHandles for PreServer {
    fn current_handle(&self, _index: u32) -> Option<WorldHandle> {
        None
    }
}

impl ServerHost for PreServer {
    fn spawn_background(&self, _job: Box<dyn FnOnce() + Send>) {
        log::warn!("Ignoring background task spawned before server initialization completed");
    }

    fn shutdown(&self, reason: &str) {
        log::error!("Shutdown requested during plugin load: {reason}");
    }

    fn run_on_world(&self, _world: u32, _task: WorldTask) -> bool {
        false
    }

    fn plugin_disabled(&self, _plugin: &str) {}

    fn is_operator(&self, _player: u128) -> bool {
        false
    }

    fn player_world(&self, _player: u128) -> Option<u32> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_campfire_and_reads_rules_during_load() {
        let config = Config::from_parts(
            hybrid_config::ServerProperties::default(),
            hybrid_config::toml::Table::new(),
            &hybrid_config::EnvOverrides::default(),
        )
        .expect("default config");
        let pre = PreServer::new(&config);
        let state = blocks::parse_state_id("minecraft:campfire").expect("campfire state");
        let text = blocks::state_text_of(state).expect("campfire text");
        assert!(text.starts_with("minecraft:campfire"), "got {text}");
        assert!(pre.rules.contains_key("bedrock.enabled"));
    }
}
