//! Audio for the players of the voice chat (`hybrid.audio`): a plugin opens a [`Channel`] and
//! sends it Opus or PCM frames (20 ms at 48 kHz, mono); the players with a voice chat mod
//! (Simple Voice Chat or Plasmo Voice) who are in range hear them, quieter with distance. The
//! voice chat plugin (`hybrid-voice`) provides it; without it every call answers
//! [`ErrorCode::NotFound`](crate::ErrorCode::NotFound).
//!
//! Every call works from any thread. Queued frames ([`Channel::queue_pcm`],
//! [`Channel::queue_opus`]) are played by the provider one every 20 ms, so a plugin can hand over
//! up to a minute at once, e.g. from a scheduler task; [`ErrorCode::Limit`](crate::ErrorCode)
//! says the queue is full. A channel closes when it is dropped; the host closes what a plugin
//! left open when it is disabled.
//!
//! ```no_run
//! use hybrid_plugin::audio::{Channel, ChannelSpec, FRAME_SAMPLES};
//! use hybrid_plugin::prelude::*;
//!
//! // A jukebox at (10, 64, 20) plays a tone for one second, heard up to 32 blocks away.
//! fn play(world: WorldHandle) -> Result<Channel> {
//!     let channel = Channel::open(&ChannelSpec::locational(world, [10.5, 64.5, 20.5]).distance(32.0))?;
//!     for i in 0..50 {
//!         let frame: Vec<i16> = (0..FRAME_SAMPLES)
//!             .map(|s| (((i * FRAME_SAMPLES + s) as f32 * 0.0572).sin() * 8000.0) as i16)
//!             .collect();
//!         channel.queue_pcm(&frame)?;
//!     }
//!     Ok(channel) // keep it until the sound has played: dropping it stops the sound
//! }
//! ```

use std::ffi::c_void;

use hybrid_abi::audio::{
    AudioCategorySpec, AudioChannelSpec, AudioSpec, AudioVoiceState, audio_channel,
    audio_channel_flag, audio_codec, audio_format, audio_frame_flag, audio_mode, audio_state,
};
use hybrid_abi::{
    self as abi, Bool, ByteSink, Bytes, Status, Str, Uuid, Vec3, WorldHandle, status,
};

use crate::entry::guard;
use crate::error::Result;
use crate::raw;
use crate::services::ServicePriority;
use crate::text::str;

/// Samples of one frame: 20 ms at 48 kHz.
pub const FRAME_SAMPLES: usize = 960;

/// Where a channel is heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChannelKind {
    /// Around a fixed point.
    Locational,
    /// Around an entity: a player is followed by the voice chat, any other entity is heard at
    /// the position of the spec, which [`Channel::update`] moves.
    Entity,
    /// By its targets ([`Channel::add_target`]), without position.
    Static,
}

/// A channel to open, or its new place for [`Channel::update`].
#[derive(Clone, Debug)]
pub struct ChannelSpec {
    pub kind: ChannelKind,
    /// The id the clients see as the source; zero: the voice chat picks one.
    pub id: Uuid,
    pub world: WorldHandle,
    pub pos: [f64; 3],
    pub entity: Uuid,
    /// How far it is heard, in blocks; 0: the voice chat's distance.
    pub distance: f32,
    /// Heard as a whisper.
    pub whisper: bool,
    /// The volume category (see [`add_category`]); empty: none.
    pub category: String,
}

impl ChannelSpec {
    fn new(kind: ChannelKind, world: WorldHandle) -> ChannelSpec {
        ChannelSpec {
            kind,
            id: Uuid::from_u128(0),
            world,
            pos: [0.0; 3],
            entity: Uuid::from_u128(0),
            distance: 0.0,
            whisper: false,
            category: String::new(),
        }
    }

    /// Heard around `pos` in `world`.
    pub fn locational(world: WorldHandle, pos: [f64; 3]) -> ChannelSpec {
        ChannelSpec {
            pos,
            ..ChannelSpec::new(ChannelKind::Locational, world)
        }
    }

    /// Heard around the entity `entity` of `world`, which is at `pos` now.
    pub fn entity(world: WorldHandle, entity: Uuid, pos: [f64; 3]) -> ChannelSpec {
        ChannelSpec {
            pos,
            entity,
            ..ChannelSpec::new(ChannelKind::Entity, world)
        }
    }

