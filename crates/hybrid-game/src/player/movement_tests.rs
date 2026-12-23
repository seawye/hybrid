//! Tests of the movement checks.

#![allow(clippy::arithmetic_side_effects, reason = "tests build input by hand")]

use std::cell::Cell;
use std::sync::{Arc, Mutex};

use hybrid_base::BlockPos;
use hybrid_config::MovementRules;
use hybrid_data::block::BlockState;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::serverbound::{MoveFlags, MovePlayerPos, MovePlayerStatusOnly};
use hybrid_protocol::sets::ServerboundPlay;

use super::*;
use crate::mob::physics::{Blocks, Stamp};

/// A stone floor below y 64 (unless `no_floor` is set) and, when `wall` is set, a wall at
/// x 2 (of scaffolding from y 64 up when `scaffolding` is set too); reads are counted.
#[derive(Default)]
struct World {
    wall: Cell<bool>,
    scaffolding: Cell<bool>,
    no_floor: Cell<bool>,
    epoch: Cell<u64>,
    reads: Cell<usize>,
}

impl Blocks for World {
    fn state(&self, pos: BlockPos) -> BlockState {
        self.reads.set(self.reads.get() + 1);
        if self.wall.get() && self.scaffolding.get() && pos.x == 2 && pos.y >= 64 {
            hybrid_data::block::ids::SCAFFOLDING.default_state()
        } else if (pos.y < 64 && !self.no_floor.get()) || (self.wall.get() && pos.x == 2) {
            hybrid_data::block::ids::STONE.default_state()
        } else {
            BlockState::AIR
        }
    }

    fn stamp(&self) -> Option<Stamp> {
        Some(Stamp::new(self.epoch.get(), None))
    }
}

#[derive(Default)]
struct Sink(Mutex<Vec<Vec<u8>>>);

impl PacketSink for Sink {
    fn send_body(&self, body: Vec<u8>) -> bool {
        self.0.lock().unwrap().push(body);
        true
    }
    fn send_shared(&self, packet: &Arc<SharedPacket>) -> bool {
        self.0.lock().unwrap().push(packet.body().to_vec());
        true
    }
    fn close(&self) {}
    fn is_closed(&self) -> bool {
        false
    }
    fn latency_ms(&self) -> u32 {
        0
    }
}

fn rules() -> MovementRules {
    <hybrid_config::WorldRules as hybrid_config::RuleSet>::for_profile(
        hybrid_config::Profile::Vanilla,
    )
    .movement
}

fn ctx<'a>(rules: &'a MovementRules, blocks: &'a dyn Blocks) -> MoveContext<'a> {
    MoveContext {
        runs_normally: true,
        rules,
        no_wrong_move_check: false,
        no_physics: false,
        dims: hybrid_world::entity::Dimensions {
            width: 0.6,
            height: 1.8,
        },
        blocks: Some(blocks),
        movement_check: true,
        too_fast_exempt: false,
        fall_distance: 0.0,
        fly_speed: 0.05,
        staying_on_surface: false,
        elytra_movement_check: true,
        ahead: None,
        allow_flight: true,
        may_fly: false,
        chunks: None,
        sleeping: false,
        fail_move: None,
        solids: None,
        resend_block: None,
    }
}

fn walk(x: f64) -> ServerboundPlay {
    ServerboundPlay::MovePlayerPos(MovePlayerPos {
        x,
        y: 64.0,
        z: 0.5,
        flags: MoveFlags {
            on_ground: true,
            horizontal_collision: false,
        },
    })
}

/// Two moves in one tick, a still one, then one into the wall (when it stands).
fn packets() -> Vec<ServerboundPlay> {
    vec![
        walk(0.8),
        ServerboundPlay::MovePlayerStatusOnly(MovePlayerStatusOnly {
            flags: MoveFlags {
                on_ground: true,
                horizontal_collision: false,
            },
        }),
        walk(1.2),
        walk(1.9),
    ]
}

