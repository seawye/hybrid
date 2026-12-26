//! `hybrid.players` for plugins: online players by UUID (identity, messages,
//! titles, the tab list, sounds, particles, kicks, transfers, moves, the client, saved data)
//! and, on the player's owner, its movement state, statistics and advancements.

use hybrid_data::names;
use std::sync::Arc;

use hybrid_abi::players::{
    BlockChange, ChatSpec, ClientInfo, EquipmentItem, KnownPlayer, ParticleSpec, PlayTimes,
    PlayerInfo, PlayerPosition, PlayerState, ResourcePackSpec, SignSpec, SoundSpec, TitleSpec,
    client_edition, client_flag, input_key, player_flag, position_flag, sound_source,
};
use hybrid_abi::{
    Aabb, BlockPos as AbiPos, ItemStack as Handle, Location, Str, Uuid as AbiUuid, Vec3 as AbiVec3,
    WorldHandle, status,
};
use hybrid_base::Vec3;
use hybrid_game::advancements::Grant;
use hybrid_game::player::PacketSink;
use hybrid_plugin_host::Text;
use hybrid_plugin_host::api::{Caller, Error, PlayersGlobal, PlayersRead, PlayersWrite, Result};
use hybrid_protocol::packets::play::clientbound::{
    DeleteChat, DisguisedChat, LevelParticles, SetActionBarText, SetSubtitleText, SetTitleText,
    SetTitlesAnimation, SoundDirect, StopSound, SystemChat, TabList, Transfer,
};
use hybrid_protocol::text::Component;
use hybrid_protocol::types::Identifier;
use hybrid_world::entity::EntityFlags;

use super::{LevelView, PluginWorld, ReadWorld, Services, component};
use crate::PluginFrame;
use crate::player_list::{PlayerEntry, Uuid};

impl Services {
    /// The global state, or `WRONG_PHASE` while the server starts or stops.
    pub(super) fn live(&self) -> Result<Arc<dyn PluginFrame>> {
        self.frame.upgrade().ok_or_else(Error::wrong_phase)
    }

    /// An online player's entry.
    fn entry(&self, player: AbiUuid) -> Result<PlayerEntry> {
        self.with_entry(player, PlayerEntry::clone)
    }

    /// The global state while players can be online; `None` while the server starts or stops,
    /// when no player is online (Paper's empty lists and `null`).
    fn running(&self) -> Option<Arc<dyn PluginFrame>> {
        self.frame.upgrade()
    }

    /// `f` on an online player's entry, without copying the list (plugins ask per packet).
    fn with_entry<R>(&self, player: AbiUuid, f: impl FnOnce(&PlayerEntry) -> R) -> Result<R> {
        self.running()
            .ok_or_else(|| Error::not_found("the player is not online"))?
            .parts()
            .roster
            .players
            .with(Uuid(player.to_u128()), f)
            .ok_or_else(|| Error::not_found("the player is not online"))
    }

    /// The name `own` a plugin gave an online player, else its plain name, as JSON.
    fn shown_name(
        &self,
        player: AbiUuid,
        own: impl FnOnce(&PlayerEntry) -> Option<Component>,
    ) -> Result<String> {
        let name = self.with_entry(player, |p| {
            own(p).unwrap_or_else(|| Component::text(p.name.clone()))
        })?;
        Ok(name.to_json().to_string())
    }

    /// An online player's connection, by its UUID.
    pub(super) fn sink_of(&self, player: u128) -> Result<Arc<dyn PacketSink>> {
        self.sink(AbiUuid::from_u128(player))
    }

    /// An online player's connection.
    fn sink(&self, player: AbiUuid) -> Result<Arc<dyn PacketSink>> {
        self.live()?
            .parts()
            .roster
            .players
            .connection(Uuid(player.to_u128()))
            .map(|(sink, _)| sink)
            .ok_or_else(|| Error::not_found("the player is not online"))
    }
}

/// The packet of a plugin's sound at its position.
pub(super) fn sound_packet(sound: &SoundSpec) -> Result<SoundDirect> {
    let name = super::field_str(sound, sound.sound)?;
    let id =
        Identifier::new(name).map_err(|_| Error::invalid("the sound is no resource location"))?;
    let category = hybrid_command_exec::sound_source(source(sound.source)?);
    // `(int)(x * 8.0)`: Java's saturating cast.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "Java's saturating `(int)` cast"
    )]
    let eighths = |v: f64| (v * 8.0) as i32;
    Ok(SoundDirect {
        sound: id,
        fixed_range: None,
        source: category,
        x: eighths(sound.pos.x),
        y: eighths(sound.pos.y),
        z: eighths(sound.pos.z),
        volume: sound.volume,
        pitch: sound.pitch,
        seed: sound.seed,
    })
}