    /// Heard by its targets only.
    pub fn targets() -> ChannelSpec {
        ChannelSpec::new(
            ChannelKind::Static,
            WorldHandle {
                index: 0,
                generation: 0,
            },
        )
    }

    /// With a distance in blocks.
    #[must_use]
    pub fn distance(mut self, blocks: f32) -> ChannelSpec {
        self.distance = blocks;
        self
    }

    /// In a volume category.
    #[must_use]
    pub fn category(mut self, id: &str) -> ChannelSpec {
        id.clone_into(&mut self.category);
        self
    }

    /// With the id the clients see.
    #[must_use]
    pub fn id(mut self, id: Uuid) -> ChannelSpec {
        self.id = id;
        self
    }

    /// The record for the host; valid while `self` lives.
    fn raw(&self) -> AudioChannelSpec {
        AudioChannelSpec {
            size: abi::size_of::<AudioChannelSpec>(),
            kind: match self.kind {
                ChannelKind::Locational => audio_channel::LOCATIONAL,
                ChannelKind::Entity => audio_channel::ENTITY,
                ChannelKind::Static => audio_channel::STATIC,
            },
            id: self.id,
            world: self.world,
            pos: Vec3 {
                x: self.pos[0],
                y: self.pos[1],
                z: self.pos[2],
            },
            entity: self.entity,
            distance: self.distance,
            flags: if self.whisper {
                audio_channel_flag::WHISPER
            } else {
                0
            },
            category: Str::new(&self.category),
        }
    }

    /// The spec of a host record; `None` for an unknown kind.
    ///
    /// # Safety
    /// The record's string is valid for `'_`.
    unsafe fn from_raw(r: &AudioChannelSpec) -> Option<ChannelSpec> {
        Some(ChannelSpec {
            kind: match r.kind {
                audio_channel::LOCATIONAL => ChannelKind::Locational,
                audio_channel::ENTITY => ChannelKind::Entity,
                audio_channel::STATIC => ChannelKind::Static,
                _ => return None,
            },
            id: r.id,
            world: r.world,
            pos: [r.pos.x, r.pos.y, r.pos.z],
            entity: r.entity,
            distance: r.distance,
            whisper: r.flags & audio_channel_flag::WHISPER != 0,
            // SAFETY: the caller's promise.
            category: unsafe { str(r.category) }.to_owned(),
        })
    }
}

fn pcm_bytes(samples: &[i16]) -> Vec<u8> {
    samples.iter().flat_map(|s| s.to_le_bytes()).collect()
}

/// An open channel; closed when dropped.
#[derive(Debug)]
pub struct Channel(u64);

impl Channel {
    /// Opens a channel. [`ErrorCode::Limit`](crate::ErrorCode) past 256 open channels of the
    /// plugin.
    pub fn open(spec: &ChannelSpec) -> Result<Channel> {
        raw::audio::open(&spec.raw()).map(Channel)
    }

    /// Moves the channel, changes its distance or category (its kind and id stay).
    pub fn update(&self, spec: &ChannelSpec) -> Result<()> {
        raw::audio::update(self.0, &spec.raw())
    }

    /// Lets `player` hear a static channel.
    pub fn add_target(&self, player: Uuid) -> Result<()> {
        raw::audio::target(self.0, player, true)
    }

    /// Stops `player` hearing a static channel.
    pub fn remove_target(&self, player: Uuid) -> Result<()> {
        raw::audio::target(self.0, player, false)
    }

    /// Sends one Opus packet (20 ms) at once.
    pub fn send_opus(&self, packet: &[u8]) -> Result<()> {
        raw::audio::frame(self.0, audio_format::OPUS, packet, 0)
    }

    /// Queues one Opus packet: played 20 ms after the one before it.
    pub fn queue_opus(&self, packet: &[u8]) -> Result<()> {
        raw::audio::frame(self.0, audio_format::OPUS, packet, audio_frame_flag::QUEUE)
    }

    /// Sends 960 samples of PCM (20 ms at 48 kHz, mono) at once.
    pub fn send_pcm(&self, samples: &[i16]) -> Result<()> {
        raw::audio::frame(self.0, audio_format::PCM16, &pcm_bytes(samples), 0)
    }

