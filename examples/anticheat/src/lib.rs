//! A speed check: every move a player makes is compared with what the server's own physics
//! allow for its state; a player who keeps moving faster is set back and, after repeated
//! violations, kicked. A concurrent plugin: moves arrive on every world at once.

#![forbid(unsafe_code)]

use std::collections::HashMap;

use hybrid_plugin::OwnerLocal;
use hybrid_plugin::abi::players::player_flag;
use hybrid_plugin::prelude::*;

/// Blocks per tick a player may move on the ground while sprinting, with some slack.
const MAX_GROUND: f64 = 0.36;
/// The same in the air (jumps, falls are checked by the server itself).
const MAX_AIR: f64 = 0.65;

struct Speed {
    kick_after: u32,
    violations: OwnerLocal<HashMap<u128, u32>>,
}

impl ConcurrentPlugin for Speed {
    fn load(load: &mut Load<Self, hybrid_plugin::Concurrent>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let kick_after = u32::try_from(config.int("kick-after").unwrap_or(20)).unwrap_or(20);
        load.permission("speed.bypass", PermissionDefault::Op)?;
        load.on::<event::PlayerMove>()
            .ignore_cancelled()
            .handle(|this, ctx, e| {
                let (from, to) = (e.from().pos, e.to().pos);
                let horizontal = (to.x - from.x).hypot(to.z - from.z);
                let state = ctx.player(e.player()).state()?;
                let flying = state.flags & player_flag::FLYING != 0;
                let limit = if state.flags & player_flag::ON_GROUND != 0 {
                    MAX_GROUND
                } else {
                    MAX_AIR
                };
                if flying
                    || horizontal <= limit
                    || Player::new(e.player()).has_permission("speed.bypass")?
                {
                    return Ok(());
                }
                e.cancel();
                let count = this.violations.with(ctx, |v| {
                    let n = v.entry(e.player().to_u128()).or_default();
                    *n += 1;
                    *n
                })?;
                if count >= this.kick_after {
                    Player::new(e.player()).kick(Text::plain("Moving too fast"))?;
                }
                Ok(())
            })?;
        Ok(Speed {
            kick_after,
            violations: OwnerLocal::new(),
        })
    }
}

hybrid_plugin::export_plugin!(concurrent Speed);
