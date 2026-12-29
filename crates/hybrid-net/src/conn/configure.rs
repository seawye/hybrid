//! Configuration-phase handshake, registries/packs, plugin channels, and configuration holds.

use super::{Conn, Result, kick, unexpected_query};
use hybrid_protocol::packets::common::{ClientInfo, ResourcePackAction};
use hybrid_protocol::packets::configuration as cfg;
use hybrid_protocol::sets::ServerboundConfiguration;
use hybrid_protocol::text::Component;
use hybrid_protocol::types::{Identifier, RawBytes};
use hybrid_protocol::{Error, State};

impl Conn {
    pub(super) async fn configure(
        &mut self,
        mut info: ClientInfo,
        again: bool,
    ) -> Result<ClientInfo> {
        self.enter(
            State::Configuration,
            Some(self.shared.config.configuration_timeout),
        );
        self.holds.open();
        if !again && let Some(hook) = &self.shared.config.config_hook {
            for plugin in hook.initial_holds() {
                let _ = self.holds.hold(plugin);
            }
        }
        let data = self.shared.configuration();
        let mut task = if again {
            if let Some(hook) = self.shared.config.config_hook.clone()
                && hook.wants_start()
            {
                let conn_id = self.peer.connection;
                let player = self.peer.player;
                let name = self.player_name.clone();
                let addr = self.addr;
                let protocol = self.details.protocol();
                let _ = tokio::task::spawn_blocking(move || {
                    hook.on_start(crate::ConfigStart {
                        connection: conn_id,
                        player,
                        name: &name,
                        address: addr,
                        protocol,
                        reconfiguring: true,
                    });
                })
                .await;
                if let Some(reason) = self.disconnect.take() {
                    return Err(kick(reason));
                }
            }
            self.next_task(Task::ResourcePack, &info)
        } else {
            self.start_configuration(&data).await?;
            Task::KnownPacks
        };
        loop {
            let Some(packet) = self
                .recv_or_released(ServerboundConfiguration::decode, None)
                .await?
            else {
                if task == Task::Plugins && self.holds.is_free() {
                    task = self.finish_configuration();
                }
                continue;
            };
            self.rate(packet.cost())?;
            match packet {
                ServerboundConfiguration::ClientInformation(c) => info = c.0,
                ServerboundConfiguration::SelectKnownPacks(p) if task == Task::KnownPacks => {
                    let registries = if p.packs == data.offered_packs {
                        &data.registries_known
                    } else {
                        &data.registries_full
                    };
                    for r in registries {
                        self.out.send_shared(r);
                    }
                    self.out.send_shared(&data.tags);
                    task = self.next_task(Task::KnownPacks, &info);
                }
                ServerboundConfiguration::AcceptCodeOfConduct(_) if task == Task::CodeOfConduct => {
                    task = self.next_task(Task::CodeOfConduct, &info);
                }
                ServerboundConfiguration::ResourcePack(p) => {
                    self.resource_pack_answer(p.action)?;
                    if task == Task::ResourcePack && is_terminal(p.action) {
                        task = self.next_task(Task::ResourcePack, &info);
                    }
                }
                ServerboundConfiguration::FinishConfiguration(_) if task == Task::Join => {
                    self.holds.close();
                    return Ok(info);
                }
                ServerboundConfiguration::KeepAlive(k) => self.keepalive_answer(k.id)?,
                ServerboundConfiguration::CustomPayload(p) => {
                    if p.channel.as_str() == "minecraft:brand"
                        && let Ok(brand) =
                            hybrid_protocol::codec::Reader::new(&p.data.0).string(128)
                    {
                        self.details.set_brand(brand);
                    }
                    if let Some(hook) = self.shared.config.config_hook.clone()
                        && hook.wants_channel(p.channel.as_str())
                    {
                        let conn_id = self.peer.connection;
                        let player = self.peer.player;
                        let channel = p.channel.as_str().to_owned();
                        let data = p.data.0;
                        let _ = tokio::task::spawn_blocking(move || {
                            hook.on_plugin_message(conn_id, player, &channel, &data);
                        })
                        .await;
                        if let Some(reason) = self.disconnect.take() {
                            return Err(kick(reason));
                        }
                        if task == Task::Plugins && self.holds.is_free() {
                            task = self.finish_configuration();
                        }
                    }
                }
                // `handleCookieResponse`: the server never asks for cookies.
                ServerboundConfiguration::CookieResponse(_) => return Err(unexpected_query()),
                ServerboundConfiguration::Pong(_)
                | ServerboundConfiguration::CustomClickAction(_) => {}
                ServerboundConfiguration::SelectKnownPacks(_)
                | ServerboundConfiguration::AcceptCodeOfConduct(_)
                | ServerboundConfiguration::FinishConfiguration(_) => {
                    return Err(Error::Invalid("unexpected configuration packet").into());
                }
            }
        }
    }

