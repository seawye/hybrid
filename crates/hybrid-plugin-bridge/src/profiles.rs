//! `hybrid.players` profiles of any player (`find_known`, `lookup_profile`): online players,
//! the user cache and, in online mode, Mojang's services through the server's cached and
//! rate-limited [`ProfileLookup`](hybrid_net::profiles::ProfileLookup).

use hybrid_abi::players::{KnownPlayer, profile_flag};
use hybrid_abi::{Str, Uuid as AbiUuid, status};
use hybrid_net::profiles::Fetched;
use hybrid_plugin_host::api::{Error, Result};
use hybrid_protocol::types::{GameProfile, Property, Uuid};

use crate::player_list::Uuid as PlayerId;

use super::Services;

/// Now in milliseconds since the Unix epoch.
pub(super) fn now_millis() -> i64 {
    hybrid_platform::time::wall()
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// `find_known`: an online player by name, else one the server's lists know.
pub(super) fn find_known(
    services: &Services,
    name: &str,
    out: &mut dyn FnMut(&KnownPlayer),
) -> Result<()> {
    let global = services.live()?;
    let roster = &global.parts().roster;
    let (uuid, name, last_seen) = if let Some(p) = roster.players.named(name) {
        (p.uuid.0, p.name, now_millis())
    } else {
        let (uuid, name) = roster
            .access
            .find_name(name)
            .ok_or_else(|| Error::not_found("no player of that name is known"))?;
        let seen = roster
            .access
            .known_users()
            .get(&uuid)
            .map_or(0, |(_, seen)| *seen);
        (uuid, name, seen)
    };
    out(&KnownPlayer {
        size: hybrid_abi::size_of::<KnownPlayer>(),
        player: AbiUuid::from_u128(uuid),
        name: Str::new(&name),
        last_seen,
    });
    Ok(())
}

/// A failed request to the services as a status.
fn failed<T>(fetched: &Fetched<T>) -> Error {
    match fetched {
        Fetched::Found(_) | Fetched::Missing => Error::not_found("no account has that profile"),
        Fetched::Limited => Error::new(status::LIMIT, "profile lookups are rate-limited"),
        Fetched::Unavailable => Error::new(status::ERROR, "the profile services do not answer"),
    }
}

/// `lookup_profile`: Paper's `PlayerProfile.complete(textures)`.
pub(super) fn lookup_profile(
    services: &Services,
    may_wait: bool,
    name: &str,
    id: AbiUuid,
    flags: u32,
) -> Result<String> {
    if flags & !(profile_flag::TEXTURES | profile_flag::CACHED) != 0 {
        return Err(Error::invalid("unknown profile flags"));
    }
    let id = Some(id.to_u128()).filter(|id| *id != 0);
    if name.is_empty() && id.is_none() {
        return Err(Error::invalid("a profile lookup needs a name or a UUID"));
    }
    if !name.is_empty() && !hybrid_net::is_valid_player_name(name) {
        return Err(Error::invalid("not a valid player name"));
    }
    let cached = flags & profile_flag::CACHED != 0;
    let textures = flags & profile_flag::TEXTURES != 0;
    if !cached && !may_wait {
        return Err(Error::new(
            status::WRONG_OWNER,
            "a profile lookup waits for the services: call it from a background task or an own thread",
        ));
    }
    let global = services.live()?;
    let roster = &global.parts().roster;
    let lookups = &services.profiles;
    let online_mode = roster.online_mode;
    let online = |id: u128| {
        roster.players.with(PlayerId(id), |p| {
            let props = &p.info.profile.properties;
            (
                p.info.profile.name.clone(),
                props
                    .iter()
                    .map(|q| Property {
                        name: q.name.clone(),
                        value: q.value.clone(),
                        signature: q.signature.clone(),
                    })
                    .collect::<Vec<_>>(),
            )
        })
    };
    // Name to UUID.
    let (id, mut name) = match id {
        Some(id) => (id, (!name.is_empty()).then(|| name.to_owned())),
        None => {
            if let Some(p) = roster.players.named(name) {
                (p.uuid.0, Some(p.name))
            } else if let Some((id, spelled)) = roster.access.find_name(name) {
                (id, Some(spelled))
            } else if !online_mode {
                (Uuid::offline(name).0, Some(name.to_owned()))
            } else {
                match lookups.by_name(name, cached) {
                    Fetched::Found((id, spelled)) => {
                        roster.access.remember_user(id, &spelled);
                        (id, Some(spelled))
                    }
                    Fetched::Unavailable if cached => {
                        return Err(Error::not_found("the server does not know that name"));
                    }
                    other => return Err(failed(&other)),
                }
            }
        }
    };
    let live = online(id);
    if name.is_none() {
        name = live
            .as_ref()
            .map(|(n, _)| n.clone())
            .or_else(|| roster.access.known_users().remove(&id).map(|(n, _)| n));
    }
    // UUID to name and properties.
    let mut properties = live.map(|(_, props)| props);
    if properties.is_none() && online_mode {
        // A request only for what the server lacks: the name, or the skin when asked for.
        let request = !cached && (name.is_none() || textures);
        match lookups.by_id(id, !request) {
            Fetched::Found(profile) => {
                if name.is_none() {
                    roster.access.remember_user(id, &profile.name);
                    name = Some(profile.name);
                }
                properties = Some(profile.properties);
            }
            Fetched::Unavailable | Fetched::Missing if !request => {}
            other => return Err(failed(&other)),
        }
    }
    let name = name.ok_or_else(|| Error::not_found("the server does not know that UUID"))?;
    Ok(profile_json(&GameProfile {
        id: Uuid(id),
        name,
        properties: properties.unwrap_or_default(),
    }))
}

/// The session server's profile JSON with the hyphenated UUID.
fn profile_json(profile: &GameProfile) -> String {
    let properties: Vec<serde_json::Value> = profile
        .properties
        .iter()
        .map(|p: &Property| match &p.signature {
            Some(sig) => serde_json::json!({"name": p.name, "value": p.value, "signature": sig}),
            None => serde_json::json!({"name": p.name, "value": p.value}),
        })
        .collect();
    serde_json::json!({
        "id": profile.id.text().as_str(),
        "name": profile.name,
        "properties": properties,
    })
    .to_string()
}
