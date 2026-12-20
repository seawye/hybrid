//! Jukeboxes (`JukeboxBlock`, `JukeboxBlockEntity`, `JukeboxSongPlayer`): a music disc put in
//! plays its song (level event 1010) until it ends or the disc comes out. While it plays, the
//! jukebox emits `jukebox_play` every second (allays dance) and gives a redstone signal of 15;
//! comparators read the song's comparator output.
//!
//! Playlist mode: under a single chest (`#jukebox_containers`) the jukebox swaps its finished
//! disc for the next one in the chest (`playlist_position`), takes the first disc when it is
//! empty, and the chest opens as the `jukebox` menu that shows the position.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::random::RandomSource;
use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_block::{PosExt, StateExt};
use hybrid_data::block::property::{CHEST_TYPE, HAS_RECORD, PLAYLIST_MODE};
use hybrid_data::block::values::ChestType;
use hybrid_data::block::{BlockId, BlockState, ids};
use hybrid_data::names;
use hybrid_nbt::{Compound, Tag};

use super::{BlockBehaviour, Interaction, ItemInteraction, UseContext};
use crate::game_events::events;
use crate::item::ItemStack;
use crate::output::GameEventContext;
use crate::state::level::Level;
use crate::state::level::block_entity::BlockEntity;
use crate::update;
use hybrid_gamedata::jukebox_song::song_id;
pub use hybrid_gamedata::jukebox_song::{JukeboxSong, is_playable, song_from_stack};

pub use crate::state::block::jukebox::Jukebox;

impl Jukebox {
    /// `loadAdditional` (on a fresh block entity).
    pub fn load(&mut self, game_data: Option<&hybrid_gamedata::GameData>, nbt: &Compound) {
        self.item = match nbt.get("RecordItem") {
            Some(Tag::Compound(c)) => crate::inventory::stack_from_nbt(c),
            _ => ItemStack::EMPTY,
        };
        if let Some(Tag::Long(ticks)) = nbt.get("ticks_since_song_started")
            && let Some(s) = song_from_stack(game_data, &self.item)
            && !s.has_finished(*ticks)
        {
            // `setSongWithoutPlaying`.
            self.song = Some(s);
            self.ticks_since_song_started = *ticks;
        }
        self.playlist_position = match nbt.get("playlist_position") {
            Some(Tag::Int(p)) => Some(*p),
            _ => None,
        };
    }

    /// `saveAdditional`.
    pub fn save(&self, out: &mut Compound) {
        if !self.item.is_empty() {
            out.insert("RecordItem", crate::inventory::stack_to_nbt(&self.item));
        }
        if self.song.is_some() {
            out.insert(
                "ticks_since_song_started",
                Tag::Long(self.ticks_since_song_started),
            );
        }
        if let Some(p) = self.playlist_position {
            out.insert("playlist_position", Tag::Int(p));
        }
    }

    /// `dataAccess.get(0)`: the playlist position, `-1` for none.
    pub fn playlist_data(&self) -> i32 {
        self.playlist_position.unwrap_or(-1)
    }

    /// `getComparatorOutput`: the comparator output of the disc's song.
    pub fn comparator_output(&self, data: Option<&hybrid_gamedata::GameData>) -> i32 {
        song_from_stack(data, &self.item).map_or(0, |s| s.comparator_output)
    }
}

/// Fills the jukebox behaviours.
pub(super) fn fill(block: BlockId, b: &mut BlockBehaviour) {
    if block == ids::JUKEBOX {
        b.signal = Some(signal);
        b.analog_output = Some(analog_output);
        b.use_without_item = Some(use_without_item);
        b.use_item_on = Some(use_item_on);
        b.affect_neighbors_after_removal = Some(affect_neighbors_after_removal);
        b.neighbor_changed = Some(neighbor_changed);
    }
}

/// `JukeboxBlockEntity.isInPlaylistMode`: a container block of `#jukebox_containers` above,
/// a chest only as a single chest.
pub fn is_in_playlist_mode(level: &Level, pos: BlockPos) -> bool {
    let above = pos.above();
    let state = level.block(above);
    let in_tag = level.game_data().is_some_and(|d| {
        d.tags.block(
            state.block().0,
            hybrid_data::tags::block::JUKEBOX_CONTAINERS,
        )
    });
    in_tag
        && super::container::items(level, above).is_some()
        && (!is_chest(state) || matches!(state.get(CHEST_TYPE), None | Some(ChestType::Single)))
}

