//! The plugin events of the player statistics ([`hybrid_gamedata::stats`]).

use hybrid_data::names;
use hybrid_gamedata::stats::StatEvents;

use super::{Event, EventKind, GameHooks, HookWorld};

/// Fires Bukkit's `PlayerStatisticIncrementEvent`s of [`StatEvents`] to the plugins.
pub trait StatEventsExt {
    /// Fires the events of player `player` (UUID) to `hooks`, which read `world`.
    fn fire(&mut self, hooks: &dyn GameHooks, world: HookWorld<'_>, player: u128);
}

impl StatEventsExt for StatEvents {
    fn fire(&mut self, hooks: &dyn GameHooks, world: HookWorld<'_>, player: u128) {
        fire_events(self, player, |ev| hooks.event(world, ev));
    }
}

pub(crate) fn fire_events(events: &mut StatEvents, player: u128, mut fire: impl FnMut(&mut Event)) {
    events.fire_with(|stat, value, extra| {
        let mut ev = Event {
            entity: player,
            entity_type: names::entity_type::PLAYER.to_owned(),
            key: stat.name(),
            value,
            extra,
            ..Event::new(EventKind::PlayerStatistic)
        };
        fire(&mut ev);
        ev.cancelled
    });
}

/// Whether a plugin listens to the statistic events (the `listened` of
/// [`hybrid_gamedata::stats::StatsCounter::prepare_new`] and
/// [`hybrid_gamedata::stats::StatsCounter::prepare_increases`]).
pub fn listened(hooks: &dyn GameHooks) -> bool {
    hooks.wants(EventKind::PlayerStatistic)
}