fn start() -> (Movement, Body) {
    let pos = Vec3::new(0.5, 64.0, 0.5);
    let mut movement = Movement::new(pos);
    movement.mark_client_loaded();
    movement.tick_count = 1;
    let body = Body {
        pos,
        velocity: Vec3::ZERO,
        y_rot: 0.0,
        x_rot: 0.0,
        on_ground: true,
        horizontal_collision: false,
        fall_flying: false,
    };
    (movement, body)
}

/// Handles `packets`' moves (with `ahead`, if given): every body after a move, the moves
/// taken and the packets sent.
fn handle(
    world: &World,
    packets: &[ServerboundPlay],
    ahead: Option<&MovesAhead>,
) -> (Vec<Body>, usize, Vec<Vec<u8>>) {
    let rules = rules();
    let (mut movement, mut body) = start();
    let sink = Sink::default();
    let mut bodies = Vec::new();
    for packet in packets {
        let ctx = MoveContext {
            ahead,
            ..ctx(&rules, world)
        };
        let request = match packet {
            ServerboundPlay::MovePlayerPos(p) => MoveRequest {
                pos: Some(Vec3::new(p.x, p.y, p.z)),
                rot: None,
                on_ground: p.flags.on_ground,
                horizontal_collision: p.flags.horizontal_collision,
            },
            ServerboundPlay::MovePlayerStatusOnly(p) => MoveRequest {
                pos: None,
                rot: None,
                on_ground: p.flags.on_ground,
                horizontal_collision: p.flags.horizontal_collision,
            },
            _ => unreachable!(),
        };
        // One position per client tick.
        movement.client_tick_end();
        movement
            .handle_move(request, &mut body, ctx, &sink)
            .unwrap();
        bodies.push(body);
    }
    let sent = sink.0.into_inner().unwrap();
    (bodies, movement.moves.len(), sent)
}

fn ahead(world: &World, packets: &[ServerboundPlay]) -> MovesAhead {
    let rules = rules();
    let (movement, body) = start();
    let mut out = MovesAhead::default();
    movement.collide_ahead(packets, &body, ctx(&rules, world), &mut out);
    out
}

/// A move into a wall asks the plugins in Paper's order (wrong, then clipped into the wall) with
/// the player's look, and goes where they let it; a creative player's is only clipped.
#[test]
fn plugins_let_a_failed_move_through() {
    use MoveCheck::{Clipped, Wrongly};

    let world = World::default();
    world.wall.set(true);
    let rules = rules();
    let go = |creative: bool, allow: &[MoveCheck]| {
        let asked = Mutex::new(Vec::new());
        let ask = |failed: FailedMove| {
            assert_eq!(failed.from, (Vec3::new(0.5, 64.0, 0.5), 0.0, 0.0));
            assert_eq!(failed.to, (Vec3::new(2.5, 64.0, 0.5), 90.0, 10.0));
            asked.lock().unwrap().push(failed.check);
            (allow.contains(&failed.check), true)
        };
        let (mut movement, mut body) = start();
        let request = MoveRequest {
            pos: Some(Vec3::new(2.5, 64.0, 0.5)),
            rot: Some((90.0, 10.0)),
            on_ground: false,
            horizontal_collision: false,
        };
        let ctx = MoveContext {
            no_wrong_move_check: creative,
            fail_move: Some(&ask),
            ..ctx(&rules, &world)
        };
        movement
            .handle_move(request, &mut body, ctx, &Sink::default())
            .unwrap();
        let through = body.pos.x > 2.0;
        assert_eq!(through, !movement.awaiting_teleport());
        (asked.into_inner().unwrap(), through)
    };
    assert_eq!(go(true, &[]), (vec![Clipped], false));
    assert_eq!(go(true, &[Clipped]), (vec![Clipped], true));
    assert_eq!(go(false, &[]), (vec![Wrongly, Clipped], false));
    assert_eq!(go(false, &[Wrongly]), (vec![Wrongly, Clipped], false));
    assert_eq!(
        go(false, &[Wrongly, Clipped]),
        (vec![Wrongly, Clipped], true)
    );
}