    /// Queues 960 samples of PCM: played 20 ms after the frame before it.
    pub fn queue_pcm(&self, samples: &[i16]) -> Result<()> {
        raw::audio::frame(
            self.0,
            audio_format::PCM16,
            &pcm_bytes(samples),
            audio_frame_flag::QUEUE,
        )
    }

    /// Ends the current sound: the clients stop waiting for more frames.
    pub fn end(&self) -> Result<()> {
        raw::audio::frame(self.0, audio_format::OPUS, &[], audio_frame_flag::QUEUE)
    }

    /// The host's handle.
    pub fn handle(&self) -> u64 {
        self.0
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        let _ = raw::audio::close(self.0);
    }
}

/// An Opus encoder (PCM to Opus) of the voice chat; closed when dropped.
#[derive(Debug)]
pub struct Encoder(u64);

impl Encoder {
    /// A new encoder for speech (`music` false) or music.
    pub fn new(music: bool) -> Result<Encoder> {
        let mode = if music {
            audio_mode::AUDIO
        } else {
            audio_mode::VOIP
        };
        raw::audio::codec_open(audio_codec::ENCODER, mode).map(Encoder)
    }

    /// Encodes 960 samples into one Opus packet.
    pub fn encode(&self, samples: &[i16]) -> Result<Vec<u8>> {
        raw::audio::codec(self.0, &pcm_bytes(samples))
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        let _ = raw::audio::close(self.0);
    }
}

/// An Opus decoder (Opus to PCM) of the voice chat; closed when dropped.
#[derive(Debug)]
pub struct Decoder(u64);

impl Decoder {
    /// A new decoder.
    pub fn new() -> Result<Decoder> {
        raw::audio::codec_open(audio_codec::DECODER, audio_mode::VOIP).map(Decoder)
    }

    /// Decodes one Opus packet (empty: a lost one) into 960 samples.
    pub fn decode(&self, packet: &[u8]) -> Result<Vec<i16>> {
        let bytes = raw::audio::codec(self.0, packet)?;
        Ok(bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b))
            .collect())
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let _ = raw::audio::close(self.0);
    }
}

/// A volume category: a slider in the players' voice chat settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Category {
    /// 1 to 16 of `a`-`z` and `_`.
    pub id: String,
    pub name: String,
    pub description: String,
    /// 16 by 16 ARGB pixels, row by row; empty: none.
    pub icon: Vec<u32>,
}

/// Adds a volume category (replaces this plugin's one with its id). Removed when the plugin is
/// disabled.
pub fn add_category(category: &Category) -> Result<()> {
    let icon: Vec<u8> = category.icon.iter().flat_map(|p| p.to_be_bytes()).collect();
    raw::audio::category(&AudioCategorySpec {
        size: abi::size_of::<AudioCategorySpec>(),
        id: Str::new(&category.id),
        name: Str::new(&category.name),
        description: Str::new(&category.description),
        icon: Bytes::new(&icon),
    })
}

/// Removes this plugin's volume category `id`.
pub fn remove_category(id: &str) -> Result<()> {
    raw::audio::category_remove(id)
}

/// How far players hear each other, in blocks: the default distance of channels.
pub fn distance() -> Result<f64> {
    raw::audio::distance()
}

/// A player's voice chat state.
#[derive(Clone, Copy, Debug)]
pub struct VoiceState {
    /// The client has a voice chat mod.
    pub has_mod: bool,
    /// Its voice connection is up.
    pub connected: bool,
    /// It turned the voice chat off.
    pub disabled: bool,
    /// The mod is Plasmo Voice.
    pub plasmo: bool,
    /// Its group; zero: none.
    pub group: Uuid,
}

impl VoiceState {
    fn from_raw(r: &AudioVoiceState) -> VoiceState {
        VoiceState {
            has_mod: r.flags & audio_state::HAS_MOD != 0,
            connected: r.flags & audio_state::CONNECTED != 0,
            disabled: r.flags & audio_state::DISABLED != 0,
            plasmo: r.flags & audio_state::PLASMO != 0,
            group: r.group,
        }
    }

    fn to_raw(self) -> AudioVoiceState {
        let mut flags = 0;
        for (on, flag) in [
            (self.has_mod, audio_state::HAS_MOD),
            (self.connected, audio_state::CONNECTED),
            (self.disabled, audio_state::DISABLED),
            (self.plasmo, audio_state::PLASMO),
        ] {
            if on {
                flags |= flag;
            }
        }
        AudioVoiceState {
            size: abi::size_of::<AudioVoiceState>(),
            flags,
            group: self.group,
        }
    }
}

