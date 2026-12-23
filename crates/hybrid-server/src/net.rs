//! The network as the server sees it: data packs for the configuration phase, the built-in
//! network pipeline, and joined connections entering the game.

use hybrid_data::names;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hybrid_base::Vec3;
use hybrid_config::{AutoOr, Config};
use hybrid_datapack::LoadedPacks;
use hybrid_game::player::{ClientInformation, GameProfile, LevelInfo, PacketSink, ProfileProperty};
use hybrid_net::{ConfigurationData, Joined, NetConfig, Network, StatusInfo};
use hybrid_protocol::chat::RAW_CHAT_TYPE;
use hybrid_protocol::text::Component;
use hybrid_protocol::types::Identifier;
use hybrid_storage::player_data::PlayerDataStore;

use crate::players::{Arrival, NetSink, WorldPlayers};
use crate::server::StartError;

/// Where the Vanilla data pack comes from.
#[derive(Clone, Debug, Default)]
pub enum VanillaPack {
    /// Downloaded once from Mojang into `<server dir>/cache` (default).
    #[default]
    Download,
    /// Extracted from this local copy of the pinned server jar.
    Jar(PathBuf),
    /// No data packs: empty registries. Only for tests whose clients do not need them.
    None,
}

impl VanillaPack {
    /// Where plugins get Mojang's server jar from ([`crate::plugins::load`]).
    pub(crate) fn server_jar(&self) -> hybrid_plugin_bridge::VanillaJar<'_> {
        match self {
            VanillaPack::Download => hybrid_plugin_bridge::VanillaJar::Download,
            VanillaPack::Jar(jar) => hybrid_plugin_bridge::VanillaJar::Local(jar),
            VanillaPack::None => hybrid_plugin_bridge::VanillaJar::None,
        }
    }
}

/// Data packs and what the worlds derive from them.
pub(crate) struct Prepared {
    pub(crate) configuration: ConfigurationData,
    pub(crate) worlds: Vec<WorldPlayers>,
    pub(crate) chat_types: crate::global::ChatTypes,
    pub(crate) registries: std::collections::BTreeMap<String, Vec<String>>,
    /// The loaded data packs; `None` with [`VanillaPack::None`].
    pub(crate) packs: Option<LoadedPacks>,
    /// The pack repository and the packs selected at start.
    pub(crate) selected: crate::packs::Selected,
    /// Seed and generators of the world.
    pub(crate) world_gen: crate::world_setup::WorldGen,
    /// Vanilla's English translations (empty without the Vanilla pack).
    pub(crate) language: hybrid_protocol::text::Language,
    /// `level.dat` has a spawn; else the server searches one (`setInitialSpawn`).
    pub(crate) spawn_known: bool,
}

/// What the players of the world `(dimension, dimension type)` are told of it: `levels` all
/// dimension keys, `spawn` its spawn.
pub(crate) fn level_info(
    config: &Config,
    packs: Option<&LoadedPacks>,
    levels: Vec<Identifier>,
    (dimension, kind): (&str, &str),
    (is_flat, sea_level): (bool, i32),
    spawn: (Vec3, f32),
) -> LevelInfo {
    let properties = &config.properties;
    let rules = config.world_rules(dimension);
    let view_distance = rules
        .distances
        .view_distance
        .or(u8::try_from(properties.view_distance.clamp(2, 32)).unwrap_or(10));
    let simulation_distance = rules
        .distances
        .simulation_distance
        .or(u8::try_from(properties.simulation_distance.clamp(2, 32)).unwrap_or(10));
    LevelInfo {
        levels,
        dimension: Identifier::new(dimension).unwrap_or_else(|_| Identifier::vanilla("overworld")),
        dimension_type: i32::try_from(registry_index(packs, names::registry::DIMENSION_TYPE, kind))
            .unwrap_or(0),
        is_flat,
        sea_level,
        spawn,
        max_players: properties.max_players,
        view_distance: i32::from(view_distance),
        simulation_distance: i32::from(simulation_distance),
        hardcore: properties.hardcore,
        online_mode: properties.online_mode,
    }
}

