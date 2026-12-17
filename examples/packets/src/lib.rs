//! Packets: a listener counts the clientbound packets of each id (shown by `/packetstats`)
//! and another one drops the packets named in the config. Listeners run on the network
//! threads, so the counters are atomics shared with the command.

#![forbid(unsafe_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use hybrid_plugin::abi::network::{packet_id, packet_state};
use hybrid_plugin::network;
use hybrid_plugin::prelude::*;

/// Counters for the packet ids 0..256.
struct Packets {
    counts: Arc<Vec<AtomicU64>>,
}

impl Plugin for Packets {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let counts: Arc<Vec<AtomicU64>> = Arc::new((0..256).map(|_| AtomicU64::new(0)).collect());
        let counter = Arc::clone(&counts);
        network::listen(true, packet_state::PLAY, packet_id::ANY)
            .priority(Priority::MONITOR)
            .handle(move |packet| {
                if let Some(c) = usize::try_from(packet.id())
                    .ok()
                    .and_then(|i| counter.get(i))
                {
                    c.fetch_add(1, Ordering::Relaxed);
                }
                Ok(())
            })?;
        let dropped = config.string_or("drop", "");
        for name in dropped.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            let id = network::packet_id(packet_state::PLAY, true, name)?;
            network::listen(true, packet_state::PLAY, id).handle(|packet| {
                packet.cancel();
                Ok(())
            })?;
        }
        load.command(
            Command::<Self>::literal("packetstats")
                .requires_level(2)
                .executes(|this, _ctx, inv| {
                    let mut top: Vec<(usize, u64)> = this
                        .counts
                        .iter()
                        .enumerate()
                        .map(|(i, c)| (i, c.load(Ordering::Relaxed)))
                        .collect();
                    top.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
                    for (id, count) in top.into_iter().take(5).filter(|(_, c)| *c > 0) {
                        let name = hybrid_plugin::raw::network::packet_name(
                            packet_state::PLAY,
                            0,
                            i32::try_from(id).unwrap_or(0),
                        )?;
                        inv.reply(&text!("<gray>{name}: <white>{count}"))?;
                    }
                    Ok(1)
                }),
        )?;
        Ok(Packets { counts })
    }
}

hybrid_plugin::export_plugin!(Packets);