/// Whether a block is a `ChestBlock` (chests, trapped and copper chests).
fn is_chest(state: BlockState) -> bool {
    use hybrid_block::{Class, class_of};
    matches!(class_of(state), Class::Chest | Class::CopperChest)
}

/// `JukeboxBlock.withUpdatedPlaylistMode` (`updateShape`).
pub fn with_updated_playlist_mode(level: &Level, state: BlockState, pos: BlockPos) -> BlockState {
    let playlist = is_in_playlist_mode(level, pos);
    if state.flag(PLAYLIST_MODE) == playlist {
        state
    } else {
        state.set(PLAYLIST_MODE, playlist)
    }
}

/// `JukeboxBlock.neighborChanged`: the playlist mode follows the block above.
fn neighbor_changed(level: &mut Level, state: BlockState, pos: BlockPos, _: BlockId, _: bool) {
    let updated = with_updated_playlist_mode(level, state, pos);
    if updated != state {
        level.set_block(pos, updated, update::CLIENTS);
    }
}

/// `shouldLoop`: a disc is in and the jukebox is in playlist mode.
fn should_loop(level: &Level, pos: BlockPos) -> bool {
    jukebox(level, pos).is_some_and(|j| is_playable(&j.item)) && is_in_playlist_mode(level, pos)
}

fn jukebox(level: &Level, pos: BlockPos) -> Option<&Jukebox> {
    match level.block_entity(pos) {
        Some(BlockEntity::Jukebox(j)) => Some(j),
        _ => None,
    }
}

fn jukebox_mut(level: &mut Level, pos: BlockPos) -> Option<&mut Jukebox> {
    match level.block_entity_mut(pos) {
        Some(BlockEntity::Jukebox(j)) => Some(j),
        _ => None,
    }
}

/// `ownSignal`: 15 while a song plays.
fn signal(level: &Level, _: BlockState, pos: BlockPos, _: Direction) -> i32 {
    if jukebox(level, pos).is_some_and(|j| j.song.is_some()) {
        15
    } else {
        0
    }
}

/// `getAnalogOutputSignal`.
fn analog_output(level: &Level, _: BlockState, pos: BlockPos, _: Direction) -> i32 {
    jukebox(level, pos).map_or(0, |j| j.comparator_output(level.game_data()))
}

/// `useWithoutItem`: a disc pops out.
fn use_without_item(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    _ctx: &UseContext,
) -> Interaction {
    if state.flag(HAS_RECORD) && jukebox(level, pos).is_some() {
        pop_out_the_item(level, pos);
        Interaction::Success
    } else {
        Interaction::Pass
    }
}

/// `useItemOn` with `JukeboxPlayable.tryInsertIntoJukebox`: a disc goes in and plays.
fn use_item_on(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    ctx: &UseContext,
    stack: &mut ItemStack,
) -> ItemInteraction {
    if state.flag(HAS_RECORD) || !is_playable(stack) {
        return ItemInteraction::TryWithEmptyHand;
    }
    // `consumeAndReturn(1, player)`: creative players keep theirs.
    let inserted = if ctx.infinite {
        stack.with_count(1)
    } else {
        stack.split(1)
    };
    if jukebox(level, pos).is_some() {
        set_the_item(level, pos, inserted);
        level.game_event_block(
            events().block_change,
            pos,
            GameEventContext::with_state(Some(ctx.player), state),
        );
    }
    level.award_stat(ctx.player, crate::stats::custom::PLAY_RECORD, 1);
    ItemInteraction::Done(Interaction::Success)
}

/// `affectNeighborsAfterRemoval`: `Containers.updateNeighboursAfterDestroy`.
fn affect_neighbors_after_removal(level: &mut Level, state: BlockState, pos: BlockPos, _: bool) {
    level.update_neighbour_for_output_signal(pos, state.block());
}