/// Where new players spawn: `spawn` of `level.dat`, else on top of the flat layers, or above
/// the noise terrain until the server searched the new world's spawn
/// (`crate::world::initial_spawn`). The flag says whether `level.dat` had one.
fn world_spawn(level_dir: &Path, is_flat: bool) -> ((Vec3, f32), bool) {
    let spawn = hybrid_storage::level_dat::LevelData::read(level_dir)
        .ok()
        .flatten()
        .and_then(|level| level.spawn);
    let pos = spawn.as_ref().map(|s| s.pos.to_vec());
    let yaw = spawn.as_ref().map_or(0.0, |s| s.yaw);
    let known = spawn.is_some();
    let spawn = match pos.as_deref() {
        Some(&[x, y, z]) => (
            Vec3::new(f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5),
            yaw,
        ),
        // The classic flat layers end 4 blocks above the overworld's bottom (-64).
        _ if is_flat => (Vec3::new(0.5, -60.0, 0.5), 0.0),
        // The top of the overworld; the player falls onto the terrain.
        _ => (Vec3::new(0.5, 320.0, 0.5), 0.0),
    };
    (spawn, known)
}

fn registry_index(packs: Option<&LoadedPacks>, registry: &str, entry: &str) -> usize {
    packs
        .and_then(|p| p.registry(registry))
        .and_then(|r| r.id_of(entry))
        .unwrap_or(0)
}

/// The Vanilla data pack's root in the cache `cache` (downloaded once), if one is used.
fn vanilla_root(pack: &VanillaPack, cache: &Path) -> Result<Option<PathBuf>, StartError> {
    Ok(match pack {
        VanillaPack::None => None,
        VanillaPack::Download | VanillaPack::Jar(_) => {
            let jar = match pack {
                VanillaPack::Jar(jar) => Some(jar.as_path()),
                _ => None,
            };
            let root = hybrid_datapack::vanilla::ensure_vanilla_pack(cache, jar)
                .map_err(|e| StartError::Io(format!("Vanilla data pack: {e}")))?;
            Some(root)
        }
    })
}

/// The Vanilla data pack's root, prepared on a thread of its own while the plugins load (on the
/// first start it is downloaded and unpacked).
pub(crate) enum VanillaRoot {
    Running(std::thread::JoinHandle<Result<Option<PathBuf>, StartError>>),
    Ready(Result<Option<PathBuf>, StartError>),
}

impl VanillaRoot {
    /// Starts preparing the Vanilla data pack of the server folder `dir`.
    pub(crate) fn start(pack: &VanillaPack, dir: &Path) -> VanillaRoot {
        let (owned, cache) = (pack.clone(), crate::vanilla_cache(dir));
        let job = hybrid_platform::thread::named("Vanilla data".into())
            .spawn(move || vanilla_root(&owned, &cache));
        match job {
            Ok(job) => VanillaRoot::Running(job),
            Err(_) => VanillaRoot::Ready(vanilla_root(pack, &crate::vanilla_cache(dir))),
        }
    }

    fn wait(self) -> Result<Option<PathBuf>, StartError> {
        match self {
            VanillaRoot::Running(job) => job.join().unwrap_or_else(|_| {
                Err(StartError::Io(
                    "Vanilla data pack: the preparing thread panicked".into(),
                ))
            }),
            VanillaRoot::Ready(root) => root,
        }
    }
}

/// The data packs enabled in the world `level_dir` (with `initial` for a new world), loaded,
/// for the offline commands; `None` without the Vanilla data pack.
pub(crate) fn load_world_packs(
    pack: &VanillaPack,
    dir: &Path,
    level_dir: &Path,
    initial: (&str, &str),
) -> Result<Option<LoadedPacks>, StartError> {
    let cache = dir.join("cache");
    let Some(root) = vanilla_root(pack, &cache)? else {
        return Ok(None);
    };
    let selected = crate::packs::select(Some(root), level_dir, &cache, initial, Vec::new(), false);
    let packs = hybrid_datapack::load_opened(&selected.opened)
        .map_err(|e| StartError::Io(format!("data packs: {e}")))?;
    Ok(Some(packs))
}

/// The selected packs loaded, with the plugins' changes of registry entries once the packs are
/// merged (`modify_registry`).
fn load_packs(
    opened: &[hybrid_datapack::OpenedPack],
    plugins: &hybrid_plugin_host::PluginHost,
) -> Result<LoadedPacks, StartError> {
    let changes = crate::plugins::registry_changes(plugins);
    let modifier = changes
        .as_ref()
        .map(|c| c as &dyn hybrid_datapack::RegistryModifier);
    let packs = hybrid_datapack::load_opened_with(opened, modifier)
        .map_err(|e| StartError::Io(format!("data packs: {e}")))?;
    for warning in &packs.warnings {
        log::warn!("{warning}");
    }
    Ok(packs)
}