/// The voice chat state of an online player.
pub fn voice_state(player: Uuid) -> Result<VoiceState> {
    raw::audio::voice_state(player).map(|r| VoiceState::from_raw(&r))
}

/// A frame for a provider.
#[derive(Clone, Copy, Debug)]
pub enum Frame<'a> {
    /// One Opus packet; empty: the end of a sound.
    Opus(&'a [u8]),
    /// 960 samples of PCM, little endian.
    Pcm(&'a [u8]),
}

/// What an audio provider (the voice chat) does. Every function may be called from any thread,
/// also from several at once; keep them short.
pub trait AudioProvider: Send + Sync + 'static {
    /// Opens a channel; its handle.
    fn open(&self, spec: &ChannelSpec) -> Result<u64>;
    /// Changes a channel.
    fn update(&self, channel: u64, spec: &ChannelSpec) -> Result<()>;
    /// Adds or removes a receiver of a static channel; zero with `add` false: all.
    fn target(&self, channel: u64, player: Uuid, add: bool) -> Result<()>;
    /// Sends a frame, or queues it (`queued`).
    fn frame(&self, channel: u64, frame: Frame<'_>, queued: bool) -> Result<()>;
    /// Closes a channel or codec.
    fn close(&self, handle: u64);
    /// Opens a codec (`encoder` or decoder, `mode` one of `audio_mode`); its handle.
    fn codec_open(&self, encoder: bool, mode: u32) -> Result<u64>;
    /// Runs a codec on one frame.
    fn codec(&self, codec: u64, data: &[u8]) -> Result<Vec<u8>>;
    /// Adds or replaces a volume category.
    fn category(&self, category: &Category) -> Result<()>;
    /// Removes a volume category.
    fn category_remove(&self, id: &str) -> Result<()>;
    /// A player's voice chat state.
    fn voice_state(&self, player: Uuid) -> Result<VoiceState>;
}

type ProviderBox = Box<dyn AudioProvider>;

fn provider_of<'a>(user: *mut c_void) -> &'a dyn AudioProvider {
    // SAFETY: `user` is the box `register_provider` made; it lives while the host calls it.
    unsafe { &**user.cast::<ProviderBox>() }
}

fn done(result: Result<()>) -> Status {
    match result {
        Ok(()) => status::OK,
        Err(e) => e.status(),
    }
}

/// Writes a handle to the host's output.
fn handle_out(result: Result<u64>, out: *mut u64) -> Status {
    // SAFETY: the host's output is valid for the call, or null.
    let Some(out) = (unsafe { out.as_mut() }) else {
        return status::INVALID_ARGUMENT;
    };
    match result {
        Ok(h) => {
            *out = h;
            status::OK
        }
        Err(e) => e.status(),
    }
}

unsafe extern "C" fn drop_provider(user: *mut c_void) {
    let _ = guard(|| {
        // SAFETY: `user` is the box `register_provider` made, freed once.
        drop(unsafe { Box::from_raw(user.cast::<ProviderBox>()) });
        status::OK
    });
}

unsafe extern "C" fn open(
    user: *mut c_void,
    spec: *const AudioChannelSpec,
    out: *mut u64,
) -> Status {
    guard(|| {
        // SAFETY: the host's record and its string are valid for the call.
        let Some(spec) =
            (unsafe { spec.as_ref() }).and_then(|s| unsafe { ChannelSpec::from_raw(s) })
        else {
            return status::INVALID_ARGUMENT;
        };
        handle_out(provider_of(user).open(&spec), out)
    })
}

unsafe extern "C" fn update(
    user: *mut c_void,
    channel: u64,
    spec: *const AudioChannelSpec,
) -> Status {
    guard(|| {
        // SAFETY: the host's record and its string are valid for the call.
        let Some(spec) =
            (unsafe { spec.as_ref() }).and_then(|s| unsafe { ChannelSpec::from_raw(s) })
        else {
            return status::INVALID_ARGUMENT;
        };
        done(provider_of(user).update(channel, &spec))
    })
}

unsafe extern "C" fn target(user: *mut c_void, channel: u64, player: Uuid, add: Bool) -> Status {
    guard(|| done(provider_of(user).target(channel, player, add != 0)))
}

unsafe extern "C" fn frame(
    user: *mut c_void,
    channel: u64,
    format: u32,
    data: Bytes,
    flags: u32,
) -> Status {
    guard(|| {
        // SAFETY: the host's bytes are valid for the call.
        let data = unsafe { data.as_slice() };
        let frame = match format {
            audio_format::OPUS => Frame::Opus(data),
            audio_format::PCM16 => Frame::Pcm(data),
            _ => return status::INVALID_ARGUMENT,
        };
        done(provider_of(user).frame(channel, frame, flags & audio_frame_flag::QUEUE != 0))
    })
}

unsafe extern "C" fn close(user: *mut c_void, handle: u64) {
    let _ = guard(|| {
        provider_of(user).close(handle);
        status::OK
    });
}

unsafe extern "C" fn codec_open(user: *mut c_void, kind: u32, mode: u32, out: *mut u64) -> Status {
    guard(|| {
        handle_out(
            provider_of(user).codec_open(kind == audio_codec::ENCODER, mode),
            out,
        )
    })
}

unsafe extern "C" fn codec(
    user: *mut c_void,
    codec: u64,
    data: Bytes,
    out: *const ByteSink,
) -> Status {
    guard(|| {
        // SAFETY: the host's bytes are valid for the call.
        let data = unsafe { data.as_slice() };
        match provider_of(user).codec(codec, data) {
            Ok(bytes) => {
                // SAFETY: the host's sink is valid for the call, or null.
                let Some(out) = (unsafe { out.as_ref() }) else {
                    return status::INVALID_ARGUMENT;
                };
                // SAFETY: the sink's function takes its own state and bytes valid for the call.
                unsafe { (out.write)(out.state, Bytes::new(&bytes)) };
                status::OK
            }
            Err(e) => e.status(),
        }
    })
}

unsafe extern "C" fn category(user: *mut c_void, spec: *const AudioCategorySpec) -> Status {
    guard(|| {
        // SAFETY: the host's record is valid for the call, or null.
        let Some(spec) = (unsafe { spec.as_ref() }) else {
            return status::INVALID_ARGUMENT;
        };
        // SAFETY: the record's strings and bytes are valid for the call.
        let (id, name, description, icon) = unsafe {
            (
                str(spec.id),
                str(spec.name),
                str(spec.description),
                spec.icon.as_slice(),
            )
        };
        let category = Category {
            id: id.to_owned(),
            name: name.to_owned(),
            description: description.to_owned(),
            icon: icon
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| u32::from_be_bytes(*b))
                .collect(),
        };
        done(provider_of(user).category(&category))
    })
}

