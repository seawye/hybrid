//! Packet listener tests: byte filters.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use hybrid_abi::network as net;
use hybrid_abi::{self as abi, Status, status};

use super::{Around, PacketInterest, PacketProtocol, Protocol, Verdict};
use crate::{PluginHost, Settings};

struct TestProtocol;

impl PacketProtocol for TestProtocol {
    fn version(&self) -> i32 {
        1
    }

    fn names(&self, _state: u32, _direction: u32) -> &'static [&'static str] {
        &["first", "second"]
    }

    fn interest(&self, _wanted: &[PacketInterest]) {}
}

/// The body a replacing listener writes: packet 1 with the needle.
const REPLACED: &[u8] = b"\x01..translate..";

static FILTERED: AtomicU32 = AtomicU32::new(0);
static EMPTY: AtomicU32 = AtomicU32::new(0);
static OLD: AtomicU32 = AtomicU32::new(0);

extern "C" fn filtered(_: *mut c_void, _: abi::Ctx, _: *mut net::PacketEvent) -> Status {
    FILTERED.fetch_add(1, Ordering::Relaxed);
    status::OK
}

extern "C" fn empty(_: *mut c_void, _: abi::Ctx, _: *mut net::PacketEvent) -> Status {
    EMPTY.fetch_add(1, Ordering::Relaxed);
    status::OK
}

extern "C" fn old(_: *mut c_void, _: abi::Ctx, _: *mut net::PacketEvent) -> Status {
    OLD.fetch_add(1, Ordering::Relaxed);
    status::OK
}

/// Replaces the body by [`REPLACED`], as `PacketOut::set` does.
extern "C" fn replace(_: *mut c_void, _: abi::Ctx, _: *mut net::PacketEvent) -> Status {
    super::REPLACEMENT.with(|slot| *slot.borrow_mut() = Some(REPLACED.to_vec()));
    status::OK
}

fn spec(run: net::PacketFn, priority: i32, filter: &[u8]) -> net::PacketSpec {
    net::PacketSpec {
        size: abi::size_of::<net::PacketSpec>(),
        direction: net::packet_direction::CLIENTBOUND,
        state: net::packet_state::PLAY,
        id: 1,
        priority,
        flags: 0,
        run,
        drop: None,
        user: std::ptr::null_mut(),
        filter: abi::Bytes::new(filter),
    }
}

fn send(host: &PluginHost, body: &[u8]) -> Verdict {
    host.packet_clientbound(
        super::Peer::default(),
        net::packet_state::PLAY,
        1,
        body,
        &mut Around::default(),
    )
}

/// A filtered listener sees only bodies that contain its bytes, also after an earlier
/// listener's replacement; an empty filter or a record from before 1.6 sees every body, and a
/// filter longer than the limit is refused.
#[test]
fn filtered_listeners_see_only_bodies_with_their_bytes() {
    let host = PluginHost::new(
        PathBuf::new(),
        Settings {
            packet_protocol: Some(Protocol(Arc::new(TestProtocol))),
            ..Settings::default()
        },
    );
    let plugin = crate::api::route::tests::plugin_in(&host, None);
    let packets = &host.inner.packets;
    let needle = b"translate";
    let long = [b'x'; net::network_limits::MAX_FILTER as usize + 1];
    assert_eq!(
        packets.add(&plugin, &spec(filtered, 0, &long)).err(),
        Some(status::INVALID_ARGUMENT)
    );
    assert!(packets.add(&plugin, &spec(filtered, 0, needle)).is_ok());
    assert!(packets.add(&plugin, &spec(empty, 0, b"")).is_ok());
    let mut before = spec(old, 0, needle);
    before.size = u32::try_from(std::mem::offset_of!(net::PacketSpec, filter)).unwrap_or(0);
    assert!(packets.add(&plugin, &before).is_ok());

    assert_eq!(send(&host, b"\x01plain"), Verdict::Pass);
    assert_eq!(FILTERED.load(Ordering::Relaxed), 0, "a miss");
    send(&host, b"\x01{translate}");
    assert_eq!(FILTERED.load(Ordering::Relaxed), 1, "a hit");
    assert_eq!(EMPTY.load(Ordering::Relaxed), 2, "an empty filter sees all");
    assert_eq!(OLD.load(Ordering::Relaxed), 2, "an old record sees all");

    // A replacement of an earlier listener is what later filters test.
    let early = packets.add(&plugin, &spec(replace, -1, b""));
    assert!(early.is_ok());
    assert_eq!(
        send(&host, b"\x01plain"),
        Verdict::Replace(REPLACED.to_vec())
    );
    assert_eq!(
        FILTERED.load(Ordering::Relaxed),
        2,
        "a hit after the replacement"
    );
    packets.forget_plugin(plugin.local);
}