/// Selects and loads the data packs (only the Vanilla pack in safe mode) and prepares each
/// world's players' side.
pub(crate) fn prepare(
    config: &Config,
    dir: &Path,
    level_dir: &Path,
    (pack, vanilla, plugins, safe_mode): (
        &VanillaPack,
        VanillaRoot,
        &hybrid_plugin_host::PluginHost,
        bool,
    ),
    player_store: &PlayerDataStore,
    phases: &mut crate::startup::StartupPhases,
) -> Result<Prepared, StartError> {
    let cache = dir.join("cache");
    let vanilla = vanilla.wait()?;
    phases.lap("vanilla pack");
    let language = vanilla
        .as_deref()
        .map(|root| load_language(root, pack))
        .unwrap_or_default();
    phases.lap("language");
    let loads_registries = vanilla.is_some();
    let properties = &config.properties;
    let selected = crate::packs::select(
        vanilla,
        level_dir,
        &cache,
        (
            &properties.initial_enabled_packs,
            &properties.initial_disabled_packs,
        ),
        plugins.data_packs(),
        safe_mode,
    );
    phases.lap("select packs");
    let packs = if loads_registries {
        Some(load_packs(&selected.opened, plugins)?)
    } else {
        None
    };
    phases.lap("load packs");
    let features: Vec<&str> = selected.packs.features.iter().map(String::as_str).collect();
    // Paper's raw chat type, for chat lines plugins format; Vanilla has none.
    let raw_chat_type = serde_json::json!({
        "chat": {"translation_key": "%s", "parameters": ["content"]},
        "narration": {"translation_key": "%s", "parameters": ["content"]},
    });
    let with_raw = config.profile != hybrid_config::Profile::Vanilla;
    let extra: &[(&str, &str, &serde_json::Value)] = if with_raw {
        &[(names::registry::CHAT_TYPE, RAW_CHAT_TYPE, &raw_chat_type)]
    } else {
        &[]
    };
    let configuration = match &packs {
        Some(packs) => ConfigurationData::from_packs_with(packs, &features, extra),
        None => ConfigurationData::new(
            Vec::new(),
            Vec::new(),
            &[],
            &[],
            &hybrid_protocol::packets::configuration::clientbound::UpdateTags {
                registries: Vec::new(),
            },
        ),
    };
    phases.lap("configuration data");
    crate::world_setup::install_facts(packs.as_ref())?;
    phases.lap("facts");
    let world_gen = crate::world_setup::WorldGen::load_or_create(
        level_dir,
        &config.properties,
        packs.as_ref(),
    )?;
    let is_flat = world_gen.is_flat();
    let (spawn, spawn_known) = world_spawn(level_dir, is_flat);
    phases.lap("world gen settings");

    let dimensions = world_gen.dimensions(packs.as_ref());
    let levels: Vec<Identifier> = dimensions
        .names()
        .map(|d| Identifier::new(d).unwrap_or_else(|_| Identifier::vanilla("overworld")))
        .chain(
            config
                .extra_worlds
                .iter()
                .filter_map(|w| crate::worlds::dimension_key(&w.name).ok())
                .filter_map(|k| Identifier::new(&k).ok()),
        )
        .collect();
    let worlds = dimensions
        .iter()
        .map(|(_, dimension, kind)| {
            let level = level_info(
                config,
                packs.as_ref(),
                levels.clone(),
                (dimension, kind),
                (is_flat, world_gen.sea_level_of(packs.as_ref(), dimension)),
                spawn,
            );
            WorldPlayers::new(level, player_store.clone())
        })
        .collect();
    let chat_type = |name: &str| {
        i32::try_from(registry_index(
            packs.as_ref(),
            names::registry::CHAT_TYPE,
            name,
        ))
        .unwrap_or(0)
    };
    let chat_types = crate::global::ChatTypes {
        chat: chat_type(names::chat_type::CHAT),
        say_command: chat_type(names::chat_type::SAY_COMMAND),
        msg_incoming: chat_type(names::chat_type::MSG_COMMAND_INCOMING),
        msg_outgoing: chat_type(names::chat_type::MSG_COMMAND_OUTGOING),
        emote_command: chat_type(names::chat_type::EMOTE_COMMAND),
        team_msg_incoming: chat_type(names::chat_type::TEAM_MSG_COMMAND_INCOMING),
        team_msg_outgoing: chat_type(names::chat_type::TEAM_MSG_COMMAND_OUTGOING),
        // Appended after the packs' chat types (`from_packs_with`) unless a pack has it.
        raw: packs
            .as_ref()
            .and_then(|p| p.registry(names::registry::CHAT_TYPE))
            .filter(|_| with_raw)
            .map(|r| r.id_of(RAW_CHAT_TYPE).unwrap_or(r.entries().len()))
            .and_then(|i| i32::try_from(i).ok()),
    };
    let registries = [
        names::registry::TIMELINE,
        names::registry::WORLD_CLOCK,
        names::registry::ENCHANTMENT,
        names::registry::DIALOG,
        names::registry::WORLDGEN_BIOME,
        // Checked by command arguments (`ResourceArgument`, `/locate structure`).
        names::registry::DAMAGE_TYPE,
        names::registry::WORLDGEN_STRUCTURE,
    ]
    .into_iter()
    .map(|name| {
        let entries = packs
            .as_ref()
            .and_then(|p| p.registry(name))
            .map(|r| r.entries().iter().map(|e| e.id.clone()).collect())
            .unwrap_or_default();
        (name.to_owned(), entries)
    })
    .collect();
    phases.lap("level info");
    Ok(Prepared {
        configuration,
        worlds,
        chat_types,
        registries,
        packs,
        selected,
        world_gen,
        language,
        spawn_known,
    })
}

