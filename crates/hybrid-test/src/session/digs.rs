//! Unfinished digs across a segment's checkpoint boundary (see [`super`]).

use hybrid_protocol::packets::play::serverbound::{DigAction, PlayerActionPacket};
use std::collections::BTreeMap;

use serde_json::{Value, json};

/// Older checkpoints omit unfinished digs. Only resume a start followed by a stop at the
/// same block across the boundary. Replaying the start would attack the block twice.
#[derive(Default)]
pub(super) struct PendingDig {
    start: Option<(u64, hybrid_base::BlockPos, u8)>,
    grounded: bool,
    matched: Option<Value>,
}

pub(super) fn checkpoint_digs(players: &[Value]) -> BTreeMap<String, PendingDig> {
    players
        .iter()
        .filter(|p| p["game_mode"] == "survival")
        .filter_map(|p| Some((p["name"].as_str()?.to_owned(), PendingDig::default())))
        .collect()
}

pub(super) fn observe_dig(
    digs: &mut BTreeMap<String, PendingDig>,
    entry: &Value,
    tick: u64,
    boundary: u64,
) {
    use hybrid_protocol::codec::{Decode, Reader};
    if digs.is_empty() {
        return;
    }
    if entry.get("untracked").is_some() {
        for dig in digs.values_mut() {
            *dig = PendingDig::default();
        }
        return;
    }
    let Some(name) = entry["player"]
        .as_str()
        .or_else(|| entry["leave"].as_str())
        .or_else(|| entry["join"].as_str())
    else {
        return;
    };
    let Some(dig) = digs.get_mut(name) else {
        return;
    };
    if dig.matched.is_some() {
        return;
    }
    if entry.get("dimension").is_some()
        || entry.get("leave").is_some()
        || entry.get("join").is_some()
    {
        *dig = PendingDig::default();
        return;
    }
    if tick < boundary
        && entry["packet"]
            .as_str()
            .is_some_and(|p| p.starts_with("move_player_"))
    {
        // Every player move ends with MoveFlags, bit zero is onGround.
        dig.grounded = entry["data"]
            .as_str()
            .and_then(|s| s.chars().next_back()?.to_digit(16))
            .is_some_and(|f| f & 1 != 0);
    }
    if entry["packet"] != "player_action" {
        return;
    }
    let packet = entry["data"]
        .as_str()
        .and_then(crate::trace::unhex)
        .and_then(|b| PlayerActionPacket::decode(&mut Reader::new(&b)).ok());
    let Some(p) = packet else {
        dig.start = None;
        return;
    };
    match p.action {
        DigAction::StartDestroyBlock if tick < boundary => {
            dig.start = Some((tick, p.pos, p.direction));
        }
        DigAction::ChangeDestroyDirection if tick < boundary => {
            if let Some((_, _, face)) = dig.start.as_mut() {
                *face = p.direction;
            }
        }
        DigAction::AbortDestroyBlock | DigAction::StartDestroyBlock => dig.start = None,
        DigAction::StopDestroyBlock => {
            if let Some((start, pos, face)) = dig.start.take()
                && tick >= boundary
                && pos == p.pos
                && let Ok(elapsed) = i32::try_from(boundary - start)
            {
                dig.matched =
                    Some(json!({"pos":[pos.x,pos.y,pos.z],"face":face,"elapsed":elapsed}));
            }
        }
        _ => {}
    }
}

pub(super) fn resume_digs(
    mut digs: BTreeMap<String, PendingDig>,
    players: &mut [Value],
    actions: &mut Vec<Value>,
) {
    let mut ground = Vec::new();
    for player in players {
        let Some(name) = player["name"].as_str().map(str::to_owned) else {
            continue;
        };
        let Some(dig) = digs.remove(&name) else {
            continue;
        };
        match player.get("dig") {
            Some(Value::Null) => {
                if let Some(p) = player.as_object_mut() {
                    p.remove("dig");
                }
                continue;
            }
            Some(_) => {}
            None => match dig.matched {
                Some(state) => player["dig"] = state,
                None => continue,
            },
        }
        // Accepting the harness's join teleport clears onGround before the stop.
        if dig.grounded {
            ground.push(json!({"tick":1,"op":"packet","entity":name,
                "packet":"move_player_status_only","data":"01"}));
        }
    }
    actions.splice(0..0, ground);
}
