//! `/world` and `/lobby`.

use std::sync::Arc;
use std::time::Instant;

use hybrid_protocol::text::{ClickEvent, Color, Component, HoverEvent, NamedColor};

use hybrid_protocol::types::Uuid;

use super::store::{self, Friend, World};
use super::text::{self, err, note, ok};
use super::{Making, Worlds, now_secs, server_name};
use crate::{Control, Shared};

/// The answer to a command.
#[derive(Debug)]
pub(crate) enum Outcome {
    /// A chat line.
    Reply(Box<Component>),
    /// Connect to this server (a world or the lobby), with a note to show first.
    Go(Arc<str>, Option<Box<Component>>),
    /// Follow this player (an admin's `/world follow`) on that server.
    Follow(Arc<str>, String),
}

/// Who runs the command.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Me<'a> {
    pub(crate) id: Uuid,
    pub(crate) name: &'a str,
    /// The server the player is on.
    pub(crate) server: Option<&'a str>,
    /// A proxy admin: joins every world, follows players.
    pub(crate) admin: bool,
}

pub(super) const DIFFICULTIES: [&str; 4] = ["peaceful", "easy", "normal", "hard"];

/// Runs `/lobby` (`world` false) or `/world <args>`.
pub(crate) fn run(
    shared: &Arc<Shared>,
    worlds: &Arc<Worlds>,
    me: Me<'_>,
    world: bool,
    args: &[&str],
) -> Outcome {
    if !world {
        return match worlds.lobby(shared) {
            Some(l) if me.server == Some(l.as_str()) => err(&["You are already in the lobby."]),
            Some(l) => Outcome::Go(Arc::from(l.as_str()), None),
            None => err(&["There is no lobby."]),
        };
    }
    match args {
        [] | ["home"] => worlds.home(me),
        ["join", owner] => worlds.join(me, owner),
        ["follow", player] if me.admin => follow(shared, me, player),
        ["invite", friend] => worlds.invite(shared, me, friend),
        ["uninvite", friend] => worlds.uninvite(shared, me, friend),
        ["list"] => worlds.list(shared, me),
        ["difficulty", level] => worlds.difficulty(shared, me, level),
        ["delete"] => worlds.ask_delete(me, Instant::now()),
        ["delete", "confirm"] => worlds.confirm_delete(shared, me, Instant::now()),
        ["delete", "cancel"] => worlds.cancel_delete(me),
        _ => text::help(me.admin),
    }
}

/// `/world follow <player>` (admins): to the player's server, next to the player.
fn follow(shared: &Shared, me: Me<'_>, who: &str) -> Outcome {
    let found = shared.players.lock().ok().and_then(|players| {
        players
            .values()
            .find(|p| p.name.eq_ignore_ascii_case(who))
            .map(|p| (p.name.clone(), p.server.clone()))
    });
    match found {
        None => err(&["", who, " is not online."]),
        Some((name, _)) if name == me.name => err(&["You cannot follow yourself."]),
        Some((name, None)) => err(&["", &name, " is changing servers. Try again in a moment."]),
        Some((name, Some(server))) => Outcome::Follow(server, name),
    }
}

