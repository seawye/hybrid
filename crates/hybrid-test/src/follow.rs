//! Whether the players of a session replay follow their recorded moves (`"follow_moves":
//! true`, set by [`crate::session`]).
//!
//! A server takes a client's move as it is (`absSnapTo`) unless it rejects it (moved too
//! quickly, moved wrongly, into a block): then it teleports the player back. A replayed player
//! whose moves the server keeps rejecting, because the replay lost something the real session
//! had (a block the player mined, the held item that mined it), stands still or walks
//! elsewhere while the recording walks on, and a comparison from there on compares a session
//! that never happened. [`stray`] finds that in Vanilla's trace: a player whose position stays
//! off its recorded moves for [`STRAY_MOVES`] moves in a row. Single rejected moves (a server
//! teleport the client acknowledged later) do not count.

use std::collections::BTreeMap;
use std::fmt;

use serde_json::Value;

use crate::trace::Trace;

/// The scenario key that asks for the check.
pub const FOLLOW_MOVES: &str = "follow_moves";
/// Blocks a player's position may be off the position of its move in that tick.
pub const TOLERANCE: f64 = 0.01;
/// Moves in a row off their recorded position that make a replay stray (one second of
/// walking).
pub const STRAY_MOVES: u32 = 20;

/// The client's move packets whose position the server takes as it is.
const PLAYER_MOVES: &[&str] = &["move_player_pos", "move_player_pos_rot"];

/// A player that did not follow its recorded moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Stray {
    pub player: String,
    /// The tick of the first move it did not follow.
    pub tick: u32,
    /// Where it was then, and where the move put it in the recording.
    pub at: Option<[f64; 3]>,
    pub recorded: [f64; 3],
    /// The most blocks it was off in the [`STRAY_MOVES`] moves.
    pub off: f64,
}

impl fmt::Display for Stray {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some([x, y, z]) = self.at else {
            return write!(
                f,
                "{} does not follow its recorded moves from tick {} on: player missing from the replay during recorded movement",
                self.player, self.tick
            );
        };
        let [rx, ry, rz] = self.recorded;
        write!(
            f,
            "{} does not follow its recorded moves from tick {} on: {STRAY_MOVES} moves in a \
             row off by up to {:.3} blocks (at {x:.3} {y:.3} {z:.3} instead of {rx:.3} {ry:.3} \
             {rz:.3}); the server rejected them, the replay lost what the session had there",
            self.player, self.tick, self.off
        )
    }
}

/// The first player (by tick) of `scenario` that strays from its recorded moves in `trace`;
/// `None` for a scenario without [`FOLLOW_MOVES`].
pub fn stray(scenario: &Value, trace: &Trace) -> Option<Stray> {
    if !scenario[FOLLOW_MOVES].as_bool().unwrap_or(false) {
        return None;
    }
    // The last recorded position of each player's moves per tick.
    let mut moves: BTreeMap<&str, BTreeMap<u32, [f64; 3]>> = BTreeMap::new();
    for a in scenario["actions"].as_array().into_iter().flatten() {
        let (Some(player), Some(packet), Some(data), Some(tick)) = (
            a["entity"].as_str(),
            a["packet"].as_str(),
            a["data"].as_str(),
            a["tick"].as_u64().and_then(|t| u32::try_from(t).ok()),
        ) else {
            continue;
        };
        if PLAYER_MOVES.contains(&packet)
            && let Some(p) = crate::session::leading_position(data)
        {
            moves.entry(player).or_default().insert(tick, clamped(p));
        }
    }
    moves
        .into_iter()
        .filter_map(|(player, moves)| player_stray(player, &moves, trace))
        .min_by_key(|s| s.tick)
}

/// Damage that a mob's or a projectile's own random decides (its aim, spread, path, attack
/// timing, fuse). A recording without `entity_seed` (a server that does not seed entities)
/// gives the replayed entities other randoms, and the mobs its server spawned are not spawned
/// in the replay, so such a hit lands elsewhere or not at all.
const ENTITY_RANDOM_DAMAGE: &[&str] = &[
    "minecraft:arrow",
    "minecraft:dragon_breath",
    "minecraft:ender_pearl",
    "minecraft:fireball",
    "minecraft:fireworks",
    "minecraft:indirect_magic",
    "minecraft:mob_attack",
    "minecraft:mob_attack_no_aggro",
    "minecraft:mob_projectile",
    "minecraft:player_explosion",
    "minecraft:sonic_boom",
    "minecraft:spear",
    "minecraft:spit",
    "minecraft:sting",
    "minecraft:thrown",
    "minecraft:trident",
    "minecraft:unattributed_fireball",
    "minecraft:wind_charge",
    "minecraft:wither_skull",
];