/// The moves handled with their collisions worked out ahead give the same bodies, moves
/// and packets as handled one by one, and read no block while the blocks are unchanged.
#[test]
fn moves_worked_out_ahead_handle_like_serial_ones() {
    for wall in [false, true] {
        let world = World::default();
        world.wall.set(wall);
        let serial = handle(&world, &packets(), None);
        let serial_reads = world.reads.replace(0);
        let ahead = ahead(&world, &packets());
        assert_eq!(ahead.len, 2);
        world.reads.set(0);
        let with_ahead = handle(&world, &packets(), Some(&ahead));
        assert_eq!(serial, with_ahead, "wall {wall}");
        // The first two moves took their answers: fewer blocks were read.
        assert!(world.reads.get() < serial_reads, "wall {wall}");
    }
    // The wall turns the last move back: a teleport goes out.
    let world = World::default();
    world.wall.set(true);
    assert_ne!(handle(&world, &packets(), None).2.len(), 0);
}

/// A block change between working out ahead and handling: the moves collide anew with
/// the changed blocks, as when handled one by one.
#[test]
fn a_block_change_after_working_out_ahead_collides_anew() {
    let world = World::default();
    let packets = [walk(1.2), walk(1.9)];
    let ahead = ahead(&world, &packets);
    world.wall.set(true);
    world.epoch.set(1);
    let serial = handle(&world, &packets, None);
    assert_eq!(serial, handle(&world, &packets, Some(&ahead)));
    // Without the new stamp the old answers would let the player into the wall.
    world.epoch.set(0);
    assert_ne!(serial, handle(&world, &packets, Some(&ahead)));
}

/// A scaffolding at the player's height does not hold it (`CollisionContext.of(player)`:
/// only from above): the move into it is taken, where a stone wall turns it back.
#[test]
fn moves_into_scaffolding_beside_the_player_are_taken() {
    let world = World::default();
    world.wall.set(true);
    world.scaffolding.set(true);
    let packets = [walk(1.2), walk(1.9)];
    let (bodies, _, sent) = handle(&world, &packets, None);
    assert_eq!(bodies.last().map(|b| b.pos.x), Some(1.9));
    assert_eq!(sent.len(), 0, "no packets");
}

/// #365: ten moves of fast creative flight (1.09 blocks per client tick) handled in one
/// server tick that came 500 ms late. Vanilla counts the batch as one packet and teleports
/// the player back ("moved too quickly"); `too-fast-lag-compensation` counts all ten as
/// long as the client sent no more than real time allows.
#[test]
fn lagging_tick_counts_fast_flight_in_real_time() {
    use hybrid_config::Profile;
    for (profile, elapsed_ms, arrives) in [
        (Profile::Vanilla, 500, false),
        (Profile::Balanced, 500, true),
        (Profile::Balanced, 0, false),
    ] {
        let rules =
            <hybrid_config::WorldRules as hybrid_config::RuleSet>::for_profile(profile).movement;
        let world = World::default();
        let (mut movement, mut body) = start();
        body.on_ground = false;
        let sink = Sink::default();
        movement.tick(&body);
        movement.lag_allowance = 0;
        movement.lag_clock = Instant::now().checked_sub(Duration::from_millis(elapsed_ms));
        let target = |i: u32| Vec3::new(0.5 + 1.09 * f64::from(i), 64.0, 0.5);
        for i in 1..=10 {
            movement.client_tick_end();
            let request = MoveRequest {
                pos: Some(target(i)),
                rot: None,
                on_ground: false,
                horizontal_collision: false,
            };
            let ctx = MoveContext {
                blocks: None,
                ..ctx(&rules, &world)
            };
            assert_eq!(
                movement.needs_move_effects(&walk(target(i).x), ctx, false),
                i == 10,
                "apply queued velocity changes at the ten-block boundary"
            );
            movement
                .handle_move(request, &mut body, ctx, &sink)
                .unwrap();
        }
        let expected = if arrives { target(10) } else { target(9) };
        assert_eq!(body.pos, expected, "{profile:?} after {elapsed_ms} ms");
        let sent = sink.0.into_inner().unwrap();
        assert_eq!(
            sent.is_empty(),
            arrives,
            "{profile:?} after {elapsed_ms} ms"
        );
    }
}

