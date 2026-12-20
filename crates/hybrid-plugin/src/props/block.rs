//! Generated from the ABI's definition of the block properties by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]

#[allow(unused_imports, reason = "only some properties take them")]
use hybrid_abi::{Uuid, Vec3};
use hybrid_abi::blocks::block_prop;

use crate::data_holder::BlockEntityMut;

crate::props::prop_methods! {
    impl BlockEntityMut;
    /// The temperature there (`Biome.getTemperature(pos, seaLevel)`: the biome's
    /// with its modifier, lowered above the sea level), a `value_tag::FLOAT`; read
    /// only.
    get temperature: f64 = block_prop::TEMPERATURE;
    /// A sign's `playerWhoMayEdit`, a `value_tag::UUID`, nil for nobody. Not saved.
    get sign_editor: Option<Uuid> = block_prop::SIGN_EDITOR;
    /// Sets [`sign_editor`](Self::sign_editor).
    set set_sign_editor: Option<Uuid> = block_prop::SIGN_EDITOR;
    /// Whether a plugin keeps a chest, ender chest, barrel or shulker box open
    /// (Paper's `Lidded.isOpen`). Setting true opens it as Paper's `Lidded.open` (the
    /// plugin counts as one viewer more: the lid opens, the sound plays), false takes
    /// that viewer away (`Lidded.close`; it closes unless players look into it). Not
    /// saved.
    get lid_open: bool = block_prop::LID_OPEN;
    /// Sets [`lid_open`](Self::lid_open).
    set set_lid_open: bool = block_prop::LID_OPEN;
    /// Whether a chest cannot be opened (`ChestBlock.isChestBlockedAt`: a block that
    /// conducts redstone or a sitting cat above it), read only.
    get chest_blocked: bool = block_prop::CHEST_BLOCKED;
    /// Since 1.7. How fast a furnace, smoker or blast furnace cooks against Vanilla
    /// (Paper's `cookSpeedMultiplier`, 0 to 200, 1 by default), a
    /// `value_tag::FLOAT`. Saved as `Paper.CookSpeedMultiplier`.
    get furnace_cook_speed: f64 = block_prop::FURNACE_COOK_SPEED;
    /// Sets [`furnace_cook_speed`](Self::furnace_cook_speed).
    set set_furnace_cook_speed: f64 = block_prop::FURNACE_COOK_SPEED;
    /// Since 1.7. The slots of a campfire that do not cook (Paper's `stopCooking`), a
    /// bit mask of slots 0 to 3. Saved as `Paper.StopCooking`.
    get campfire_stopped: i64 = block_prop::CAMPFIRE_STOPPED;
    /// Sets [`campfire_stopped`](Self::campfire_stopped).
    set set_campfire_stopped: i64 = block_prop::CAMPFIRE_STOPPED;
    /// Since 1.7. The ticks a brewing stand's brewing takes (Paper's
    /// `recipeBrewTime`, 400 by default, at least 1). Saved as `Paper.RecipeBrewTime`.
    get brewing_recipe_time: i64 = block_prop::BREWING_RECIPE_TIME;
    /// Sets [`brewing_recipe_time`](Self::brewing_recipe_time).
    set set_brewing_recipe_time: i64 = block_prop::BREWING_RECIPE_TIME;
    /// Since 1.7. The range a sculk sensor or calibrated sculk sensor hears vibrations
    /// in (Paper's listener range, 8 by default, at least 1). Saved as
    /// `Paper.ListenerRange`.
    get sculk_listener_range: i64 = block_prop::SCULK_LISTENER_RANGE;
    /// Sets [`sculk_listener_range`](Self::sculk_listener_range).
    set set_sculk_listener_range: i64 = block_prop::SCULK_LISTENER_RANGE;
    /// Since 1.7. The creaking a creaking heart protects (`creakingInfo`), a
    /// `value_tag::UUID`, nil for none. Set a creaking of the world to bind it to the
    /// heart (`setCreakingInfo`, the creaking's home becomes the heart), nil to unbind
    /// the old one (`clearCreakingInfo`).
    get creaking_heart_creaking: Option<Uuid> = block_prop::CREAKING_HEART_CREAKING;
    /// Sets [`creaking_heart_creaking`](Self::creaking_heart_creaking).
    set set_creaking_heart_creaking: Option<Uuid> = block_prop::CREAKING_HEART_CREAKING;
    /// Since 1.7. Whether an ender chest cannot be opened (`EnderChestBlock`: a block
    /// that conducts redstone above it), read only.
    get ender_chest_blocked: bool = block_prop::ENDER_CHEST_BLOCKED;
    /// Since 1.11. Write true to remove the custom name of a block entity.
    set set_clear_custom_name: bool = block_prop::CLEAR_CUSTOM_NAME;
    /// Since 1.11. Write true to clear a skull's profile.
    set set_clear_profile: bool = block_prop::CLEAR_PROFILE;
    /// Since 1.11. Write true to clear a skull's note block sound.
    set set_clear_note_block_sound: bool = block_prop::CLEAR_NOTE_BLOCK_SOUND;
    /// Since 1.11. Write true to clear an end gateway's exit position.
    set set_clear_exit_portal: bool = block_prop::CLEAR_EXIT_PORTAL;
    /// Since 1.11. Write true to clear a beehive's flower position.
    set set_clear_flower: bool = block_prop::CLEAR_FLOWER;
}
