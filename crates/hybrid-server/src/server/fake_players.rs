//! `hybrid.fakeplayers` for the global owner: the world a plugin's player goes to places it
//! ([`crate::world::ServerWorld::place_fake`]), while every world is lent to this thread.

use hybrid_abi::{Status, status};
use hybrid_plugin_host::FakePlayer;

use super::LentWorlds;
use crate::player_list::Uuid;

impl LentWorlds<'_> {
    /// Places `fake` in its world now: the world the plugin names, or the one its saved data
    /// puts it into.
    pub(super) fn place_fake_now(&mut self, fake: &FakePlayer) -> Result<(), Status> {
        let mut world = fake.at.world.index;
        for here in [false, true] {
            let index = usize::try_from(world).map_err(|_| status::NOT_FOUND)?;
            match self.visit_world_framed(index, |w, _| w.place_fake(fake, here)) {
                Some(Ok(Some(other))) if !here => world = other.index,
                Some(Ok(_)) => return Ok(()),
                Some(Err(code)) => return Err(code),
                None => return Err(status::NOT_FOUND),
            }
        }
        Ok(())
    }

    /// Takes the oldest packet the connection of a player a plugin placed keeps
    /// ([`hybrid_game::player::PacketSink::take_kept`]).
    pub(super) fn take_fake_packet_now(&mut self, uuid: u128) -> Result<Option<Vec<u8>>, Status> {
        let sink = self.global.roster.players.fake_sink(Uuid(uuid));
        Ok(sink.ok_or(status::NOT_FOUND)?.take_kept())
    }

    /// Lets a player a plugin placed quit now; not a client that logged in with its UUID since.
    pub(super) fn remove_fake_now(&mut self, uuid: u128) -> Result<(), Status> {
        if self.global.roster.players.fake_sink(Uuid(uuid)).is_none() {
            return Err(status::NOT_FOUND);
        }
        let world =
            hybrid_plugin_host::GlobalWorlds::entity_world(self, uuid).ok_or(status::NOT_FOUND)?;
        let index = usize::try_from(world).map_err(|_| status::NOT_FOUND)?;
        self.visit_world_framed(index, |w, _| w.remove_fake(uuid))
            .unwrap_or(Err(status::NOT_FOUND))
    }
}