    /// `startConfiguration`: the brand, channels, links, features, optional configuration
    /// plugin start hook, and the known packs; the task queue starts with the answer to the
    /// packs.
    async fn start_configuration(&mut self, data: &crate::ConfigurationData) -> Result<()> {
        let mut brand = Vec::new();
        hybrid_protocol::codec::write_str(&mut brand, &self.shared.config.brand);
        self.out.send(&cfg::clientbound::CustomPayload {
            channel: Identifier::vanilla("brand"),
            data: RawBytes(brand),
        });
        let config = &self.shared.config;
        let mut channels = config.channels.clone();
        if let Some(hook) = &config.config_hook {
            for ch in hook.channels() {
                if !channels.contains(&ch) {
                    channels.push(ch);
                }
            }
        }
        if !channels.is_empty() {
            self.out.send(&cfg::clientbound::CustomPayload {
                channel: Identifier::vanilla("register"),
                data: RawBytes(channels.join("\0").into_bytes()),
            });
        }
        if !config.server_links.is_empty() {
            self.out.send(&cfg::clientbound::ServerLinks {
                links: config.server_links.clone(),
            });
        }
        self.out.send_shared(&data.features);
        if let Some(hook) = config.config_hook.clone()
            && hook.wants_start()
        {
            let conn_id = self.peer.connection;
            let player = self.peer.player;
            let name = self.player_name.clone();
            let addr = self.addr;
            let protocol = self.details.protocol();
            let _ = tokio::task::spawn_blocking(move || {
                hook.on_start(crate::ConfigStart {
                    connection: conn_id,
                    player,
                    name: &name,
                    address: addr,
                    protocol,
                    reconfiguring: false,
                });
            })
            .await;
            if let Some(reason) = self.disconnect.take() {
                return Err(kick(reason));
            }
        }
        self.out.send_shared(&data.select_known_packs);
        Ok(())
    }

    /// Starts the configuration task after `done` and returns it: the code of conduct, the
    /// resource pack, then joining (`finish_configuration`).
    fn next_task(&mut self, done: Task, info: &ClientInfo) -> Task {
        let config = &self.shared.config;
        // Clients of the multi-version layer older than 1.21.9 cannot show (or accept) it.
        let shows_conduct = self
            .adapter
            .as_ref()
            .is_none_or(|a| a.version().has_code_of_conduct());
        if done < Task::CodeOfConduct && !config.code_of_conduct.is_empty() && shows_conduct {
            let text = config
                .code_of_conduct
                .get(&info.language.to_lowercase())
                .or_else(|| config.code_of_conduct.get("en_us"))
                .or_else(|| config.code_of_conduct.values().next())
                .cloned()
                .unwrap_or_default();
            self.out.send(&cfg::clientbound::CodeOfConduct { text });
            return Task::CodeOfConduct;
        }
        if done < Task::ResourcePack
            && let Some(pack) = &config.resource_pack
        {
            self.out.send(&cfg::clientbound::ResourcePackPush {
                id: pack.id,
                url: pack.url.clone(),
                hash: pack.hash.clone(),
                required: pack.required,
                prompt: pack.prompt.clone(),
            });
            return Task::ResourcePack;
        }
        if !self.holds.is_free() {
            return Task::Plugins;
        }
        self.finish_configuration()
    }

    /// Sends `finish_configuration`: the client joins once it answers.
    fn finish_configuration(&mut self) -> Task {
        self.holds.close();
        self.out.send(&cfg::clientbound::FinishConfiguration);
        // The client is in play after `finish_configuration`: a configuration keepalive sent
        // now would reach it as an unknown play packet.
        self.keepalive.enabled = false;
        Task::Join
    }

    /// `handleResourcePackResponse`: declining a required pack kicks.
    pub(super) fn resource_pack_answer(&self, action: ResourcePackAction) -> Result<()> {
        if action == ResourcePackAction::Declined
            && self
                .shared
                .config
                .resource_pack
                .as_ref()
                .is_some_and(|p| p.required)
        {
            return Err(kick(Component::translatable(
                "multiplayer.requiredTexturePrompt.disconnect",
                vec![],
            )));
        }
        Ok(())
    }
}

/// The configuration task waited for, in Vanilla's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Task {
    /// `SynchronizeRegistriesTask`: the answer to `select_known_packs`.
    KnownPacks,
    /// `ServerCodeOfConductConfigurationTask`.
    CodeOfConduct,
    /// `ServerResourcePackConfigurationTask`.
    ResourcePack,
    /// Plugins keep the client in configuration (Paper's configuration tasks).
    Plugins,
    /// `JoinWorldTask`: the client's `finish_configuration`.
    Join,
}

/// `ServerboundResourcePackPacket.Action.isTerminal`.
fn is_terminal(action: ResourcePackAction) -> bool {
    !matches!(
        action,
        ResourcePackAction::Accepted | ResourcePackAction::Downloaded
    )
}
