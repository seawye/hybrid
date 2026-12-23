//! `/world delete`: an owner deletes their world after a confirmation. Players on it go to the
//! lobby, the server is stopped, then its entry, invites and folder are removed. Until then the
//! world cannot be joined, started or created anew.

use std::sync::Arc;
use std::time::{Duration, Instant};

use hybrid_protocol::text::Component;
use hybrid_protocol::types::Uuid;

use super::command::{Me, Outcome, no_world};
use super::text::{self, bad, err, good, note};
use super::{Worlds, server_name};
use crate::ondemand::State;
use crate::{Control, Shared};

/// How long `[Confirm]` works.
pub(super) const CONFIRM_FOR: Duration = Duration::from_secs(30);
/// How long players on the world get to leave before it is stopped anyway.
const LEAVE_WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(250);

impl Worlds {
    /// `/world delete`: asks for the confirmation.
    pub(super) fn ask_delete(&self, me: Me<'_>, now: Instant) -> Outcome {
        let mut state = self.lock();
        if !state.worlds.iter().any(|w| w.owner == me.id) {
            return no_world();
        }
        if state.deleting.contains(&me.id) {
            return err(&["Your world is already being deleted."]);
        }
        if let Err(refused) = self.may_change(&mut state, me.id) {
            return refused;
        }
        state
            .confirm
            .retain(|_, t| now.saturating_duration_since(*t) < CONFIRM_FOR);
        state.confirm.insert(me.id, now);
        text::reply(text::delete_question(CONFIRM_FOR.as_secs()))
    }

    /// `/world delete cancel`.
    pub(super) fn cancel_delete(&self, me: Me<'_>) -> Outcome {
        self.lock().confirm.remove(&me.id);
        text::reply(note(&["Your world stays."]))
    }

    /// The checks of `/world delete confirm` at `now`; marks the world as being deleted and
    /// counts the change. `Ok` with the note of the limit, if any.
    pub(super) fn begin_delete(
        &self,
        me: Me<'_>,
        now: Instant,
    ) -> Result<Option<Component>, Outcome> {
        let mut state = self.lock();
        match state.confirm.remove(&me.id) {
            Some(t) if now.saturating_duration_since(t) < CONFIRM_FOR => {}
            Some(_) => {
                return Err(err(&[
                    "The confirmation has expired: type ",
                    "/world delete",
                    " again.",
                ]));
            }
            None => return Err(err(&["Type ", "/world delete", " first."])),
        }
        if !state.worlds.iter().any(|w| w.owner == me.id) {
            return Err(no_world());
        }
        if !state.deleting.insert(me.id) {
            return Err(err(&["Your world is already being deleted."]));
        }
        if let Err(refused) = self.may_change(&mut state, me.id) {
            state.deleting.remove(&me.id);
            return Err(refused);
        }
        let notice = self.changed(&mut state, me.id);
        self.save(&mut state);
        Ok(notice)
    }

    /// `/world delete confirm`: deletes the world in the background.
    pub(super) fn confirm_delete(
        self: &Arc<Self>,
        shared: &Arc<Shared>,
        me: Me<'_>,
        now: Instant,
    ) -> Outcome {
        let notice = match self.begin_delete(me, now) {
            Ok(n) => n,
            Err(refused) => return refused,
        };
        log::info!("{} deletes their world", me.name);
        tokio::spawn(Arc::clone(self).delete(Arc::clone(shared), me.id, me.name.to_owned()));
        let mut out = note(&["Deleting your world..."]);
        if let Some(n) = notice {
            out = out.append(Component::text("\n")).append(n);
        }
        text::reply(out)
    }

    async fn delete(self: Arc<Self>, shared: Arc<Shared>, owner: Uuid, name: String) {
        let server = server_name(owner);
        // Nobody starts it from here on, also not a connection that is already on its way.
        shared.on_demand.allow_start(&server, false);
        self.delete_stopped(&shared, &server, owner, &name).await;
        shared.on_demand.allow_start(&server, true);
    }

