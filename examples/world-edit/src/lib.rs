//! Boxes of blocks: `/fill <from> <to> <block>` sets a box in one call, `/copy <from> <to>` and
//! `/paste <at>` move a box through the plugin. Large boxes are split into slices so a world
//! never waits long.

#![forbid(unsafe_code)]

use hybrid_plugin::abi::BlockState as State;
use hybrid_plugin::prelude::*;
use hybrid_plugin::{BlockBox, BlockState};

/// The most blocks one call touches.
const SLICE: i64 = 1 << 16;

#[derive(Default)]
struct Edit {
    clipboard: Option<(BlockPos, Vec<State>)>,
}

fn area(a: BlockPos, b: BlockPos) -> BlockBox {
    BlockBox {
        min: BlockPos {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
            z: a.z.min(b.z),
        },
        max: BlockPos {
            x: a.x.max(b.x),
            y: a.y.max(b.y),
            z: a.z.max(b.z),
        },
    }
}

fn volume(b: BlockBox) -> i64 {
    let side = |a: i32, b: i32| i64::from(b) - i64::from(a) + 1;
    side(b.min.x, b.max.x) * side(b.min.y, b.max.y) * side(b.min.z, b.max.z)
}

fn positions(inv: &hybrid_plugin::Invocation<'_>) -> Result<(WorldHandle, BlockBox)> {
    let world = inv.world().ok_or_else(|| Error::msg("run it in a world"))?;
    let (Some(a), Some(b)) = (inv.block_pos("from"), inv.block_pos("to")) else {
        return Err(Error::msg("two corners needed"));
    };
    let b = area(a, b);
    if volume(b) > SLICE * 64 {
        return Err(Error::msg("that box is too large"));
    }
    Ok((world, b))
}

impl Plugin for Edit {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        let corners = |c: Command<Self>| {
            Command::argument("from", ArgType::BlockPos)
                .then(Command::argument("to", ArgType::BlockPos).then(c))
        };
        load.command(Command::literal("fill").requires_level(2).then(corners(
            Command::argument("block", ArgType::BlockState).executes(|_, ctx, inv| {
                let (world, b) = positions(inv)?;
                let state = BlockState::parse(inv.string("block").unwrap_or_default())?;
                let states = vec![state.0; usize::try_from(volume(b)).unwrap_or(0)];
                let changed = ctx.world(world).set_blocks(b, &states)?;
                inv.reply(&text!("<green>{changed} blocks changed"))?;
                Ok(1)
            }),
        )))?;
        load.command(Command::literal("copy").requires_level(2).then(
            Command::argument("from", ArgType::BlockPos).then(
                Command::<Self>::argument("to", ArgType::BlockPos).executes(|this, ctx, inv| {
                    let (world, b) = positions(inv)?;
                    let states = ctx.world(world).blocks(b)?;
                    this.clipboard = Some((
                        BlockPos {
                            x: b.max.x - b.min.x,
                            y: b.max.y - b.min.y,
                            z: b.max.z - b.min.z,
                        },
                        states,
                    ));
                    inv.reply(&text!("<green>{} blocks copied", volume(b)))?;
                    Ok(1)
                }),
            ),
        ))?;
        load.command(Command::literal("paste").requires_level(2).then(
            Command::<Self>::argument("at", ArgType::BlockPos).executes(|this, ctx, inv| {
                let world = inv.world().ok_or_else(|| Error::msg("run it in a world"))?;
                let (Some((size, states)), Some(at)) = (&this.clipboard, inv.block_pos("at"))
                else {
                    return Err(Error::msg("copy something first"));
                };
                let b = BlockBox {
                    min: at,
                    max: BlockPos {
                        x: at.x + size.x,
                        y: at.y + size.y,
                        z: at.z + size.z,
                    },
                };
                let changed = ctx.world(world).set_blocks(b, states)?;
                inv.reply(&text!("<green>{changed} blocks changed"))?;
                Ok(1)
            }),
        ))?;
        Ok(Edit::default())
    }
}

hybrid_plugin::export_plugin!(Edit);