/// The packet of a plugin's particles (`/particle`'s particle text: an id with SNBT options).
pub(super) fn particle_packet(particles: &ParticleSpec) -> Result<LevelParticles> {
    let text = super::field_str(particles, particles.particle)?;
    let (name, options) = match text.find('{') {
        Some(at) => (
            text[..at].trim(),
            hybrid_nbt::snbt::parse_compound(&text[at..])
                .map_err(|_| Error::invalid("the particle options are no SNBT compound"))?,
        ),
        None => (text.trim(), hybrid_nbt::Compound::new()),
    };
    let particle = hybrid_command_exec::particle(name, Some(&options))
        .map_err(|_| Error::invalid("unknown particle or invalid options"))?;
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the packet's spread is a float"
    )]
    let spread = |v: f64| v as f32;
    let d = particles.delta;
    Ok(LevelParticles {
        particle,
        override_limiter: particles.force != 0,
        always_show: false,
        x: particles.pos.x,
        y: particles.pos.y,
        z: particles.pos.z,
        x_dist: spread(d.x),
        y_dist: spread(d.y),
        z_dist: spread(d.z),
        x_max_speed: particles.speed,
        y_max_speed: particles.speed,
        z_max_speed: particles.speed,
        count: particles.count,
        randomization: 0,
    })
}

/// The category of a plugin's sound; `None` for an unknown one.
pub(super) fn category(
    index: u32,
) -> Option<hybrid_protocol::packets::play::clientbound::SoundSource> {
    source(index).ok().map(hybrid_command_exec::sound_source)
}

/// A sound source of a plugin (`sound_source`, up to `UI`).
fn source(source: u32) -> Result<u8> {
    u8::try_from(source)
        .ok()
        .filter(|&s| u32::from(s) <= sound_source::UI)
        .ok_or_else(|| Error::invalid("unknown sound source"))
}

/// A player's position record from what its world published; `None` before it is in a world.
fn position_of(
    global: &dyn PluginFrame,
    player: Uuid,
    world: hybrid_server_state::WorldId,
    presence: &hybrid_game::presence::Presence,
) -> Option<PlayerPosition> {
    let p = presence.latest()?;
    let v = |v: Vec3| AbiVec3 {
        x: v.x,
        y: v.y,
        z: v.z,
    };
    Some(PlayerPosition {
        size: hybrid_abi::size_of::<PlayerPosition>(),
        player: AbiUuid::from_u128(player.0),
        world: super::owners::handle_of(global, u32::from(world.0))?,
        pos: v(p.pos),
        eye: v(p.eye),
        yaw: p.rot.0,
        pitch: p.rot.1,
        flags: if p.alive { position_flag::ALIVE } else { 0 }
            | if p.spectator {
                position_flag::SPECTATOR
            } else {
                0
            },
    })
}

impl PlayersGlobal for Services {
    fn position(&self, _caller: &Caller<'_>, player: AbiUuid) -> Result<PlayerPosition> {
        let global = self
            .running()
            .ok_or_else(|| Error::not_found("the player is not online in a world"))?;
        let uuid = Uuid(player.to_u128());
        global
            .parts()
            .roster
            .players
            .presence(uuid)
            .and_then(|(world, presence)| position_of(&*global, uuid, world, &presence))
            .ok_or_else(|| Error::not_found("the player is not online in a world"))
    }