    async fn delete_stopped(
        self: &Arc<Self>,
        shared: &Arc<Shared>,
        server: &str,
        owner: Uuid,
        name: &str,
    ) {
        self.settle_folder(owner).await;
        if !self.stop_for_delete(shared, server, owner).await {
            self.lock().deleting.remove(&owner);
            log::warn!("Could not delete the world of {name}: its server did not stop");
            shared.control_by_name(
                name,
                Control::Chat(bad(&[
                    "Your world could not be stopped, so it was not deleted. Please try again later.",
                ])),
            );
            return;
        }
        let dir = self.world_dir(owner);
        let discarded = tokio::task::spawn_blocking(move || super::discard(&dir))
            .await
            .unwrap_or(false);
        if !discarded {
            self.lock().deleting.remove(&owner);
            shared.control_by_name(
                name,
                Control::Chat(bad(&[
                    "Your world's folder could not be deleted. Please try again later.",
                ])),
            );
            return;
        }
        {
            let mut state = self.lock();
            state.worlds.retain(|w| w.owner != owner);
            state.runtime.remove(&owner);
            state.making.remove(&owner);
            state.deleting.remove(&owner);
            self.save(&mut state);
        }
        log::info!("Deleted the world of {name}");
        shared.control_by_name(
            name,
            Control::Chat(good(&[
                "Your world has been deleted. ",
                "/world",
                " creates a new one.",
            ])),
        );
    }

    /// Waits until the folder of `owner`'s world is made if a connection is making it, and
    /// keeps others from making it: the world is being deleted.
    pub(super) async fn settle_folder(&self, owner: Uuid) {
        let making = self.lock().making.get(&owner).cloned();
        if let Some(making) = making {
            making.get_or_init(|| async { false }).await;
        }
    }

    /// Sends the players on `server` to the lobby, stops it and waits until its process has
    /// ended (saved), not only until it stops answering; whether it has.
    async fn stop_for_delete(&self, shared: &Arc<Shared>, server: &str, owner: Uuid) -> bool {
        if !self.stop_server(shared, server, owner).await {
            return false;
        }
        let deadline = later(
            self.settings()
                .on_demand
                .stop_timeout
                .saturating_add(LEAVE_WAIT),
        );
        while !shared.on_demand.stopped(server) {
            if Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(POLL).await;
        }
        true
    }

    async fn stop_server(&self, shared: &Arc<Shared>, server: &str, owner: Uuid) -> bool {
        let on_it = |p: &crate::Online| p.server.as_deref() == Some(server);
        if let Some(lobby) = self.lobby(shared) {
            let lobby: Arc<str> = Arc::from(lobby.as_str());
            shared.control_all(on_it, || {
                Control::Chat(note(&["This world is being deleted by its owner."]))
            });
            shared.control_all(on_it, || Control::Send(Arc::clone(&lobby)));
        }
        let left_by = later(LEAVE_WAIT);
        while Instant::now() < left_by
            && shared
                .players
                .lock()
                .is_ok_and(|players| players.values().any(on_it))
        {
            tokio::time::sleep(POLL).await;
        }
        let settings = Arc::clone(&self.settings().on_demand);
        let limit = settings
            .start_timeout
            .saturating_add(settings.stop_timeout)
            .saturating_add(LEAVE_WAIT);
        let deadline = later(limit);
        loop {
            match shared.on_demand.state(server) {
                State::Stopped | State::Unknown => return true,
                State::Running => break,
                State::Starting | State::Stopping if Instant::now() < deadline => {
                    tokio::time::sleep(POLL).await;
                }
                State::Starting | State::Stopping => return false,
            }
        }
        let port = self
            .lock()
            .worlds
            .iter()
            .find(|w| w.owner == owner)
            .and_then(|w| w.port);
        let Some(address) = port.map(|p| self.address(p)) else {
            return false;
        };
        shared
            .on_demand
            .stop_all(vec![server.to_owned()], |_| {
                Some((Arc::clone(&settings), address.clone()))
            })
            .await;
        shared.on_demand.state(server) != State::Running
    }
}

fn later(after: Duration) -> Instant {
    let now = Instant::now();
    now.checked_add(after).unwrap_or(now)
}
