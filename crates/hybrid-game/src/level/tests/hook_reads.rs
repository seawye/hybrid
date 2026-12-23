use std::sync::Mutex;

use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::{BlockState, ids};

use hybrid_block::StateExt;

use super::{flat_level, tick, update};
use crate::hooks::{Event, GameHooks, HookWorld, NewText};
use crate::level::explosion::BlockInteraction;

/// Records per event the block at the event's position as read through the lent level
/// and the event text; empties the block list of explosions when `keep_blocks`.
#[derive(Default)]
pub(super) struct Reads {
    seen: Mutex<Vec<(crate::hooks::EventKind, Option<BlockState>, String)>>,
    pub(super) keep_blocks: bool,
}

impl Reads {
    pub(super) fn seen(&self, kind: crate::hooks::EventKind) -> Vec<(Option<BlockState>, String)> {
        let seen = self.seen.lock().unwrap();
        seen.iter()
            .filter(|s| s.0 == kind)
            .map(|s| (s.1, s.2.clone()))
            .collect()
    }
}

impl GameHooks for Reads {
    fn wants(&self, kind: crate::hooks::EventKind) -> bool {
        use crate::hooks::EventKind;
        matches!(
            kind,
            EventKind::EntityExplode
                | EventKind::BlockFluidFlow
                | EventKind::BlockPiston
                | EventKind::BlockRedstone
        )
    }

    fn event(&self, world: HookWorld<'_>, event: &mut Event) {
        let state = world.level.and_then(|l| l.loaded_block(event.pos));
        self.seen
            .lock()
            .unwrap()
            .push((event.kind, state, event.text.clone()));
        if event.kind == crate::hooks::EventKind::EntityExplode && self.keep_blocks {
            event.text_out = Some(NewText::Plain(String::new()));
        }
    }
}

#[test]
fn explosion_names_its_blocks_and_a_plugin_can_keep_them() {
    let mut level = flat_level();
    let hooks = std::sync::Arc::new(Reads {
        keep_blocks: true,
        ..Reads::default()
    });
    level.set_hooks(hooks.clone());
    let target = BlockPos::new(0, -60, 0);
    level.set_block(target, ids::STONE.default_state(), update::ALL);
    level.explode(
        None,
        None,
        Vec3::new(0.5, -59.5, 0.5),
        3.0,
        BlockInteraction::Destroy,
    );
    let seen = hooks.seen(crate::hooks::EventKind::EntityExplode);
    let (state, text) = seen.first().expect("explosion event");
    assert!(
        state.is_some_and(|s| s.is(ids::STONE)),
        "read in the handler: {state:?}"
    );
    assert!(text.split(';').any(|p| p == "0,-60,0"), "{text}");
    assert!(
        level.block(target).is(ids::STONE),
        "the plugin kept every block"
    );
    assert!(level.block(BlockPos::new(0, -61, 0)).is(ids::GRASS_BLOCK));
}

/// A command block a neighbour powers fires Bukkit's `BlockRedstoneEvent` (0 to 15).
#[test]
fn powered_command_block_fires_block_redstone() {
    let mut level = flat_level();
    let hooks = std::sync::Arc::new(Reads::default());
    level.set_hooks(hooks.clone());
    let pos = BlockPos::new(0, -60, 0);
    level.set_block(pos, ids::COMMAND_BLOCK.default_state(), update::ALL);
    level.set_block(
        BlockPos::new(1, -60, 0),
        ids::REDSTONE_BLOCK.default_state(),
        update::ALL,
    );
    let seen = hooks.seen(crate::hooks::EventKind::BlockRedstone);
    assert!(
        seen.iter()
            .any(|(state, _)| state.is_some_and(|s| s.is(ids::COMMAND_BLOCK))),
        "{seen:?}"
    );
}

#[test]
fn fluid_flow_lends_the_level() {
    let mut level = flat_level();
    let hooks = std::sync::Arc::new(Reads::default());
    level.set_hooks(hooks.clone());
    level.set_block(
        BlockPos::new(0, -60, 0),
        ids::WATER.default_state(),
        update::ALL,
    );
    for _ in 0..10 {
        tick(&mut level);
    }
    let seen = hooks.seen(crate::hooks::EventKind::BlockFluidFlow);
    assert!(!seen.is_empty(), "no flow event");
    assert!(
        seen.iter().all(|(state, _)| state.is_some()),
        "every handler could read the level"
    );
}

/// Per spawn event: whether the lent level reads its chunk and whether the entities hold
/// the new entity.
#[derive(Default)]
struct Spawns(Mutex<Vec<(bool, bool)>>);

impl GameHooks for Spawns {
    fn wants(&self, kind: crate::hooks::EventKind) -> bool {
        kind == crate::hooks::EventKind::EntitySpawn
    }

    fn event(&self, world: HookWorld<'_>, event: &mut Event) {
        let [x, y, z] = event.to.pos;
        let pos = BlockPos::containing(x, y, z);
        let block = world.level.and_then(|l| l.loaded_block(pos)).is_some();
        let entities = world.entities.or(world.level.map(|l| &*l.entities));
        let entity = entities.is_some_and(|e| e.store.by_uuid(event.entity).is_some());
        self.0.lock().unwrap().push((block, entity));
    }
}

#[test]
fn spawn_events_lend_the_level() {
    let seeds = &crate::seeds::Seeds::default();
    let mut level = flat_level();
    let hooks = std::sync::Arc::new(Spawns::default());
    level.set_hooks(hooks.clone());
    let at = Vec3::new(0.5, -59.0, 0.5);
    // In the level, with the level's entities lent out (`with_spawn_world`) and in a mob
    // environment.
    crate::block::tnt::spawn_primed(&mut level, at, None, Some(|_| 80));
    crate::experience_orb::award(&mut level, at, 3);
    crate::level::mob_env::with_mob_env(&mut level, |level, ents, _, _| {
        crate::experience_orb::spawn(
            seeds,
            ents,
            Some(level),
            level.network_ids(),
            at,
            Vec3::ZERO,
            1,
        );
    });
    assert_eq!(*hooks.0.lock().unwrap(), vec![(true, true); 3]);
}

/// Records the entity each `LightningStrikeEvent` names.
#[derive(Default)]
struct Bolts(Mutex<Vec<u128>>);

impl GameHooks for Bolts {
    fn wants(&self, kind: crate::hooks::EventKind) -> bool {
        kind == crate::hooks::EventKind::LightningStrike
    }

    fn event(&self, _world: HookWorld<'_>, event: &mut Event) {
        self.0.lock().unwrap().push(event.entity);
    }
}

/// A plugin's queued strike gave out its bolt's UUID: its `LightningStrikeEvent` names that bolt,
/// which then enters the world with it (Paper's event holds the bolt it adds).
#[test]
fn queued_strike_names_the_bolt_it_adds() {
    let mut level = flat_level();
    let hooks = std::sync::Arc::new(Bolts::default());
    level.set_hooks(hooks.clone());
    let at = Vec3::new(0.5, -59.0, 0.5);
    let uuid = 0x5eed_b017;
    assert!(crate::lightning::may_strike_as(&level, at, true, 0, uuid));
    let bolt = crate::lightning::spawn_as(&mut level, at, true, uuid);
    assert_eq!(*hooks.0.lock().unwrap(), [uuid]);
    assert_eq!(level.entities.store.get(bolt).map(|e| e.uuid()), Some(uuid));
}
