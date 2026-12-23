//! `hybrid.audio`: audio for the players of a voice chat, played by plugins. A provider (the
//! voice chat plugin) registers a record of functions; consumers open channels through the host,
//! which hands each call to the provider that registered with the highest [`service_priority`]
//! (of equal priorities the later registration) when the channel was opened.
//!
//! A channel sends Opus frames (20 ms, 48 kHz) to the players with a voice chat mod who hear it:
//! a [`audio_channel::LOCATIONAL`] channel from a fixed point, an [`audio_channel::ENTITY`] one
//! from an entity (a player is followed by the provider; for any other entity the consumer moves
//! the channel with `update`), a [`audio_channel::STATIC`] one without position to the players
//! added with `target`. Frames may also be 16-bit PCM, which the provider encodes on the calling
//! thread. Queued frames ([`audio_frame_flag::QUEUE`]) are sent by the provider one every 20 ms,
//! so a plugin may hand over up to a minute at once from any thread; other frames go out at
//! once. Players who turned their voice chat off hear nothing.
//!
//! Handles (channels and codecs) belong to the plugin that opened them: the host closes them
//! when that plugin is disabled, and they answer [`status::NOT_FOUND`] once their provider is
//! gone. Without a provider every call but `provider_register` answers [`status::NOT_FOUND`]. Nothing
//! runs while no plugin opens a channel.

use super::prelude::*;
#[allow(unused_imports, reason = "the documentation links to it")]
use super::services::service_priority;

decl! {
    types {
        /// Opens a channel (`spec`) and writes the provider's handle of it to `out`.
        pub type AudioOpenFn = unsafe extern "C" fn(
            user: *mut c_void,
            spec: *const AudioChannelSpec,
            out: *mut u64,
        ) -> Status;
        /// Changes a channel's position, entity, distance, flags and category to those of
        /// `spec` (its kind and id stay).
        pub type AudioUpdateFn = unsafe extern "C" fn(
            user: *mut c_void,
            channel: u64,
            spec: *const AudioChannelSpec,
        ) -> Status;
        /// Adds `player` to the receivers of a static channel, or removes it (`add` zero); the
        /// all-zero UUID with `add` zero removes every receiver.
        pub type AudioTargetFn = unsafe extern "C" fn(
            user: *mut c_void,
            channel: u64,
            player: Uuid,
            add: Bool,
        ) -> Status;
        /// Sends a frame (`format` one of [`audio_format`], `flags` of [`audio_frame_flag`]).
        /// [`status::LIMIT`] when the channel's queue is full.
        pub type AudioFrameFn = unsafe extern "C" fn(
            user: *mut c_void,
            channel: u64,
            format: u32,
            data: Bytes,
            flags: u32,
        ) -> Status;
        /// Closes a channel or a codec; a channel's queued frames are dropped.
        pub type AudioCloseFn = unsafe extern "C" fn(user: *mut c_void, handle: u64);
        /// Opens a codec (`kind` one of [`audio_codec`], `mode` one of [`audio_mode`]) and
        /// writes its handle to `out`.
        pub type AudioCodecOpenFn = unsafe extern "C" fn(
            user: *mut c_void,
            kind: u32,
            mode: u32,
            out: *mut u64,
        ) -> Status;
        /// Runs a codec on one frame: an encoder takes 960 samples of 16-bit PCM (little
        /// endian) and writes Opus, a decoder takes Opus (empty: a lost frame) and writes 960
        /// samples.
        pub type AudioCodecFn = unsafe extern "C" fn(
            user: *mut c_void,
            codec: u64,
            data: Bytes,
            out: *const ByteSink,
        ) -> Status;
        /// Adds a volume category, or replaces the one with its id.
        pub type AudioCategoryFn =
            unsafe extern "C" fn(user: *mut c_void, spec: *const AudioCategorySpec) -> Status;
        /// Removes the volume category `id`.
        pub type AudioCategoryRemoveFn = unsafe extern "C" fn(user: *mut c_void, id: Str) -> Status;
        /// Writes the voice chat state of `player` to `out`.
        pub type AudioStateFn = unsafe extern "C" fn(
            user: *mut c_void,
            player: Uuid,
            out: *mut AudioVoiceState,
        ) -> Status;
    }
    consts {
        /// Kinds of channels ([`AudioChannelSpec::kind`]).
        pub mod audio_channel: u32 {
            /// Heard around a fixed point ([`AudioChannelSpec::pos`]).
            LOCATIONAL = 1,
            /// Heard around an entity ([`AudioChannelSpec::entity`]).
            ENTITY = 2,
            /// Heard by its targets only, without position.
            STATIC = 3,
        }
        /// Flags of [`AudioChannelSpec::flags`].
        pub mod audio_channel_flag: u32 {
            /// Whispered: heard as a whispering player (entity channels).
            WHISPER = 1,
        }
        /// Formats of frames.
        pub mod audio_format: u32 {
            /// One Opus packet of 20 ms at 48 kHz; empty: the end of a stream.
            OPUS = 1,
            /// 960 samples (20 ms at 48 kHz, mono) of 16-bit PCM, little endian.
            PCM16 = 2,
        }
        /// Flags of a frame.
        pub mod audio_frame_flag: u32 {
            /// Sent by the provider 20 ms after the frame before it, instead of at once.
            QUEUE = 1,
        }
        /// Kinds of codecs.
        pub mod audio_codec: u32 {
            /// PCM to Opus.
            ENCODER = 1,
            /// Opus to PCM.
            DECODER = 2,
        }
        /// Opus applications of an encoder (the numbers of the voice chat's `codec` setting).
        pub mod audio_mode: u32 {
            /// Speech.
            VOIP = 0,
            /// Music and other audio.
            AUDIO = 1,
            /// The lowest delay.
            RESTRICTED_LOWDELAY = 2,
        }
        /// Flags of [`AudioVoiceState::flags`].
        pub mod audio_state: u32 {
            /// The player's client has a voice chat mod.
            HAS_MOD = 1,
            /// Its voice connection is up.
            CONNECTED = 2,
            /// It turned the voice chat off.
            DISABLED = 4,
            /// The mod is Plasmo Voice (else Simple Voice Chat).
            PLASMO = 8,
        }
    }
    structs {
        /// An audio provider.
        pub struct AudioSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`service_priority`].
            pub priority: u32,
            /// How far players hear each other, in blocks: the default distance of channels.
            pub distance: f64,
            /// Passed to every function.
            pub user: *mut c_void,
            /// Frees `user` when the provider goes away; null: nothing to free.
            pub drop: Option<DropFn>,
            /// Opens a channel.
            pub open: AudioOpenFn,
            /// Changes a channel.
            pub update: AudioUpdateFn,
            /// Adds or removes receivers of a static channel.
            pub target: AudioTargetFn,
            /// Sends a frame.
            pub frame: AudioFrameFn,
            /// Closes a channel or codec.
            pub close: AudioCloseFn,
            /// Opens a codec.
            pub codec_open: AudioCodecOpenFn,
            /// Runs a codec.
            pub codec: AudioCodecFn,
            /// Adds a volume category.
            pub category: AudioCategoryFn,
            /// Removes a volume category.
            pub category_remove: AudioCategoryRemoveFn,
            /// A player's voice chat state.
            pub state: AudioStateFn,
        }
        /// A channel to open or change.
        pub struct AudioChannelSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`audio_channel`].
            pub kind: u32,
            /// The channel's id, which the clients see as the sound's source; all zero: the
            /// provider picks one.
            pub id: Uuid,
            /// The world of a locational or entity channel.
            pub world: WorldHandle,
            /// The position of a locational channel; of an entity channel whose entity is not a
            /// player.
            pub pos: Vec3,
            /// The entity of an entity channel.
            pub entity: Uuid,
            /// How far it is heard, in blocks; 0 or less: the provider's distance.
            pub distance: f32,
            /// Flags of [`audio_channel_flag`].
            pub flags: u32,
            /// The volume category players set its volume with (`category`); empty: none.
            pub category: Str,
        }
        /// A volume category: a slider in the players' voice chat settings for the channels of
        /// that category.
        pub struct AudioCategorySpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The id: 1 to 16 bytes of `a`-`z` and `_`.
            pub id: Str,
            /// The name players see.
            pub name: Str,
            /// A description; empty: none.
            pub description: Str,
            /// A 16 by 16 icon of ARGB pixels as 32-bit big-endian numbers, row by row (1024
            /// bytes); empty: none.
            pub icon: Bytes,
        }
        /// A player's voice chat state.
        pub struct AudioVoiceState {
            /// Size of this record in bytes (set by the host).
            pub size: u32,
            /// Flags of [`audio_state`].
            pub flags: u32,
            /// The group it talks in; all zero: none.
            pub group: Uuid,
        }
    }
}