    fn positions(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&PlayerPosition)) -> Result<()> {
        let Some(global) = self.running() else {
            return Ok(());
        };
        for (uuid, world, presence) in global.parts().roster.players.presences() {
            if let Some(p) = position_of(&*global, uuid, world, &presence) {
                out(&p);
            }
        }
        Ok(())
    }

    fn item_use_hand(&self, _caller: &Caller<'_>, player: AbiUuid) -> Result<i32> {
        use hybrid_abi::hand;
        use hybrid_protocol::packets::play::serverbound::Hand;
        self.with_entry(player, |p| match p.presence.item_use_hand() {
            Some(Hand::MainHand) => hand::MAIN.cast_signed(),
            Some(Hand::OffHand) => hand::OFF.cast_signed(),
            None => -1,
        })
    }

    fn hidden_by_default(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&AbiUuid)) -> Result<()> {
        let Some(global) = self.running() else {
            return Ok(());
        };
        for uuid in global.parts().roster.players.hidden_by_default() {
            out(&AbiUuid::from_u128(uuid.0));
        }
        Ok(())
    }

    fn online(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&AbiUuid)) -> Result<()> {
        let Some(global) = self.running() else {
            return Ok(());
        };
        for uuid in global.parts().roster.players.uuids() {
            out(&AbiUuid::from_u128(uuid.0));
        }
        Ok(())
    }

    fn find(&self, _caller: &Caller<'_>, name: &str) -> Result<AbiUuid> {
        self.running()
            .ok_or_else(|| Error::not_found("no online player has that name"))?
            .parts()
            .roster
            .players
            .snapshot()
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
            .map(|p| AbiUuid::from_u128(p.uuid.0))
            .ok_or_else(|| Error::not_found("no online player has that name"))
    }

    fn name(&self, _caller: &Caller<'_>, player: AbiUuid) -> Result<String> {
        self.with_entry(player, |p| p.name.clone())
    }

    fn info(&self, _caller: &Caller<'_>, player: AbiUuid) -> Result<PlayerInfo> {
        let global = self
            .running()
            .ok_or_else(|| Error::not_found("the player is not online"))?;
        let (world, game_mode, latency) =
            self.with_entry(player, |p| (p.world, p.info.game_mode, p.latency_ms()))?;
        Ok(PlayerInfo {
            size: hybrid_abi::size_of::<PlayerInfo>(),
            world: super::owners::handle_of(&*global, u32::from(world.0))
                .unwrap_or(WorldHandle::NONE),
            game_mode: super::plugin_game_mode(game_mode),
            op_level: global
                .parts()
                .roster
                .access
                .op_level(player.to_u128())
                .map_or(0, u32::from),
            ping: i32::try_from(latency).unwrap_or(i32::MAX),
        })
    }

    fn client(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        out: &mut dyn FnMut(&ClientInfo),
    ) -> Result<()> {
        let global = self.live()?;
        let entry = self.entry(player)?;
        let own = hybrid_protocol::PROTOCOL_VERSION;
        let protocol = entry.details.as_ref().map_or(own, |d| d.protocol());
        let mut version = if protocol == own {
            hybrid_protocol::VERSION_ID.to_owned()
        } else {
            hybrid_multiversion::Accepted::all()
                .version(protocol)
                .and_then(|v| v.names.first().map(|n| (*n).to_owned()))
                .unwrap_or_default()
        };
        let brand = entry
            .details
            .as_ref()
            .and_then(|d| d.brand())
            .unwrap_or_default()
            .to_owned();
        let mut info = ClientInfo {
            size: hybrid_abi::size_of::<ClientInfo>(),
            edition: client_edition::JAVA,
            protocol,
            flags: 0,
            input_mode: 0,
            device_os: 0,
            version: Str::new(""),
            brand: Str::new(""),
            address: Str::new(""),
            virtual_host: Str::new(""),
            handshake_host: Str::new(""),
        };
        if protocol != own {
            info.flags |= client_flag::TRANSLATED;
        }
        if entry.details.is_none() || entry.bedrock {
            info.flags |= client_flag::VIRTUAL;
        }
        if entry.bedrock {
            info.edition = client_edition::BEDROCK;
            if let Some(b) = global.bedrock().and_then(|f| f.player(player.to_u128())) {
                info.input_mode = u32::try_from(b.input_mode).unwrap_or(0);
                info.device_os = b.device_os;
                version.clone_from(&b.version);
            }
        }
        info.version = Str::new(&version);
        info.brand = Str::new(&brand);
        let address = match entry.ip.parse::<std::net::IpAddr>() {
            Ok(ip) => std::net::SocketAddr::new(ip, entry.port).to_string(),
            Err(_) => entry.ip.clone(),
        };
        info.address = Str::new(&address);
        let details = entry.details.as_ref();
        info.virtual_host = Str::new(details.and_then(|d| d.virtual_host()).unwrap_or_default());
        info.handshake_host =
            Str::new(details.and_then(|d| d.handshake_host()).unwrap_or_default());
        out(&info);
        Ok(())
    }

    fn send_message(&self, _caller: &Caller<'_>, player: AbiUuid, message: Text<'_>) -> Result<()> {
        self.sink(player)?.send(&SystemChat {
            content: component(message),
            overlay: false,
        });
        Ok(())
    }

    fn send_chat(&self, _caller: &Caller<'_>, player: AbiUuid, chat: &ChatSpec) -> Result<()> {
        if (chat.size as usize) < size_of::<ChatSpec>() {
            return Err(Error::invalid("the chat record is too small"));
        }
        let name = super::field_str(chat, chat.chat_type)?;
        let global = self.live()?;
        let chat_type = if name == hybrid_protocol::chat::RAW_CHAT_TYPE {
            global.parts().roster.chat_types.raw
        } else {
            global
                .parts()
                .systems
                .packs
                .loaded()
                .and_then(|p| {
                    p.registry(names::registry::CHAT_TYPE)
                        .and_then(|r| r.id_of(name))
                })
                .and_then(|i| i32::try_from(i).ok())
        }
        .ok_or_else(|| Error::not_found(format!("no chat type {name}")))?;
        let message = component(super::field_text(chat, chat.message)?);
        let sender = component(super::field_text(chat, chat.sender)?);
        let target = (chat.target.text.len != 0)
            .then(|| super::field_text(chat, chat.target).map(component))
            .transpose()?;
        self.sink(player)?.send(&DisguisedChat {
            message,
            chat_type: hybrid_protocol::chat::ChatTypeBound {
                chat_type,
                name: sender,
                target_name: target,
            },
        });
        Ok(())
    }

    fn delete_chat(&self, _caller: &Caller<'_>, player: AbiUuid, signature: &[u8]) -> Result<()> {
        let bytes: [u8; hybrid_protocol::chat::SIGNATURE_BYTES] = signature
            .try_into()
            .map_err(|_| Error::invalid("a message signature has 256 bytes"))?;
        let signature = hybrid_protocol::chat::PackedSignature::Full(
            hybrid_protocol::chat::MessageSignature(Box::new(bytes)),
        );
        self.sink(player)?.send(&DeleteChat { signature });
        Ok(())
    }

    fn send_action_bar(&self, _caller: &Caller<'_>, player: AbiUuid, text: Text<'_>) -> Result<()> {
        self.sink(player)?.send(&SetActionBarText {
            text: component(text),
        });
        Ok(())
    }

    fn send_title(&self, _caller: &Caller<'_>, player: AbiUuid, title: &TitleSpec) -> Result<()> {
        if (title.size as usize) < size_of::<TitleSpec>() {
            return Err(Error::invalid("the title record is too small"));
        }
        let part = |t: hybrid_abi::Text| -> Result<Option<Text<'_>>> {
            if t.text.len == 0 {
                return Ok(None);
            }
            super::field_text(title, t).map(Some)
        };
        let (main, subtitle) = (part(title.title)?, part(title.subtitle)?);
        let sink = self.sink(player)?;
        sink.send(&SetTitlesAnimation {
            fade_in: title.fade_in_ticks,
            stay: title.stay_ticks,
            fade_out: title.fade_out_ticks,
        });
        if let Some(subtitle) = subtitle {
            sink.send(&SetSubtitleText {
                text: component(subtitle),
            });
        }
        // The title shows the subtitle too: it is sent even when empty.
        sink.send(&SetTitleText {
            text: main.map_or_else(Component::empty, component),
        });
        Ok(())
    }

    fn set_tab_list(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        header: Text<'_>,
        footer: Text<'_>,
    ) -> Result<()> {
        self.sink(player)?.send(&TabList {
            header: component(header),
            footer: component(footer),
        });
        Ok(())
    }

    fn play_sound(&self, _caller: &Caller<'_>, player: AbiUuid, sound: &SoundSpec) -> Result<()> {
        let packet = sound_packet(sound)?;
        self.sink(player)?.send(&packet);
        Ok(())
    }

    fn stop_sound(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        sound: &str,
        source_id: u32,
    ) -> Result<()> {
        let sound = if sound.is_empty() {
            None
        } else {
            Some(
                Identifier::new(sound)
                    .map_err(|_| Error::invalid("the sound is no resource location"))?,
            )
        };
        let category = match source_id {
            sound_source::ANY => None,
            s => Some(hybrid_command_exec::sound_source(source(s)?)),
        };
        self.sink(player)?.send(&StopSound {
            source: category,
            sound,
        });
        Ok(())
    }

    fn spawn_particle(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        particles: &ParticleSpec,
    ) -> Result<()> {
        let packet = particle_packet(particles)?;
        self.sink(player)?.send(&packet);
        Ok(())
    }

    fn kick(&self, _caller: &Caller<'_>, player: AbiUuid, reason: Text<'_>) -> Result<()> {
        let global = self.live()?;
        let entry = self.entry(player)?;
        let world = u32::from(entry.world.0);
        if let Some(reason) = super::player_kick(
            &global.plugin().plugins,
            world,
            player.to_u128(),
            component(reason),
        ) {
            entry.sink.kick(reason);
        }
        Ok(())
    }

    fn transfer(&self, _caller: &Caller<'_>, player: AbiUuid, host: &str, port: u32) -> Result<()> {
        let port = u16::try_from(port).map_err(|_| Error::invalid("the port is out of range"))?;
        if host.is_empty() || host.len() > 255 {
            return Err(Error::invalid("the host name is empty or too long"));
        }
        self.sink(player)?.send(&Transfer {
            host: host.to_owned(),
            port: i32::from(port),
            properties: Vec::new(),
        });
        Ok(())
    }

    fn move_to(&self, _caller: &Caller<'_>, player: AbiUuid, to: &Location) -> Result<()> {
        let pos = Vec3::new(to.pos.x, to.pos.y, to.pos.z);
        let finite = [pos.x, pos.y, pos.z]
            .iter()
            .all(|v| v.is_finite() && v.abs() < 3.0e7);
        if !finite || !to.yaw.is_finite() || !to.pitch.is_finite() {
            return Err(Error::invalid("the location is not finite"));
        }
        let global = self.live()?;
        let from = self.with_entry(player, |p| p.world)?;
        let dest = hybrid_command_exec::exec::plugin_world(&global.parts(), to.world.index)
            .ok_or_else(|| Error::invalid("unknown world"))?;
        if !hybrid_command_exec::exec::in_spawnable_bounds(pos) {
            return Err(Error::invalid("the position is outside the world"));
        }
        let player = player.to_u128();
        let cause = hybrid_abi::events::teleport_cause::PLUGIN;
        let (g, rotation) = (Arc::clone(&global), (to.yaw, to.pitch));
        let generation = to.world.generation;
        if g.parts().world.dimensions.generation(dest) != Some(generation) {
            return Err(Error::invalid("stale destination"));
        }
        self.live()?.run_in_world(from, move |w| {
            if g.parts().world.dimensions.generation(dest) != Some(generation) {
                return;
            }
            let frame = w.plugin_frame();
            if dest != w.id() {
                w.teleport_to_world(player, dest, pos, Some(rotation), Some(cause));
                return;
            }
            let entities = w.entities();
            let target = hybrid_command_exec::find_uuid(entities, player)
                .and_then(|id| hybrid_command_exec::local_target(entities, dest, id));
            if let Some(target) = target {
                let _ = hybrid_command_exec::exec::teleport_local(
                    w.level_mut(),
                    &g.parts(),
                    &*frame,
                    &target,
                    pos,
                    0,
                    rotation.0,
                    rotation.1,
                    cause,
                );
            }
        });
        Ok(())
    }

    fn saved_data(&self, _caller: &Caller<'_>, player: AbiUuid) -> Result<Vec<u8>> {
        let player = player.to_u128();
        let root = self
            .player_store
            .load_nbt(player)
            .map_err(|e| {
                log::warn!("Cannot read the data of player {player:032x}: {e}");
                Error::new(status::ERROR, "cannot read the player's data")
            })?
            .ok_or_else(|| Error::not_found("the player has no saved data"))?;
        let mut out = Vec::new();
        hybrid_nbt::write::write_named("", &root, &mut out)
            .map_err(|_| Error::code(status::ERROR))?;
        Ok(out)
    }

    fn known(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&KnownPlayer)) -> Result<()> {
        let global = self.live()?;
        let players = self.player_store.known().map_err(|e| {
            log::warn!("Cannot list the players' data: {e}");
            Error::new(status::ERROR, "cannot list the players' data")
        })?;
        let roster = &global.parts().roster;
        let users = roster.access.known_users();
        let now = super::profiles::now_millis();
        for uuid in players {
            let (name, seen) = users.get(&uuid).map_or(("", 0), |(n, s)| (n.as_str(), *s));
            let online = roster.players.contains(Uuid(uuid));
            out(&KnownPlayer {
                size: hybrid_abi::size_of::<KnownPlayer>(),
                player: AbiUuid::from_u128(uuid),
                name: Str::new(name),
                last_seen: if online { now } else { seen },
            });
        }
        Ok(())
    }

    fn find_known(
        &self,
        _caller: &Caller<'_>,
        name: &str,
        out: &mut dyn FnMut(&KnownPlayer),
    ) -> Result<()> {
        super::profiles::find_known(self, name, out)
    }

    fn lookup_profile(
        &self,
        caller: &Caller<'_>,
        name: &str,
        id: AbiUuid,
        flags: u32,
    ) -> Result<String> {
        super::profiles::lookup_profile(self, caller.may_wait(), name, id, flags)
    }

    fn play_times(&self, _caller: &Caller<'_>, player: AbiUuid) -> Result<PlayTimes> {
        let player = player.to_u128();
        let times = self
            .player_store
            .play_times(player)
            .map_err(|e| {
                log::warn!("Cannot read the data of player {player:032x}: {e}");
                Error::new(status::ERROR, "cannot read the player's data")
            })?
            .ok_or_else(|| Error::not_found("the player never played"))?;
        Ok(PlayTimes {
            size: hybrid_abi::size_of::<PlayTimes>(),
            played_before: times.played_before.into(),
            first_played: times.first_played,
            last_played: times.last_played,
            last_login: times.last_login,
            last_seen: times.last_seen,
        })
    }

    fn save_data(&self, _caller: &Caller<'_>, player: AbiUuid, mut nbt: &[u8]) -> Result<()> {
        let root = hybrid_nbt::read::read_named(&mut nbt, &mut hybrid_nbt::read::Budget::file())
            .map_err(|_| Error::invalid("the data is no NBT compound"))?;
        let global = self.live()?;
        let player = Uuid(player.to_u128());
        if self.player_store.merge_offline(player.0, root, || {
            global.parts().roster.players.contains(player)
        }) {
            Ok(())
        } else {
            Err(Error::new(status::WRONG_PHASE, "the player is online"))
        }
    }

    fn send_block_changes(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        changes: &[BlockChange],
    ) -> Result<()> {
        super::player_views::send_block_changes(self, player.to_u128(), changes)
    }

    fn send_sign(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        pos: AbiPos,
        sign: &SignSpec,
    ) -> Result<()> {
        super::player_views::send_sign(self, player.to_u128(), pos, sign)
    }

    fn send_equipment(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        entity: i32,
        items: &[EquipmentItem],
    ) -> Result<()> {
        super::player_views::send_equipment(self, player.to_u128(), entity, items)
    }

    fn push_resource_pack(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        pack: &ResourcePackSpec,
    ) -> Result<()> {
        super::player_views::push_resource_pack(self, player.to_u128(), pack)
    }

    fn pop_resource_pack(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        id: AbiUuid,
        all: bool,
    ) -> Result<()> {
        super::player_views::pop_resource_pack(self, player.to_u128(), id.to_u128(), all)
    }

    fn set_list_name(&self, _caller: &Caller<'_>, player: AbiUuid, name: Text<'_>) -> Result<()> {
        super::player_views::set_list_entry(self, player.to_u128(), Some(name), None)
    }

    fn set_list_order(&self, _caller: &Caller<'_>, player: AbiUuid, order: i32) -> Result<()> {
        super::player_views::set_list_entry(self, player.to_u128(), None, Some(order))
    }

    fn set_display_name(
        &self,
        _caller: &Caller<'_>,
        player: AbiUuid,
        name: Text<'_>,
    ) -> Result<()> {
        super::player_views::set_chat_name(self, player.to_u128(), name)
    }

    fn display_name(&self, _caller: &Caller<'_>, player: AbiUuid) -> Result<String> {
        self.shown_name(player, |p| p.chat_name.clone())
    }

    fn list_name(&self, _caller: &Caller<'_>, player: AbiUuid) -> Result<String> {
        self.shown_name(player, |p| p.info.display_name.clone())
    }

    fn profile_properties(&self, _caller: &Caller<'_>, player: AbiUuid) -> Result<String> {
        self.with_entry(player, |p| {
            let list: Vec<serde_json::Value> = p
                .info
                .profile
                .properties
                .iter()
                .map(|q| match &q.signature {
                    Some(sig) => {
                        serde_json::json!({"name": q.name, "value": q.value, "signature": sig})
                    }
                    None => serde_json::json!({"name": q.name, "value": q.value}),
                })
                .collect();
            serde_json::Value::Array(list).to_string()
        })
    }
}

