//! `hybrid.audio`: the host side of [`hybrid_abi::audio`]. The providers live in
//! [`crate::services`], the handles in [`crate::audio`].

#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::audio::*;
#[allow(
    unused_imports,
    clippy::wildcard_imports,
    reason = "the generated code names the definition's types"
)]
use hybrid_abi::{
    Aabb, BlockBox, BlockPos, BlockState, Bool, Bytes, Ctx, DataValue, Each, In, InOut, ItemStack,
    Items, ItemsMut, Key, Location, Opt, Owner, PluginId, Ptr, Str, Text, Uuid, Value, Vec3,
    WorldHandle,
};

hybrid_abi::hybrid_audio!(crate::api::generate::host_interface {
    global AudioGlobal, read AudioRead, write AudioWrite, host AudioHost;
});

use hybrid_abi::{size_of, status};

use crate::api::{Error, HostCall, Result};
use crate::audio::{Handle, Kind, MAX_CHANNELS, MAX_CODECS};
use crate::services::{Called, check, valid_priority};

/// Largest Opus frame (the codec's limit for one packet).
const MAX_OPUS: usize = 1275;
/// Bytes of one PCM frame: 960 samples of 16 bits.
const PCM_FRAME: usize = 960 * 2;

/// A record of at least the size of `T` (the 1.0 records), or an error.
fn full<T>(size: u32, what: &'static str) -> Result<()> {
    if size < size_of::<T>() {
        return Err(Error::invalid(what));
    }
    Ok(())
}

fn no_provider() -> Error {
    Error::not_found("no plugin provides audio")
}

fn gone() -> Error {
    Error::not_found("no such audio handle (closed, or its provider went away)")
}