/// Vanilla's `en_us.json` with its `deprecated.json` applied (`Language.loadDefault`), for texts
/// of the console and RCON. Without it, translation keys are shown.
fn load_language(root: &Path, pack: &VanillaPack) -> hybrid_protocol::text::Language {
    let jar = match pack {
        VanillaPack::Jar(jar) => Some(jar.as_path()),
        VanillaPack::Download | VanillaPack::None => None,
    };
    let read = |path: &Path| hybrid_platform::fs::read_to_string(path).map_err(|e| e.to_string());
    let text = hybrid_datapack::vanilla::ensure_language(root, jar)
        .map_err(|e| e.to_string())
        .and_then(|(en_us, deprecated)| {
            let deprecated = read(&deprecated).unwrap_or_else(|e| {
                log::warn!("Vanilla's deprecated translation keys unavailable: {e}");
                "{}".to_owned()
            });
            Ok((read(&en_us)?, deprecated))
        })
        .and_then(|(en_us, deprecated)| {
            hybrid_protocol::text::Language::from_json_with_deprecated(&en_us, &deprecated)
                .map_err(|e| e.to_string())
        });
    match text {
        Ok(language) => language,
        Err(e) => {
            log::warn!("English translations unavailable, showing translation keys: {e}");
            hybrid_protocol::text::Language::default()
        }
    }
}

/// The running network.
pub(crate) struct NetState {
    /// The players of a restart with `restart.keep-players` while the server starts; declared
    /// before `network` so it is dropped first (a failed start tells them why).
    adoption: Option<hybrid_net::Adoption>,
    pub(crate) network: Network,
    arrivals: hybrid_net::Arrivals,
    status: StatusInfo,
    online: usize,
    /// Player names for Query.
    pub(crate) query: Arc<hybrid_net::query::QueryPlayers>,
    /// State of the random picks of the player sample.
    random: u64,
    /// The Bedrock frontend (`bedrock.enabled`).
    pub(crate) bedrock: Option<(hybrid_bedrock::Frontend, Arc<hybrid_bedrock::Status>)>,
    /// The tunnel to the relay (`tunnel.enabled`, #673).
    pub(crate) tunnel: Option<hybrid_net::tunnel::Tunnel>,
    /// The check for new releases (`updates`); only the server binary turns it on
    /// ([`crate::Server::check_updates`]).
    pub(crate) updates: Option<crate::updates::Updates>,
    /// The embedder's status events, for the tunnel's states.
    pub(crate) events: crate::events::Events,
    /// The server owner's stand-in blocks for older clients (`multiversion-blocks.toml`).
    pub(crate) stand_ins: hybrid_multiversion::StandIns,
    /// The resource packs of single client versions (`multiversion-resource-packs.toml`).
    pub(crate) resource_packs: hybrid_net::ResourcePacks,
}