/// Movement state from the store or the acting player's synchronous callback.
pub(super) fn state(w: &impl ReadWorld, player: AbiUuid) -> Result<PlayerState> {
    let entities = w.entities()?;
    let id = entities
        .player_by_uuid(player.to_u128())
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    let e = entities
        .store
        .get(id)
        .ok_or_else(|| Error::not_found("no such player"))?;
    let vec = |v: Vec3| AbiVec3 {
        x: v.x,
        y: v.y,
        z: v.z,
    };
    let bounds = e.aabb();
    let now = e.flags();
    let mut flags = 0;
    for (have, bit) in [
        (EntityFlags::ON_GROUND, player_flag::ON_GROUND),
        (EntityFlags::SPRINTING, player_flag::SPRINTING),
        (EntityFlags::CROUCHING, player_flag::SNEAKING),
        (EntityFlags::SWIMMING, player_flag::SWIMMING),
        (EntityFlags::FALL_FLYING, player_flag::FALL_FLYING),
        (EntityFlags::PASSENGER, player_flag::PASSENGER),
    ] {
        if now.contains(have) {
            flags |= bit;
        }
    }
    let rot = e.rot();
    let mut state = PlayerState {
        size: hybrid_abi::size_of::<PlayerState>(),
        flags,
        pos: vec(e.pos()),
        bounds: Aabb {
            min: vec(Vec3::new(bounds.min_x, bounds.min_y, bounds.min_z)),
            max: vec(Vec3::new(bounds.max_x, bounds.max_y, bounds.max_z)),
        },
        velocity: vec(e.velocity()),
        yaw: rot.y_rot,
        pitch: rot.x_rot,
        fall_distance: 0.0,
        attack_strength: 0.0,
        input: 0,
        teleport_id: -1,
    };
    let (survival, connection) = if let Some(p) = entities.player(id) {
        (
            &p.survival,
            hybrid_game::hooks::LentConnection::new(&p.connection, p.survival.flying),
        )
    } else if let Some(lent) = w.lent_attributes(player.to_u128()) {
        (lent.survival, lent.connection)
    } else {
        return Ok(state);
    };
    state.flags |= player_flag::DETAILED;
    if connection.flying {
        state.flags |= player_flag::FLYING;
    }
    if let Some(teleport) = connection.teleport {
        state.flags |= player_flag::AWAITING_TELEPORT;
        state.teleport_id = teleport;
    }
    if connection.loaded {
        state.flags |= player_flag::CLIENT_LOADED;
    }
    state.fall_distance = survival.fall_distance;
    state.attack_strength = hybrid_game::mob::survival_attack_strength(survival, 0.5);
    state.input = input_bits(connection.input);
    Ok(state)
}

