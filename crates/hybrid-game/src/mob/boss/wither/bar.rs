//! The wither's boss bar (`WitherBoss.bossEvent`): its progress, name and players, and the
//! bar plugins read and change.

use hybrid_protocol::packets::play::clientbound::{BossBarColor, BossBarFlags, BossBarOverlay};
use hybrid_protocol::text::Component;
use hybrid_world::entity::EntityId;

use super::state;
use crate::boss_bar::BossBar;
use crate::mob::{Kind, MobContext, MobData, Tick};
use crate::state::Entities;

/// `new ServerBossEvent(...)` of a wither with its bar's UUID and invulnerable ticks
/// ([`bar_seed`]): empty while it charges up.
fn new_bar((id, invul): (u128, i32)) -> BossBar {
    let mut bar = BossBar::new(
        id,
        Component::translatable(Kind::Wither.translation_key(), Vec::new()),
        BossBarColor::Purple,
        BossBarOverlay::Progress,
    )
    .with_flags(BossBarFlags {
        darken_screen: true,
        play_music: false,
        create_fog: false,
    });
    if invul > 0 {
        bar.set_progress(0.0, &mut Vec::new());
    }
    bar
}

/// What a wither's bar is made of: its UUID and the invulnerable ticks; `None` for other mobs.
pub fn bar_seed(m: &MobData) -> Option<(u128, i32)> {
    state(m).map(|s| (s.bar_id, s.invulnerable_ticks))
}

/// The boss bar of a wither, from its [`bar_seed`]: made as its first tick makes it when it
/// has none yet (also for plugins, `Boss.getBossBar`).
pub fn plugin_bar(cx: &mut MobContext, id: EntityId, seed: (u128, i32)) -> &mut BossBar {
    cx.boss_bars.entry(id).or_insert_with(|| new_bar(seed))
}

/// `bossEvent.setProgress`.
pub(super) fn set_bar_progress(t: &mut Tick<'_, '_>, progress: f32) {
    let bar_id = state(t.mob_ref()).map_or(0, |s| s.bar_id);
    let bar =
        t.cx.boss_bars
            .entry(t.id)
            .or_insert_with(|| new_bar((bar_id, 0)));
    bar.set_progress(progress, t.env.out);
}

/// `startSeenByPlayer` / `stopSeenByPlayer`, approximated by the players whose view holds the
/// wither's chunk within its tracking range.
pub(super) fn sync_bar(t: &mut Tick<'_, '_>) {
    let id = t.id;
    let pos = t.pos();
    let chunk = t.block_pos().chunk();
    let range = f64::from(t.core().kind().info().tracking_range) * 16.0;
    let mut wanted = Vec::new();
    for (player, p) in t.ents.all_players() {
        let Some(e) = t.ents.store.get(player) else {
            continue;
        };
        let viewer = hybrid_world::tracking::Viewer {
            entity: player,
            view_center: p.chunk_view.center,
            view_distance: p.chunk_view.view_distance,
            sent_radius: 0,
        };
        let r = range.min(f64::from(p.chunk_view.view_distance) * 16.0);
        let d = e.pos() - pos;
        if d.x * d.x + d.z * d.z <= r * r && viewer.sees_chunk(chunk) {
            wanted.push(player);
        }
    }
    let seed = bar_seed(t.mob_ref()).unwrap_or((0, 0));
    // `setCustomName` / `readAdditionalSaveData`: the bar shows `getDisplayName`.
    let name = crate::mob::combat::mob_name(t.mob_ref());
    let bar = plugin_bar(t.cx, id, seed);
    bar.set_boss_name(name, t.env.out);
    bar.sync_kept(&wanted, t.env.out);
}

/// Removes the boss bars of entities that are gone (removed, died or unloaded) from their
/// players. Run once per tick after the entity tick.
pub fn sweep_boss_bars(cx: &mut MobContext, ents: &Entities, out: &mut Vec<crate::output::Effect>) {
    if cx.boss_bars.is_empty() {
        return;
    }
    cx.boss_bars.retain(|&id, bar| {
        let alive = ents.mob(id).is_some_and(|m| !m.removed);
        if !alive {
            bar.remove_all_players(out);
        }
        alive
    });
}
