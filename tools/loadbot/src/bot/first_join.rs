//! `--first-join`: how long a starting server takes until its first player is in the world.
//!
//! Started before the server, it tries to join (and, beside that, to read the server list
//! entry) every [`RETRY`] until both work, and prints the Unix times of what it saw as one JSON
//! line:
//!
//! - `status`: the first answer to a server list ping (with the version it names);
//! - `in_world`: the player has its position and the chunk it stands in with all eight around
//!   it, which a client needs to draw the ground and let the player walk;
//! - `full_view`: every chunk within the view distance (a circle) has arrived.
//!
//! A login the server accepts but does not answer yet stays open, as a player's would, and is
//! only given up after [`READ_TIMEOUT`], the client's own limit.

use std::collections::{BTreeMap, HashSet};
use std::hash::BuildHasherDefault;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hybrid_protocol::Decode;
use hybrid_protocol::codec::Encode;
use hybrid_protocol::codec::Reader;
use hybrid_protocol::ids;
use hybrid_protocol::packets::handshake::{Intent, Intention};
use hybrid_protocol::packets::play::clientbound::PlayerPosition;
use hybrid_protocol::packets::play::serverbound::{
    AcceptTeleportation, ChunkBatchReceived, PlayerLoaded,
};
use hybrid_protocol::packets::status::{StatusRequest, StatusResponse};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::time::{sleep, timeout};

use super::{Action, BotResult, Conn, body, connect_from};
use crate::{ChunkHasher, Config, Metrics};

type Chunks = HashSet<(i32, i32), BuildHasherDefault<ChunkHasher>>;

/// Pause between two attempts: the most a result can be late by.
const RETRY: Duration = Duration::from_millis(5);
/// The client drops a connection that sends nothing for this long.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest wait for one server list answer.
const STATUS_TIMEOUT: Duration = Duration::from_secs(1);
/// Longest wait for the whole view once the player is in the world.
const VIEW_TIMEOUT: Duration = Duration::from_secs(60);
/// How the error of an attempt starts that found no open port.
const NO_CONNECTION: &str = "connect: ";

fn unix_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// Runs until the player had its whole view or `limit` is over; the times seen until then.
pub async fn run(config: &Config, limit: Duration) -> Value {
    let (status, join) = tokio::join!(
        timeout(limit, first_status(config)),
        timeout(limit, first_join(config))
    );
    let mut out = join.unwrap_or_else(|_| json!({"error": "nobody could join in time"}));
    if let Ok((at, info)) = status {
        out["status"] = json!(at);
        out["version"] = info["version"]["name"].clone();
        out["protocol"] = info["version"]["protocol"].clone();
    }
    out
}

/// Attempt `n` comes from its own loopback address: retries are no reason for a server to
/// throttle the player.
async fn connect(config: &Config, n: u64) -> BotResult<TcpStream> {
    let stream = match config.host.parse::<Ipv4Addr>() {
        Ok(host) if host.is_loopback() => connect_from(host, config.port, n % 250).await,
        _ => TcpStream::connect((config.host.as_str(), config.port)).await,
    }
    .map_err(|e| format!("{NO_CONNECTION}{e}"))?;
    stream
        .set_nodelay(true)
        .map_err(|e| format!("nodelay: {e}"))?;
    Ok(stream)
}

async fn first_status(config: &Config) -> (f64, Value) {
    let mut n = 0;
    loop {
        if let Ok(Ok(found)) = timeout(STATUS_TIMEOUT, status(config, n)).await {
            return found;
        }
        n += 1;
        sleep(RETRY).await;
    }
}

async fn status(config: &Config, n: u64) -> BotResult<(f64, Value)> {
    let mut conn = Conn::new(connect(config, n).await?, Arc::new(Metrics::default()));
    conn.queue(&Intention {
        protocol_version: hybrid_protocol::PROTOCOL_VERSION,
        host: config.host.clone(),
        port: config.port,
        intent: Intent::Status,
    })?;
    conn.queue(&StatusRequest)?;
    conn.flush().await?;
    let frame = conn.next_frame().await?;
    let at = unix_now();
    let mut r = Reader::new(&frame);
    r.varint().map_err(|e| format!("status: {e}"))?;
    let answer = StatusResponse::decode(&mut r).map_err(|e| format!("status: {e}"))?;
    let info = serde_json::from_str(&answer.json).map_err(|e| format!("status: {e}"))?;
    Ok((at, info))
}

