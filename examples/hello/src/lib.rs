//! The smallest useful plugin: a configurable join message and a `/hello` command that answers
//! in the player's language (`lang/<locale>.json`, translated by the server).

#![forbid(unsafe_code)]

use hybrid_plugin::TextColor;
use hybrid_plugin::prelude::*;

struct Hello {
    greeting: String,
}

impl Plugin for Hello {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let greeting = config.string_or("greeting", "Welcome, {name}!");

        load.on::<event::PlayerJoin>().handle(|this, _ctx, e| {
            let text = this.greeting.replace("{name}", e.name());
            Player::new(e.player()).send(Text::mini(&text))
        })?;

        load.command(
            Command::literal("hello")
                .requires("hello.use")
                .executes(|_, _ctx, inv| {
                    let name = inv.player()?.name()?;
                    let reply = Component::translatable("hello.reply").args([name]);
                    inv.reply(&reply.color(TextColor::GREEN).into())?;
                    Ok(1)
                }),
        )?;
        load.permission("hello.use", PermissionDefault::True)?;

        Ok(Hello { greeting })
    }
}

hybrid_plugin::export_plugin!(Hello);
