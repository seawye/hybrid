//! Paper's `Player.loadData`: the saved data of an online player read again over it.

use super::WorldPlayers;
use super::arrival::{load_motion, load_post_effects, load_tags};
use hybrid_base::Vec3;
use hybrid_game::entities::PERSISTENT_DATA;
use hybrid_game::level::Level;
use hybrid_nbt::Tag;
use hybrid_world::entity::{EntityFlags, EntityId, Rotation};

impl WorldPlayers {
    /// `Entity.load` of the player's data file over the online player `id`: what the file holds
    /// of the entity replaces the live state as at a join (motion, on-ground, rotation, the
    /// survival state, inventory, equipment, selected slot, ender chest, recipe book, tags,
    /// persistent data, post effects). Game modes, statistics and advancements are not part of
    /// it (they are read at the join only), the player stays in its world. Returns the saved
    /// position when it differs from the live one (the caller moves the player there), `None`
    /// also when the player has no saved data (nothing changes then).
    pub(crate) fn reload_player(
        &self,
        level: &mut Level,
        global: &crate::global::Global,
        id: EntityId,
    ) -> std::io::Result<Option<(Vec3, f32, f32)>> {
        let level_data = level.game_data_arc().cloned();
        let entities = &mut level.entities;
        let Some(uuid) = entities.store.get(id).map(|e| e.uuid()) else {
            return Ok(None);
        };
        let Some(saved) = self.store.load_for_reload(uuid)? else {
            return Ok(None);
        };
        let data = &saved.other;
        let Some(player) = entities.player_mut(id) else {
            return Ok(None);
        };
        player.survival.reload(data);
        // The equipment compares with what it was before, as `detectEquipmentUpdates` does after
        // Vanilla's load: only a slot whose stack differs fires EntityEquipmentChangedEvent and
        // goes to the viewers. The modifiers follow through `equipment_dirty`.
        player.inventory.reload(data);
        player.post_effects = load_post_effects(data);
        if let (Some(Tag::Compound(book)), Some(game)) =
            (data.get("recipeBook"), level_data.as_deref())
        {
            player.recipe_book =
                hybrid_game::recipe::book::PlayerRecipeBook::load(book, &game.recipes.book);
        }
        entities.set_tags(id, load_tags(data));
        entities.set_persistent_data(
            id,
            match data.get(PERSISTENT_DATA) {
                Some(Tag::Compound(c)) => Some(c.clone()),
                _ => None,
            },
        );
        if let Some(icon) = data
            .get("locator_bar_icon")
            .and_then(Tag::as_compound)
            .and_then(crate::command_state::WaypointIcon::from_nbt)
        {
            global.systems.game.waypoints().insert(uuid, icon);
        }
        let pos = Vec3::new(saved.pos[0], saved.pos[1], saved.pos[2]);
        let Some(mut entity) = entities.store.get_mut(id) else {
            return Ok(None);
        };
        entity.set_velocity(load_motion(data));
        entity.set_flags(EntityFlags::ON_GROUND, saved.on_ground);
        let [y_rot, x_rot] = saved.rotation;
        let moved = entity.as_ref().pos() != pos;
        if !moved {
            entity.set_rot(Rotation {
                y_rot,
                x_rot,
                y_head_rot: y_rot,
            });
        }
        Ok(moved.then_some((pos, y_rot, x_rot)))
    }
}