async fn first_join(config: &Config) -> Value {
    let mut refused = BTreeMap::<String, u64>::new();
    let (mut n, mut accepted) = (0, 0);
    loop {
        let from = unix_now();
        let mut seen = Seen::default();
        let error = join(config, n, &mut seen).await.err();
        accepted += u64::from(!error.as_ref().is_some_and(|e| e.starts_with(NO_CONNECTION)));
        if let Some(at) = seen.in_world {
            return json!({
                "in_world": at,
                "full_view": seen.full_view,
                "login_from": from,
                "logins": accepted,
                "refused": refused,
            });
        }
        if let Some(e) = error.filter(|e| !e.starts_with(NO_CONNECTION)) {
            *refused.entry(e).or_default() += 1;
        }
        n += 1;
        sleep(RETRY).await;
    }
}

#[derive(Default)]
struct Seen {
    in_world: Option<f64>,
    full_view: Option<f64>,
}

/// One attempt: login, then the play packets a client must answer until the whole view is there.
async fn join(config: &Config, n: u64, seen: &mut Seen) -> BotResult<()> {
    let silent = |_| "the server did not answer".to_owned();
    let mut conn = Conn::new(connect(config, n).await?, Arc::new(Metrics::default()));
    timeout(
        READ_TIMEOUT,
        conn.login(&format!("{}00000", config.prefix), config, None),
    )
    .await
    .map_err(silent)??;
    let mut pos: Option<(f64, f64)> = None;
    let mut loaded = Chunks::default();
    let mut actions = Vec::new();
    let view = i32::from(config.view_distance.max(1));
    loop {
        let wait = match seen.in_world {
            Some(at) => {
                VIEW_TIMEOUT.saturating_sub(Duration::from_secs_f64((unix_now() - at).max(0.0)))
            }
            None => READ_TIMEOUT,
        };
        timeout(wait, conn.stream.readable())
            .await
            .map_err(silent)?
            .map_err(|e| format!("read: {e}"))?;
        conn.fill()?;
        conn.drain_play(&mut actions, false, false)?;
        for action in actions.drain(..) {
            answer(&mut conn, &mut pos, &mut loaded, action)?;
        }
        if let Some((x, z)) = pos {
            let (cx, cz) = ((x / 16.0).floor() as i32, (z / 16.0).floor() as i32);
            if seen.in_world.is_none() && surrounded(&loaded, (cx, cz), 1, |_, _| true) {
                seen.in_world = Some(unix_now());
                conn.queue(&PlayerLoaded)?;
            }
            if surrounded(&loaded, (cx, cz), view, |dx, dz| {
                dx * dx + dz * dz <= view * view
            }) {
                seen.full_view = Some(unix_now());
                return Ok(());
            }
        }
        conn.flush().await?;
    }
}

/// Whether every chunk within `reach` of `center` that `counts` (by its offset) is there.
fn surrounded(
    loaded: &Chunks,
    (cx, cz): (i32, i32),
    reach: i32,
    counts: impl Fn(i32, i32) -> bool,
) -> bool {
    (-reach..=reach).all(|dz| {
        (-reach..=reach).all(|dx| !counts(dx, dz) || loaded.contains(&(cx + dx, cz + dz)))
    })
}

fn answer(
    conn: &mut Conn,
    pos: &mut Option<(f64, f64)>,
    loaded: &mut Chunks,
    action: Action,
) -> BotResult<()> {
    match action {
        Action::KeepAlive(id) => {
            let mut b = body(ids::play::serverbound::KEEP_ALIVE);
            id.encode(&mut b);
            conn.queue_body(&b)
        }
        Action::Ping(id) => {
            let mut b = body(ids::play::serverbound::PONG);
            id.encode(&mut b);
            conn.queue_body(&b)
        }
        Action::Teleport(PlayerPosition {
            teleport_id,
            change,
            ..
        }) => {
            // The position of a join is absolute.
            let p = change.position;
            *pos = Some((p.x, p.z));
            conn.queue(&AcceptTeleportation {
                id: teleport_id,
                x: p.x,
                y: p.y,
                z: p.z,
                y_rot: change.y_rot,
                x_rot: change.x_rot,
            })
        }
        Action::BatchFinished => conn.queue(&ChunkBatchReceived {
            desired_chunks_per_tick: 64.0,
        }),
        Action::Chunk(x, z, _) => {
            loaded.insert((x, z));
            Ok(())
        }
        Action::Forget(x, z) => {
            loaded.remove(&(x, z));
            Ok(())
        }
        Action::Disconnect(reason, _) => Err(format!("kicked: {reason}")),
        _ => Ok(()),
    }
}
