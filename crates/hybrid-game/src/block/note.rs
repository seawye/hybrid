//! Note blocks (`NoteBlock`): they play their note when they get a signal, when used and when
//! hit. The instrument follows the blocks above and below (`updateShape`, shared with world
//! generation).

use hybrid_base::BlockPos;
use hybrid_base::jcast;
use hybrid_base::random::RandomSource;
use hybrid_block::PosExt;
use hybrid_data::block::property::{INSTRUMENT, NOTE, POWERED};
use hybrid_data::block::values::NoteBlockInstrument;
use hybrid_data::block::{BlockId, BlockState, ids};
use hybrid_world::entity::EntityId;

use super::{BlockBehaviour, Interaction, ItemInteraction, UseContext, sound_id};
use crate::game_events::events;
use crate::item::ItemStack;
use crate::output::SOUND_RECORDS;
use crate::state::level::Level;

/// Fills the note block behaviours.
pub(super) fn fill(block: BlockId, b: &mut BlockBehaviour) {
    if block == ids::NOTE_BLOCK {
        b.neighbor_changed = Some(neighbor_changed);
        b.trigger_event = Some(trigger_event);
        b.use_without_item = Some(use_without_item);
        b.use_item_on = Some(use_item_on);
        b.attack = Some(|level, state, pos, player| {
            play_note(level, Some(player), state, pos);
            level.award_stat(player, crate::stats::custom::PLAY_NOTEBLOCK, 1);
        });
    }
}

/// `NoteBlock.useItemOn`: a mob head held against the top is placed instead of tuning.
fn use_item_on(
    level: &mut Level,
    _: BlockState,
    _: BlockPos,
    context: &UseContext,
    stack: &mut ItemStack,
) -> ItemInteraction {
    let top_instrument = level.game_data().is_some_and(|d| {
        d.tags.item(
            stack.item,
            hybrid_data::tags::item::NOTEBLOCK_TOP_INSTRUMENTS,
        )
    });
    if top_instrument && context.face == hybrid_base::Direction::Up {
        ItemInteraction::Pass
    } else {
        ItemInteraction::TryWithEmptyHand
    }
}

/// The instrument of a note block state.
fn instrument(state: BlockState) -> &'static str {
    state
        .get(INSTRUMENT)
        .map_or("harp", NoteBlockInstrument::name)
}

/// `NoteBlockInstrument.worksAboveNoteBlock()`: mob heads and custom heads.
fn works_above_note_block(instrument: &str) -> bool {
    matches!(
        instrument,
        "zombie" | "skeleton" | "creeper" | "dragon" | "wither_skeleton" | "piglin" | "custom_head"
    )
}

/// `NoteBlock.getPitchFromNote(note)`.
pub fn pitch_from_note(note: i32) -> f32 {
    jcast::d2f(hybrid_base::jmath::pow(2.0, f64::from(note - 12) / 12.0))
}

/// `NoteBlock.neighborChanged`: a rising signal plays the note.
fn neighbor_changed(level: &mut Level, state: BlockState, pos: BlockPos, _: BlockId, _: bool) {
    let signal = level.has_neighbor_signal(pos);
    if signal != state.flag(POWERED) {
        if signal {
            play_note(level, None, state, pos);
        }
        level.set_block_and_update(pos, state.set(POWERED, signal));
    }
}

/// `NoteBlock.playNote`: base instruments only play with air above.
fn play_note(level: &mut Level, source: Option<EntityId>, state: BlockState, pos: BlockPos) {
    if works_above_note_block(instrument(state)) || level.block(pos.above()).is_air() {
        // `NOTE_PLAY` (Bukkit's `NotePlayEvent`): a plugin may cancel or retune it; a
        // changed note travels as the block event's parameter (note + 1).
        let note = state.get(NOTE).unwrap_or(0);
        let mut param = 0;
        if let Some(ev) =
            crate::block::hook_events::fire(level, crate::hooks::EventKind::NotePlay, |base| {
                crate::hooks::Event {
                    pos,
                    key: instrument(state).to_owned(),
                    value: i64::from(note),
                    ..base
                }
            })
        {
            if ev.cancelled {
                return;
            }
            if ev.value != i64::from(note) {
                param = i32::try_from(ev.value.clamp(0, 24)).unwrap_or(0) + 1;
            }
        }
        level.block_event(pos, ids::NOTE_BLOCK, 0, param);
        level.game_event_at(source, events().note_block_play, pos);
    }
}