/// `movement.too-fast-exempt`: a listed player (by name or UUID) moving 20 blocks in one packet
/// is not teleported back, like Vanilla's singleplayer owner; any other player is.
#[test]
fn too_fast_exempt_players_are_not_lagged_back() {
    let mut rules = rules();
    rules.too_fast_exempt = vec![
        "Owner".to_owned(),
        "00000000-0000-0000-0000-00000000002a".to_owned(),
    ];
    let world = World::default();
    for (name, uuid, exempt) in [
        ("owner", 1, true),
        ("Someone", 42, true),
        ("Someone", 1, false),
    ] {
        let (mut movement, mut body) = start();
        body.on_ground = false;
        let sink = Sink::default();
        movement.tick(&body);
        movement.client_tick_end();
        let target = Vec3::new(20.5, 64.0, 0.5);
        let request = MoveRequest {
            pos: Some(target),
            rot: None,
            on_ground: false,
            horizontal_collision: false,
        };
        let ctx = MoveContext {
            blocks: None,
            too_fast_exempt: rules.too_fast_exempts(name, uuid),
            ..ctx(&rules, &world)
        };
        movement
            .handle_move(request, &mut body, ctx, &sink)
            .unwrap();
        assert_eq!(body.pos == target, exempt, "{name} {uuid}");
        assert_eq!(
            sink.0.into_inner().unwrap().is_empty(),
            exempt,
            "{name} {uuid}"
        );
    }
}

/// #621: like Vanilla, which tests the reported `yDist` kept before the move, a falling
/// player does not float (falling into the void never kicks); rising or hovering does.
#[test]
fn only_moves_that_do_not_fall_float() {
    let rules = rules();
    let world = World::default();
    let (mut movement, mut body) = start();
    let sink = Sink::default();
    for (y, floating) in [(66.0, true), (66.0, true), (65.9, false), (65.0, false)] {
        let ctx = MoveContext {
            allow_flight: false,
            ..ctx(&rules, &world)
        };
        let request = MoveRequest {
            pos: Some(Vec3::new(0.5, y, 0.5)),
            rot: None,
            on_ground: false,
            horizontal_collision: false,
        };
        movement.client_tick_end();
        movement
            .handle_move(request, &mut body, ctx, &sink)
            .unwrap();
        assert_eq!(movement.floating.player, floating, "y {y}");
    }
}

#[test]
fn floating_waits_for_the_teleport_destination_without_another_move() {
    use crate::player::float_tick;
    use hybrid_config::GameMode;

    let rules = rules();
    let sink = Sink::default();
    for (x, y, grounded) in [(1101.5, -60.0, true), (1104.1, -58.0, false)] {
        let mut level = crate::level::tests::flat_level();
        let pos = Vec3::new(x, y, -1.5);
        let id = crate::block::spawner_tests::add_player(&mut level, pos, GameMode::Survival);
        let (mut movement, mut body) = start();
        movement.teleport(&mut body, pos, 0.0, 0.0, &sink);
        movement.reset_position(pos);
        let ack = AcceptTeleportation {
            id: movement.pending_teleport().unwrap().0,
            x,
            y,
            z: pos.z,
            y_rot: 0.0,
            x_rot: 0.0,
        };
        let ctx = MoveContext {
            allow_flight: false,
            ..ctx(&rules, &level)
        };
        movement
            .accept_teleport(&ack, &mut body, ctx, &sink)
            .unwrap();
        let f = &mut movement.floating;
        assert!(f.active());
        let target = BlockPos::containing(x, y, pos.z).chunk();
        if !grounded {
            // The box still reaches into the missing neighbour.
            level.load_chunk(target);
        }
        for _ in 0..100 {
            assert!(f.tick(&float_tick(&level, id).unwrap()).is_none());
        }
        assert!(f.active());
        assert_eq!(f.above_ground_ticks, 0);
        level.load_chunk(BlockPos::new(1101, -60, -2).chunk());
        for _ in 0..80 {
            assert!(f.tick(&float_tick(&level, id).unwrap()).is_none());
        }
        assert_eq!(f.active(), !grounded);
        assert_eq!(
            f.tick(&float_tick(&level, id).unwrap()).is_some(),
            !grounded
        );
    }
}

