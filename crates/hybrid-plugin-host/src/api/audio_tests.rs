//! The host's audio handles: a consumer's channels, codecs and categories are closed with their
//! provider when the consumer goes, and a provider that goes leaves `NOT_FOUND` behind.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a test: a failed step fails it"
)]

use std::ffi::c_void;
use std::sync::Arc;

use hybrid_abi::audio::{
    AudioCategorySpec, AudioChannelSpec, AudioSpec, AudioVoiceState, audio_channel, audio_codec,
    audio_format, audio_mode,
};
use hybrid_abi::services::service_priority;
use hybrid_abi::{Bool, ByteSink, Bytes, Status, Str, Uuid, Vec3, WorldHandle, size_of, status};

use super::AudioHost;
use crate::PluginHost;
use crate::api::HostCall;
use crate::api::route::tests::plugin_named;

/// What the provider was asked, in order.
type Calls = crate::lockcheck::CheckedMutex<Vec<String>>;

fn calls(user: *mut c_void) -> &'static Calls {
    // SAFETY: the test passes a leaked `Calls` as the provider's data.
    unsafe { &*user.cast::<Calls>() }
}

fn log(user: *mut c_void, call: String) {
    calls(user).lock().unwrap().push(call);
}

unsafe extern "C" fn open(
    user: *mut c_void,
    _spec: *const AudioChannelSpec,
    out: *mut u64,
) -> Status {
    log(user, "open".into());
    // SAFETY: the host's output for the call.
    unsafe { *out = 70 };
    status::OK
}

unsafe extern "C" fn update(
    user: *mut c_void,
    channel: u64,
    _spec: *const AudioChannelSpec,
) -> Status {
    log(user, format!("update {channel}"));
    status::OK
}

unsafe extern "C" fn target(user: *mut c_void, channel: u64, _player: Uuid, _add: Bool) -> Status {
    log(user, format!("target {channel}"));
    status::OK
}

unsafe extern "C" fn frame(
    user: *mut c_void,
    channel: u64,
    format: u32,
    data: Bytes,
    _flags: u32,
) -> Status {
    log(user, format!("frame {channel} {format} {}", data.len));
    status::OK
}

unsafe extern "C" fn close(user: *mut c_void, handle: u64) {
    log(user, format!("close {handle}"));
}

unsafe extern "C" fn codec_open(
    user: *mut c_void,
    _kind: u32,
    _mode: u32,
    out: *mut u64,
) -> Status {
    log(user, "codec_open".into());
    // SAFETY: the host's output for the call.
    unsafe { *out = 71 };
    status::OK
}

unsafe extern "C" fn codec(
    user: *mut c_void,
    codec: u64,
    _data: Bytes,
    out: *const ByteSink,
) -> Status {
    log(user, format!("codec {codec}"));
    // SAFETY: the host's sink for the call.
    let bytes = [1u8, 2];
    // SAFETY: the host's sink for the call, with bytes valid for it.
    unsafe {
        ((*out).write)(
            (*out).state,
            Bytes {
                ptr: bytes.as_ptr(),
                len: 2,
            },
        );
    }
    status::OK
}

unsafe extern "C" fn category(user: *mut c_void, spec: *const AudioCategorySpec) -> Status {
    // SAFETY: the host's spec and its strings for the call.
    let id = unsafe { (*spec).id.to_str() }
        .unwrap_or_default()
        .to_owned();
    log(user, format!("category {id}"));
    status::OK
}

unsafe extern "C" fn category_remove(user: *mut c_void, id: Str) -> Status {
    // SAFETY: the host's string for the call.
    let id = unsafe { id.to_str() }.unwrap_or_default().to_owned();
    log(user, format!("category_remove {id}"));
    status::OK
}

unsafe extern "C" fn state(_user: *mut c_void, _player: Uuid, out: *mut AudioVoiceState) -> Status {
    // SAFETY: the host's output for the call.
    unsafe { (*out).flags = 3 };
    status::OK
}

fn spec(calls: &'static Calls) -> AudioSpec {
    AudioSpec {
        size: size_of::<AudioSpec>(),
        priority: service_priority::NORMAL,
        distance: 48.0,
        user: std::ptr::from_ref(calls).cast_mut().cast(),
        drop: None,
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
    }
}

fn channel() -> AudioChannelSpec {
    AudioChannelSpec {
        size: size_of::<AudioChannelSpec>(),
        kind: audio_channel::LOCATIONAL,
        id: Uuid::from_u128(5),
        world: WorldHandle {
            index: 0,
            generation: 0,
        },
        pos: Vec3 {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        },
        entity: Uuid::from_u128(0),
        distance: 0.0,
        flags: 0,
        category: Str::new("music_discs"),
    }
}

fn category_spec() -> AudioCategorySpec {
    AudioCategorySpec {
        size: size_of::<AudioCategorySpec>(),
        id: Str::new("music_discs"),
        name: Str::new("Music Discs"),
        description: Str::new(""),
        icon: Bytes {
            ptr: std::ptr::null(),
            len: 0,
        },
    }
}