/// `onSongChanged`: in playlist mode a stopped song makes way for the next disc; neighbours
/// and comparators update.
fn on_song_changed(level: &mut Level, pos: BlockPos) {
    if jukebox(level, pos).is_some_and(|j| j.song.is_none()) && should_loop(level, pos) {
        try_to_advance_playlist(level, pos, true);
    }
    let state = level.block(pos);
    level.update_neighbors_at(pos, state.block());
    super::container::set_changed(level, pos);
}

/// `setTheItem`: the jukebox shows the disc and plays its song, or stops.
pub fn set_the_item(level: &mut Level, pos: BlockPos, item: ItemStack) {
    let song = song_from_stack(level.game_data(), &item);
    let inserted = !item.is_empty();
    let Some(j) = jukebox_mut(level, pos) else {
        return;
    };
    j.item = item;
    level.block_entities.touch(pos.chunk());
    // `notifyItemChangedInJukebox`: only while the block is still the jukebox.
    let state = level.block(pos);
    if state.is(ids::JUKEBOX) {
        let new = state.set(HAS_RECORD, inserted);
        level.set_block(pos, new, update::CLIENTS);
        if !inserted || !is_in_playlist_mode(level, pos) {
            level.game_event_block(
                events().block_change,
                pos,
                GameEventContext {
                    source: None,
                    affected: Some(new),
                    owner: None,
                },
            );
        }
    }
    match song {
        Some(s) if inserted => play(level, pos, s),
        _ => stop(level, pos),
    }
}

/// `JukeboxSongPlayer.play`.
fn play(level: &mut Level, pos: BlockPos, s: JukeboxSong) {
    let id = song_id(level.game_data(), &s);
    if let Some(j) = jukebox_mut(level, pos) {
        j.song = Some(s);
        j.ticks_since_song_started = 0;
    }
    level.level_event(None, 1010, pos, id);
    on_song_changed(level, pos);
}

/// Stops the song of the jukebox at `pos` (Bukkit's `Jukebox.stopPlaying`); the disc stays
/// in. False when no song plays there.
pub fn stop_playing(level: &mut Level, pos: BlockPos) -> bool {
    if jukebox(level, pos).is_none_or(|j| j.song.is_none()) {
        return false;
    }
    stop(level, pos);
    true
}

/// Starts the song of the disc in the jukebox at `pos` from the beginning (Bukkit's
/// `Jukebox.startPlaying`). `None` for a block that is no jukebox; `Some(false)` without a
/// playable disc or while a song plays.
pub fn start_playing(level: &mut Level, pos: BlockPos) -> Option<bool> {
    let j = jukebox(level, pos)?;
    if j.song.is_some() {
        return Some(false);
    }
    let Some(s) = song_from_stack(level.game_data(), &j.item) else {
        return Some(false);
    };
    play(level, pos, s);
    Some(true)
}

/// Drops the disc of the jukebox at `pos` (Bukkit's `Jukebox.eject`: `popOutTheItem`). `None`
/// for a block that is no jukebox; `Some(false)` without a disc.
pub fn eject(level: &mut Level, pos: BlockPos) -> Option<bool> {
    if jukebox(level, pos)?.item.is_empty() {
        return Some(false);
    }
    pop_out_the_item(level, pos);
    Some(true)
}

/// `JukeboxSongPlayer.stop`.
fn stop(level: &mut Level, pos: BlockPos) {
    let Some(j) = jukebox_mut(level, pos) else {
        return;
    };
    if j.song.take().is_none() {
        return;
    }
    j.ticks_since_song_started = 0;
    let state = level.block(pos);
    level.game_event_block(
        events().jukebox_stop_play,
        pos,
        GameEventContext {
            source: None,
            affected: Some(state),
            owner: None,
        },
    );
    level.level_event(None, 1011, pos, 0);
    on_song_changed(level, pos);
}

/// `popOutTheItem`: the disc jumps out on top.
pub fn pop_out_the_item(level: &mut Level, pos: BlockPos) {
    eject_into(&mut super::drops::BreakDrops::default(), level, pos);
}

