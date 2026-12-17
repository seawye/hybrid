//! Virtual Java connections. A pending packet stays owned by the stream when a
//! caller's buffer is too small. The receiver waker never takes the registry lock.

use super::{
    Conn, ConnOptions, Instance, Result, Str, UserData, WakeFn, callbacks, input, invalid, server,
    status,
};
use hybrid_protocol::{
    Reader, codec,
    frame::MAX_FRAME,
    types::{GameProfile, Uuid},
};
use hybrid_server::VirtualConnection;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Wake, Waker};

#[derive(Default)]
struct Signal(Mutex<(WakeFn, usize, bool)>);
impl Wake for Signal {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }
    fn wake_by_ref(self: &Arc<Self>) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !state.2 {
            state.2 = true;
            callbacks::wake(state.0, state.1);
        }
    }
}

pub(super) struct Stream {
    channel: VirtualConnection,
    pending: Option<Vec<u8>>,
    signal: Arc<Signal>,
    prefix: Vec<u8>,
}
impl Drop for Stream {
    fn drop(&mut self) {
        *self.signal.0.lock().unwrap_or_else(PoisonError::into_inner) = Default::default();
    }
}

pub(super) fn open(id: Instance, options: *const ConnOptions, out: *mut Conn) -> Result {
    let out = input::output(out)?;
    let o = input::record(options)?;
    let name = input::text(&o.name, 16)?;
    if o.uuid.to_u128() == 0 || !hybrid_net::is_valid_player_name(name) || o.reserved != 0 {
        return Err(invalid());
    }
    let addr = match input::text(&o.address, 128)? {
        "" => std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 0)),
        address => address.parse().map_err(|_| invalid())?,
    };
    let paced = input::boolean(o.paced)?;
    let profile = GameProfile {
        id: Uuid(o.uuid.to_u128()),
        name: name.into(),
        properties: input::properties(o.properties)?,
    };
    out.put(server::lock().open(id, |opener| Stream {
        channel: opener.open_embedded(profile, addr, paced),
        pending: None,
        signal: Arc::default(),
        prefix: Vec::with_capacity(5),
    })?);
    Ok(())
}
fn blocked() -> super::Failure {
    (status::WOULD_BLOCK, String::new())
}
fn closed() -> super::Failure {
    (status::CLOSED, "connection closed".into())
}

pub(super) fn write(key: Conn, data: *const u8, len: usize, taken: *mut usize) -> Result {
    let taken = input::output(taken)?;
    taken.put(0);
    if data.is_null() || len == 0 || len > isize::MAX as usize {
        return Err(invalid());
    }
    // SAFETY: data is borrowed for this call and does not overlap taken.
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    let mut registry = server::lock();
    let stream = registry.stream(key)?;
    let mut r = Reader::new(bytes);
    while r.remaining() > 0 {
        let before = r.remaining();
        let size = r.len_prefix("frame", MAX_FRAME, 1).map_err(|_| invalid())?;
        if size == 0 || before - r.remaining() > 3 {
            return Err(invalid());
        }
        let body = r.take(size).map_err(|_| invalid())?;
        match stream.channel.to_server.try_reserve() {
            Ok(slot) => slot.send(body.to_vec()),
            Err(_) if before < len => break,
            Err(tokio::sync::mpsc::error::TrySendError::Full(())) => return Err(blocked()),
            Err(_) => return Err(closed()),
        }
        taken.put(len - r.remaining());
    }
    Ok(())
}

impl Stream {
    fn fill(&mut self) -> Poll<bool> {
        if self.pending.is_some() {
            return Poll::Ready(true);
        }
        let waker = Waker::from(Arc::clone(&self.signal));
        match self
            .channel
            .from_server
            .poll_recv(&mut Context::from_waker(&waker))
        {
            Poll::Ready(Some(body)) => {
                self.prefix.clear();
                codec::write_len(&mut self.prefix, body.len());
                self.pending = Some(body);
                Poll::Ready(true)
            }
            Poll::Ready(None) => Poll::Ready(false),
            Poll::Pending => Poll::Pending,
        }
    }
}

pub(super) fn read(key: Conn, buf: *mut u8, cap: usize, len: *mut usize) -> Result {
    let len = input::output(len)?;
    len.put(0);
    if (buf.is_null() && cap != 0) || cap > isize::MAX as usize {
        return Err(invalid());
    }
    let mut registry = server::lock();
    let stream = registry.stream(key)?;
    stream
        .signal
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .2 = false;
    let mut used = 0;
    loop {
        match stream.fill() {
            Poll::Ready(true) => {}
            _ if used > 0 => return Ok(()),
            Poll::Pending => return Err(blocked()),
            Poll::Ready(false) => return Err(closed()),
        }
        let body = stream.pending.as_ref().ok_or_else(closed)?;
        let size = body.len() + stream.prefix.len();
        if size > cap - used {
            if used > 0 {
                return Ok(());
            }
            len.put(size);
            return Err((status::BUFFER_TOO_SMALL, "frame does not fit".into()));
        }
        for bytes in [&stream.prefix, body] {
            // SAFETY: both slices fit in the checked, exclusive output range. The
            // host need not initialize the destination before reading.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf.add(used), bytes.len());
            }
            used += bytes.len();
        }
        len.put(used);
        stream.pending = None;
    }
}
pub(super) fn set_wakeup(key: Conn, wake: WakeFn, user: UserData) -> Result {
    let mut registry = server::lock();
    let stream = registry.stream(key)?;
    *stream
        .signal
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = (wake, user as usize, false);
    if wake.is_some() && stream.fill().is_ready() {
        stream.signal.wake_by_ref();
    }
    Ok(())
}
pub(super) fn close(key: Conn, reason: Str) -> Result {
    input::text(&reason, 32767)?;
    server::lock().close(key)
}