/// A player's movement keys as `input_key` bits.
fn input_bits(keys: hybrid_protocol::packets::play::serverbound::Input) -> u32 {
    [
        (keys.forward, input_key::FORWARD),
        (keys.backward, input_key::BACKWARD),
        (keys.left, input_key::LEFT),
        (keys.right, input_key::RIGHT),
        (keys.jump, input_key::JUMP),
        (keys.shift, input_key::SHIFT),
        (keys.sprint, input_key::SPRINT),
    ]
    .into_iter()
    .filter(|&(on, _)| on)
    .fold(0, |bits, (_, bit)| bits | bit)
}

/// A statistic of a player by its criterion name (`minecraft.mined:minecraft.stone`).
fn stat(name: &str) -> Result<hybrid_game::stats::Stat> {
    hybrid_game::stats::Stat::by_criteria_name(name)
        .ok_or_else(|| Error::not_found("unknown statistic"))
}

/// A statistic of a player of this world.
pub(super) fn statistic(w: &impl ReadWorld, player: u128, name: &str) -> Result<i32> {
    let stat = stat(name)?;
    if let Some(stats) = w.lent_attributes(player).and_then(|a| a.stats) {
        return Ok(stats.get(stat));
    }
    let entities = w.entities()?;
    let p = entities
        .player_by_uuid(player)
        .and_then(|id| entities.player(id))
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    Ok(p.stats.get(stat))
}

