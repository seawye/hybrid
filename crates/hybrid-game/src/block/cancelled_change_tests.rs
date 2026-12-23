//! Plugins that cancel the events of a block change an entity causes: the block stays as it is.

use std::sync::Arc;

use hybrid_base::{BlockPos, Vec3};
use hybrid_data::block::property::LIT;
use hybrid_data::block::{BlockId, ids};
use hybrid_world::entity::EntityId;

use super::{composter, eggs, projectile_hit, weather};
use crate::hooks::{Event, EventKind, GameHooks, HookWorld};
use crate::level::tests::flat_level;
use crate::level::{Level, update};

/// Cancels (or lets pass) every event these changes may ask.
struct Answer {
    cancel: bool,
}

impl GameHooks for Answer {
    fn wants(&self, kind: EventKind) -> bool {
        matches!(
            kind,
            EventKind::EntityChangeBlock
                | EventKind::BlockIgnite
                | EventKind::GameplayAction
                | EventKind::CompostItem
        )
    }

    fn event(&self, _: HookWorld<'_>, event: &mut Event) {
        event.cancelled = self.cancel;
    }
}

const POS: BlockPos = BlockPos::new(4, -60, 4);

type Change = fn(&mut Level, EntityId);

fn hit(level: &mut Level, projectile: EntityId) {
    projectile_hit::projectile_hit_block(level, POS, Vec3::new(4.5, -59.5, 4.0), projectile, 3.0);
}

fn trample(level: &mut Level, by: EntityId) {
    eggs::trample_turtle_egg(level, POS, by, true, 1);
}

fn step(level: &mut Level, by: EntityId) {
    let state = level.block(POS);
    weather::redstone_ore_interact(level, state, POS, by);
}

fn compost(level: &mut Level, by: EntityId) {
    let state = level.block(POS);
    let one = composter::IntProvider::Constant(1);
    let seeds = crate::item::ItemStack::new(hybrid_data::item::ids::WHEAT_SEEDS.0, 1);
    let new = composter::add_layer(level, Some(by), state, POS, &one, &seeds);
    assert_eq!(new.is_none(), level.block(POS) == state);
}

const ARROW: &str = "{id:arrow,Pos:[4.5d,-59.5d,3.9d],Fire:100s}";
const ZOMBIE: &str = "{id:zombie,Pos:[4.5d,-59d,4.5d]}";

const CASES: [(BlockId, &str, Change); 7] = [
    (ids::DECORATED_POT, ARROW, hit),
    (ids::CHORUS_FLOWER, ARROW, hit),
    (ids::TNT, ARROW, hit),
    (ids::CAMPFIRE, ARROW, hit),
    (ids::TURTLE_EGG, ZOMBIE, trample),
    (ids::REDSTONE_ORE, ZOMBIE, step),
    (ids::COMPOSTER, ZOMBIE, compost),
];

#[test]
fn a_cancelled_change_leaves_the_block() {
    for (block, by, change) in CASES {
        // Without a plugin and with one that lets it pass the block changes.
        for cancel in [None, Some(false), Some(true)] {
            let mut level = flat_level();
            level.set_game_data(Some(hybrid_gamedata::test_support::vanilla_data()));
            let state = block.default_state();
            let state = if block == ids::CAMPFIRE {
                state.with(LIT, false).expect("a campfire has it")
            } else {
                state
            };
            level.set_block(POS, state, update::CLIENTS);
            let nbt = hybrid_nbt::snbt::parse_compound(by).expect("snbt");
            assert!(level.load_entity(nbt));
            let by = level.entities.store.ids().next().expect("loaded");
            if let Some(cancel) = cancel {
                level.set_hooks(Arc::new(Answer { cancel }));
            }
            change(&mut level, by);
            let stays = level.block(POS) == state;
            assert_eq!(stays, cancel == Some(true), "{} {cancel:?}", block.name());
        }
    }
}
