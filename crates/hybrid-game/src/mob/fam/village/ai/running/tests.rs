//! What plugins decide about a villager working at its composter.

use super::*;
use crate::hooks::{Event, EventKind, GameHooks, HookWorld};
use std::sync::Arc;

/// Cancels one kind, and lets every seed raise the composter by 3 levels.
struct Answer(Option<EventKind>);

impl GameHooks for Answer {
    fn wants(&self, kind: EventKind) -> bool {
        matches!(kind, EventKind::CompostItem | EventKind::EntityChangeBlock)
    }

    fn event(&self, _: HookWorld<'_>, event: &mut Event) {
        assert_ne!(event.entity, 0);
        event.cancelled = self.0 == Some(event.kind);
        event.value = 3;
    }
}

/// Seeds the villager has left of 30 and the levels it gave the composter, which had `from`.
fn work(from: i32, cancel: Option<EventKind>) -> (i32, Vec<i32>) {
    let pos = BlockPos::new(1, -60, 0);
    let (mut level, id) = crate::mob::brain::tests::level_with(crate::mob::Kind::Villager, 1);
    let provider = items::WHEAT_SEEDS.info().compostable.to_owned();
    let one = crate::block::composter::IntProvider::Constant(1);
    level.set_game_data(Some(Arc::new(hybrid_gamedata::GameData {
        compostables: [(provider, one)].into(),
        ..Default::default()
    })));
    let composter = hybrid_data::block::ids::COMPOSTER.default_state();
    level.set_block_and_update(pos, composter.set(LEVEL, from));
    let m = level.entities.mob_mut(id).expect("mob");
    state_mut(m).merchant.inventory[0] = ItemStack::new(items::WHEAT_SEEDS.0, 30);
    level.set_hooks(Arc::new(Answer(cancel)));
    let levels = crate::mob::brain::tests::with_tick(&mut level, id, 0, |t| {
        use_composter(t, pos);
        let set = t.cx.actions.iter().filter_map(|a| match a {
            WorldAction::SetBlock(_, state, _) => state.get(LEVEL),
            _ => None,
        });
        set.collect()
    });
    let m = level.entities.mob_mut(id).expect("mob");
    (state_mut(m).merchant.inventory[0].count, levels)
}

#[test]
fn plugins_decide_about_a_villagers_composting() {
    assert_eq!(work(0, None), (27, vec![3, 6, 7]));
    // Cancelled, the villager keeps its seeds and the composter its bone meal.
    assert_eq!(work(0, Some(EventKind::CompostItem)), (30, vec![]));
    assert_eq!(work(0, Some(EventKind::EntityChangeBlock)), (30, vec![]));
    assert_eq!(work(8, Some(EventKind::EntityChangeBlock)), (30, vec![]));
    assert_eq!(work(8, None), (27, vec![0, 3, 6, 7]));
}
