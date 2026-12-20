//! Block change and fluid flow events lend their level for chunk plugin data writes
//! ([`crate::hooks::LentWrites::PluginData`]): a handler's `Chunk.getPersistentDataContainer`
//! change applies at once, as on Paper, and the block change goes on as without plugins.

use std::sync::{Arc, Mutex};

use hybrid_base::{BlockPos, ChunkPos};
use hybrid_data::block::ids;

use crate::hooks::{Event, EventKind, GameHooks, LentLevel, LentWrites};
use crate::level::tests::flat_level;
use crate::level::{Level, update};

/// What the handler stores as the chunk's data.
const MARK: [u8; 3] = [1, 2, 3];

/// A plugin listening to `kind` that writes the chunk data of the event's position through
/// the lent level and records what it was lent.
struct OnEvent {
    kind: EventKind,
    lent: Mutex<Vec<LentWrites>>,
}

impl GameHooks for OnEvent {
    fn wants(&self, kind: EventKind) -> bool {
        kind == self.kind
    }

    fn event_level(&self, lent: &mut LentLevel<'_>, event: &mut Event) {
        if event.kind != self.kind {
            return;
        }
        self.lent
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(lent.writes);
        let chunk = chunk_of(event.pos);
        lent.level
            .chunks
            .set_stored_extra(chunk, Some(Arc::from(&MARK[..])));
    }
}

/// A flat level with a plugin listening to `kind`.
fn level_with(kind: EventKind) -> (Level, Arc<OnEvent>) {
    let mut level = flat_level();
    let hooks = Arc::new(OnEvent {
        kind,
        lent: Mutex::new(Vec::new()),
    });
    level.set_hooks(hooks.clone());
    (level, hooks)
}

/// The handler was lent the chunk data only, and its write is in the chunk at `pos`.
fn assert_written(level: &Level, hooks: &OnEvent, pos: BlockPos) {
    let lent = hooks
        .lent
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert!(!lent.is_empty(), "the event fired");
    assert!(
        lent.iter().all(|w| *w == LentWrites::PluginData),
        "{lent:?}"
    );
    let extra = level
        .chunks
        .chunk(chunk_of(pos))
        .and_then(|c| c.extra.clone());
    assert_eq!(extra.as_deref(), Some(&MARK[..]));
}

/// `BLOCK_FLUID_FLOW` (`BlockFromToEvent`): water flowing out of a source.
#[test]
fn fluid_flow_lends_chunk_data() {
    let (mut level, hooks) = level_with(EventKind::BlockFluidFlow);
    let pos = BlockPos::new(4, -60, 4);
    let water = ids::WATER.default_state();
    level.set_block(pos, water, update::ALL);
    super::fluid::tick(&mut level, pos, water, water.fluid_state());
    assert_written(
        &level,
        &hooks,
        pos.relative(hybrid_base::Direction::North),
    );
    assert!(
        !level
            .block(pos.relative(hybrid_base::Direction::North))
            .is_air()
    );
}

/// `BLOCK_FORM` (`BlockFormEvent`): lava flowing down onto water makes stone.
#[test]
fn block_form_lends_chunk_data() {
    let (mut level, hooks) = level_with(EventKind::BlockForm);
    let (lava_pos, water_pos) = (BlockPos::new(4, -59, 4), BlockPos::new(4, -60, 4));
    let lava = ids::LAVA.default_state();
    level.set_block(water_pos, ids::WATER.default_state(), update::CLIENTS);
    level.set_block(lava_pos, lava, update::CLIENTS);
    super::fluid::tick(&mut level, lava_pos, lava, lava.fluid_state());
    assert_written(&level, &hooks, water_pos);
    assert_eq!(level.block(water_pos), ids::STONE.default_state());
}

/// `BLOCK_SPREAD` (`BlockSpreadEvent`): the change goes through the block change helper all
/// spread sites use.
#[test]
fn block_spread_lends_chunk_data() {
    let (mut level, hooks) = level_with(EventKind::BlockSpread);
    let pos = BlockPos::new(4, -60, 4);
    let fire = ids::FIRE.default_state();
    assert!(super::hook_events::set_block_and_update(
        &mut level,
        EventKind::BlockSpread,
        pos,
        fire,
    ));
    assert_written(&level, &hooks, pos);
    assert_eq!(level.block(pos), fire);
}

fn chunk_of(pos: BlockPos) -> ChunkPos {
    ChunkPos::new(pos.x >> 4, pos.z >> 4)
}