/// Whether `id` is a valid volume category id: 1 to 16 bytes of `a`-`z` and `_`.
fn category_id(id: &str) -> bool {
    (1..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

fn channel_spec(spec: &AudioChannelSpec) -> Result<()> {
    full::<AudioChannelSpec>(spec.size, "the channel spec is too small")?;
    if !(audio_channel::LOCATIONAL..=audio_channel::STATIC).contains(&spec.kind) {
        return Err(Error::invalid("the kind is not one of audio_channel"));
    }
    if !spec.distance.is_finite()
        || !(spec.pos.x.is_finite() && spec.pos.y.is_finite() && spec.pos.z.is_finite())
    {
        return Err(Error::invalid("the position or distance is not finite"));
    }
    // SAFETY: the plugin's string is valid for the call.
    let category = unsafe { crate::api::generate::str_arg(spec.category) }?;
    if !category.is_empty() && !category_id(category) {
        return Err(Error::invalid("the category is not a valid category id"));
    }
    Ok(())
}

impl HostCall<'_> {
    /// The handle `id` of the calling plugin with its provider.
    fn handle(&self, id: u64, kind: Kind) -> Result<(Handle, Called<AudioSpec>)> {
        let handles = &self.inner.contracts.audio_handles;
        let handle = handles
            .get(self.plugin.local, id)
            .filter(|h| h.kind == kind)
            .ok_or_else(gone)?;
        let provider = self
            .inner
            .contracts
            .audio
            .by_seq(self.inner, handle.provider)
            .ok_or_else(gone)?;
        Ok((handle, provider))
    }

    fn provider(&self) -> Result<(u64, Called<AudioSpec>)> {
        self.inner
            .contracts
            .audio
            .first_seq(self.inner)
            .ok_or_else(no_provider)
    }

    /// Opens a handle of `kind` with the provider, within the plugin's limit.
    fn open_handle(
        &self,
        kind: Kind,
        limit: usize,
        open: impl FnOnce(&AudioSpec, *mut std::ffi::c_void, *mut u64) -> i32,
    ) -> Result<u64> {
        let handles = &self.inner.contracts.audio_handles;
        if handles.count(self.plugin.local, kind) >= limit {
            return Err(Error::new(
                status::LIMIT,
                format!("the plugin has {limit} audio handles of this kind open"),
            ));
        }
        let (seq, provider) = self.provider()?;
        let mut remote = 0u64;
        let s = provider.call(|spec, user| open(spec, user, &raw mut remote));
        check(s, "audio")?;
        Ok(handles.insert(Handle {
            consumer: self.plugin.local,
            provider: seq,
            remote,
            kind,
        }))
    }
}

impl AudioHost for HostCall<'_> {
    fn provider_register(&self, spec: &AudioSpec) -> Result<()> {
        full::<AudioSpec>(spec.size, "the audio spec is too small")?;
        if !valid_priority(spec.priority) {
            return Err(Error::invalid(
                "the priority is not one of service_priority",
            ));
        }
        self.inner.contracts.add_audio(self.plugin, *spec);
        Ok(())
    }

    fn provider_unregister(&self) -> Result<()> {
        use hybrid_abi::services::contract;
        if self.inner.contracts.remove(self.plugin, contract::AUDIO) {
            Ok(())
        } else {
            Err(Error::not_found("the plugin provides no audio"))
        }
    }

    fn distance(&self) -> Result<f64> {
        Ok(self.provider()?.1.spec.distance)
    }

    fn open(&self, spec: &AudioChannelSpec) -> Result<u64> {
        channel_spec(spec)?;
        self.open_handle(Kind::Channel, MAX_CHANNELS, |p, user, out| {
            // SAFETY: the provider's function with its data; the spec and output are valid for
            // the call.
            unsafe { (p.open)(user, spec, out) }
        })
    }

    fn update(&self, channel: u64, spec: &AudioChannelSpec) -> Result<()> {
        channel_spec(spec)?;
        let (handle, provider) = self.handle(channel, Kind::Channel)?;
        let s = provider.call(|p, user| {
            // SAFETY: the provider's function with its data; the spec is valid for the call.
            unsafe { (p.update)(user, handle.remote, spec) }
        });
        check(s, "audio")
    }

    fn target(&self, channel: u64, player: Uuid, add: bool) -> Result<()> {
        let (handle, provider) = self.handle(channel, Kind::Channel)?;
        let s = provider.call(|p, user| {
            // SAFETY: the provider's function with its data.
            unsafe { (p.target)(user, handle.remote, player, Bool::from(add)) }
        });
        check(s, "audio")
    }

    fn frame(&self, channel: u64, format: u32, data: &[u8], flags: u32) -> Result<()> {
        let valid = match format {
            audio_format::OPUS => data.len() <= MAX_OPUS,
            audio_format::PCM16 => data.len() == PCM_FRAME,
            _ => return Err(Error::invalid("the format is not one of audio_format")),
        };
        if !valid {
            return Err(Error::invalid(
                "the frame is not one Opus packet or 960 samples of PCM",
            ));
        }
        let (handle, provider) = self.handle(channel, Kind::Channel)?;
        let s = provider.call(|p, user| {
            // SAFETY: the provider's function with its data; the bytes are valid for the call.
            unsafe {
                (p.frame)(
                    user,
                    handle.remote,
                    format,
                    Bytes {
                        ptr: data.as_ptr(),
                        len: data.len(),
                    },
                    flags,
                )
            }
        });
        if s == status::LIMIT {
            return Err(Error::new(status::LIMIT, "the channel's queue is full"));
        }
        check(s, "audio")
    }

    fn close(&self, handle: u64) -> Result<()> {
        let handles = &self.inner.contracts.audio_handles;
        let h = handles.remove(self.plugin.local, handle).ok_or_else(gone)?;
        if let Some(provider) = self.inner.contracts.audio.by_seq(self.inner, h.provider) {
            provider.call(|p, user| {
                // SAFETY: the provider's function with its data.
                unsafe { (p.close)(user, h.remote) };
                status::OK
            });
        }
        Ok(())
    }

    fn codec_open(&self, kind: u32, mode: u32) -> Result<u64> {
        if !(audio_codec::ENCODER..=audio_codec::DECODER).contains(&kind) {
            return Err(Error::invalid("the kind is not one of audio_codec"));
        }
        if mode > audio_mode::RESTRICTED_LOWDELAY {
            return Err(Error::invalid("the mode is not one of audio_mode"));
        }
        self.open_handle(Kind::Codec, MAX_CODECS, |p, user, out| {
            // SAFETY: the provider's function with its data; the output is valid for the call.
            unsafe { (p.codec_open)(user, kind, mode, out) }
        })
    }

    fn codec(&self, codec: u64, data: &[u8]) -> Result<Vec<u8>> {
        if data.len() > PCM_FRAME {
            return Err(Error::invalid("the frame is longer than 960 samples"));
        }
        let (handle, provider) = self.handle(codec, Kind::Codec)?;
        let mut out = Vec::new();
        let s = crate::sink::with_byte_sink(
            |b: &[u8]| out.extend_from_slice(b),
            |sink| {
                provider.call(|p, user| {
                    // SAFETY: the provider's function with its data; the bytes and the sink
                    // are valid for the call.
                    unsafe {
                        (p.codec)(
                            user,
                            handle.remote,
                            Bytes {
                                ptr: data.as_ptr(),
                                len: data.len(),
                            },
                            sink,
                        )
                    }
                })
            },
        );
        check(s, "audio")?;
        Ok(out)
    }

    fn category(&self, spec: &AudioCategorySpec) -> Result<()> {
        full::<AudioCategorySpec>(spec.size, "the category spec is too small")?;
        // SAFETY: the plugin's strings are valid for the call.
        let id = unsafe { crate::api::generate::str_arg(spec.id) }?;
        // SAFETY: as above.
        unsafe { crate::api::generate::str_arg(spec.name) }?;
        // SAFETY: as above.
        unsafe { crate::api::generate::str_arg(spec.description) }?;
        if !category_id(id) {
            return Err(Error::invalid("the id is not 1 to 16 bytes of a-z and _"));
        }
        if spec.icon.len != 0 && spec.icon.len != 16 * 16 * 4 {
            return Err(Error::invalid("the icon is not 16 by 16 pixels"));
        }
        let (seq, provider) = self.provider()?;
        if !self
            .inner
            .contracts
            .audio_handles
            .add_category(self.plugin.local, seq, id)
        {
            return Err(Error::new(
                status::LIMIT,
                "the plugin has 64 volume categories",
            ));
        }
        let s = provider.call(|p, user| {
            // SAFETY: the provider's function with its data; the spec is valid for the call.
            unsafe { (p.category)(user, spec) }
        });
        if s != status::OK {
            self.inner
                .contracts
                .audio_handles
                .remove_category(self.plugin.local, id);
        }
        check(s, "audio")
    }

    fn category_remove(&self, id: &str) -> Result<()> {
        let seq = self
            .inner
            .contracts
            .audio_handles
            .remove_category(self.plugin.local, id)
            .ok_or_else(|| Error::not_found("the plugin added no such category"))?;
        let provider = self
            .inner
            .contracts
            .audio
            .by_seq(self.inner, seq)
            .ok_or_else(gone)?;
        let s = provider.call(|p, user| {
            // SAFETY: the provider's function with its data; the string is valid for the call.
            unsafe { (p.category_remove)(user, Str::new(id)) }
        });
        check(s, "audio")
    }

    fn voice_state(&self, player: Uuid) -> Result<AudioVoiceState> {
        let (_, provider) = self.provider()?;
        let mut state = AudioVoiceState {
            size: size_of::<AudioVoiceState>(),
            flags: 0,
            group: Uuid::from_u128(0),
        };
        let s = provider.call(|p, user| {
            // SAFETY: the provider's function with its data; the output is valid for the call.
            unsafe { (p.state)(user, player, &raw mut state) }
        });
        check(s, "audio")?;
        state.size = size_of::<AudioVoiceState>();
        Ok(state)
    }
}

#[cfg(test)]
#[path = "audio_tests.rs"]
mod tests;