/// `verticalCollisionBelow` only changes with a move that has a vertical part: a player whose
/// last vertical move collided below keeps standing for still moves even where no block is,
/// a move that lands exactly on a block's top collides with nothing (the reported delta is
/// the free one), and a respawned player starts without a collision below.
#[test]
fn still_moves_keep_the_collision_below_of_the_last_vertical_move() {
    let rules = rules();
    let world = World::default();
    let (mut movement, mut body) = start();
    let sink = Sink::default();
    let mut step = |movement: &mut Movement, y: f64| {
        let ctx = MoveContext {
            allow_flight: false,
            ..ctx(&rules, &world)
        };
        let request = MoveRequest {
            pos: Some(Vec3::new(0.5, y, 0.5)),
            rot: None,
            on_ground: true,
            horizontal_collision: false,
        };
        movement.client_tick_end();
        movement
            .handle_move(request, &mut body, ctx, &sink)
            .unwrap();
        movement.floating.player
    };
    // Up and down onto the floor: the landing reaches the floor without being shortened.
    assert!(!step(&mut movement, 64.5));
    assert!(!step(&mut movement, 64.0));
    assert!(!movement.floating.player_below);
    world.no_floor.set(true);
    // Without the floor the still moves float.
    assert!(step(&mut movement, 64.0));
    // A landing reports falling (no float), then the still moves float again.
    assert!(!step(&mut movement, 63.5));
    assert!(step(&mut movement, 63.5));
    // After a move that collided below, still moves stand even without a block.
    movement.floating.player_below = true;
    assert!(!step(&mut movement, 63.5));
    assert!(!step(&mut movement, 63.5));
    // A move up starts from that collision, then collides with nothing: then they float.
    assert!(!step(&mut movement, 63.75));
    assert!(step(&mut movement, 63.75));
    // A respawned player has nothing below it yet.
    movement.floating.player_below = true;
    movement.floating.respawned();
    assert!(step(&mut movement, 63.75));
}

/// Serves only the chunk at its position.
struct OnlyChunk(hybrid_base::ChunkPos);

impl crate::player::chunks::ChunkSource for OnlyChunk {
    fn chunk_packet(&self, pos: hybrid_base::ChunkPos) -> Option<Arc<SharedPacket>> {
        (pos == self.0).then(|| Arc::new(SharedPacket::new(vec![0])))
    }
}