/// Sets a statistic of a player; its scores follow at the end of the player's tick.
pub(super) fn set_statistic(
    w: &mut PluginWorld<'_>,
    player: u128,
    name: &str,
    value: i32,
) -> Result<()> {
    if value < 0 {
        return Err(Error::invalid("a statistic is never negative"));
    }
    let stat = stat(name)?;
    let id =
        w.0.entities()
            .player_by_uuid(player)
            .ok_or_else(|| Error::not_found("no such player in this world"))?;
    let p =
        w.0.entities_mut()
            .player_mut(id)
            .ok_or_else(|| Error::not_found("no such player"))?;
    p.stats.set_by_plugin(stat, value);
    Ok(())
}

/// `HumanEntity.openMerchant(villager, force)`.
fn open_merchant(w: &mut PluginWorld<'_>, player: u128, merchant: u128, force: bool) -> Result<()> {
    use hybrid_game::mob::{OpenTradeError, open_for_plugin};
    let entities = w.0.entities();
    let player = entities
        .player_by_uuid(player)
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    let merchant = entities
        .store
        .by_uuid(merchant)
        .ok_or_else(|| Error::not_found("no such entity in this world"))?;
    open_for_plugin(w.0.level_mut(), merchant, player, force).map_err(|e| match e {
        OpenTradeError::NotMerchant => Error::invalid("not a villager or wandering trader"),
        OpenTradeError::Trading => Error::code(hybrid_abi::status::DENIED),
    })
}