impl NetState {
    /// Starts the network pipeline with the settings of `server.properties`.
    /// Without `listen` it binds to a free port of the loopback interface only.
    #[allow(clippy::too_many_arguments, reason = "wires up separate parts")]
    pub(crate) fn start(
        config: &Config,
        dir: &Path,
        configuration: ConfigurationData,
        (listen, inherited): (bool, Option<hybrid_net::Inherited>),
        enforces_secure_chat: bool,
        language: Arc<hybrid_protocol::text::Language>,
        (tap, http_plugins): (
            Arc<hybrid_protocol::tap::PacketTap>,
            Arc<hybrid_net::http::HttpPlugins>,
        ),
        (io_threads, auto_level): (usize, i32),
        (on_idle, hooks): (Option<hybrid_net::IdleHook>, hybrid_net::Hooks),
        tick_gate: Option<Arc<hybrid_net::TickGate>>,
        handed: Option<hybrid_net::handover::Package>,
    ) -> Result<NetState, StartError> {
        let p = &config.properties;
        let ip: std::net::IpAddr = if p.server_ip.is_empty() {
            std::net::Ipv4Addr::UNSPECIFIED.into()
        } else {
            p.server_ip
                .parse()
                .map_err(|_| StartError::Io(format!("invalid server-ip {:?}", p.server_ip)))?
        };
        let bind = if listen {
            (ip, p.server_port).into()
        } else {
            std::net::SocketAddr::from(([127, 0, 0, 1], 0))
        };
        let security = &config.server.security;
        let stand_ins = hybrid_multiversion::StandIns::default();
        load_stand_ins(dir, &stand_ins);
        let resource_packs = hybrid_net::ResourcePacks::default();
        crate::admin::load_resource_packs(dir, p, &resource_packs);
        // `network.compression-level`: `auto` (from `auto_level`) needs a second network
        // thread, so a slower level holds up no other connection.
        let (compression_level, auto_compression) = match config.server.network.compression_level {
            AutoOr::Auto => (auto_level, io_threads > 1),
            AutoOr::Value(level) => (i32::from(level), false),
        };
        // Bedrock on the Java port: TCP belongs to the Java listener, which hands the Bedrock
        // clients' NetherNet signaling (HTTP) over to the Bedrock frontend.
        let b = &config.server.bedrock;
        let (http, signaling) = if b.enabled && listen && b.port == p.server_port {
            let (tx, rx) = tokio::sync::mpsc::channel(256);
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };
        let net = NetConfig {
            http,
            bind,
            io_threads,
            compression_level,
            auto_compression,
            online_mode: p.online_mode,
            prevent_proxy_connections: p.prevent_proxy_connections,
            compression_threshold: p.network_compression_threshold,
            accepts_transfers: p.accepts_transfers,
            // Room for every allowed player plus logins in progress.
            max_connections: usize::try_from(p.max_players)
                .unwrap_or(0)
                .saturating_add(256)
                .max(NetConfig::default().max_connections),
            forwarding_secret: hybrid_net::velocity::Secret::new(
                config.server.proxy.velocity_secret.as_bytes(),
            ),
            bungee_forwarding: config.server.proxy.bungeecord,
            bungeeguard_tokens: hybrid_net::bungee::Tokens::new(
                config
                    .server
                    .proxy
                    .bungeeguard_tokens
                    .iter()
                    .map(String::as_str),
            ),
            trusted_proxies: trusted_proxies(&config.server.proxy.trusted_proxies),
            allow_direct_connections: config.server.proxy.allow_direct_connections,
            reasonable_player_names: security.reasonable_player_names,
            multiversion: hybrid_multiversion::Accepted::parse(
                &config.server.multiversion.versions,
            )
            .map_err(|e| StartError::Io(format!("hybrid.toml multiversion.versions: {e}")))?
            .with_stand_ins(stand_ins.clone()),
            enable_status: p.enable_status,
            rate_limit: u32::try_from(p.rate_limit).unwrap_or(0),
            rate_limits: hybrid_net::RateLimit::buckets(
                f32::from(u16::try_from(security.max_packet_rate).unwrap_or(u16::MAX)),
                f32::from(u16::try_from(security.packet_rate_interval).unwrap_or(u16::MAX)),
            ),
            max_inbound_packets: usize::try_from(security.max_inbound_packets).unwrap_or(4096),
            degrade_oversized_packets: security.degrade_oversized_packets,
            max_pending_connections: usize::try_from(security.max_pending_connections)
                .unwrap_or(256),
            max_new_connections_per_ip: security.max_new_connections_per_ip,
            max_inbound_bytes_per_second: security.max_inbound_bytes_per_second,
            write_timeout: std::time::Duration::from_secs(u64::from(security.write_timeout)),
            log_ips: p.log_ips,
            resource_pack: crate::admin::resource_pack(p),
            resource_packs: resource_packs.clone(),
            server_links: crate::admin::server_links(p),
            code_of_conduct: if p.enable_code_of_conduct {
                crate::admin::codes_of_conduct(dir).map_err(StartError::Io)?
            } else {
                std::collections::BTreeMap::new()
            },
            tap,
            http_plugins: Some(http_plugins),
            on_idle,
            status_hook: hooks.status,
            configure_hook: hooks.configure,
            tick_gate,
            ..NetConfig::default()
        };
        warn_unprotected_bungee(&net);
        if direct_players_unverified(&net) {
            log::warn!(
                "proxy.allow-direct-connections is on while online-mode=false: players who \
                 connect directly can join under any name"
            );
        }
        let status = StatusInfo {
            description: Component::text(p.motd.clone()),
            max_players: p.max_players,
            favicon: crate::admin::server_icon(dir, &p.level_name),
            enforces_secure_chat,
            ..StatusInfo::default()
        };
        // A restart that kept the players hands over the listening socket with them.
        let mut handed = handed;
        let inherited = inherited.or_else(|| {
            handed
                .as_mut()
                .and_then(hybrid_net::handover::Package::take_listener)
                .map(|listener| hybrid_net::Inherited {
                    listener,
                    connection: None,
                })
        });
        let (network, arrivals) =
            Network::start_inherited(net, &status, configuration, None, inherited).map_err(
                |e| StartError::Io(format!("cannot listen on {ip}:{}: {e}", p.server_port)),
            )?;
        let bedrock_sockets = handed
            .as_mut()
            .and_then(hybrid_net::handover::Package::take_bedrock);
        let adoption = handed.map(|handed| network.adopt(handed));
        let bedrock = if config.server.bedrock.enabled {
            let start = (ip, listen, bedrock_sockets, signaling);
            Some(start_bedrock(config, &network, start, language)?)
        } else {
            None
        };
        let state = NetState {
            adoption,
            network,
            arrivals,
            status,
            online: 0,
            query: Arc::default(),
            random: u64::from_le_bytes(hybrid_net::rand_bytes()) | 1,
            bedrock,
            tunnel: None,
            updates: None,
            events: crate::events::Events::default(),
            stand_ins,
            resource_packs,
        };
        Ok(state)
    }