unsafe extern "C" fn category_remove(user: *mut c_void, id: Str) -> Status {
    guard(|| {
        // SAFETY: the host's string is valid for the call.
        let id = unsafe { str(id) };
        done(provider_of(user).category_remove(id))
    })
}

unsafe extern "C" fn state(user: *mut c_void, player: Uuid, out: *mut AudioVoiceState) -> Status {
    guard(|| {
        // SAFETY: the host's output is valid for the call, or null.
        let Some(out) = (unsafe { out.as_mut() }) else {
            return status::INVALID_ARGUMENT;
        };
        match provider_of(user).voice_state(player) {
            Ok(s) => {
                *out = s.to_raw();
                status::OK
            }
            Err(e) => e.status(),
        }
    })
}

/// Becomes the audio provider (replaces this plugin's earlier one); `distance` is how far
/// players hear each other.
pub fn register_provider(
    priority: ServicePriority,
    distance: f64,
    provider: impl AudioProvider,
) -> Result<()> {
    let user: *mut ProviderBox = Box::into_raw(Box::new(Box::new(provider)));
    let spec = AudioSpec {
        size: abi::size_of::<AudioSpec>(),
        priority: priority.raw(),
        distance,
        user: user.cast(),
        drop: Some(drop_provider),
        open,
        update,
        target,
        frame,
        close,
        codec_open,
        codec,
        category,
        category_remove,
        state,
    };
    let result = raw::audio::provider_register(&spec);
    if result.is_err() {
        // SAFETY: refused: the host never frees it, so it is still this call's.
        drop(unsafe { Box::from_raw(user) });
    }
    result
}

/// Removes this plugin's audio provider.
pub fn unregister_provider() -> Result<()> {
    raw::audio::provider_unregister()
}
