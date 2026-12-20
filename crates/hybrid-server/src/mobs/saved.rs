//! The saved data the mob systems of a world hand to the world save: each keeps the last
//! state its system wrote until the next save takes it.

use hybrid_data::names;
use std::sync::atomic::{AtomicI32, Ordering};

use hybrid_game::mob::DragonFight;

/// The dragon fight's saved data: the last state the fight wrote, taken by the next save.
#[derive(Debug, Default)]
pub(super) struct FightData(pub(super) std::sync::Mutex<Option<hybrid_nbt::Compound>>);

impl hybrid_storage::saved_data::SavedData for FightData {
    fn id(&self) -> &'static str {
        DragonFight::ID
    }

    fn save(&self) -> Option<hybrid_nbt::Compound> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }
}

/// The raids' saved data (`minecraft:raids`): the last state the raids wrote, taken by the
/// next save.
/// The raids' `tick` as it is at the save (it moves every tick; the state is written when it
/// changed).
#[derive(Debug, Default)]
pub(super) struct RaidsData(
    pub(super) std::sync::Mutex<Option<hybrid_nbt::Compound>>,
    pub(super) AtomicI32,
);

impl hybrid_storage::saved_data::SavedData for RaidsData {
    fn id(&self) -> &'static str {
        names::debug_subscription::RAIDS
    }

    fn save(&self) -> Option<hybrid_nbt::Compound> {
        let mut nbt = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()?;
        nbt.insert("tick", self.1.load(Ordering::Relaxed));
        Some(nbt)
    }
}

/// The wandering trader spawner's saved data: the last state it wrote, taken by the next save.
#[derive(Debug, Default)]
pub(super) struct TraderSavedData(pub(super) std::sync::Mutex<Option<hybrid_nbt::Compound>>);

impl hybrid_storage::saved_data::SavedData for TraderSavedData {
    fn id(&self) -> &'static str {
        names::entity_type::WANDERING_TRADER
    }

    fn save(&self) -> Option<hybrid_nbt::Compound> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }
}
