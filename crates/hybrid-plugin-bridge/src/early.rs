//! Early-phase server services available during plugin `load` before worlds exist.

use hybrid_abi::blocks::support_type;
use hybrid_abi::{Aabb, BlockPos, BlockState, Key, Vec3, WorldHandle};
use hybrid_base::Direction;
use hybrid_plugin_host::api::{
    AdvancementsGlobal, BedrockGlobal, BlocksGlobal, BossBarsGlobal, Caller, ChunksGlobal,
    ClientGlobal, CommandsGlobal, DataGlobal, EntitiesGlobal, Error, HostingGlobal,
    InventoriesGlobal, ItemsGlobal, MapsGlobal, MenuStorageGlobal, NetworkGlobal, PlayersGlobal,
    RecipesGlobal, Result, SchedulerGlobal, ScoreboardGlobal, ServerGlobal, StructuresGlobal,
    TrimGlobal, WorldHandles, WorldsGlobal, keys,
};
use hybrid_plugin_host::{ServerHost, WorldTask};

use super::{blocks, parse_state, state_text};

/// Server services exposed during plugin `load` before the live server starts.
///
/// Only pure static block-state queries (`BlocksGlobal`) are active here; stateful `[global]`
/// calls fall through to the default `UNSUPPORTED` stub, which `api::global` maps to
/// `WRONG_PHASE`.
#[derive(Debug, Default)]
pub(crate) struct EarlyServices;

fn block_state(state: BlockState) -> Result<hybrid_data::block::BlockState> {
    blocks::plugin_state(state).ok_or_else(|| Error::invalid("unknown block state id"))
}

fn face_dir(face: u32) -> Result<Direction> {
    usize::try_from(face)
        .ok()
        .and_then(|i| Direction::ALL.get(i).copied())
        .ok_or_else(|| Error::invalid("unknown face"))
}

impl ServerHost for EarlyServices {
    fn spawn_background(&self, _job: Box<dyn FnOnce() + Send>) {}

    fn shutdown(&self, reason: &str) {
        log::error!("Stopping the server during early load: {reason}");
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

impl WorldHandles for EarlyServices {
    fn current_handle(&self, _index: u32) -> Option<WorldHandle> {
        None
    }
}

impl BlocksGlobal for EarlyServices {
    fn parse_state(&self, _caller: &Caller<'_>, text: &str) -> Result<BlockState> {
        parse_state(text)
            .map(|s| u32::from(s.0))
            .ok_or_else(|| Error::invalid(format!("unknown block state {text}")))
    }

    fn state_text(&self, _caller: &Caller<'_>, state: BlockState) -> Result<String> {
        block_state(state).map(state_text)
    }

    fn state_type(&self, _caller: &Caller<'_>, state: BlockState) -> Result<Key> {
        keys::intern(block_state(state)?.block().name())
    }

    fn face_sturdy(
        &self,
        _caller: &Caller<'_>,
        state: BlockState,
        face: u32,
        support: u32,
    ) -> Result<bool> {
        use hybrid_block::{SupportType, is_face_sturdy};
        let support = match support {
            support_type::FULL => SupportType::Full,
            support_type::CENTER => SupportType::Center,
            support_type::RIGID => SupportType::Rigid,
            _ => return Err(Error::invalid("unknown support type")),
        };
        Ok(is_face_sturdy(
            block_state(state)?,
            face_dir(face)?,
            support,
        ))
    }

    fn state_shape(
        &self,
        _caller: &Caller<'_>,
        state: BlockState,
        pos: BlockPos,
        out: &mut dyn FnMut(&Aabb),
    ) -> Result<()> {
        let state = block_state(state)?;
        let (dx, dz) = hybrid_game::mob::collision_offset(state, pos.x, pos.z);
        for b in state.collision_shape() {
            out(&Aabb {
                min: Vec3 {
                    x: b[0] + dx,
                    y: b[1],
                    z: b[2] + dz,
                },
                max: Vec3 {
                    x: b[3] + dx,
                    y: b[4],
                    z: b[5] + dz,
                },
            });
        }
        Ok(())
    }
}

impl AdvancementsGlobal for EarlyServices {}
impl BedrockGlobal for EarlyServices {}
impl BossBarsGlobal for EarlyServices {}
impl ChunksGlobal for EarlyServices {}
impl ClientGlobal for EarlyServices {}
impl CommandsGlobal for EarlyServices {}
impl DataGlobal for EarlyServices {}
impl EntitiesGlobal for EarlyServices {}
impl HostingGlobal for EarlyServices {}
impl InventoriesGlobal for EarlyServices {}
impl ItemsGlobal for EarlyServices {}
impl MapsGlobal for EarlyServices {}
impl MenuStorageGlobal for EarlyServices {}
impl NetworkGlobal for EarlyServices {}
impl PlayersGlobal for EarlyServices {}
impl RecipesGlobal for EarlyServices {}
impl SchedulerGlobal for EarlyServices {}
impl ScoreboardGlobal for EarlyServices {}
impl ServerGlobal for EarlyServices {}
impl StructuresGlobal for EarlyServices {}
impl TrimGlobal for EarlyServices {}
impl WorldsGlobal for EarlyServices {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brewery_campfire_block_data_is_available_before_worlds() {
        // BreweryX.onLoad -> createBlockData(CAMPFIRE) -> blocks.parse_state.
        // No world, PluginFrame or live Services may be necessary for this lookup.
        let early = EarlyServices;
        let caller = Caller::server();
        let state = early.parse_state(&caller, "minecraft:campfire").unwrap();
        assert_eq!(
            state,
            u32::from(hybrid_data::block::ids::CAMPFIRE.default_state().0)
        );
        let changed = early
            .parse_state(&caller, "minecraft:campfire[lit=false]")
            .unwrap();
        assert_ne!(state, changed);
        assert_eq!(
            early.state_type(&caller, changed).unwrap(),
            keys::intern("minecraft:campfire").unwrap()
        );
        let text = early.state_text(&caller, changed).unwrap();
        assert_eq!(early.parse_state(&caller, &text).unwrap(), changed);
        assert!(
            early
                .parse_state(&caller, "minecraft:campfire[lit=invalid]")
                .is_err()
        );
        assert!(early.parse_state(&caller, "minecraft:not_a_block").is_err());
        assert!(early.current_handle(0).is_none());
        // Opening static block queries does not grant stateful APIs in onLoad.
        assert_eq!(
            early.server_rule(&caller, "profile").unwrap_err().code,
            hybrid_abi::status::UNSUPPORTED
        );
    }
}
