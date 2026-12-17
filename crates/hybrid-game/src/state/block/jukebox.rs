use crate::item::ItemStack;
use hybrid_gamedata::jukebox_song::JukeboxSong;

/// The data of a `JukeboxBlockEntity` with its `JukeboxSongPlayer`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Jukebox {
    /// The disc.
    pub item: ItemStack,
    /// The playing song (`song`): a registry entry or the disc's inline song.
    pub song: Option<JukeboxSong>,
    /// `ticksSinceSongStarted`.
    pub ticks_since_song_started: i64,
    /// `playlistPosition`: the chest slot the playlist last took a disc from.
    pub playlist_position: Option<i32>,
}