/// A host with a provider and a consumer plugin; the provider's calls.
fn setup() -> (
    PluginHost,
    Arc<crate::Plugin>,
    Arc<crate::Plugin>,
    &'static Calls,
) {
    let host = PluginHost::empty();
    let provider = plugin_named(&host, "voice", None);
    let consumer = plugin_named(&host, "discs", None);
    let calls: &'static Calls = Box::leak(Box::new(crate::lockcheck::CheckedMutex::new(
        "test.audio.calls",
        Vec::new(),
    )));
    let call = HostCall {
        inner: &host.inner,
        plugin: &provider,
    };
    call.provider_register(&spec(calls)).unwrap();
    (host, provider, consumer, calls)
}

#[test]
fn without_a_provider_every_call_is_not_found() {
    let host = PluginHost::empty();
    let consumer = plugin_named(&host, "discs", None);
    let call = HostCall {
        inner: &host.inner,
        plugin: &consumer,
    };
    assert_eq!(call.open(&channel()).unwrap_err().code, status::NOT_FOUND);
    assert_eq!(call.distance().unwrap_err().code, status::NOT_FOUND);
    assert_eq!(
        call.frame(1, audio_format::OPUS, &[1], 0).unwrap_err().code,
        status::NOT_FOUND
    );
    assert_eq!(call.close(1).unwrap_err().code, status::NOT_FOUND);
}

#[test]
fn a_consumers_handles_are_closed_when_it_goes() {
    let (host, _provider, consumer, calls) = setup();
    let call = HostCall {
        inner: &host.inner,
        plugin: &consumer,
    };
    assert_eq!(call.distance().unwrap(), 48.0);
    let ch = call.open(&channel()).unwrap();
    call.frame(ch, audio_format::OPUS, &[1, 2, 3], 0).unwrap();
    call.update(ch, &channel()).unwrap();
    let codec = call
        .codec_open(audio_codec::ENCODER, audio_mode::AUDIO)
        .unwrap();
    assert_eq!(call.codec(codec, &[0; 1920]).unwrap(), [1, 2]);
    call.category(&category_spec()).unwrap();
    assert_eq!(call.voice_state(Uuid::from_u128(9)).unwrap().flags, 3);
    // A codec is no channel, and another plugin cannot use the consumer's handles.
    assert_eq!(
        call.frame(codec, audio_format::OPUS, &[1], 0)
            .unwrap_err()
            .code,
        status::NOT_FOUND
    );
    let other = plugin_named(&host, "other", None);
    let other_call = HostCall {
        inner: &host.inner,
        plugin: &other,
    };
    assert_eq!(other_call.close(ch).unwrap_err().code, status::NOT_FOUND);
    // Frames the provider cannot take are refused before it is asked.
    assert_eq!(
        call.frame(ch, audio_format::PCM16, &[0; 10], 0)
            .unwrap_err()
            .code,
        status::INVALID_ARGUMENT
    );
    calls.lock().unwrap().clear();
    host.inner
        .contracts
        .remove_plugin(&host.inner, consumer.local);
    let mut seen = calls.lock().unwrap().clone();
    seen.sort();
    assert_eq!(
        seen,
        ["category_remove music_discs", "close 70", "close 71"]
    );
    assert_eq!(
        call.frame(ch, audio_format::OPUS, &[1], 0)
            .unwrap_err()
            .code,
        status::NOT_FOUND
    );
}

#[test]
fn a_providers_handles_answer_not_found_once_it_goes() {
    let (host, provider, consumer, calls) = setup();
    let call = HostCall {
        inner: &host.inner,
        plugin: &consumer,
    };
    let ch = call.open(&channel()).unwrap();
    call.category(&category_spec()).unwrap();
    host.inner
        .contracts
        .remove_plugin(&host.inner, provider.local);
    calls.lock().unwrap().clear();
    for code in [
        call.frame(ch, audio_format::OPUS, &[1], 0)
            .unwrap_err()
            .code,
        call.update(ch, &channel()).unwrap_err().code,
        call.target(ch, Uuid::from_u128(1), true).unwrap_err().code,
        call.close(ch).unwrap_err().code,
        call.category_remove("music_discs").unwrap_err().code,
        call.open(&channel()).unwrap_err().code,
    ] {
        assert_eq!(code, status::NOT_FOUND);
    }
    // Nothing reached the provider that is gone.
    assert!(calls.lock().unwrap().is_empty());
    // The consumer going later finds nothing to close.
    host.inner
        .contracts
        .remove_plugin(&host.inner, consumer.local);
    assert!(calls.lock().unwrap().is_empty());
}

#[test]
fn a_plugin_has_at_most_256_channels() {
    let (host, _provider, consumer, _calls) = setup();
    let call = HostCall {
        inner: &host.inner,
        plugin: &consumer,
    };
    for _ in 0..crate::audio::MAX_CHANNELS {
        call.open(&channel()).unwrap();
    }
    assert_eq!(call.open(&channel()).unwrap_err().code, status::LIMIT);
}
