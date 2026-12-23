//! `handlePlaceRecipe` with Paper's `PlayerRecipeBookClickEvent`.

use super::Connection;
use crate::player::play::PlayContext;

impl Connection {
    /// `handlePlaceRecipe`: a known recipe from the recipe book into the open crafting grid or
    /// furnace; a ghost recipe when items are missing.
    pub(super) fn place_recipe(
        &mut self,
        p: &hybrid_protocol::packets::play::serverbound::PlaceRecipe,
        play: &mut PlayContext<'_>,
    ) {
        use crate::menu::recipe_place as place;
        use crate::recipe::book::RecipeRef;
        let sink = self.sink.as_ref();
        let actor = play.actor;
        if actor.game_mode == hybrid_config::GameMode::Spectator {
            return;
        }
        let recipes = &play.data.recipes;
        let Some(entry) = recipes.book.entry(p.recipe) else {
            return;
        };
        if !play
            .recipe_book
            .as_deref()
            .is_some_and(|b| b.contains(&entry.id))
        {
            return;
        }
        let Some(use_max_items) = click_event(play, &entry.id, p.use_max_items) else {
            return;
        };
        let Some(placement) = recipes.placement(entry.recipe) else {
            log::debug!("A player tried to place impossible recipe {}", entry.id);
            return;
        };
        let creative = actor.game_mode == hybrid_config::GameMode::Creative;
        let open_id = play
            .inventory
            .container
            .as_ref()
            .map_or(0, |m| m.state.container_id);
        if open_id != p.container_id {
            return;
        }
        let ghost = if play.inventory.container.is_none() {
            let RecipeRef::Crafting(index) = entry.recipe else {
                return;
            };
            let input = crate::recipe::CraftingInput::of(2, 2, &play.inventory.craft);
            let matches = recipes.crafting_matches(index, &input);
            let grid = place::grid_of(2, 2, 1);
            let ghost = place::place(
                Some(play.data),
                &mut *play.inventory,
                &grid,
                &placement,
                matches,
                use_max_items,
                creative,
                play.drops,
            );
            play.craft_prepare_event();
            play.inventory.flush_result_updates(sink);
            ghost
        } else {
            play.acting(|play| {
                let PlayContext {
                    level,
                    inventory,
                    drops,
                    survival,
                    ..
                } = play;
                let Some(level) = level.level_mut() else {
                    return false;
                };
                let in_range = |pos| actor.within_block_range(pos, 4.0);
                if !crate::menu::container::still_valid(
                    inventory,
                    level,
                    actor.entity,
                    &in_range,
                    &|b| actor.within_entity_range(b, 4.0),
                ) {
                    log::debug!("A player interacted with an invalid menu");
                    return false;
                }
                let (xp, random) = survival
                    .as_deref_mut()
                    .map(|s| (&mut s.xp, &mut s.random))
                    .unzip();
                let acting = level.entities.acting.is_some();
                crate::menu::container::with_view(inventory, level, actor.pos, xp, random, |view| {
                    view.acting = acting;
                    crate::menu::container::plugin::locked(view, true, |view| {
                        let Some((grid, matches)) =
                            place::container_grid(view, play.data, entry.recipe)
                        else {
                            return false;
                        };
                        let ghost = place::place(
                            Some(play.data),
                            view,
                            &grid,
                            &placement,
                            matches,
                            use_max_items,
                            creative,
                            drops,
                        );
                        view.flush_result_updates(sink);
                        ghost
                    })
                })
                .unwrap_or(false)
            })
        };
        if ghost && let Some(display) = recipes.book.display(Some(play.data), p.recipe) {
            sink.send(
                &hybrid_protocol::packets::play::clientbound::PlaceGhostRecipe {
                    container_id: p.container_id,
                    display,
                },
            );
        }
    }
}

/// Paper's `PlayerRecipeBookClickEvent`: whether as many as possible are placed (a handler may
/// change it); `None` when a handler cancelled it and nothing is placed.
fn click_event(
    play: &PlayContext<'_>,
    recipe: &impl std::fmt::Display,
    use_max_items: bool,
) -> Option<bool> {
    let kind = crate::hooks::EventKind::PlayerRecipeBookClick;
    let hook_world = play.hook_world();
    match crate::player::player_event(play.hooks, hook_world, kind, play.actor.uuid, |e| {
        e.key = recipe.to_string();
        e.flags = u32::from(use_max_items);
    }) {
        Some(e) if e.cancelled => None,
        Some(e) => Some(e.flags != 0),
        None => Some(use_max_items),
    }
}