/// Whether `name` can be a Java player name (whose offline-mode UUID it stands for).
fn java_name(name: &str) -> bool {
    (1..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Whether `name` can be a player name (Java names, Bedrock names with their prefix).
fn valid_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

impl Worlds {
    /// `/world`: the player's own world, created on first use.
    pub(super) fn home(&self, me: Me<'_>) -> Outcome {
        let name = server_name(me.id);
        if me.server == Some(name.as_str()) {
            return err(&["You are already in your world."]);
        }
        let mut state = self.lock();
        if state.deleting.contains(&me.id) {
            return err(&["Your world is being deleted. Please try again in a moment."]);
        }
        if let Some(w) = state.worlds.iter_mut().find(|w| w.owner == me.id) {
            if w.owner_name != me.name {
                me.name.clone_into(&mut w.owner_name);
                self.save(&mut state);
            }
            return Outcome::Go(Arc::from(name), None);
        }
        if state.worlds.len() >= self.settings().max_worlds {
            return err(&["No more worlds can be created right now."]);
        }
        if let Err(refused) = self.may_change(&mut state, me.id) {
            return refused;
        }
        // Its folder is made off this thread, by the connection that starts it.
        state.making.insert(me.id, Making::default());
        let now = now_secs();
        state.worlds.push(World {
            owner: me.id,
            owner_name: me.name.to_owned(),
            created: now,
            last_used: now,
            difficulty: String::new(),
            port: None,
            invited: Vec::new(),
        });
        let notice = self.changed(&mut state, me.id);
        self.save(&mut state);
        log::info!("Created the world of {}", me.name);
        Outcome::Go(Arc::from(name), notice.map(Box::new))
    }

    /// `/world join <owner>`.
    pub(super) fn join(&self, me: Me<'_>, owner: &str) -> Outcome {
        let mut state = self.lock();
        let super::Book {
            worlds, deleting, ..
        } = &mut *state;
        let Some(world) = worlds
            .iter_mut()
            .find(|w| w.owner_name.eq_ignore_ascii_case(owner))
        else {
            return err(&["", owner, " has no world."]);
        };
        let name = server_name(world.owner);
        if me.server == Some(name.as_str()) {
            return err(&["You are already in this world."]);
        }
        if deleting.contains(&world.owner) {
            return err(&["This world is being deleted."]);
        }
        if world.owner != me.id && !me.admin {
            let Some(friend) = world.invited.iter_mut().find(|f| f.is(me.id, me.name)) else {
                return err(&["", &world.owner_name, " has not invited you."]);
            };
            if friend.uuid.is_none() || friend.name != me.name {
                friend.uuid = Some(me.id);
                me.name.clone_into(&mut friend.name);
                self.save(&mut state);
            }
        }
        Outcome::Go(Arc::from(name), None)
    }

    /// `/world invite <name>`.
    fn invite(&self, shared: &Shared, me: Me<'_>, friend: &str) -> Outcome {
        if !valid_name(friend) {
            return err(&["", friend, " is not a player name."]);
        }
        if friend.eq_ignore_ascii_case(me.name) {
            return err(&["You can always join your own world."]);
        }
        let online = online_id(shared, friend);
        let offline_mode = !shared.config().online_mode;
        let mut state = self.lock();
        // Invites belong to a UUID: the online player's, one known here by that name, or in
        // offline mode the one the name stands for. Only a name nobody used yet waits for the
        // first player who joins with it.
        let resolved = online.clone().or_else(|| {
            store::known_id(&state.worlds, friend)
                .or_else(|| (offline_mode && java_name(friend)).then(|| Uuid::offline(friend)))
                .map(|id| (id, friend.to_owned()))
        });
        let Some(world) = state.worlds.iter_mut().find(|w| w.owner == me.id) else {
            return no_world();
        };
        let already = world
            .invited
            .iter()
            .any(|f| match (f.uuid, resolved.as_ref()) {
                (Some(a), Some((b, _))) => a == *b,
                _ => f.name.eq_ignore_ascii_case(friend),
            });
        if already {
            return err(&["", friend, " is already invited."]);
        }
        if world.invited.len() >= self.settings().max_invites {
            let max = self.settings().max_invites.to_string();
            return err(&["You can invite at most ", &max, " players."]);
        }
        let (uuid, exact) = match &resolved {
            Some((id, name)) => (Some(*id), name.clone()),
            None => (None, friend.to_owned()),
        };
        world.invited.push(Friend {
            name: exact.clone(),
            uuid,
        });
        self.save(&mut state);
        drop(state);
        if online.is_some() {
            let command = format!("/world join {}", me.name);
            let line = note(&["", me.name, " invited you to their world. "]).append(
                Component::text("[Join]")
                    .color(Color::Named(NamedColor::Green))
                    .click(ClickEvent::RunCommand(command.clone()))
                    .hover(HoverEvent::ShowText(Component::text(command))),
            );
            shared.control_by_name(&exact, Control::Chat(line));
        }
        let join = format!("/world join {}", me.name);
        if uuid.is_none() {
            return ok(&[
                "Invited ",
                &exact,
                ". They join with ",
                &join,
                ". Nobody with this name has played here yet: the invite goes to the first \
                 player who joins with it.",
            ]);
        }
        ok(&["Invited ", &exact, ". They join with ", &join, "."])
    }

    /// `/world uninvite <name>`: a friend on the world now goes back to the lobby.
    fn uninvite(&self, shared: &Shared, me: Me<'_>, friend: &str) -> Outcome {
        let online = online_id(shared, friend).map(|(id, _)| id);
        let mut state = self.lock();
        let Some(world) = state.worlds.iter_mut().find(|w| w.owner == me.id) else {
            return no_world();
        };
        let mut removed = Vec::new();
        world.invited.retain(|f| {
            let gone =
                f.name.eq_ignore_ascii_case(friend) || (f.uuid.is_some() && f.uuid == online);
            if gone {
                removed.push(f.clone());
            }
            !gone
        });
        if removed.is_empty() {
            return err(&["", friend, " is not invited."]);
        }
        self.save(&mut state);
        drop(state);
        // Anyone still on the world without an invite is also sent away by the next check.
        let here = server_name(me.id);
        let lobby = self.lobby(shared);
        let on_world = shared.players.lock().ok().and_then(|players| {
            players
                .iter()
                .find(|(id, p)| {
                    p.server.as_deref() == Some(&*here)
                        && removed.iter().any(|f| f.is(**id, &p.name))
                })
                .map(|(_, p)| p.control.clone())
        });
        if let (Some(control), Some(lobby)) = (on_world, lobby) {
            let line = note(&["", me.name, " took back your invite."]);
            let _ = control.try_send(Control::Chat(line));
            let _ = control.try_send(Control::Send(Arc::from(lobby.as_str())));
        }
        ok(&["", friend, " can no longer join your world."])
    }

    /// `/world list`.
    fn list(&self, shared: &Shared, me: Me<'_>) -> Outcome {
        let state = self.lock();
        let running = |w: &World| {
            shared.on_demand.state(&server_name(w.owner)) == crate::ondemand::State::Running
        };
        let gray = |t: &str| Component::text(t).color(Color::Named(NamedColor::Gray));
        let mut out = text::header("Your world");
        match state.worlds.iter().find(|w| w.owner == me.id) {
            None => {
                out = out
                    .append(gray("\nNo world yet: "))
                    .append(text::command("/world", true));
            }
            Some(w) => {
                let (status, color) = if running(w) {
                    ("running", NamedColor::Green)
                } else {
                    ("sleeping", NamedColor::Gray)
                };
                let difficulty = if w.difficulty.is_empty() {
                    "normal"
                } else {
                    &w.difficulty
                };
                let friends: Vec<&str> = w.invited.iter().map(|f| f.name.as_str()).collect();
                let friends = if friends.is_empty() {
                    "nobody".to_owned()
                } else {
                    friends.join(", ")
                };
                out = out
                    .append(gray("\nStatus: "))
                    .append(Component::text(status).color(Color::Named(color)))
                    .append(gray(", difficulty: "))
                    .append(Component::text(difficulty).color(Color::Named(NamedColor::White)))
                    .append(gray("\nInvited: "))
                    .append(Component::text(friends).color(Color::Named(NamedColor::Yellow)));
            }
        }
        let mut guest: Vec<&World> = state
            .worlds
            .iter()
            .filter(|w| w.invited.iter().any(|f| f.is(me.id, me.name)))
            .collect();
        guest.sort_unstable_by(|a, b| a.owner_name.cmp(&b.owner_name));
        if !guest.is_empty() {
            out = out.append(gray("\nYou may join: "));
            for (i, w) in guest.into_iter().enumerate() {
                if i > 0 {
                    out = out.append(gray(", "));
                }
                let color = if running(w) {
                    NamedColor::Green
                } else {
                    NamedColor::Yellow
                };
                out = out.append(
                    Component::text(w.owner_name.clone())
                        .color(Color::Named(color))
                        .click(ClickEvent::RunCommand(format!(
                            "/world join {}",
                            w.owner_name
                        )))
                        .hover(HoverEvent::ShowText(gray("Click to join"))),
                );
            }
        }
        text::reply(out)
    }

    /// `/world difficulty <level>`: saved for the next start and set at once if it runs.
    fn difficulty(&self, shared: &Shared, me: Me<'_>, level: &str) -> Outcome {
        let level = level.to_ascii_lowercase();
        if !DIFFICULTIES.contains(&level.as_str()) {
            return err(&["Use ", "/world difficulty <peaceful|easy|normal|hard>", "."]);
        }
        let mut state = self.lock();
        let Some(world) = state.worlds.iter_mut().find(|w| w.owner == me.id) else {
            return no_world();
        };
        level.clone_into(&mut world.difficulty);
        self.save(&mut state);
        drop(state);
        let name = server_name(me.id);
        if shared.on_demand.state(&name) == crate::ondemand::State::Running
            && let Err(e) = shared
                .on_demand
                .console(&name, &format!("difficulty {level}"))
        {
            log::warn!("Cannot set the difficulty of {name}: {e}");
            return ok(&[
                "Your world's difficulty is ",
                &level,
                " from its next start.",
            ]);
        }
        ok(&["Your world's difficulty is now ", &level, "."])
    }
}

pub(super) fn no_world() -> Outcome {
    err(&["You have no world yet: create it with ", "/world", "."])
}

/// The UUID and exact name of the online player named `name`.
fn online_id(shared: &Shared, name: &str) -> Option<(Uuid, String)> {
    let players = shared.players.lock().ok()?;
    players
        .iter()
        .find(|(_, p)| p.name.eq_ignore_ascii_case(name))
        .map(|(id, p)| (*id, p.name.clone()))
}