    /// Starts or stops the check for new releases (`updates`).
    pub(crate) fn apply_updates(&mut self, config: &Config) {
        if let Some(updates) = &mut self.updates {
            updates.apply(&config.server.updates);
        }
    }

    /// Stops the Bedrock frontend and the network.
    pub(crate) fn shutdown(self) {
        if let Some(adoption) = self.adoption {
            adoption.finish();
        }
        drop(self.tunnel);
        if let Some((frontend, _)) = self.bedrock {
            frontend.shutdown();
        }
        self.network.shutdown();
    }

    /// The next login waiting for the server's decision.
    pub(crate) fn next_login(&self) -> Option<hybrid_net::LoginCheck> {
        self.arrivals.logins.try_recv().ok()
    }

    /// The next joined connection.
    pub(crate) fn next_join(&self) -> Option<Joined> {
        self.arrivals.joins.try_recv().ok()
    }

    /// Rebuilds the player sample of the server list (`buildPlayerStatus`; Vanilla does it
    /// every 5 seconds): up to 12 players from a random offset, shuffled, anonymous for players
    /// who do not allow listing, none with `hide-online-players`.
    pub(crate) fn update_sample(&mut self, players: &[(String, u128, bool)], hide: bool) {
        let sample = if hide {
            Vec::new()
        } else {
            let state = &mut self.random;
            let mut random = |bound: usize| {
                // xorshift64.
                *state ^= *state << 13;
                *state ^= *state >> 7;
                *state ^= *state << 17;
                usize::try_from(*state % u64::try_from(bound.max(1)).unwrap_or(1)).unwrap_or(0)
            };
            crate::admin::player_sample(players, &mut random)
        };
        if sample != self.status.sample {
            self.status.sample = sample;
            self.network.status().update(&self.status);
        }
    }

    /// Replaces the message of the day of the server list (a plugin's).
    pub(crate) fn set_motd(&mut self, motd: Component) {
        self.status.description = motd;
        self.network.status().update(&self.status);
    }

    /// Updates the maximum player count of the server list (a plugin's `setMaxPlayers`).
    pub(crate) fn set_max_players(&mut self, max: usize) {
        let max = i32::try_from(max).unwrap_or(i32::MAX);
        if max != self.status.max_players {
            self.status.max_players = max;
            self.network.status().update(&self.status);
            if let Some((_, status)) = &self.bedrock {
                status.set_max(u32::try_from(max).unwrap_or(0));
            }
        }
    }