pub(crate) fn eject_into(drops: &mut super::drops::BreakDrops, level: &mut Level, pos: BlockPos) {
    let Some(item) = jukebox(level, pos).map(|j| j.item.clone()) else {
        return;
    };
    if item.is_empty() {
        return;
    }
    // `removeTheItem` → `setTheItem(EMPTY)`.
    set_the_item(level, pos, ItemStack::EMPTY);
    let at = if is_in_playlist_mode(level, pos) {
        // `atBottomCenterOf(pos).add(0, 2.2F, 0)`: on top of the chest.
        Vec3::new(
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + f64::from(2.2f32),
            f64::from(pos.z) + 0.5,
        )
    } else {
        // `atLowerCornerWithOffset(pos, 0.5, 1.01, 0.5).offsetRandomXZ(random, 0.7)`.
        let random = level.random();
        let dx = (random.next_float() - 0.5) * 0.7;
        let dz = (random.next_float() - 0.5) * 0.7;
        Vec3::new(
            f64::from(pos.x) + 0.5 + f64::from(dx),
            f64::from(pos.y) + 1.01,
            f64::from(pos.z) + 0.5 + f64::from(dz),
        )
    };
    drops.spawn(level, at, item, None, 10);
    on_song_changed(level, pos);
}

/// The jukebox ticker (`getTicker`): `tickWithRecord` with a disc, `tickWithoutRecord` in
/// playlist mode, none otherwise.
pub fn tick(level: &mut Level, pos: BlockPos, state: BlockState) {
    if state.flag(HAS_RECORD) {
        if jukebox(level, pos).is_some_and(|j| j.song.is_some()) {
            song_tick(level, pos, state);
        } else if should_loop(level, pos) {
            try_to_advance_playlist(level, pos, true);
        }
    } else if state.flag(PLAYLIST_MODE) {
        try_to_advance_playlist(level, pos, false);
    }
}

/// `JukeboxSongPlayer.tick` of a playing song.
fn song_tick(level: &mut Level, pos: BlockPos, state: BlockState) {
    let Some(j) = jukebox(level, pos) else {
        return;
    };
    let Some(s) = &j.song else {
        return;
    };
    let ticks = j.ticks_since_song_started;
    if s.has_finished(ticks) {
        stop(level, pos);
        return;
    }
    if ticks % 20 == 0 {
        level.game_event_block(
            events().jukebox_play,
            pos,
            GameEventContext {
                source: None,
                affected: Some(state),
                owner: None,
            },
        );
        // `spawnMusicParticles`: a note above the jukebox (above its chest in playlist mode)
        // in one of four colours.
        let y = 1.2f32 + if should_loop(level, pos) { 1.0 } else { 0.0 };
        let color = level.random().next_int_bounded(4) as f32 / 24.0;
        let at = Vec3::new(
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + f64::from(y),
            f64::from(pos.z) + 0.5,
        );
        level.send_particles(
            crate::particles::simple(names::particle_type::NOTE),
            at,
            0,
            Vec3::new(f64::from(color), 0.0, 0.0),
            1.0,
        );
    }
    // The song's time is no slot: it leaves the jukebox unchanged for hoppers.
    if let Some(BlockEntity::Jukebox(j)) = level.block_entities.get_mut_unchanged(pos) {
        j.ticks_since_song_started += 1;
    }
}

/// `findNextPlaylistPosition`: the next slot after `start` (wrapping) with a disc.
fn find_next_playlist_position(
    level: &mut Level,
    container: super::container::ContainerRef,
    start: i32,
) -> Option<i32> {
    let size = container.size(level);
    if size == 0 {
        return None;
    }
    // `RandomizableContainerBlockEntity.getItem` rolls the loot table first.
    container.unpack(level, 0);
    let size = i64::try_from(size).ok()?;
    let start = i64::from(start).clamp(-1, size);
    (1..=size)
        .map(|offset| (start + offset).rem_euclid(size))
        .find(|&slot| usize::try_from(slot).is_ok_and(|i| is_playable(&container.get(level, i))))
        .and_then(|slot| i32::try_from(slot).ok())
}

