//! Server boss bars (`ServerBossEvent`): the bar's state, its players and the `boss_event`
//! packets that keep the players' bars in sync.

use std::sync::Arc;

use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::clientbound::{
    BossBarColor, BossBarFlags, BossBarOverlay, BossEvent, BossEventOperation,
};
use hybrid_protocol::text::Component;
use hybrid_protocol::types::Uuid;
use hybrid_world::entity::EntityId;

use crate::output::Effect;

/// A boss bar shown to a set of players.
#[derive(Clone, Debug, PartialEq)]
pub struct BossBar {
    pub id: u128,
    name: Component,
    progress: f32,
    color: BossBarColor,
    overlay: BossBarOverlay,
    flags: BossBarFlags,
    visible: bool,
    players: Vec<EntityId>,
    /// What plugins changed of a boss's bar that follows its boss ([`BossBar::sync_kept`]).
    kept: Option<Box<Kept>>,
}

/// A plugin's changes to a boss's bar, kept while the boss updates it as Vanilla does.
#[derive(Clone, Debug, PartialEq, Default)]
struct Kept {
    /// The name the boss gave the bar last ([`BossBar::set_boss_name`]).
    boss_name: Option<Component>,
    /// Players a plugin added: they keep the bar.
    added: Vec<EntityId>,
    /// Players a plugin removed: they get it back once they stop seeing the boss.
    removed: Vec<EntityId>,
}

impl BossBar {
    /// `new ServerBossEvent(id, name, color, overlay)`: full progress, visible, no players.
    pub fn new(id: u128, name: Component, color: BossBarColor, overlay: BossBarOverlay) -> BossBar {
        BossBar {
            id,
            name,
            progress: 1.0,
            color,
            overlay,
            flags: BossBarFlags::default(),
            visible: true,
            players: Vec::new(),
            kept: None,
        }
    }

    /// With `setDarkenScreen` / `setPlayBossMusic` / `setCreateWorldFog` (before players see it).
    #[must_use]
    pub fn with_flags(mut self, flags: BossBarFlags) -> BossBar {
        self.flags = flags;
        self
    }

    /// The players that see the bar.
    pub fn players(&self) -> &[EntityId] {
        &self.players
    }