    /// Updates the player count of the server list.
    pub(crate) fn set_online(&mut self, online: usize) {
        if online != self.online {
            self.online = online;
            self.status.online_players = i32::try_from(online).unwrap_or(i32::MAX);
            self.network.status().update(&self.status);
            if let Some((_, status)) = &self.bedrock {
                status.set_online(u32::try_from(online).unwrap_or(u32::MAX));
            }
        }
    }
}

/// Starts the Bedrock frontend: each Bedrock player becomes a remote virtual connection.
fn start_bedrock(
    config: &Config,
    network: &Network,
    (ip, listen, inherited, java): (
        std::net::IpAddr,
        bool,
        Option<hybrid_net::handover::BedrockSockets>,
        Option<hybrid_net::HttpReceiver>,
    ),
    language: Arc<hybrid_protocol::text::Language>,
) -> Result<(hybrid_bedrock::Frontend, Arc<hybrid_bedrock::Status>), StartError> {
    let b = &config.server.bedrock;
    let p = &config.properties;
    let bind = if listen {
        (ip, b.port).into()
    } else {
        std::net::SocketAddr::from(([127, 0, 0, 1], 0))
    };
    let opener = network.virtual_opener();
    let connector: hybrid_bedrock::Connector =
        Arc::new(move |profile, address| opener.open_remote(profile, address));
    let status = Arc::new(hybrid_bedrock::Status::new(
        &p.motd,
        u32::try_from(p.max_players).unwrap_or(0),
    ));
    let bedrock = hybrid_bedrock::BedrockConfig {
        bind,
        online_mode: b.online_mode,
        min_protocol: i32::try_from(b.min_protocol).unwrap_or(i32::MAX),
        name_prefix: b.name_prefix.clone(),
        world_name: p.level_name.clone(),
        max_connections: u32::try_from(p.max_players).unwrap_or(0).saturating_add(64),
        max_connections_per_ip: b.max_connections_per_ip,
        max_packets_per_second: b.max_packets_per_second,
        max_view_distance: b.max_view_distance,
        chunk_cache_sections: usize::try_from(b.chunk_cache_sections).unwrap_or(0),
        identity_file: Some("bedrock-identity.key".into()),
        language,
        log_ips: p.log_ips,
        lan_discovery: lan_discovery(b.lan_discovery, &b.lan_discovery_bind),
        attack_indicator: match b.attack_indicator {
            hybrid_config::AttackIndicator::ActionBar => hybrid_bedrock::AttackIndicator::ActionBar,
            hybrid_config::AttackIndicator::Title => hybrid_bedrock::AttackIndicator::Title,
            hybrid_config::AttackIndicator::Off => hybrid_bedrock::AttackIndicator::Off,
        },
        ..hybrid_bedrock::BedrockConfig::default()
    };
    let frontend = hybrid_bedrock::Frontend::start_inherited(
        bedrock,
        connector,
        Arc::clone(&status),
        usize::from(b.threads),
        inherited,
        java,
    )
    .map_err(|e| StartError::Io(format!("cannot listen on UDP {bind} for Bedrock: {e}")))?;
    Ok((frontend, status))
}

/// `bedrock.lan-discovery-bind` when `bedrock.lan-discovery` is on (an address alone means port
/// 7551); a warning and off for an invalid one.
fn lan_discovery(on: bool, bind: &str) -> Option<std::net::SocketAddr> {
    if !on {
        return None;
    }
    let bind = bind.trim();
    let parsed = bind.parse().ok().or_else(|| {
        let ip: std::net::IpAddr = bind.trim_matches(['[', ']']).parse().ok()?;
        Some(std::net::SocketAddr::new(ip, 7551))
    });
    if parsed.is_none() {
        log::warn!(
            "hybrid.toml bedrock.lan-discovery-bind: {bind:?} is not an address; LAN discovery is off"
        );
    }
    parsed
}

/// `proxy.trusted-proxies`: the valid entries; a warning for each invalid one.
fn trusted_proxies(list: &[String]) -> Vec<hybrid_net::IpNet> {
    list.iter()
        .filter_map(|entry| {
            let net = hybrid_net::IpNet::parse(entry);
            if net.is_none() {
                log::warn!(
                    "hybrid.toml proxy.trusted-proxies: {entry:?} is not an address or \
                     network; ignored"
                );
            }
            net
        })
        .collect()
}

/// Whether players who bypass the proxy can join under any name: forwarding is on, direct
/// connections are allowed and `online-mode` does not check them.
fn direct_players_unverified(net: &NetConfig) -> bool {
    (net.forwarding_secret.is_some() || net.bungee_forwarding)
        && net.allow_direct_connections
        && !net.online_mode
}

