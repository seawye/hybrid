//! Logins on their way into the game: the plugins' pre-login event (Bukkit's
//! `AsyncPlayerPreLoginEvent`) on login threads of its own, so handlers that wait (a ban
//! database, an address lookup) never hold up a tick, then the server's checks on the tick,
//! at most `security.max-joins-per-tick` of them per tick.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use hybrid_net::LoginCheck;
use hybrid_plugin_host::PluginHost;
use hybrid_protocol::text::Component;

use super::Server;
use crate::net::NetState;

/// Threads that run pre-login events at once: a slow handler holds up only the logins behind it
/// on its thread.
const THREADS: usize = 4;

/// The login threads and the logins they let through, started with the first login a plugin
/// listens to.
#[derive(Debug)]
pub(super) struct PreLogins {
    to_check: Sender<LoginCheck>,
    checked: Receiver<LoginCheck>,
}

impl PreLogins {
    fn start(plugins: &PluginHost) -> Option<PreLogins> {
        let (to_check, waiting) = channel::<LoginCheck>();
        let (passed, checked) = channel();
        let waiting = Arc::new(Mutex::new(waiting));
        for i in 0..THREADS {
            let (waiting, passed, plugins) =
                (Arc::clone(&waiting), passed.clone(), plugins.clone());
            let spawned = hybrid_platform::thread::named(format!("hybrid-login-{i}"))
                .spawn(move || run(&waiting, &passed, &plugins));
            if let Err(e) = spawned {
                log::error!("Couldn't start a login thread: {e}");
                return None;
            }
        }
        Some(PreLogins { to_check, checked })
    }
}

/// One login thread: the pre-login event of each login; a refused one ends here, the others
/// go back to the tick.
fn run(waiting: &Mutex<Receiver<LoginCheck>>, passed: &Sender<LoginCheck>, plugins: &PluginHost) {
    loop {
        let next = waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .recv();
        let Ok(mut check) = next else {
            return;
        };
        let address = check.address.ip().to_string();
        let (host, sent) = crate::plugins::virtual_host(&check);
        let properties = hybrid_net::properties_json(&check.profile.properties);
        let outcome = plugins.player_pre_login(
            check.profile.id.0,
            &check.profile.name,
            (&address, &host, &sent),
            &properties,
        );
        if let Some(json) = outcome.as_ref().and_then(|o| o.profile.as_deref()) {
            change_profile(&mut check, json);
        }
        match outcome {
            Some(o) if o.refused => check.refuse(o.message.map_or_else(
                || Component::translatable("multiplayer.disconnect.generic", vec![]),
                |m| crate::plugins::new_component(&m),
            )),
            _ => {
                if passed.send(check).is_err() {
                    return;
                }
            }
        }
    }
}

/// Paper's `AsyncPlayerPreLoginEvent.setPlayerProfile`: the connection logs in with the
/// profile a handler set (the player's own client and everyone who sees it get it), unless it
/// is not one the client accepts.
fn change_profile(check: &mut LoginCheck, json: &str) {
    match hybrid_net::changed_profile(json, &check.profile) {
        Some(profile) => check.profile = profile,
        None => log::warn!(
            "A plugin's pre-login profile for {} is not valid; it logs in with its own",
            check.profile.name
        ),
    }
}

impl Server {
    /// The waiting logins: a plugin's pre-login event first (on the login threads), then
    /// [`Self::verify_login`], at most `security.max-joins-per-tick` per tick.
    pub(super) fn take_logins(&mut self) {
        let max = self.config.server.security.max_joins_per_tick;
        let pre = self
            .global
            .plugin
            .plugins
            .wants(hybrid_abi::events::event::PLAYER_PRE_LOGIN);
        let mut verified = 0;
        while verified < max {
            let passed = self
                .pre_logins
                .as_ref()
                .and_then(|p| p.checked.try_recv().ok());
            let (mut check, from_threads) = match passed {
                Some(check) => (check, true),
                None => match self.net.as_ref().and_then(NetState::next_login) {
                    Some(check) => (check, false),
                    None => break,
                },
            };
            if pre && !from_threads {
                if self.pre_logins.is_none() {
                    self.pre_logins = PreLogins::start(&self.global.plugin.plugins);
                }
                if let Some(p) = &self.pre_logins {
                    match p.to_check.send(check) {
                        Ok(()) => continue,
                        Err(back) => check = back.0,
                    }
                }
            }
            if std::mem::take(&mut self.generators_released) {
                // Built while the client configures, before its first chunks need them.
                for id in self.loaded_worlds() {
                    self.run_in_world(id, Box::new(crate::world::ServerWorld::prepare_generator));
                }
            }
            self.verify_login(check);
            verified += 1;
        }
    }

    /// Why the player may not join under `name` while names are not those of accounts
    /// (`security.unique-offline-names`): another player online has it, whatever the case.
    pub(super) fn name_refusal(
        &self,
        uuid: u128,
        name: &str,
    ) -> Option<hybrid_protocol::text::Component> {
        let roster = &self.global.roster;
        if roster.online_mode || !self.config.server.security.unique_offline_names {
            return None;
        }
        roster
            .players
            .has_other_named(name, hybrid_server_state::player_list::Uuid(uuid))
            .then(|| {
                hybrid_protocol::text::Component::translatable(
                    "multiplayer.disconnect.name_taken",
                    vec![],
                )
            })
    }

    /// `ServerLoginPacketListenerImpl.verifyLoginAndFinishConnectionSetup`: refuses the login
    /// (a login disconnect) or lets it finish; `PLAYER_LOGIN` plugins may change the result.
    fn verify_login(&mut self, check: LoginCheck) {
        crate::progress::prefetch_advancements(&self.global, &self.compute);
        // A proxy admin is an operator while it plays (not saved in `ops.json`).
        let uuid = check.profile.id.0;
        let admin = check.proxy.is_some_and(|s| s.admin);
        self.global.roster.access.set_proxy_admin(uuid, admin);
        let connection = check.connection.clone();
        let ip = check.address.ip().to_string();
        let (reason, refusal) = self.can_player_login(uuid, &ip, check.memory);
        let decided = if self
            .global
            .plugin
            .plugins
            .wants(hybrid_abi::events::event::PLAYER_LOGIN)
        {
            let name = check.profile.name.clone();
            let (host, sent) = crate::plugins::virtual_host(&check);
            let who = (uuid, name.as_str());
            crate::plugins::login(
                &*self.frame,
                who,
                (&ip, &host, &sent),
                reason,
                refusal.clone(),
            )
        } else {
            refusal.clone()
        };
        // A plugin may let in who the server refused, but not past a required plugin or under
        // the name of another player.
        let test_bot = check.memory && self.test_bots.contains(&uuid);
        let decided = decided
            .or_else(|| self.required_refusal(uuid, test_bot))
            .or_else(|| self.name_refusal(uuid, &check.profile.name));
        if let Some(reason) = decided {
            check.refuse(reason);
        } else {
            check.admit(refusal.is_some());
            self.prepare_spawn(uuid, connection);
        }
    }
}