    pub fn progress(&self) -> f32 {
        self.progress
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn name(&self) -> &Component {
        &self.name
    }

    pub fn color(&self) -> BossBarColor {
        self.color
    }

    pub fn overlay(&self) -> BossBarOverlay {
        self.overlay
    }

    pub fn flags(&self) -> BossBarFlags {
        self.flags
    }

    /// The boss names its bar (`bossEvent.setName` on `setCustomName`): only a new name of the
    /// boss replaces the bar's, so a name a plugin gave it stays until the boss is renamed.
    pub fn set_boss_name(&mut self, name: Component, out: &mut Vec<Effect>) {
        let kept = self.kept.get_or_insert_with(Box::default);
        if kept.boss_name.as_ref() == Some(&name) {
            return;
        }
        kept.boss_name = Some(name.clone());
        self.set_name(name, out);
    }

    /// A plugin's `addPlayer` / `removePlayer` on a boss's bar: kept through
    /// [`BossBar::sync_kept`].
    pub fn set_plugin_player(&mut self, player: EntityId, shown: bool, out: &mut Vec<Effect>) {
        let kept = self.kept.get_or_insert_with(Box::default);
        if shown {
            kept.removed.retain(|&p| p != player);
            if !kept.added.contains(&player) {
                kept.added.push(player);
            }
            self.add_player(player, out);
        } else {
            kept.added.retain(|&p| p != player);
            if !kept.removed.contains(&player) {
                kept.removed.push(player);
            }
            self.remove_player(player, out);
        }
    }

    fn packet(&self, operation: BossEventOperation) -> Arc<SharedPacket> {
        SharedPacket::of(&BossEvent {
            id: Uuid(self.id),
            operation,
        })
    }

    fn add_packet(&self) -> Arc<SharedPacket> {
        self.packet(BossEventOperation::Add {
            name: self.name.clone(),
            progress: self.progress,
            color: self.color,
            overlay: self.overlay,
            flags: self.flags,
        })
    }

    fn broadcast(&self, operation: BossEventOperation, out: &mut Vec<Effect>) {
        if !self.visible || self.players.is_empty() {
            return;
        }
        let packet = self.packet(operation);
        for &player in &self.players {
            out.push(Effect::To {
                player,
                packet: Arc::clone(&packet),
            });
        }
    }

    /// `setProgress`: sent when it changed.
    pub fn set_progress(&mut self, progress: f32, out: &mut Vec<Effect>) {
        if progress != self.progress {
            self.progress = progress;
            self.broadcast(BossEventOperation::UpdateProgress(progress), out);
        }
    }

    /// `setName`.
    pub fn set_name(&mut self, name: Component, out: &mut Vec<Effect>) {
        if name != self.name {
            self.name = name.clone();
            self.broadcast(BossEventOperation::UpdateName(name), out);
        }
    }

    /// `setColor` and `setOverlay`.
    pub fn set_style(
        &mut self,
        color: BossBarColor,
        overlay: BossBarOverlay,
        out: &mut Vec<Effect>,
    ) {
        if color != self.color || overlay != self.overlay {
            self.color = color;
            self.overlay = overlay;
            self.broadcast(BossEventOperation::UpdateStyle { color, overlay }, out);
        }
    }

    /// `setDarkenScreen` / `setPlayBossMusic` / `setCreateWorldFog`.
    pub fn set_flags(&mut self, flags: BossBarFlags, out: &mut Vec<Effect>) {
        if flags != self.flags {
            self.flags = flags;
            self.broadcast(BossEventOperation::UpdateProperties(flags), out);
        }
    }

    /// `addPlayer`.
    pub fn add_player(&mut self, player: EntityId, out: &mut Vec<Effect>) {
        if self.players.contains(&player) {
            return;
        }
        self.players.push(player);
        if self.visible {
            out.push(Effect::To {
                player,
                packet: self.add_packet(),
            });
        }
    }

    /// `removePlayer`.
    pub fn remove_player(&mut self, player: EntityId, out: &mut Vec<Effect>) {
        let Some(i) = self.players.iter().position(|&p| p == player) else {
            return;
        };
        self.players.swap_remove(i);
        if self.visible {
            out.push(Effect::To {
                player,
                packet: self.packet(BossEventOperation::Remove),
            });
        }
    }

    /// `removeAllPlayers`.
    pub fn remove_all_players(&mut self, out: &mut Vec<Effect>) {
        self.broadcast(BossEventOperation::Remove, out);
        self.players.clear();
    }

    /// `setVisible`.
    pub fn set_visible(&mut self, visible: bool, out: &mut Vec<Effect>) {
        if visible == self.visible {
            return;
        }
        self.visible = visible;
        for &player in &self.players {
            out.push(Effect::To {
                player,
                packet: if visible {
                    self.add_packet()
                } else {
                    self.packet(BossEventOperation::Remove)
                },
            });
        }
    }

    /// [`BossBar::sync_players`] of a boss that shows its bar to the players that see it
    /// (`startSeenByPlayer` / `stopSeenByPlayer`): the players plugins added keep it, those they
    /// removed stay without it while they see the boss.
    pub fn sync_kept(&mut self, wanted: &[EntityId], out: &mut Vec<Effect>) {
        let Some(kept) = self.kept.as_deref_mut() else {
            self.sync_players(wanted, out);
            return;
        };
        kept.removed.retain(|p| wanted.contains(p));
        let mut all: Vec<EntityId> = wanted
            .iter()
            .copied()
            .filter(|p| !kept.removed.contains(p))
            .collect();
        for &p in &kept.added {
            if !all.contains(&p) {
                all.push(p);
            }
        }
        self.sync_players(&all, out);
    }

    /// Makes the players exactly `wanted` (the bosses' per-second player update): removes the
    /// others, adds the new ones. `wanted` must not contain duplicates.
    pub fn sync_players(&mut self, wanted: &[EntityId], out: &mut Vec<Effect>) {
        let gone: Vec<EntityId> = self
            .players
            .iter()
            .copied()
            .filter(|p| !wanted.contains(p))
            .collect();
        for p in gone {
            self.remove_player(p, out);
        }
        for &p in wanted {
            self.add_player(p, out);
        }
    }
}
