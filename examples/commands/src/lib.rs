//! Commands: a `/warp` tree with an argument, suggestions, a permission per sub-command and
//! a reply. Warps are kept in memory.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use hybrid_plugin::prelude::*;

#[derive(Default)]
struct Warps {
    warps: BTreeMap<String, Location>,
}

impl Plugin for Warps {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        load.permission("warps.use", PermissionDefault::True)?;
        load.permission("warps.set", PermissionDefault::Op)?;
        load.command(
            Command::literal("warp")
                .requires("warps.use")
                .then(
                    Command::<Self>::argument("name", ArgType::Word)
                        .suggests(|this, _ctx, _req| Ok(this.warps.keys().cloned().collect()))
                        .executes(|this, ctx, inv| {
                            let name = inv.string("name").unwrap_or_default();
                            let Some(to) = this.warps.get(name) else {
                                return Err(Error::msg(format!("No warp {name}")));
                            };
                            let player = inv.player()?;
                            ctx.entity(player.uuid())
                                .teleport(to)
                                .or_else(|_| player.move_to(to))?;
                            inv.reply(&text!("<green>Warped to {name}"))?;
                            Ok(1)
                        }),
                )
                .then(Command::literal("set").requires("warps.set").then(
                    Command::<Self>::argument("name", ArgType::Word).executes(|this, ctx, inv| {
                        let name = inv.string("name").unwrap_or_default().to_owned();
                        let here = ctx.entity(inv.player()?.uuid()).location()?;
                        this.warps.insert(name.clone(), here);
                        inv.reply(&text!("<green>Warp {name} set"))?;
                        Ok(1)
                    }),
                )),
        )?;
        Ok(Warps::default())
    }
}

hybrid_plugin::export_plugin!(Warps);