/// Whether a recorded damage entry holds a hit of [`ENTITY_RANDOM_DAMAGE`].
fn entity_random_damage(entry: &Value) -> bool {
    entry["damage"].as_array().into_iter().flatten().any(|d| {
        d[0].as_str()
            .is_some_and(|kind| ENTITY_RANDOM_DAMAGE.contains(&kind))
    })
}

/// Recorded outcomes are assertions against Vanilla, never inputs that force a hit or teleport.
/// Without a recorded `entity_seed` a player's health is not checked from its first
/// [`ENTITY_RANDOM_DAMAGE`] on: the replay cannot reproduce that hit. Respawns still are.
pub fn encounter_mismatch(scenario: &Value, trace: &Trace) -> Option<(u32, String)> {
    let seeded = scenario["entity_seed"].is_i64();
    let mut unreplayable: Vec<&str> = Vec::new();
    for entry in scenario["encounters"].as_array()? {
        let tick = u32::try_from(entry["tick"].as_u64()?).ok()?;
        let player = entry["player"].as_str()?;
        if !seeded && entry["health"].is_number() && entity_random_damage(entry) {
            unreplayable.push(player);
        }
        let entity = player_at(trace, tick, player);
        if let Some(pos) = crate::session::vec3(&entry["pos"]) {
            let at = entity.map(|e| e.pos);
            if !at.is_some_and(|p| (0..3).all(|i| (p[i] - pos[i]).abs() <= TOLERANCE)) {
                return Some((
                    tick,
                    format!("{player} respawn at tick {tick}: {at:?}, recorded {pos:?}"),
                ));
            }
        } else if let Some(health) = entry["health"].as_f64()
            && !unreplayable.contains(&player)
        {
            let hp = entity
                .and_then(|e| e.detail.as_ref()?.get("hp"))
                .and_then(crate::trace::EntityObs::float_bits)
                .map(f64::from);
            if hp != Some(health) {
                return Some((
                    tick,
                    format!(
                        "{player} after {} at tick {tick}: health {hp:?}, recorded {health}",
                        entry["damage"]
                    ),
                ));
            }
        }
    }
    None
}

fn player_at<'a>(trace: &'a Trace, tick: u32, player: &str) -> Option<&'a crate::trace::EntityObs> {
    let i = trace.frames.binary_search_by_key(&tick, |f| f.tick).ok()?;
    trace.frames[i]
        .entities
        .iter()
        .find(|e| e.name() == Some(player))
}

/// The first stray of `player` with the recorded `moves` in `trace`.
fn player_stray(player: &str, moves: &BTreeMap<u32, [f64; 3]>, trace: &Trace) -> Option<Stray> {
    let mut run: Option<Stray> = None;
    let mut count = 0;
    for (&tick, &recorded) in moves {
        let at = player_at(trace, tick, player).map(|e| e.pos);
        let off = at.map_or(0.0, |at| {
            (0..3).fold(0.0_f64, |m, i| m.max((at[i] - recorded[i]).abs()))
        });
        // After an early death the player can disappear from the trace while the
        // recording still moves. Those moves were rejected too.
        if at.is_some() && off <= TOLERANCE {
            (run, count) = (None, 0);
            continue;
        }
        count += 1;
        let s = run.get_or_insert(Stray {
            player: player.to_owned(),
            tick,
            at,
            recorded,
            off,
        });
        s.off = s.off.max(off);
        if count >= STRAY_MOVES {
            return run;
        }
    }
    None
}