/// `NoteBlock.useWithoutItem`: the note goes up one step and plays.
fn use_without_item(
    level: &mut Level,
    state: BlockState,
    pos: BlockPos,
    context: &UseContext,
) -> Interaction {
    let note = state.get(NOTE).unwrap_or(0);
    let state = state.set(NOTE, (note + 1) % 25);
    level.set_block_and_update(pos, state);
    play_note(level, Some(context.player), state, pos);
    level.award_stat(context.player, crate::stats::custom::TUNE_NOTEBLOCK, 1);
    Interaction::Success
}

/// `NoteBlock.triggerEvent`: the sound, with the note's pitch for tunable instruments.
fn trigger_event(level: &mut Level, state: BlockState, pos: BlockPos, _: i32, param: i32) -> bool {
    let instrument = instrument(state);
    let pitch = if works_above_note_block(instrument) {
        1.0
    } else if param > 0 {
        pitch_from_note(param - 1)
    } else {
        pitch_from_note(state.get(NOTE).unwrap_or(0))
    };
    let mut direct = None;
    let sound = match instrument {
        // The `note_block_sound` of the head above (`getCustomSoundId`), sent as a direct
        // variable range sound event of that name (also one only a resource pack knows).
        "custom_head" => {
            let custom = match level.block_entity(pos.above()) {
                Some(crate::state::level::block_entity::BlockEntity::Skull(s)) => {
                    s.note_block_sound.clone()
                }
                _ => None,
            };
            let Some(custom) = custom else {
                return false;
            };
            direct = hybrid_protocol::types::Identifier::new(&custom).ok();
            u16::MAX
        }
        "zombie" => sound_id("block.note_block.imitate.zombie"),
        "skeleton" => sound_id("block.note_block.imitate.skeleton"),
        "creeper" => sound_id("block.note_block.imitate.creeper"),
        "dragon" => sound_id("block.note_block.imitate.ender_dragon"),
        "wither_skeleton" => sound_id("block.note_block.imitate.wither_skeleton"),
        "piglin" => sound_id("block.note_block.imitate.piglin"),
        base => {
            let mut name = [0u8; 48];
            let prefix = b"block.note_block.";
            let len = prefix.len() + base.len();
            name[..prefix.len()].copy_from_slice(prefix);
            name[prefix.len()..len].copy_from_slice(base.as_bytes());
            sound_id(std::str::from_utf8(&name[..len]).unwrap_or_default())
        }
    };
    let seed = level.random().next_long();
    if let Some(sound) = direct {
        use hybrid_protocol::packets::play::clientbound::{SoundDirect, SoundSource};
        // `(int)(x * 8.0)` of the block centre; the range of volume 3 is 48 blocks.
        let eighths = |v: i32| v.saturating_mul(8).saturating_add(4);
        let packet = SoundDirect {
            sound,
            fixed_range: None,
            source: SoundSource::Records,
            x: eighths(pos.x),
            y: eighths(pos.y),
            z: eighths(pos.z),
            volume: 3.0,
            pitch,
            seed,
        };
        let at = hybrid_base::Vec3::new(
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        );
        level
            .output()
            .push_nearby((at, 48.0, hybrid_protocol::SharedPacket::of(&packet)));
        return true;
    }
    if sound == u16::MAX {
        return true;
    }
    level.play_seeded_sound(
        None,
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
        sound,
        SOUND_RECORDS,
        3.0,
        pitch,
        seed,
    );
    true
}