/// `movement.unsent-chunk-check`: a move into a chunk the client was not sent is held
/// (teleported back, so the client cannot fall through the missing ground) until the
/// chunk went out; spectators are not held, and without the rule the move is accepted.
#[test]
fn moves_into_unsent_chunks_are_held() {
    use crate::player::chunks::PlayerChunks;
    use hybrid_base::ChunkPos;
    let world = World::default();
    let sink = Sink::default();
    let mut chunks = PlayerChunks::new(false);
    chunks.update_view(ChunkPos::new(0, 0), 2, &sink);
    let walk =
        |rules: &MovementRules, chunks: &PlayerChunks, no_physics: bool, x: f64| -> (Body, bool) {
            let (mut movement, mut body) = start();
            let ctx = MoveContext {
                chunks: Some(chunks),
                no_physics,
                ..ctx(rules, &world)
            };
            let request = MoveRequest {
                pos: Some(Vec3::new(x, 64.0, 0.5)),
                rot: None,
                on_ground: true,
                horizontal_collision: false,
            };
            movement
                .handle_move(request, &mut body, ctx, &sink)
                .unwrap();
            (body, movement.awaiting_teleport())
        };
    let vanilla = rules();
    assert!(!vanilla.unsent_chunk_check, "off in the vanilla profile");
    let balanced = <hybrid_config::WorldRules as hybrid_config::RuleSet>::for_profile(
        hybrid_config::Profile::Balanced,
    );
    assert!(
        !balanced.movement.unsent_chunk_check,
        "off in the balanced profile"
    );
    let rules = MovementRules {
        unsent_chunk_check: true,
        ..vanilla
    };
    let start = Vec3::new(0.5, 64.0, 0.5);
    // Nothing sent yet: held, also within the player's own chunk.
    assert_eq!(
        walk(&rules, &chunks, false, 0.8),
        (
            Body {
                pos: start,
                ..start_body()
            },
            true
        )
    );
    // The own chunk went out: moves in it pass, moves into the unsent neighbour are held.
    chunks.send_next_chunks(&OnlyChunk(ChunkPos::new(0, 0)), &sink);
    let (body, held) = walk(&rules, &chunks, false, 0.8);
    assert!(!held);
    assert!((body.pos.x - 0.8).abs() < 1e-9);
    assert_eq!(walk(&rules, &chunks, false, -0.2).0.pos, start);
    // Outside the view: held.
    let mut far = PlayerChunks::new(false);
    far.update_view(ChunkPos::new(40, 40), 2, &sink);
    assert!(walk(&rules, &far, false, 0.8).1);
    // Spectators, and the rule off: accepted.
    assert!(!walk(&rules, &chunks, true, -0.2).1);
    let off = MovementRules {
        unsent_chunk_check: false,
        ..rules.clone()
    };
    assert!(!walk(&off, &chunks, false, -0.2).1);
    // A plugin's refresh of a sent chunk: the client still has it.
    assert!(chunks.resend(ChunkPos::new(0, 0)));
    assert!(!walk(&rules, &chunks, false, 0.8).1);
}

#[test]
fn dimension_change_restarts_only_the_plugins_wait_for_the_client() {
    let (mut movement, _) = start();
    assert_eq!(movement.take_loaded_event(), Some(false));
    // Paper hears of the client loading the new world again; Vanilla's wait stays done.
    movement.start_changing_dimension(false);
    assert!(movement.has_client_loaded());
    movement.mark_client_loaded();
    assert_eq!(movement.take_loaded_event(), Some(false));
    // Without `player_loaded`, the wait ends after the timeout.
    movement.start_changing_dimension(false);
    for _ in 1..CLIENT_LOADED_TIMEOUT {
        movement.tick_client_load_timeout();
    }
    assert_eq!(movement.take_loaded_event(), None);
    movement.tick_client_load_timeout();
    assert_eq!(movement.take_loaded_event(), Some(true));
    movement.mark_client_loaded();
    assert_eq!(movement.take_loaded_event(), None);
}

/// With Paper plugins a change of dimension protects the player until its client has loaded the
/// new world, at most [`CLIENT_LOADED_TIMEOUT`] ticks, however often the client reports it.
#[test]
fn dimension_change_waits_for_the_client_with_paper_plugins() {
    let (mut movement, _) = start();
    movement.take_loaded_event();
    movement.start_changing_dimension(true);
    assert!(!movement.has_client_loaded());
    movement.mark_client_loaded();
    assert!(movement.has_client_loaded());
    assert_eq!(movement.take_loaded_event(), Some(false));
    // A client that never reports it: the wait ends with the timeout and does not start again.
    movement.start_changing_dimension(true);
    for _ in 1..CLIENT_LOADED_TIMEOUT {
        movement.tick_client_load_timeout();
        assert!(!movement.has_client_loaded());
    }
    movement.tick_client_load_timeout();
    assert!(movement.has_client_loaded());
    assert_eq!(movement.take_loaded_event(), Some(true));
    movement.mark_client_loaded();
    movement.tick_client_load_timeout();
    assert!(movement.has_client_loaded());
    assert_eq!(movement.take_loaded_event(), None);
}

/// A plugin heals a dead player before its respawn request arrives: the request is refused
/// and the player waits for a respawn (no use, input or attack) until a change of dimension
/// ends the wait, as in Paper.
#[test]
fn dimension_change_ends_the_wait_for_a_respawn() {
    let (mut movement, _) = start();
    movement.mark_client_unloaded();
    assert!(!movement.has_client_loaded());
    movement.tick_client_load_timeout();
    assert!(!movement.has_client_loaded());
    movement.start_changing_dimension(false);
    assert!(movement.has_client_loaded());
}