/// `p` clamped like Vanilla's `handlePlayerPositionChange` (`clampHorizontal`,
/// `clampVertical`).
fn clamped(p: [f64; 3]) -> [f64; 3] {
    const HORIZONTAL: f64 = 3.0e7;
    const VERTICAL: f64 = 2.0e7;
    [
        p[0].clamp(-HORIZONTAL, HORIZONTAL),
        p[1].clamp(-VERTICAL, VERTICAL),
        p[2].clamp(-HORIZONTAL, HORIZONTAL),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trace::{EntityObs, Frame};
    use hybrid_base::BlockPos;
    use serde_json::json;

    /// A replay of `ticks` moves one block a tick along x, and its trace where the player
    /// stands still from tick `stuck` on.
    fn replay(ticks: u32, stuck: u32) -> (Value, Trace) {
        let x = |t: u32| f64::from(t.min(stuck));
        let actions: Vec<Value> = (1..=ticks)
            .map(|t| {
                let mut data = String::new();
                for c in [f64::from(t), 64.0, 0.5] {
                    data.extend(c.to_be_bytes().iter().map(|b| format!("{b:02x}")));
                }
                data.push_str("01");
                json!({"tick": t, "op": "packet", "entity": "p0",
                       "packet": "move_player_pos", "data": data})
            })
            .collect();
        let mut trace = Trace::new(BlockPos::default(), BlockPos::default());
        trace.frames = (0..=ticks)
            .map(|t| {
                let mut detail = serde_json::Map::new();
                detail.insert("name".to_owned(), json!("p0"));
                Frame {
                    tick: t,
                    entities: vec![EntityObs {
                        kind: "minecraft:player".to_owned(),
                        pos: [x(t), 64.0, 0.5],
                        motion: [0.0; 3],
                        detail: Some(detail),
                    }],
                    ..Frame::default()
                }
            })
            .collect();
        (json!({FOLLOW_MOVES: true, "actions": actions}), trace)
    }

    #[test]
    fn a_player_stuck_for_a_second_strays_from_its_first_rejected_move() {
        let (scenario, trace) = replay(100, 40);
        let stray = stray(&scenario, &trace).expect("strays");
        assert_eq!((stray.player.as_str(), stray.tick), ("p0", 41));
        assert_eq!(stray.at, Some([40.0, 64.0, 0.5]));
        assert_eq!(stray.recorded, [41.0, 64.0, 0.5]);
        let mut missing = trace;
        for frame in &mut missing.frames[41..] {
            frame.entities.clear();
        }
        let absent = super::stray(&scenario, &missing).expect("missing player");
        assert_eq!((absent.tick, absent.at), (41, None));
    }

    #[test]
    fn damage_and_respawn_must_match_even_without_another_move() {
        let (mut scenario, mut trace) = replay(2, 2);
        scenario["entity_seed"] = json!(7);
        scenario["encounters"] = json!([
            {"tick": 1, "player": "p0", "health": 0.0, "damage": [["minecraft:mob_attack", 3.0]]},
            {"tick": 2, "player": "p0", "pos": [2.0, 64.0, 0.5]}
        ]);
        trace.frames[1].entities[0]
            .detail
            .as_mut()
            .expect("player")
            .insert("hp".into(), json!(0));
        assert_eq!(encounter_mismatch(&scenario, &trace), None);
        trace.frames[2].entities[0].pos[0] += 1.0;
        assert_eq!(encounter_mismatch(&scenario, &trace).map(|m| m.0), Some(2));
        trace.frames[1].entities.clear();
        assert_eq!(encounter_mismatch(&scenario, &trace).map(|m| m.0), Some(1));
    }

    #[test]
    fn unseeded_mob_hits_end_the_health_check_but_not_the_respawn_check() {
        let (mut scenario, mut trace) = replay(3, 3);
        scenario["encounters"] = json!([
            {"tick": 1, "player": "p0", "health": 17.0, "damage": [["minecraft:mob_attack", 3.0]]},
            {"tick": 2, "player": "p0", "health": 13.0, "damage": [["minecraft:fall", 4.0]]},
            {"tick": 3, "player": "p0", "pos": [3.0, 64.0, 0.5]}
        ]);
        assert_eq!(encounter_mismatch(&scenario, &trace), None);
        trace.frames[3].entities[0].pos[0] += 1.0;
        assert_eq!(encounter_mismatch(&scenario, &trace).map(|m| m.0), Some(3));
        scenario["encounters"][0]["damage"] = json!([["minecraft:fall", 3.0]]);
        assert_eq!(encounter_mismatch(&scenario, &trace).map(|m| m.0), Some(1));
    }

    #[test]
    fn short_rejections_and_unflagged_scenarios_pass() {
        let (scenario, trace) = replay(40 + STRAY_MOVES - 1, 40);
        assert_eq!(
            stray(&scenario, &trace),
            None,
            "fewer moves than STRAY_MOVES"
        );
        let (mut scenario, trace) = replay(100, 40);
        scenario[FOLLOW_MOVES] = json!(false);
        assert_eq!(stray(&scenario, &trace), None, "not asked for");
    }
}