/// `Player.hideEntity` / `showEntity`: what this player is told about the entity, dropped when
/// its default already says so. Hidden, it leaves the player's client at once, a player also
/// its tab list; shown, it comes back with the next tracker update.
pub(super) fn set_entity_hidden(
    w: &mut PluginWorld<'_>,
    player: u128,
    entity: u128,
    hidden: bool,
) -> Result<()> {
    let entities = w.0.entities_mut();
    let id = entities
        .player_by_uuid(player)
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    if player == entity {
        return Ok(());
    }
    let target = entities.store.by_uuid(entity);
    let here = target
        .and_then(|e| entities.store.get(e))
        .map(|e| e.flags().contains(EntityFlags::HIDDEN_BY_DEFAULT));
    let p = entities
        .player_mut(id)
        .ok_or_else(|| Error::not_found("no such player"))?;
    // `ChunkMap.updatePlayer` for every entity, as after a move to another chunk.
    p.connection.movement.chunk_move = true;
    let presence = Arc::clone(&p.connection.presence);
    let players = &w.1.parts().roster.players;
    // A player in another world has its default in the player list.
    let elsewhere = || {
        players
            .presence(Uuid(entity))
            .map(|(_, p)| p.hidden_by_default())
    };
    let by_default = here.or_else(elsewhere);
    let vote = Some(!hidden).filter(|&visible| !visible || by_default != Some(false));
    let plugin = hybrid_plugin_host::api::calling_plugin_number();
    let mut kept = true;
    let tab = players.change_sight(entity, |_| {
        kept = presence.tell(entity, plugin, vote);
    });
    if !kept {
        return Err(Error::invalid("too many hidden entities"));
    }
    // What enters in this tick pairs before the tracker reads the flag anew.
    if let Some(mut e) = w.0.entities_mut().store.get_mut(id) {
        e.set_flags(EntityFlags::VIEW_FILTERED, presence.has_told());
    }
    // The entity leaves the client before its tab list entry, as on Paper.
    let sees = hybrid_game::presence::may_see(presence.told(entity), by_default == Some(true));
    if let Some(target) = target.filter(|_| hidden && !sees) {
        w.0.stop_showing(id, target);
    }
    tab.send();
    Ok(())
}

/// `/advancement (grant|revoke) <player> only <advancement> [<criterion>]`, with the rewards
/// of what it completes; an empty criterion means all of them.
pub(super) fn set_advancement(
    w: &mut PluginWorld<'_>,
    player: u128,
    advancement: &str,
    criterion: &str,
    grant: bool,
) -> Result<()> {
    let set = w.1.parts().systems.game.advancements();
    let index = set
        .index(&hybrid_data::registry::qualify(advancement))
        .ok_or_else(|| Error::invalid("unknown advancement"))?;
    let criterion = if criterion.is_empty() {
        None
    } else {
        Some(
            set.get(index)
                .and_then(|a| a.criterion(criterion))
                .ok_or_else(|| Error::invalid("unknown criterion"))?,
        )
    };
    let action = if grant { Grant::Grant } else { Grant::Revoke };
    let global = w.1;
    let parts = global.parts();
    let mut env = super::player_props::env(w, &parts);
    let id = env
        .level
        .entities
        .player_by_uuid(player)
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    hybrid_command_exec::perform_advancement(&mut env, id, action, &[index], criterion, true);
    Ok(())
}

/// Whether a player of this world has completed an advancement.
pub(super) fn advancement_done(
    w: &impl ReadWorld,
    player: u128,
    advancement: &str,
) -> Result<bool> {
    let entities = w.entities()?;
    let p = entities
        .player_by_uuid(player)
        .and_then(|id| entities.player(id))
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    let index = p
        .advancements
        .advancements()
        .index(&hybrid_data::registry::qualify(advancement))
        .ok_or_else(|| Error::invalid("unknown advancement"))?;
    Ok(p.advancements.is_done(index))
}

/// The chunks a player of this world has on its client, as `x & 0xffffffff | z << 32` keys.
fn sent_chunks(w: &impl ReadWorld, player: u128, out: &mut dyn FnMut(&i64)) -> Result<()> {
    let entities = w.entities()?;
    let p = entities
        .player_by_uuid(player)
        .and_then(|id| entities.player(id))
        .ok_or_else(|| Error::not_found("no such player in this world"))?;
    p.connection.chunks.for_each_sent(|pos| {
        out(&pos.as_long());
    });
    Ok(())
}

macro_rules! players_read {
    ($ty:ty) => {
        impl PlayersRead for $ty {
            fn spectator_target(&self, player: AbiUuid) -> Result<AbiUuid> {
                let entities = self.entities()?;
                entities
                    .player_by_uuid(player.to_u128())
                    .and_then(|id| entities.player(id))
                    .and_then(|p| p.connection.camera)
                    .and_then(|id| entities.store.get(id))
                    .map(|e| AbiUuid::from_u128(e.uuid()))
                    .ok_or_else(|| Error::not_found("no spectator target"))
            }

            fn state(&self, player: AbiUuid) -> Result<PlayerState> {
                state(self, player)
            }

            fn statistic(&self, player: AbiUuid, name: &str) -> Result<i32> {
                statistic(self, player.to_u128(), name)
            }

            fn advancement_done(&self, player: AbiUuid, advancement: &str) -> Result<bool> {
                advancement_done(self, player.to_u128(), advancement)
            }

            fn cooldown(&self, player: AbiUuid, group: &str) -> Result<i32> {
                super::player_views::cooldown(self, player.to_u128(), group)
            }

            fn sent_chunks(&self, player: AbiUuid, out: &mut dyn FnMut(&i64)) -> Result<()> {
                sent_chunks(self, player.to_u128(), out)
            }
        }
    };
}

