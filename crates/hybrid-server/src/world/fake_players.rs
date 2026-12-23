//! `hybrid.fakeplayers` in a world: a player a plugin places itself joins like a player
//! whose client finished its configuration (saved data, join event, player list), without the
//! login checks, and is online and in this world when the call returns, as after Paper's
//! `placeNewPlayer`. Its connection is a [`MemoryConnection`]. A real client that logs in with
//! its UUID takes the normal duplicate path: the placed player is kicked (its connection
//! closes, it leaves and is saved) before the client joins.
//!
//! The world's owner places it between its steps (a phase boundary, a world task, a handover,
//! the global owner), so every world thread may: the player list entry reserves the UUID first
//! (one atomic check and insert), and only the thread that holds the reservation reads the
//! saved data and places the player, so two worlds or a client never make two players or two
//! copies of its items.

use std::sync::Arc;

use hybrid_abi::{Status, WorldHandle, status};
use hybrid_base::Vec3;
use hybrid_game::player::PacketSink;
use hybrid_plugin_host::FakePlayer;

use super::{ServerWorld, WorldId};
use crate::player_list::Uuid;
use crate::players::{Arrival, MemoryConnection, PACKETS_PER_TICK, SpawnAt};

/// The player list entry of a player being placed; it leaves the list again unless
/// [`Reserved::keep`] says it was placed.
struct Reserved<'a> {
    players: &'a crate::player_list::PlayerList,
    uuid: u128,
    kept: bool,
}

impl Reserved<'_> {
    fn keep(mut self) {
        self.kept = true;
    }
}

impl Drop for Reserved<'_> {
    fn drop(&mut self) {
        if !self.kept {
            self.players.remove(Uuid(self.uuid));
        }
    }
}

impl ServerWorld {
    /// Places `fake` in this world now; see the module. When its saved data puts it into
    /// another loaded world and not `here`, nothing changes and the answer is that world.
    pub(crate) fn place_fake(
        &mut self,
        fake: &FakePlayer,
        here: bool,
    ) -> Result<Option<WorldHandle>, Status> {
        let global = Arc::clone(&self.frame.global);
        let at = &fake.at;
        let pos = Vec3::new(at.pos.x, at.pos.y, at.pos.z);
        if !crate::world::travel::valid_destination(pos)
            || !at.yaw.is_finite()
            || !at.pitch.is_finite()
        {
            return Err(status::INVALID_ARGUMENT);
        }
        let properties = crate::plugins::profile_properties(&fake.properties)
            .map_err(|_| status::INVALID_ARGUMENT)?;
        let dimensions = &global.world.dimensions;
        let home = u16::try_from(at.world.index).map_err(|_| status::NOT_FOUND)?;
        if dimensions.generation(WorldId(home)) != Some(at.world.generation) {
            return Err(status::NOT_FOUND);
        }
        let dimension = dimensions
            .name(WorldId(home))
            .ok_or(status::NOT_FOUND)?
            .to_owned();
        let (connection, inbound) = MemoryConnection::new(PACKETS_PER_TICK, true);
        let sink: Arc<dyn PacketSink> = connection;
        let client = hybrid_game::player::ClientInformation {
            view_distance: if fake.view_distance == 0 {
                hybrid_game::player::ClientInformation::default().view_distance
            } else {
                fake.view_distance
            },
            ..Default::default()
        };
        let mut arrival = Arrival {
            uuid: fake.id,
            profile: hybrid_game::player::GameProfile {
                name: fake.name.clone(),
                properties,
            },
            inbox: Arc::new(std::sync::Mutex::new(hybrid_game::player::ChatInbox::new(
                client.chat_visibility,
            ))),
            client,
            // `getDefaultGameType` until the saved data is read.
            game_mode: crate::players::game_mode_by_id(global.world.level.default_game_type())
                .unwrap_or(hybrid_config::GameMode::Survival),
            sink,
            inbound,
            memory_connection: true,
            virtual_connection: true,
            saved: None,
            stats: None,
            advancements: None,
            address: "127.0.0.1".to_owned(),
            transferred: false,
            details: None,
            spawn_at: Some(SpawnAt {
                dimension,
                pos,
                rot: (at.yaw, at.pitch),
            }),
        };
        let players = &global.roster.players;
        let address = std::net::SocketAddr::from(([127, 0, 0, 1], 0));
        let mut entry = crate::players::player_entry(&arrival, self.id, address);
        entry.fake = true;
        if !players.add(entry) {
            return Err(status::DENIED);
        }
        let reserved = Reserved {
            players,
            uuid: fake.id,
            kept: false,
        };
        // Until the player is online, plugins cannot change its saved data.
        let _joining = self.players.store.joining(fake.id);
        let records = self.players.store.load_join(fake.id).map_err(|e| {
            log::error!("Failed to load player data of {}: {e}", fake.name);
            status::ERROR
        })?;
        // `placeNewPlayer`: the saved dimension, else the level the plugin made the player in.
        if !here
            && let Some(world) = (records.data.as_ref())
                .and_then(|s| dimensions.world(&s.dimension))
                .filter(|&w| w != self.id)
        {
            let generation = dimensions.generation(world).ok_or(status::NOT_FOUND)?;
            return Ok(Some(WorldHandle {
                index: u32::from(world.0),
                generation,
            }));
        }
        let default_mode = arrival.game_mode;
        arrival.game_mode = crate::net::join_game_mode(
            records.data.as_ref(),
            default_mode,
            global.roster.force_game_mode,
        );
        let mode = arrival.game_mode;
        if mode != default_mode {
            players.update_info(Uuid(fake.id), |info| info.game_mode = mode);
        }
        arrival.saved = records.data;
        arrival.stats = records.stats;
        arrival.advancements = records.advancements;
        if self.place_now(&global, arrival).is_err() {
            return Err(status::NOT_LOADED);
        }
        reserved.keep();
        Ok(None)
    }

    /// Lets the player `uuid` a plugin placed quit now; not a client that logged in with its
    /// UUID since, nor a player of another world (`NOT_FOUND`).
    pub(crate) fn remove_fake(&mut self, uuid: u128) -> Result<(), Status> {
        let global = Arc::clone(&self.frame.global);
        if global.roster.players.fake_sink(Uuid(uuid)).is_none() {
            return Err(status::NOT_FOUND);
        }
        if self.remove_now(&global, uuid) {
            Ok(())
        } else {
            Err(status::NOT_FOUND)
        }
    }
}
