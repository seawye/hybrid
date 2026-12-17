//! Protected regions: no block breaking or placing and no explosion damage inside boxes from
//! the config, unless a player has `protect.bypass`.

#![forbid(unsafe_code)]

use hybrid_plugin::prelude::*;

struct Protect {
    regions: Vec<(BlockPos, BlockPos)>,
}

impl Protect {
    fn protected(&self, pos: BlockPos) -> bool {
        self.regions.iter().any(|(min, max)| {
            (min.x..=max.x).contains(&pos.x)
                && (min.y..=max.y).contains(&pos.y)
                && (min.z..=max.z).contains(&pos.z)
        })
    }

    fn denied(&self, player: Uuid, pos: BlockPos) -> Result<bool> {
        Ok(self.protected(pos) && !Player::new(player).has_permission("protect.bypass")?)
    }
}

fn parse(text: &str) -> Option<BlockPos> {
    let mut parts = text.split(',').map(|p| p.trim().parse::<i32>().ok());
    Some(BlockPos {
        x: parts.next()??,
        y: parts.next()??,
        z: parts.next()??,
    })
}

impl Plugin for Protect {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let mut regions = Vec::new();
        let (mut i, mut found) = (0, true);
        while found {
            found = false;
            if let (Ok(min), Ok(max)) = (
                config.string(&format!("regions.r{i}.min")),
                config.string(&format!("regions.r{i}.max")),
            ) && let (Some(min), Some(max)) = (parse(&min), parse(&max))
            {
                regions.push((min, max));
                found = true;
            }
            i += 1;
        }
        load.permission("protect.bypass", PermissionDefault::Op)?;
        for_block_events(load)?;
        load.on::<event::EntityExplode>().handle(|this, _ctx, e| {
            let blocks = e.blocks().to_vec();
            for (keep, pos) in e.destroy().iter_mut().zip(blocks) {
                if this.protected(pos) {
                    *keep = 0;
                }
            }
            Ok(())
        })?;
        Ok(Protect { regions })
    }
}

fn for_block_events(load: &mut Load<Protect>) -> Result<()> {
    load.on::<event::BlockBreak>()
        .priority(Priority::HIGH)
        .handle(|this, _ctx, e| {
            if this.denied(e.player(), e.pos())? {
                e.cancel();
            }
            Ok(())
        })?;
    load.on::<event::BlockPlace>()
        .priority(Priority::HIGH)
        .handle(|this, _ctx, e| {
            if this.denied(e.player(), e.pos())? {
                e.cancel();
            }
            Ok(())
        })?;
    Ok(())
}

hybrid_plugin::export_plugin!(Protect);