players_read!(PluginWorld<'_>);
players_read!(LevelView<'_>);

impl PlayersWrite for PluginWorld<'_> {
    fn set_statistic(&mut self, player: AbiUuid, name: &str, value: i32) -> Result<()> {
        set_statistic(self, player.to_u128(), name, value)
    }

    fn set_advancement(
        &mut self,
        player: AbiUuid,
        advancement: &str,
        criterion: &str,
        granted: bool,
    ) -> Result<()> {
        set_advancement(self, player.to_u128(), advancement, criterion, granted)
    }

    fn set_profile(&mut self, player: AbiUuid, name: &str, properties: &str) -> Result<()> {
        super::player_profile::set_profile(self, player.to_u128(), name, properties)
    }

    fn resend_inventory(&mut self, player: AbiUuid) -> Result<()> {
        use hybrid_game::menu;
        let level = self.0.level_mut();
        let id = level
            .entities
            .player_by_uuid(player.to_u128())
            .ok_or_else(|| Error::not_found("no such player in this world"))?;
        menu::with_open_menu(level, id, |slots, sink| menu::send_all(slots, sink))
            .ok_or_else(Error::wrong_owner)
    }

    fn request_respawn(&mut self, player: AbiUuid) -> Result<()> {
        if self.0.request_respawn(player.to_u128()) {
            Ok(())
        } else {
            Err(Error::not_found("no such player in this world"))
        }
    }

    fn refresh(&mut self, player: AbiUuid, respawn: bool) -> Result<()> {
        if self.0.refresh_player(player.to_u128(), respawn) {
            Ok(())
        } else {
            Err(Error::not_found("no such player in this world"))
        }
    }

    fn set_entity_hidden(&mut self, player: AbiUuid, entity: AbiUuid, hidden: bool) -> Result<()> {
        set_entity_hidden(self, player.to_u128(), entity.to_u128(), hidden)
    }

    fn load_data(&mut self, player: AbiUuid) -> Result<()> {
        let player = player.to_u128();
        match self.0.reload_player(player) {
            Ok(true) => Ok(()),
            Ok(false) => Err(Error::not_found("no such player in this world")),
            Err(e) => {
                log::warn!("Cannot read the data of player {player:032x}: {e}");
                Err(Error::new(status::ERROR, "cannot read the player's data"))
            }
        }
    }

    fn save_live(&mut self, player: AbiUuid) -> Result<()> {
        match self.0.save_player_data(player.to_u128()) {
            Ok(true) => Ok(()),
            Ok(false) => Err(Error::not_found("no such player in this world")),
            Err(e) => {
                if e.kind() == std::io::ErrorKind::WouldBlock {
                    return Err(Error::new(status::DENIED, "retry after a joint world save"));
                }
                log::warn!("Cannot save player data: {e}");
                Err(Error::new(status::ERROR, "cannot save player data"))
            }
        }
    }

    fn open_merchant(&mut self, player: AbiUuid, merchant: AbiUuid, force: bool) -> Result<()> {
        open_merchant(self, player.to_u128(), merchant.to_u128(), force)
    }

    fn show_dialog(&mut self, player: AbiUuid, dialog: &str) -> Result<()> {
        super::dialogs::show(self, player.to_u128(), dialog)
    }

    fn clear_dialog(&mut self, player: AbiUuid) -> Result<()> {
        super::dialogs::clear(self, player.to_u128())
    }

    fn chat(&mut self, player: AbiUuid, text: &str) -> Result<()> {
        if text.chars().count() > 256
            || hybrid_game::player::is_chat_message_illegal(text)
            || text.starts_with('/')
        {
            return Err(Error::invalid(
                "not a chat message (too long, illegal characters or a command)",
            ));
        }
        let uuid = player.to_u128();
        let entities = self.0.entities();
        let name = entities
            .player_by_uuid(uuid)
            .and_then(|id| entities.player(id))
            .map(|p| p.profile.name.clone())
            .ok_or_else(|| Error::not_found("no such player in this world"))?;
        let global = self.1;
        global.plugin_chat(self, &name, uuid, text);
        Ok(())
    }

    fn set_cooldown(&mut self, player: AbiUuid, group: &str, ticks: i32) -> Result<()> {
        super::player_views::set_cooldown(self, player.to_u128(), group, ticks)
    }

    fn open_book(&mut self, player: AbiUuid, book: Handle) -> Result<()> {
        super::player_views::open_book(self, player.to_u128(), book)
    }

    fn open_sign(&mut self, player: AbiUuid, pos: AbiPos, front: bool) -> Result<()> {
        super::player_views::open_sign(self, player.to_u128(), pos, front)
    }
}

impl PlayersWrite for LevelView<'_> {
    fn set_statistic(&mut self, player: AbiUuid, name: &str, value: i32) -> Result<()> {
        let stats = self
            .lent_attributes(player.to_u128())
            .and_then(|a| a.stats)
            .ok_or_else(Error::wrong_owner)?;
        if value < 0 {
            return Err(Error::invalid("a statistic is never negative"));
        }
        stats.set(stat(name)?, value);
        Ok(())
    }
}