output_by_pointer!(AudioVoiceState);

interface! {
    /// Audio for the players of a voice chat, played by plugins.
    pub interface Audio = "hybrid.audio" (1, 0), export hybrid_audio {
        /// Becomes an audio provider; replaces the plugin's earlier one.
        fn provider_register(plugin: PluginId, spec: In<AudioSpec>) [host];
        /// Removes the plugin's audio provider; the channels and codecs it served answer
        /// [`status::NOT_FOUND`] from then on.
        fn provider_unregister(plugin: PluginId) [host];
        /// How far players hear each other, in blocks.
        fn distance(plugin: PluginId) -> f64 [host];
        /// Opens a channel; its handle. [`status::LIMIT`] past 256 open channels of the plugin.
        fn open(plugin: PluginId, spec: In<AudioChannelSpec>) -> u64 [host];
        /// Changes a channel's position, entity, distance, flags and category (its kind and id
        /// stay).
        fn update(plugin: PluginId, channel: u64, spec: In<AudioChannelSpec>) [host];
        /// Adds `player` to the receivers of a static channel, or removes it; the all-zero UUID
        /// removes every receiver.
        fn target(plugin: PluginId, channel: u64, player: Uuid, add: Bool) [host];
        /// Sends a frame (one of [`audio_format`], flags of [`audio_frame_flag`]).
        /// [`status::LIMIT`] when a minute of frames waits in the channel's queue.
        fn frame(plugin: PluginId, channel: u64, format: u32, data: Bytes, flags: u32) [host];
        /// Closes a channel or codec of the plugin.
        fn close(plugin: PluginId, handle: u64) [host];
        /// Opens an Opus codec (one of [`audio_codec`], one of [`audio_mode`]); its handle.
        /// [`status::LIMIT`] past 256 open codecs of the plugin.
        fn codec_open(plugin: PluginId, kind: u32, mode: u32) -> u64 [host];
        /// Runs a codec on one frame (see [`AudioCodecFn`]).
        fn codec(plugin: PluginId, codec: u64, data: Bytes) -> Bytes [host];
        /// Adds a volume category, or replaces the plugin's one with its id. The host removes
        /// it when the plugin is disabled.
        fn category(plugin: PluginId, spec: In<AudioCategorySpec>) [host];
        /// Removes the plugin's volume category `id`.
        fn category_remove(plugin: PluginId, id: Str) [host];
        /// The voice chat state of `player`; [`status::NOT_FOUND`] for a player who is not
        /// online.
        fn voice_state(plugin: PluginId, player: Uuid) -> AudioVoiceState [host];
    }
}

unit!(Audio);
