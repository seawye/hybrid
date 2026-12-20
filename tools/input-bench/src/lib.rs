//! Measurement plugin for load tests (`cargo xtask loadtest --plugin tools/input-bench`):
//! listeners on the players' input events (join, quit, chat messages, commands and plugin
//! messages on `bench:ping`) that read another player, which may be in another world, and in
//! commands move the sender where it stands. With `join = "spread"` joining players go to the
//! three dimensions in turn. The numbers of events and of failed calls are logged when the
//! server stops.

#![forbid(unsafe_code)]

use hybrid_plugin::abi::worlds::environment;
use hybrid_plugin::prelude::*;

/// The channel bots send plugin messages on.
const CHANNEL: &str = "bench:ping";

#[derive(Default)]
struct InputBench {
    spread: bool,
    /// The nether and the end, once the worlds exist.
    worlds: Option<[WorldHandle; 2]>,
    /// The online players, for reads of another one.
    online: Vec<Uuid>,
    next: usize,
    events: u64,
    failed: u64,
}

impl InputBench {
    /// Another online player than `player`, in turn.
    fn other(&mut self, player: Uuid) -> Option<Uuid> {
        let count = self.online.len();
        (0..count).find_map(|_| {
            self.next = self.next.wrapping_add(1);
            let other = self.online[self.next % count];
            (other.to_u128() != player.to_u128()).then_some(other)
        })
    }

    /// Counts an event and whether its calls failed.
    fn count(&mut self, ok: bool) {
        self.events += 1;
        if !ok {
            self.failed += 1;
        }
    }

    /// Reads where another player is and its health.
    fn read_other(&mut self, ctx: &Ctx<'_>, player: Uuid) -> Result<()> {
        let Some(other) = self.other(player) else {
            return Ok(());
        };
        let entity = ctx.entity(other);
        entity.location()?;
        entity.get(prop::HEALTH)?;
        Ok(())
    }
}

impl Plugin for InputBench {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let spread = config.string_or("join", "spawn") == "spread";
        load.channel(CHANNEL)?;
        load.on::<event::PlayerJoin>().handle(|bench, ctx, e| {
            let player = e.player();
            let read = bench.read_other(ctx, player);
            bench.online.push(player);
            let target = match (bench.spread, bench.worlds, player.to_u128() % 3) {
                (true, Some([nether, _]), 1) => Some((nether, 0.5, 128.0, 0.5)),
                (true, Some([_, end]), 2) => Some((end, 100.5, 49.0, 0.5)),
                _ => None,
            };
            let moved = target.map_or(Ok(()), |(world, x, y, z)| {
                Player::new(player).move_to(&Location {
                    world,
                    pos: Vec3 { x, y, z },
                    yaw: 0.0,
                    pitch: 0.0,
                })
            });
            bench.count(read.and(moved).is_ok());
            Ok(())
        })?;
        load.on::<event::PlayerLeave>().handle(|bench, ctx, e| {
            let player = e.player();
            bench.online.retain(|p| p.to_u128() != player.to_u128());
            let read = bench.read_other(ctx, player);
            bench.count(read.is_ok());
            Ok(())
        })?;
        load.on::<event::PlayerChat>().handle(|bench, ctx, e| {
            let read = bench.read_other(ctx, e.player());
            bench.count(read.is_ok());
            Ok(())
        })?;
        load.on::<event::PlayerCommand>().handle(|bench, ctx, e| {
            let player = e.player();
            let read = bench.read_other(ctx, player);
            let entity = ctx.entity(player);
            let moved = entity.location().and_then(|at| entity.teleport(&at));
            bench.count(read.and(moved).is_ok());
            Ok(())
        })?;
        load.on::<event::PlayerPluginMessage>()
            .handle(|bench, ctx, e| {
                let read = bench.read_other(ctx, e.player());
                bench.count(read.is_ok());
                Ok(())
            })?;
        Ok(InputBench {
            spread,
            ..InputBench::default()
        })
    }

    fn enable(&mut self, _ctx: &Ctx<'_>) -> Result<()> {
        if self.spread {
            let (mut nether, mut end) = (None, None);
            for world in World::all()? {
                world.info(|info| match info.environment {
                    environment::NETHER => nether = nether.or(Some(world.0)),
                    environment::THE_END => end = end.or(Some(world.0)),
                    _ => {}
                })?;
            }
            self.worlds = nether.zip(end).map(|(nether, end)| [nether, end]);
        }
        hybrid_plugin::info!(
            "input bench: spread {}, worlds {}",
            self.spread,
            self.worlds.is_some()
        );
        Ok(())
    }

    fn disable(&mut self, _ctx: &Ctx<'_>) -> Result<()> {
        hybrid_plugin::info!(
            "input bench: {} events, {} with a failed call",
            self.events,
            self.failed
        );
        Ok(())
    }
}

hybrid_plugin::export_plugin!(InputBench);