/// `BungeeCord` forwarding without a token or a trusted-proxy list takes any player's identity
/// from whoever reaches the port: say so at every start, like Spigot and Paper.
fn warn_unprotected_bungee(net: &NetConfig) {
    if !net.bungee_forwarding || net.bungeeguard_tokens.is_some() || !net.trusted_proxies.is_empty()
    {
        return;
    }
    if net.forwarding_secret.is_some() {
        log::warn!(
            "proxy.bungeecord and proxy.velocity-secret are both on: BungeeCord forwarding data is \
             refused unless it carries a proxy.bungeeguard-tokens token or comes from \
             proxy.trusted-proxies"
        );
        return;
    }
    log::warn!(
        "proxy.bungeecord is on without proxy.bungeeguard-tokens or proxy.trusted-proxies: \
         anyone who reaches this server's port directly can join as any player, operators \
         included. Let only the proxy reach the port (firewall), or set one of them."
    );
}

/// `loadGameTypes`: the saved game mode, else (or with `force-gamemode`) the default one.
pub(crate) fn join_game_mode(
    saved: Option<&hybrid_storage::player_data::PlayerData>,
    default_mode: hybrid_config::GameMode,
    force: bool,
) -> hybrid_config::GameMode {
    let saved_mode = saved.and_then(|s| match s.game_mode {
        0 => Some(hybrid_config::GameMode::Survival),
        1 => Some(hybrid_config::GameMode::Creative),
        2 => Some(hybrid_config::GameMode::Adventure),
        3 => Some(hybrid_config::GameMode::Spectator),
        _ => None,
    });
    if force {
        default_mode
    } else {
        saved_mode.unwrap_or(default_mode)
    }
}

/// Turns a joined connection into an arrival for a world.
pub(crate) fn arrival(
    joined: Joined,
    saved: Option<hybrid_storage::player_data::PlayerData>,
    default_mode: hybrid_config::GameMode,
    properties: &hybrid_config::ServerProperties,
) -> (Arrival, Arc<dyn PacketSink>) {
    let sink: Arc<dyn PacketSink> = Arc::new(NetSink::new(
        joined.outbound,
        joined.latency,
        joined.injector,
    ));
    let game_mode = join_game_mode(saved.as_ref(), default_mode, properties.force_gamemode);
    let profile = GameProfile {
        name: joined.profile.name.clone(),
        properties: joined
            .profile
            .properties
            .iter()
            .map(|p| ProfileProperty {
                name: p.name.clone(),
                value: p.value.clone(),
                signature: p.signature.clone(),
            })
            .collect(),
    };
    let client = ClientInformation::from(&joined.client_info);
    let inbox = Arc::new(std::sync::Mutex::new(hybrid_game::player::ChatInbox::new(
        client.chat_visibility,
    )));
    let arrival = Arrival {
        uuid: joined.profile.id.0,
        profile,
        client,
        game_mode,
        sink: Arc::clone(&sink),
        inbound: joined.inbound,
        memory_connection: joined.memory,
        virtual_connection: joined.is_virtual,
        saved,
        stats: None,
        advancements: None,
        address: hybrid_net::logged_addr(joined.address, properties.log_ips).to_string(),
        inbox,
        transferred: joined.transferred,
        details: Some(joined.details),
        spawn_at: None,
    };
    (arrival, sink)
}

impl crate::server::Server {
    /// The open connections by number (the packet tap's `connection`), while the network runs.
    pub fn connections(&self) -> Option<hybrid_net::Connections> {
        self.network().map(Network::connections)
    }
}

/// Reads the server owner's stand-in blocks for older clients (`multiversion-blocks.toml` next
/// to `hybrid.toml`; without it only the built-in ones apply) into `stand_ins`, for the
/// clients that join from now on. Returns the warnings about skipped entries, also logged.
pub(crate) fn load_stand_ins(dir: &Path, stand_ins: &hybrid_multiversion::StandIns) -> Vec<String> {
    let path = dir.join(hybrid_multiversion::STAND_INS_FILE);
    let warnings = match hybrid_platform::fs::read_to_string(&path) {
        Ok(text) => stand_ins.load(&text),
        Err(e) => {
            stand_ins.clear();
            if e.kind() == std::io::ErrorKind::NotFound {
                Vec::new()
            } else {
                vec![format!(
                    "{} cannot be read, only the built-in stand-ins apply: {e}",
                    path.display()
                )]
            }
        }
    };
    for w in &warnings {
        log::warn!("{w}");
    }
    warnings
}
