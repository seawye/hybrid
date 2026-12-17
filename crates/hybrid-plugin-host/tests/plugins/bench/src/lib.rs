//! The plugin of the plugin host's dispatch benchmark (`benches/dispatch.rs`): a block break
//! handler that does nothing (the cost of a dispatch) and a block place handler that makes one
//! upcall, a permission check (a dispatch with one call back into the host).

#![forbid(unsafe_code)]

use hybrid_plugin::prelude::*;

struct Bench;

impl Plugin for Bench {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        load.on::<event::BlockBreak>().handle(|_, _, _| Ok(()))?;
        load.on::<event::BlockPlace>().handle(|_, _, e| {
            if Player::new(e.player()).has_permission("bench.bypass")? {
                e.cancel();
            }
            Ok(())
        })?;
        Ok(Bench)
    }
}

hybrid_plugin::export_plugin!(Bench);