/// The server moved the player on since the teleport the client accepts: a passenger stays with
/// its vehicle and only turns, any other player goes back to the target. Neither reads the
/// blocks on the way in between.
#[test]
fn a_late_accepted_teleport_starts_at_its_target() {
    let rules = rules();
    for passenger in [true, false] {
        let world = World::default();
        let sink = Sink::default();
        let (mut movement, mut body) = start();
        let target = body.pos;
        movement.teleport(&mut body, target, 0.0, 0.0, &sink);
        let now = Vec3::new(400.5, 90.0, 300.5);
        body.pos = now;
        movement.passenger = passenger;
        movement.reset_position(now);
        let ack = AcceptTeleportation {
            id: movement.pending_teleport().unwrap().0,
            x: now.x,
            y: now.y,
            z: now.z,
            y_rot: 90.0,
            x_rot: 10.0,
        };
        movement
            .accept_teleport(&ack, &mut body, ctx(&rules, &world), &sink)
            .unwrap();
        assert_eq!(world.reads.get(), 0);
        assert_eq!(body.pos, if passenger { now } else { target });
        assert_eq!(movement.awaiting_teleport(), !passenger);
        assert_eq!(body.y_rot, if passenger { 90.0 } else { 0.0 });
    }
}

fn start_body() -> Body {
    start().1
}

#[test]
fn elevated_fly_speed_scales_too_fast_limit() {
    let rules = rules();
    let world = World::default();
    let sink = Sink::default();

    // At default fly_speed (0.05), a 20-block jump in one tick fails moved-too-quickly (400 > 100).
    let (mut mv_default, mut body_default) = start();
    let base_ctx = MoveContext {
        no_wrong_move_check: true,
        no_physics: true,
        ..ctx(&rules, &world)
    };
    mv_default
        .handle_move(
            MoveRequest {
                pos: Some(Vec3::new(20.5, 64.0, 0.5)),
                rot: None,
                on_ground: false,
                horizontal_collision: false,
            },
            &mut body_default,
            base_ctx,
            &sink,
        )
        .unwrap();
    assert!(
        (body_default.pos.x - 0.5).abs() < 1e-9,
        "default fly_speed should rubberband 20-block jump"
    );

    // At elevated fly_speed (0.25 = 5x Vanilla), limit scales to 100 * 25 = 2500, allowing 20-block move.
    let (mut mv_fast, mut body_fast) = start();
    let fast_ctx = MoveContext {
        fly_speed: 0.25,
        ..base_ctx
    };
    mv_fast
        .handle_move(
            MoveRequest {
                pos: Some(Vec3::new(20.5, 64.0, 0.5)),
                rot: None,
                on_ground: false,
                horizontal_collision: false,
            },
            &mut body_fast,
            fast_ctx,
            &sink,
        )
        .unwrap();
    assert!(
        (body_fast.pos.x - 20.5).abs() < 1e-9,
        "elevated fly_speed should allow 20-block move without rubberband"
    );
}

#[test]
fn vehicle_moves_of_a_tick_count_from_its_first() {
    let (mut movement, body) = start();
    let mut ids = hybrid_base::slot_map::SlotMap::default();
    let (boat, pig): (hybrid_world::entity::EntityId, _) = (ids.insert(()), ids.insert(()));
    let at = |x: f64| Vec3::new(x, 64.0, 0.0);
    assert_eq!(movement.vehicle_way(boat, at(0.0), at(9.0)), 81.0);
    assert_eq!(movement.vehicle_way(boat, at(9.0), at(18.0)), 324.0);
    // Another vehicle and the next tick start anew.
    assert_eq!(movement.vehicle_way(pig, at(9.0), at(18.0)), 81.0);
    movement.tick(&body);
    assert_eq!(movement.vehicle_way(pig, at(18.0), at(27.0)), 81.0);
}
