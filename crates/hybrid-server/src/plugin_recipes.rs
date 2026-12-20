//! Recipes plugins add at runtime (`hybrid.recipes`): kept as recipe file JSON and loaded
//! by the same recipe manager as the data packs' recipes. A change rebuilds the recipes on a
//! worker thread (changes that come meanwhile are built together); the new game data is
//! swapped in at the next global pre-phase, and every player gets the recipes and the recipe
//! book again, as after `/reload`.

use hybrid_data::names;
use std::sync::{Arc, PoisonError};

use hybrid_game::recipe::Recipes;

use crate::global::Global;

/// The plugin recipes changed: rebuilds the recipes off the tick and swaps them in.
pub(crate) fn changed(global: &Global, frame: &std::sync::Arc<crate::frame::Frame>) {
    if !global.systems.packs.plugin_recipes.start() {
        return;
    }
    let Some(global) = global.arc() else {
        return;
    };
    let synchronous = global.systems.packs.is_synchronous();
    let frame = Arc::clone(frame);
    let work = move || {
        while let Some(extra) = global.systems.packs.plugin_recipes.next() {
            // Reloads and rebuilds load one at a time, so they are applied in order.
            let _serial = global.systems.packs.serial();
            let roots = global.systems.packs.roots();
            let game = global.world.game();
            let recipes = Recipes::load_with(
                &roots,
                &|tag| game.tag_entries(names::registry::ITEM, tag),
                &extra,
            );
            let recipes = Arc::new(recipes);
            match frame.handle.get() {
                Some(handle) => {
                    let applied = Arc::clone(&global);
                    handle.run_global(move |server| apply(&applied, server.frame(), recipes));
                }
                None => apply(&global, &frame, recipes),
            }
        }
    };
    if synchronous {
        work();
        return;
    }
    if let Err(e) = hybrid_platform::thread::named("Plugin recipes".to_owned()).spawn(work) {
        log::warn!("Could not rebuild the plugin recipes: {e}");
    }
}

/// Installs new recipes into the current game data and tells every player.
fn apply(global: &Global, frame: &std::sync::Arc<crate::frame::Frame>, recipes: Arc<Recipes>) {
    let game = global.world.game().with_recipes(recipes);
    let packet = hybrid_protocol::SharedPacket::of(&game.recipes.update_packet());
    global.world.set_game(Arc::new(game));
    *global
        .world
        .recipes_packet
        .write()
        .unwrap_or_else(PoisonError::into_inner) = Arc::clone(&packet);
    global.roster.players.broadcast_shared(&packet, None);
    send_recipe_books(global, frame);
}

/// `ServerRecipeBook.sendInitialRecipeBook` for every player: the recipe book of the current
/// recipes (their displays change with the recipes).
pub(crate) fn send_recipe_books(global: &Global, frame: &std::sync::Arc<crate::frame::Frame>) {
    let game = global.world.game();
    for index in global.world.dimensions.worlds().map(|w| w.0) {
        let data = std::sync::Arc::clone(&game);
        frame.run_in_world(crate::world::WorldId(index), move |w| {
            let entities = w.entities_mut();
            let ids: Vec<_> = entities.all_players().map(|(id, _)| id).collect();
            for id in ids {
                if let Some(p) = entities.player(id) {
                    let (settings, book) = p.recipe_book.initial(Some(&data), &data.recipes.book);
                    p.connection.sink.send(&settings);
                    p.connection.sink.send(&book);
                }
            }
        });
    }
}
