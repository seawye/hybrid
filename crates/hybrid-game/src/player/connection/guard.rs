//! The `anticheat.interaction` checks of a connection: no actions of a dead or sleeping player
//! (`immobile-check`), and the throttle of item uses and drops (`throttle`). Both are off in
//! the `vanilla` profile.

use hybrid_platform::time::Duration;

use hybrid_protocol::packets::play::serverbound::DigAction;
use hybrid_protocol::sets::ServerboundPlay;

/// Item uses accepted within one [`USE_WINDOW`].
const USES_PER_WINDOW: u8 = 4;
/// The window of [`USES_PER_WINDOW`].
const USE_WINDOW: Duration = Duration::from_millis(30);
/// Drops in one tick beyond which the player is disconnected.
const DROPS_PER_TICK: u16 = 20;

pub use crate::state::player::connection::guard::InteractionGuard;

/// What becomes of a packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Handle,
    /// Ignored; its block change sequence, if any, is still acknowledged.
    Ignore,
    /// The player dropped items too quickly.
    Kick,
}

impl InteractionGuard {
    /// A new tick: the drop count starts over.
    pub(super) fn tick(&mut self) {
        self.drops = 0;
    }

    /// Checks `packet` of a player that is dead or sleeping (`immobile`).
    pub(super) fn check(&mut self, packet: &ServerboundPlay, immobile: bool) -> Verdict {
        if self.immobile_check && immobile && acts(packet) {
            return Verdict::Ignore;
        }
        if !self.throttle {
            return Verdict::Handle;
        }
        match packet {
            ServerboundPlay::UseItem(_) | ServerboundPlay::UseItemOn(_) => {
                let now = hybrid_platform::time::now();
                match self.window {
                    Some(start) if now.saturating_duration_since(start) < USE_WINDOW => {
                        if self.uses >= USES_PER_WINDOW {
                            return Verdict::Ignore;
                        }
                        self.uses = self.uses.saturating_add(1);
                    }
                    _ => {
                        self.window = Some(now);
                        self.uses = 1;
                    }
                }
            }
            ServerboundPlay::PlayerAction(p)
                if matches!(p.action, DigAction::DropItem | DigAction::DropAllItems) =>
            {
                self.drops = self.drops.saturating_add(1);
                if self.drops > DROPS_PER_TICK {
                    log::warn!("Player dropped items too quickly");
                    return Verdict::Kick;
                }
            }
            _ => {}
        }
        Verdict::Handle
    }
}

/// The packets of a player acting on blocks, items, entities and menus.
fn acts(packet: &ServerboundPlay) -> bool {
    matches!(
        packet,
        ServerboundPlay::PlayerAction(_)
            | ServerboundPlay::UseItemOn(_)
            | ServerboundPlay::UseItem(_)
            | ServerboundPlay::Interact(_)
            | ServerboundPlay::Attack(_)
            | ServerboundPlay::ContainerClick(_)
            | ServerboundPlay::ContainerButtonClick(_)
            | ServerboundPlay::PlaceRecipe(_)
            | ServerboundPlay::SelectTrade(_)
            | ServerboundPlay::RenameItem(_)
            | ServerboundPlay::PickItemFromBlock(_)
            | ServerboundPlay::PickItemFromEntity(_)
            | ServerboundPlay::Punch(_)
            | ServerboundPlay::MoveVehicle(_)
            | ServerboundPlay::SetCarriedItem(_)
            | ServerboundPlay::SetCreativeModeSlot(_)
            | ServerboundPlay::SelectBundleItem(_)
            | ServerboundPlay::ContainerSlotStateChanged(_)
            | ServerboundPlay::SetBeacon(_)
            | ServerboundPlay::SignUpdate(_)
            | ServerboundPlay::EditBook(_)
    )
}

/// The block change sequence an ignored packet still acknowledges.
pub(super) fn sequence(packet: &ServerboundPlay) -> Option<i32> {
    match packet {
        ServerboundPlay::PlayerAction(p) => Some(p.sequence),
        ServerboundPlay::UseItemOn(p) => Some(p.sequence),
        ServerboundPlay::UseItem(p) => Some(p.sequence),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hybrid_protocol::packets::play::serverbound::{Punch, SetCarriedItem};

    #[test]
    fn a_dead_player_neither_swings_nor_changes_its_slot() {
        let packets = [
            ServerboundPlay::Punch(Punch),
            ServerboundPlay::SetCarriedItem(SetCarriedItem { slot: 3 }),
        ];
        for packet in &packets {
            for (immobile_check, dead, verdict) in [
                (true, true, Verdict::Ignore),
                (true, false, Verdict::Handle),
                // The `vanilla` profile.
                (false, true, Verdict::Handle),
            ] {
                let mut guard = InteractionGuard {
                    immobile_check,
                    ..InteractionGuard::default()
                };
                assert_eq!(guard.check(packet, dead), verdict);
            }
        }
    }
}
