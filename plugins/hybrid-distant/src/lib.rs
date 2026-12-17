//! Distant terrain for players with the Distant Horizons client mod: its clients ask for the
//! terrain far beyond the view distance, section by section (4×4 chunks), and this plugin
//! answers from the chunks the world has, loaded or saved. It never loads, generates or
//! changes a chunk: sections nobody generated stay empty, and nothing it does changes what a
//! session replay compares.
//!
//! Work happens on the plugin's own threads ([`service`]), bounded per player and in total;
//! players without the mod cost nothing.

pub mod chunk;
pub mod lod;
mod service;
pub mod wire;

use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use hybrid_plugin::prelude::*;
use hybrid_plugin::{Concurrent, ConcurrentPlugin, Config};

use crate::service::{Service, Settings};
use crate::wire::{CHANNEL, SessionConfig, plan};

/// An integer setting within its bounds; the default (with a warning) otherwise.
fn int(config: Config, key: &str, range: std::ops::RangeInclusive<i32>, default: i32) -> i32 {
    match config.int(key) {
        Ok(v) => match i32::try_from(v) {
            Ok(v) if range.contains(&v) => v,
            _ => {
                hybrid_plugin::warn!(
                    "{key} = {v} is not within {} to {}, using {default}",
                    range.start(),
                    range.end()
                );
                default
            }
        },
        Err(_) => default,
    }
}

fn read_settings(config: Config) -> Settings {
    let count =
        |key: &str, range, default| usize::try_from(int(config, key, range, default)).unwrap_or(1);
    let seconds = int(config, "update-interval", 1..=600, 10);
    Settings {
        session: SessionConfig {
            plan: plan::CHUNKS_ONLY,
            max_request_distance: int(config, "radius", 16..=4096, 256),
            bounds_x: 0,
            bounds_z: 0,
            bounds_radius: 0,
            request_rate: int(config, "requests-per-player", 1..=100, 8),
            updates: config.bool_or("updates", true),
            update_distance: int(config, "update-radius", 16..=4096, 128),
            sync: config.bool_or("sync", true),
            sync_distance: int(config, "radius", 16..=4096, 256),
            sync_rate: int(config, "sync-requests-per-player", 1..=100, 4),
            bandwidth: int(config, "bandwidth", 0..=1_000_000, 500),
        },
        threads: count("threads", 1..=16, 1),
        queue: count("queue", 16..=4096, 64),
        update_interval: Duration::from_secs(u64::from(seconds.unsigned_abs())),
        debug: config.bool_or("debug", false),
    }
}

struct DistantPlugin {
    service: Arc<Service>,
    workers: Mutex<Vec<JoinHandle<()>>>,
}

impl ConcurrentPlugin for DistantPlugin {
    fn load(load: &mut Load<Self, Concurrent>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let service = Arc::new(Service::new(read_settings(config)));
        load.channel(CHANNEL)?;
        load.on::<event::PlayerJoin>().handle(|_this, _ctx, e| {
            // Mod clients send on a channel only once the server announced it.
            let _ = Player::new(e.player()).announce_channels(&[CHANNEL]);
            Ok(())
        })?;
        load.on::<event::PlayerLeave>().handle(|this, _ctx, e| {
            this.service.leave(e.player().to_u128());
            Ok(())
        })?;
        load.on::<event::PlayerPluginMessage>()
            .handle(|this, _ctx, e| {
                if e.channel() == CHANNEL {
                    this.service.message(e.player().to_u128(), e.data());
                }
                Ok(())
            })?;
        load.on::<event::BlockPlace>().handle(|this, _ctx, e| {
            let pos = e.pos();
            this.service.touch(World(e.world()), pos.x >> 4, pos.z >> 4);
            Ok(())
        })?;
        load.on::<event::BlockBreak>().handle(|this, _ctx, e| {
            let pos = e.pos();
            this.service.touch(World(e.world()), pos.x >> 4, pos.z >> 4);
            Ok(())
        })?;
        load.on::<event::ChunksSaved>().handle(|this, _ctx, e| {
            let world = World(e.world());
            for &packed in e.chunks() {
                let x = i32::try_from(packed << 32 >> 32).unwrap_or(0);
                let z = i32::try_from(packed >> 32).unwrap_or(0);
                this.service.touch(world, x, z);
            }
            Ok(())
        })?;
        Ok(DistantPlugin {
            service,
            workers: Mutex::new(Vec::new()),
        })
    }

    fn enable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        let mut workers = self.workers.lock().unwrap_or_else(PoisonError::into_inner);
        for i in 0..self.service.threads() {
            let service = Arc::clone(&self.service);
            #[allow(
                clippy::disallowed_methods,
                reason = "the plugin's own thread: it runs no plugin code of others, and its \
                          frames are small (the chunk reader's depth is bounded)"
            )]
            let worker = std::thread::Builder::new()
                .name(format!("distant-terrain-{i}"))
                .spawn(move || service.work())
                .map_err(|e| Error::new(hybrid_plugin::ErrorCode::Other, e.to_string()))?;
            workers.push(worker);
        }
        Ok(())
    }

    fn disable(&self, _ctx: &Ctx<'_>) -> Result<()> {
        self.service.stop();
        let workers =
            std::mem::take(&mut *self.workers.lock().unwrap_or_else(PoisonError::into_inner));
        for worker in workers {
            let _ = worker.join();
        }
        Ok(())
    }
}

hybrid_plugin::export_plugin!(concurrent DistantPlugin);
