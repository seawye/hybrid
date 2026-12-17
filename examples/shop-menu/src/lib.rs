//! A shop menu: `/shop` opens a chest menu with an item to buy; a click takes gold nuggets from
//! the player's hand and gives the item. The coins a player spent are kept in its persistent
//! data.

#![forbid(unsafe_code)]

use hybrid_plugin::prelude::*;

const SLOT: u32 = 13;
const PRICE: u32 = 5;
const PRICE_DATA: i32 = 5;

struct Shop {
    coin: Key,
    title: Text,
}

impl Plugin for Shop {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        let config = load.config(include_str!("../config.toml"))?;
        let coin = load.key("minecraft:gold_nugget")?;
        let title = config.text("title")?;
        load.command(Command::<Self>::literal("shop").executes(|this, ctx, inv| {
            let player = inv.player()?;
            let offer = ItemStack::of("minecraft:diamond", 1)?
                .with_name(&text!("<aqua>Diamond <gray>({PRICE} nuggets)"))?;
            let menu = Menu::new("minecraft:generic_9x3", this.title.clone()).set(SLOT, offer);
            ctx.player(player.uuid()).open(&menu)?;
            Ok(1)
        }))?;
        load.on::<event::InventoryClick>().handle(|this, ctx, e| {
            if e.menu_type() != "minecraft:generic_9x3"
                || e.slot() != i32::try_from(SLOT).unwrap_or(-1)
            {
                return Ok(());
            }
            e.cancel();
            let player = ctx.player(e.player());
            let hand = player.entity().slot("weapon.mainhand")?;
            if hand.kind()? != this.coin || hand.count()? < PRICE {
                return player
                    .player()
                    .send(text!("<red>You need {PRICE} gold nuggets in your hand"));
            }
            hand.set_count(hand.count()? - PRICE)?;
            player.entity().set_slot("weapon.mainhand", &hand)?;
            player.give(&ItemStack::of("minecraft:diamond", 1)?)?;
            let spent = player.entity().data_int("shop:spent")?.unwrap_or(0);
            player
                .entity()
                .set_data_int("shop:spent", spent + PRICE_DATA)?;
            Ok(())
        })?;
        Ok(Shop { coin, title })
    }
}

hybrid_plugin::export_plugin!(Shop);