/// `tryToAdvancePlaylist`: the jukebox swaps its disc for the next one of the container above,
/// or replays its own (`replayCurrentSongOtherwise`) when there is none.
fn try_to_advance_playlist(level: &mut Level, pos: BlockPos, replay_otherwise: bool) {
    let above = pos.above();
    if super::container::items(level, above).is_none() {
        return;
    }
    let container = super::container::ContainerRef::Block(above);
    let start = jukebox(level, pos).map_or(-1, Jukebox::playlist_data);
    let next = find_next_playlist_position(level, container, start);
    let Some(j) = jukebox_mut(level, pos) else {
        return;
    };
    j.playlist_position = next;
    match next.and_then(|n| usize::try_from(n).ok()) {
        // `advancePlaylist`: the disc and the chest's slot trade places (one move each way).
        Some(slot) => {
            let record = container.get(level, slot);
            let current = jukebox(level, pos)
                .map(|j| j.item.clone())
                .unwrap_or_default();
            container.set(level, slot, current);
            container.set_changed(level);
            set_the_item(level, pos, record);
        }
        // `replayCurrentSong`.
        None if replay_otherwise => {
            let current = jukebox(level, pos)
                .map(|j| j.item.clone())
                .unwrap_or_default();
            set_the_item(level, pos, current);
        }
        None => {}
    }
}

/// `setRemoved` of a removed jukebox: listeners and clients hear it stop.
pub fn removed(level: &mut Level, pos: BlockPos, state: BlockState) {
    level.game_event_block(
        events().jukebox_stop_play,
        pos,
        GameEventContext {
            source: None,
            affected: Some(state),
            owner: None,
        },
    );
    level.level_event(None, 1011, pos, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An inline (`Holder.direct`) song of a patched `jukebox_playable` (#272 I5-17): the
    /// jukebox keeps its length and comparator output; its level event id is -1.
    #[test]
    fn inline_song_plays() {
        use hybrid_protocol::components::ids::JUKEBOX_PLAYABLE;
        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let data: Option<&hybrid_gamedata::GameData> = None;
        let mut v = vec![0, 1, 8, 0, 1, b'x'];
        v.extend_from_slice(&10.0f32.to_be_bytes());
        v.push(7);
        let mut disc = ItemStack::new(
            hybrid_data::registry::ITEM
                .id("minecraft:stick")
                .unwrap_or(1),
            1,
        );
        disc.set_component(JUKEBOX_PLAYABLE, v.into());
        let s = song_from_stack(data, &disc).expect("inline song");
        assert_eq!((s.length_in_seconds, s.comparator_output), (10.0, 7));
        assert_eq!(song_id(data, &s), -1);
        assert!(is_playable(&disc));
        let j = Jukebox {
            item: disc,
            ..Jukebox::default()
        };
        assert_eq!(j.comparator_output(game_data), 7);
    }

    /// Bukkit's `Jukebox.startPlaying` and `eject`: a jukebox with a disc starts once, ejects
    /// its disc once; other blocks are no jukebox.
    #[test]
    fn plugins_start_and_eject() {
        use hybrid_protocol::components::ids::JUKEBOX_PLAYABLE;
        let mut level = crate::level::tests::flat_level();
        let pos = BlockPos::new(0, -60, 0);
        assert_eq!(start_playing(&mut level, pos), None);
        assert!(level.set_block(pos, ids::JUKEBOX.default_state(), update::ALL));
        assert_eq!(start_playing(&mut level, pos), Some(false));
        assert_eq!(eject(&mut level, pos), Some(false));
        let mut v = vec![0, 1, 8, 0, 1, b'x'];
        v.extend_from_slice(&10.0f32.to_be_bytes());
        v.push(7);
        let mut disc = ItemStack::new(
            hybrid_data::registry::ITEM
                .id("minecraft:stick")
                .unwrap_or(1),
            1,
        );
        disc.set_component(JUKEBOX_PLAYABLE, v.into());
        if let Some(j) = jukebox_mut(&mut level, pos) {
            j.item = disc;
        }
        assert_eq!(start_playing(&mut level, pos), Some(true));
        assert_eq!(start_playing(&mut level, pos), Some(false));
        assert_eq!(eject(&mut level, pos), Some(true));
        assert!(jukebox(&level, pos).is_some_and(|j| j.item.is_empty()));
        assert_eq!(eject(&mut level, pos), Some(false));
    }
}
