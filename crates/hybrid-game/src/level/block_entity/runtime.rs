//! What `loadWithComponents` keeps of a live block entity. Vanilla loads saved data into the
//! existing object (`/data`, `setblock`, `clone`, Paper's `BlockState.update`), so every field
//! its `loadAdditional` does not set keeps running: a ringing bell, an active conduit, the
//! viewers of a chest. Hybrid loads a fresh block entity and takes those fields over from the
//! one it replaces.

use super::BlockEntity;
use hybrid_nbt::Compound;

/// Takes the fields Vanilla's `loadAdditional` leaves alone from `old` (the live block entity at
/// the position) into `new` (loaded from `nbt`). Items and other saved contents always come
/// from `nbt`, so nothing is copied twice or lost.
pub(super) fn keep(old: &BlockEntity, new: &mut BlockEntity, nbt: &Compound) {
    use BlockEntity as E;
    match (old, new) {
        // `BellBlockEntity` saves and loads nothing.
        (E::Bell(o), E::Bell(n)) => *n = o.clone(),
        // No data at all: the viewers of the lid.
        (E::EnderChest { .. }, n @ E::EnderChest { .. }) => *n = old.clone(),
        (E::MovingPiston(o), E::MovingPiston(n)) => n.last_ticked = o.last_ticked,
        (E::Container(o), E::Container(n)) => {
            // `openersCounter`, the chest lid and the shulker lid animation.
            n.openers = o.openers;
            n.plugin_open = o.plugin_open;
            if n.lid.is_some() && o.lid.is_some() {
                n.lid.clone_from(&o.lid);
            }
        }
        (E::Hopper(o), E::Hopper(n)) => n.ticked_game_time = o.ticked_game_time,
        (E::BrewingStand(o), E::BrewingStand(n)) => n.last_bottles = o.last_bottles,
        (E::Brushable(o), E::Brushable(n)) => {
            n.brush_count = o.brush_count;
            n.resets_at = o.resets_at;
            n.cooldown_ends_at = o.cooldown_ends_at;
        }
        (E::EndGateway(o), E::EndGateway(n)) => n.cooldown = o.cooldown,
        (E::Sign(o), E::Sign(n)) => n.editor = o.editor,
        (E::TestBlock(o), E::TestBlock(n)) => n.triggered = o.triggered,
        (E::Beacon(o), E::Beacon(n)) => {
            n.levels = o.levels;
            n.last_check_y = o.last_check_y;
            n.checking_sections = o.checking_sections;
            n.beam_sections = o.beam_sections;
        }
        (E::Conduit(o), E::Conduit(n)) => {
            // `destroyTarget` is the only field `ConduitBlockEntity` loads.
            n.active = o.active;
            n.hunting = o.hunting;
            n.frame = o.frame;
            n.next_ambient = o.next_ambient;
            n.tick_count = o.tick_count;
        }
        (E::CreakingHeart(o), E::CreakingHeart(n)) => {
            n.ticker = o.ticker;
            n.emitter = o.emitter;
            n.emitter_target = o.emitter_target;
            n.output_signal = o.output_signal;
            // `setCreakingInfo(uuid)` restarts `ticksExisted`, `clearCreakingInfo` keeps it.
            if n.creaking.is_none() {
                n.ticks_existed = o.ticks_existed;
            }
        }
        (E::TrialSpawner(o), E::TrialSpawner(n)) => {
            // `TrialSpawnerStateData.apply` sets the saved fields only.
            n.display = o.display;
            n.ominous = o.ominous;
            n.dispensing.clone_from(&o.dispensing);
        }
        (E::Vault(o), E::Vault(n)) => {
            // `VaultServerData.set` and `VaultSharedData.set` copy neither these nor `isDirty`.
            n.total_ejections_needed = o.total_ejections_needed;
            n.last_insert_fail = o.last_insert_fail;
            n.server_dirty = o.server_dirty;
            n.shared_dirty = o.shared_dirty;
        }
        (E::Jukebox(o), E::Jukebox(n)) => {
            // The song keeps playing for the same disc unless the data sets its progress.
            if nbt.get("ticks_since_song_started").is_none()
                && o.song.is_some()
                && !o.item.is_empty()
                && o.item.same_item_same_components(&n.item)
            {
                n.song.clone_from(&o.song);
                n.ticks_since_song_started = o.ticks_since_song_started;
            }
        }
        (E::PotentSulfur { countdown: o }, E::PotentSulfur { countdown: n })
            if nbt.get("countdown").is_none() =>
        {
            *n = *o;
        }
        _ => {}
    }
}
