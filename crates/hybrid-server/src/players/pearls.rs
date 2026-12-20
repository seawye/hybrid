//! The ender pearls of players in their data files (`ServerPlayer.saveEnderPearls`,
//! `loadAndSpawnEnderPearls`).

use hybrid_game::level::Level;
use hybrid_game::mob;

use super::WorldPlayers;
use crate::global::Global;

/// `ServerPlayer.ENDER_PEARLS_TAG`.
pub(super) const PEARLS_TAG: &str = "ender_pearls";

impl WorldPlayers {
    /// `saveEnderPearls` and the removal of a leaving player's ender pearls: those of this
    /// world go into its data file now, the other worlds add theirs when they get the request.
    pub(super) fn store_pearls(
        &self,
        level: &mut Level,
        global: &Global,
        frame: &std::sync::Arc<crate::frame::Frame>,
        uuid: u128,
    ) {
        let dimension = self.level.dimension.as_str().to_owned();
        let pearls = mob::take_owned(&mut level.entities, uuid, &dimension);
        self.store.update(uuid, move |data| {
            if pearls.is_empty() {
                data.other.remove(PEARLS_TAG);
            } else {
                let list = pearls
                    .into_iter()
                    .map(hybrid_nbt::Tag::Compound)
                    .collect();
                data.other.insert(
                    PEARLS_TAG,
                    hybrid_nbt::Tag::List(hybrid_nbt::List(list)),
                );
            }
        });
        for (world, other, _) in global.world.dimensions.iter() {
            if other == dimension.as_str() {
                continue;
            }
            frame.run_in_world(world, move |world| {
                world.add_pearls_of(uuid);
            });
        }
    }

    /// The ender pearls of a player that left another world: removed here, added to its data
    /// file.
    pub(crate) fn add_pearls(&self, level: &mut Level, uuid: u128) {
        let dimension = self.level.dimension.as_str();
        let pearls = mob::take_owned(&mut level.entities, uuid, dimension);
        if pearls.is_empty() {
            return;
        }
        self.store.update(uuid, move |data| {
            let mut list = match data.other.remove(PEARLS_TAG) {
                Some(hybrid_nbt::Tag::List(list)) => list.0,
                _ => Vec::new(),
            };
            list.extend(pearls.into_iter().map(hybrid_nbt::Tag::Compound));
            data.other.insert(
                PEARLS_TAG,
                hybrid_nbt::Tag::List(hybrid_nbt::List(list)),
            );
        });
    }

    /// Takes the ender pearls out of a joining player's data (`loadAndSpawnEnderPearls`): they
    /// return to their worlds and live there until the player leaves again.
    pub(crate) fn take_saved_pearls(
        &self,
        uuid: u128,
        saved: Option<&hybrid_nbt::Tag>,
    ) -> Vec<hybrid_nbt::Compound> {
        let Some(hybrid_nbt::Tag::List(list)) = saved else {
            return Vec::new();
        };
        self.store.update(uuid, |data| {
            data.other.remove(PEARLS_TAG);
        });
        list.0
            .iter()
            .filter_map(|t| t.as_compound().cloned())
            .collect()
    }
}
