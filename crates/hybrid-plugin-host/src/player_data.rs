//! The `player-data` slot filled by a plugin: safe calls into its store
//! ([`slots::PlayerDataSpec`]). The server adapts them to its player data contract.
//!
//! The provider is called regardless of the plugin's enabled flag, like every provider: the
//! server saves its players after the plugins' `disable` and closes the store after that.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};

use hybrid_abi::slots::{PlayerDataSpec, PlayerDataWorld, player_record};
use hybrid_abi::{self as abi, status};

use crate::{Plugin, PluginHost, Shared};

/// Largest record taken from a store: more is an error, not a record cut short.
const MAX_RECORD: usize = 64 << 20;

/// Largest number of players a store lists.
const MAX_KNOWN: usize = 1 << 24;

/// The records of a player ([`player_record`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerRecord {
    /// Its data (named NBT).
    Data,
    /// Its statistics (JSON).
    Stats,
    /// Its advancements (JSON).
    Advancements,
}

impl PlayerRecord {
    fn id(self) -> u32 {
        match self {
            PlayerRecord::Data => player_record::DATA,
            PlayerRecord::Stats => player_record::STATS,
            PlayerRecord::Advancements => player_record::ADVANCEMENTS,
        }
    }
}

/// The player data store a plugin provides.
pub struct PlayerDataProvider {
    plugin: Arc<Plugin>,
    spec: Shared<PlayerDataSpec>,
    closed: AtomicBool,
}

impl std::fmt::Debug for PlayerDataProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerDataProvider")
            .field("plugin", &self.plugin.id())
            .finish_non_exhaustive()
    }
}

impl PluginHost {
    /// The store of the plugin that fills the `player-data` slot, if any (once).
    pub fn take_player_data(&self) -> Option<PlayerDataProvider> {
        let (local, spec) = self
            .inner
            .player_data
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        Some(PlayerDataProvider {
            plugin: self.inner.plugin(local)?,
            spec,
            closed: AtomicBool::new(false),
        })
    }
}

impl PlayerDataProvider {
    /// The id of the plugin that provides it.
    pub fn plugin(&self) -> &str {
        self.plugin.id()
    }

    fn failed(&self, what: &str, s: abi::Status) -> String {
        format!("plugin {} could not {what} (status {s})", self.plugin.id())
    }

    /// Opens the store for the world `name` in the folder `dir`.
    pub fn open(&self, name: &str, dir: &str) -> Result<(), String> {
        let world = PlayerDataWorld {
            size: abi::size_of::<PlayerDataWorld>(),
            name: abi::Str::new(name),
            dir: abi::Str::new(dir),
        };
        let spec = self.spec;
        let s = self.plugin.call_provider(|| {
            // SAFETY: the plugin's function and user data live as long as its library; the
            // record is valid for the call.
            unsafe { (spec.open)(spec.user, &raw const world) }
        });
        if s == status::OK {
            Ok(())
        } else {
            Err(self.failed("open its player data store", s))
        }
    }

    /// A record of `player`: `Ok(None)` when the store has none.
    pub fn read(&self, player: u128, record: PlayerRecord) -> Result<Option<Vec<u8>>, String> {
        let spec = self.spec;
        let mut out: Option<Vec<u8>> = None;
        let mut too_large = false;
        let s = crate::sink::with_byte_sink(
            |bytes: &[u8]| {
                let buf = out.get_or_insert_with(Vec::new);
                if buf.len() + bytes.len() > MAX_RECORD {
                    too_large = true;
                } else {
                    buf.extend_from_slice(bytes);
                }
            },
            |sink| {
                self.plugin.call_provider(|| {
                    // SAFETY: as in `open`; the sink is valid for the call.
                    unsafe {
                        (spec.read)(spec.user, abi::Uuid::from_u128(player), record.id(), sink)
                    }
                })
            },
        );
        if s != status::OK {
            return Err(self.failed("read a player's record", s));
        }
        if too_large {
            return Err(format!(
                "plugin {} returned a player record of more than {MAX_RECORD} bytes",
                self.plugin.id()
            ));
        }
        Ok(out)
    }

    /// Replaces a record of `player`.
    pub fn write(&self, player: u128, record: PlayerRecord, data: &[u8]) -> Result<(), String> {
        if self.closed.load(Ordering::Acquire) {
            return Err(format!(
                "the player data store of plugin {} is closed",
                self.plugin.id()
            ));
        }
        let spec = self.spec;
        let s = self.plugin.call_provider(|| {
            // SAFETY: as in `open`; the bytes are valid for the call.
            unsafe {
                (spec.write)(
                    spec.user,
                    abi::Uuid::from_u128(player),
                    record.id(),
                    abi::Bytes::new(data),
                )
            }
        });
        if s == status::OK {
            Ok(())
        } else {
            Err(self.failed("write a player's record", s))
        }
    }

    /// The players with data.
    pub fn known(&self) -> Result<Vec<u128>, String> {
        let spec = self.spec;
        let mut out: Vec<u128> = Vec::new();
        let sink = abi::ListSink::<abi::Uuid> {
            size: abi::size_of::<abi::ListSink<abi::Uuid>>(),
            state: std::ptr::from_mut(&mut out).cast(),
            push: push_player,
        };
        let s = self.plugin.call_provider(|| {
            // SAFETY: as in `open`; the sink and its state are valid for the call.
            unsafe { (spec.known)(spec.user, &raw const sink) }
        });
        if s != status::OK {
            return Err(self.failed("list its players", s));
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }

    /// Closes the store (once; later writes fail).
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        let spec = self.spec;
        if let Some(close) = spec.close {
            self.plugin.call_provider(|| {
                // SAFETY: as in `open`.
                unsafe { close(spec.user) };
                status::OK
            });
        }
    }
}

unsafe extern "C" fn push_player(state: *mut std::ffi::c_void, player: *const abi::Uuid) {
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: the host passes its own `Vec<u128>` as state for the call.
        let Some(out) = (unsafe { state.cast::<Vec<u128>>().as_mut() }) else {
            return;
        };
        // SAFETY: the plugin passes a record valid for the call, or null.
        if let Some(player) = unsafe { player.as_ref() }
            && out.len() < MAX_KNOWN
        {
            out.push(player.to_u128());
        }
    });
}
