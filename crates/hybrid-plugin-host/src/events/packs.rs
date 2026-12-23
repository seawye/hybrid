//! `PLAYER_CONFIGURE`: the resource packs plugins offer a client in its configuration.

use std::ffi::c_void;
use std::panic::{self, AssertUnwindSafe};

use hybrid_abi::events::{self as ev, event};
use hybrid_abi::{self as abi, Status, status};

use super::bus::{self, record};
use super::{NewText, id};
use crate::PluginHost;
use crate::api::events::convert::Conv;

/// The most packs the plugins offer one player.
const MAX_PACKS: usize = 32;

/// The longest URL the packet holds.
const MAX_URL: usize = 32767;

/// A client in its configuration, as `PLAYER_CONFIGURE` shows it.
#[derive(Clone, Copy, Debug)]
pub struct ConfiguringPlayer<'a> {
    pub player: u128,
    pub name: &'a str,
    /// Its IP address.
    pub address: &'a str,
    /// The `host:port` it connected to; empty when unknown.
    pub hostname: &'a str,
    /// Its language; empty when it has not sent it.
    pub locale: &'a str,
    /// Its protocol version.
    pub protocol: i32,
    /// The number of its connection.
    pub connection: u64,
}

/// A resource pack a plugin offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfferedPack {
    pub id: u128,
    pub url: String,
    /// SHA-1 in lower-case hex; empty without one.
    pub hash: String,
    pub required: bool,
    pub prompt: Option<NewText>,
}

/// Whether `url` and `hash` (empty for none) can go to a client as a resource pack's.
pub fn check_resource_pack(url: &str, hash: &str) -> Result<(), &'static str> {
    if url.is_empty() || url.len() > MAX_URL {
        return Err("the URL is empty or too long");
    }
    if !hash.is_empty() && (hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Err("the hash is no SHA-1 in hexadecimal digits");
    }
    Ok(())
}

impl PluginHost {
    /// A client is in its configuration (`PLAYER_CONFIGURE`): the resource packs the plugins
    /// offer it, in order. Runs on the calling thread, no owner; handlers may wait.
    pub fn player_configure(&self, client: &ConfiguringPlayer<'_>) -> Vec<OfferedPack> {
        let kind = event::PLAYER_CONFIGURE;
        if !self.wants(kind) {
            return Vec::new();
        }
        // Boxed: its address stays the same while handlers hold it.
        let mut packs = Box::new(Vec::new());
        let out = ev::ResourcePacksOut {
            size: abi::size_of::<ev::ResourcePacksOut>(),
            state: std::ptr::from_mut::<Vec<OfferedPack>>(&mut *packs).cast(),
            add: add_pack,
        };
        self.inner.fire_kind(
            kind,
            None,
            false,
            &mut |c: &mut bool, _: &mut Conv, h: bus::Handlers<'_>| {
                record!(
                    h,
                    c,
                    event::PLAYER_CONFIGURE,
                    ev::PlayerConfigureEvent {
                        player: id(client.player),
                        name: abi::Str::new(client.name),
                        address: abi::Str::new(client.address),
                        hostname: abi::Str::new(client.hostname),
                        locale: abi::Str::new(client.locale),
                        protocol: client.protocol,
                        connection: client.connection,
                        packs_out: &raw const out,
                    }
                );
            },
        );
        *packs
    }
}

/// The add function of a [`ev::ResourcePacksOut`].
unsafe extern "C" fn add_pack(
    state: *mut c_void,
    id: abi::Uuid,
    url: abi::Str,
    hash: abi::Str,
    prompt: abi::Text,
    required: abi::Bool,
) -> Status {
    panic::catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the host passes its own list as state for the dispatch; the plugin's texts are
        // valid for the call.
        let (packs, url, hash, text) = unsafe {
            (
                state.cast::<Vec<OfferedPack>>().as_mut(),
                crate::api::record_str(url),
                crate::api::record_str(hash),
                crate::api::record_text(prompt),
            )
        };
        let (Some(packs), Ok(url), Ok(hash), Ok(text)) = (packs, url, hash, text) else {
            return status::INVALID_ARGUMENT;
        };
        if check_resource_pack(url, hash).is_err() {
            return status::INVALID_ARGUMENT;
        }
        if packs.len() >= MAX_PACKS {
            return status::LIMIT;
        }
        packs.push(OfferedPack {
            id: id.to_u128(),
            url: url.to_owned(),
            hash: hash.to_ascii_lowercase(),
            required: required != 0,
            prompt: (prompt.text.len != 0).then(|| match text {
                crate::Text::Plain(t) => NewText::Plain(t.to_owned()),
                crate::Text::Json(t) => NewText::Json(t.to_owned()),
            }),
        });
        status::OK
    }))
    .unwrap_or(status::PANICKED)
}
