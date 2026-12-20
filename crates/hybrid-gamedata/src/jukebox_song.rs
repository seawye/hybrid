//! The `minecraft:jukebox_song` registry and the songs of music disc items.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_item::ItemStack;

/// A `minecraft:jukebox_song` registry entry (`JukeboxSong`).
#[derive(Clone, Debug, PartialEq)]
pub struct JukeboxSong {
    /// The registry name.
    pub name: String,
    /// `lengthInSeconds`.
    pub length_in_seconds: f32,
    /// `comparatorOutput`.
    pub comparator_output: i32,
}

impl JukeboxSong {
    /// Reads a registry entry's JSON.
    pub fn from_json(name: &str, json: &serde_json::Value) -> JukeboxSong {
        JukeboxSong {
            name: name.to_owned(),
            length_in_seconds: json["length_in_seconds"].as_f64().unwrap_or(0.0) as f32,
            comparator_output: json["comparator_output"].as_i64().unwrap_or(0) as i32,
        }
    }

    /// `lengthInTicks`.
    #[inline]
    pub fn length_in_ticks(&self) -> i64 {
        (self.length_in_seconds * 20.0).ceil() as i64
    }

    /// `hasFinished(ticksElapsed)`.
    #[inline]
    pub fn has_finished(&self, ticks: i64) -> bool {
        ticks >= self.length_in_ticks() + 20
    }
}

/// The song of a registry id.
fn song<R>(
    data: Option<&crate::GameData>,
    id: u32,
    f: impl FnOnce(&JukeboxSong) -> R,
) -> Option<R> {
    data?.jukebox_songs.get(usize::try_from(id).ok()?).map(f)
}

/// `JukeboxSong.fromStack` with the song itself: a registry entry, or the inline
/// (`Holder.direct`) song of a patched `jukebox_playable`.
pub fn song_from_stack(data: Option<&crate::GameData>, stack: &ItemStack) -> Option<JukeboxSong> {
    use hybrid_protocol::components::ids::JUKEBOX_PLAYABLE;
    if let Some(v) = stack.patch().and_then(|p| p.get(JUKEBOX_PLAYABLE))
        && !stack.is_empty()
    {
        let mut r = hybrid_protocol::codec::Reader::new(v);
        if r.varint().ok()? == 0 {
            return inline_song(&mut r);
        }
    }
    song_of(data, stack).and_then(|id| song(data, id, Clone::clone))
}

/// `JukeboxSong.DIRECT_STREAM_CODEC`: the sound event (holder), the description (a text
/// component), `length_in_seconds` and `comparator_output`. The name stays empty.
pub fn inline_song(r: &mut hybrid_protocol::codec::Reader<'_>) -> Option<JukeboxSong> {
    // `SoundEvent.STREAM_CODEC`: a registry id + 1, or 0 with the location and the range.
    if r.varint().ok()? == 0 {
        r.string(32767).ok()?;
        if r.u8().ok()? != 0 {
            r.f32().ok()?;
        }
    }
    let mut rest = r.take_rest();
    hybrid_nbt::read::read_network(&mut rest, &mut hybrid_nbt::read::Budget::network())
        .ok()?;
    let mut r = hybrid_protocol::codec::Reader::new(rest);
    Some(JukeboxSong {
        name: String::new(),
        length_in_seconds: r.f32().ok()?,
        comparator_output: r.varint().ok()?,
    })
}

/// The registry id of a song (`-1` for an inline song, `Registry.getId` of a direct holder).
pub fn song_id(data: Option<&crate::GameData>, s: &JukeboxSong) -> i32 {
    data.and_then(|d| {
        d.jukebox_songs
            .iter()
            .position(|e| e.name == s.name && !s.name.is_empty())
    })
    .and_then(|i| i32::try_from(i).ok())
    .unwrap_or(-1)
}

/// `JukeboxSong.fromStack`: the registry id of the stack's `jukebox_playable` song (a patched
/// holder or the default of the music discs). Inline songs are not registered and give none.
pub fn song_of(data: Option<&crate::GameData>, stack: &ItemStack) -> Option<u32> {
    use hybrid_protocol::components::ids::JUKEBOX_PLAYABLE;
    if stack.is_empty() {
        return None;
    }
    if let Some(p) = stack.patch() {
        if let Some(v) = p.get(JUKEBOX_PLAYABLE) {
            let holder = hybrid_protocol::codec::Reader::new(v).varint().ok()?;
            return u32::try_from(holder.checked_sub(1)?).ok();
        }
        if p.is_removed(JUKEBOX_PLAYABLE) {
            return None;
        }
    }
    // The music discs: `music_disc_<song>` plays `minecraft:<song>`.
    let name = hybrid_item::item::item_id(stack).name();
    let song = name.strip_prefix("minecraft:music_disc_")?;
    data?
        .jukebox_songs
        .iter()
        .position(|s| hybrid_data::registry::is_identifier(&s.name, song))
        .and_then(|i| u32::try_from(i).ok())
}

/// Whether a stack has the `jukebox_playable` component.
pub fn is_playable(stack: &ItemStack) -> bool {
    use hybrid_protocol::components::ids::JUKEBOX_PLAYABLE;
    match stack.patch() {
        Some(p) if p.get(JUKEBOX_PLAYABLE).is_some() => true,
        Some(p) if p.is_removed(JUKEBOX_PLAYABLE) => false,
        _ => {
            !stack.is_empty()
                && hybrid_item::item::item_id(stack)
                    .name()
                    .starts_with("minecraft:music_disc_")
        }
    }
}
