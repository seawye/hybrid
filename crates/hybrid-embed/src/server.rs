//! The registry lock linearizes handle lookup, connection mutation and shutdown.
//! Waiting drops it. The server thread never joins itself or runs a host command inline.

use super::{
    Conn, Instance, Result, StartOptions, Str, callbacks, connections::Stream, input, invalid,
    missing, phase, status,
};
use hybrid_abi::embed::embed_state as state;
use hybrid_platform::time::Duration;
use hybrid_server::{ServerBuilder, ServerHandle, VanillaPack, VirtualOpener, embedding};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

pub(super) struct Registry {
    next: u64,
    slot: Option<Slot>,
}
struct Slot {
    id: Instance,
    thread: Option<JoinHandle<()>>,
    state: u32,
    finished: bool,
    failure: String,
    control: Option<ServerHandle>,
    opener: Option<VirtualOpener>,
    port: Option<u16>,
    connections: BTreeMap<Conn, Stream>,
}
static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    next: 0,
    slot: None,
});
static CHANGE: Condvar = Condvar::new();
pub(super) fn lock() -> MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(PoisonError::into_inner)
}
impl Registry {
    fn next(&mut self) -> Result<u64> {
        self.next = self
            .next
            .checked_add(1)
            .ok_or_else(|| (status::LIMIT, "handle space exhausted".into()))?;
        Ok(self.next)
    }
    fn slot(&mut self, id: Instance) -> Result<&mut Slot> {
        self.slot
            .as_mut()
            .filter(|s| s.id == id)
            .ok_or_else(missing)
    }
    pub(super) fn open(
        &mut self,
        id: Instance,
        create: impl FnOnce(&VirtualOpener) -> Stream,
    ) -> Result<Conn> {
        let key = self.next()?;
        let slot = self.slot(id)?;
        if slot.state != state::READY {
            return Err(phase());
        }
        if slot.connections.len() >= 256 {
            return Err((status::LIMIT, "too many connections".into()));
        }
        let stream = create(slot.opener.as_ref().ok_or_else(phase)?);
        slot.connections.insert(key, stream);
        Ok(key)
    }
    pub(super) fn stream(&mut self, key: Conn) -> Result<&mut Stream> {
        self.slot
            .as_mut()
            .and_then(|s| s.connections.get_mut(&key))
            .ok_or_else(missing)
    }
    pub(super) fn close(&mut self, key: Conn) -> Result {
        self.slot
            .as_mut()
            .and_then(|s| s.connections.remove(&key))
            .map(drop)
            .ok_or_else(missing)
    }
}
impl Slot {
    fn transition(&mut self, next: u32) {
        self.state = next;
        CHANGE.notify_all();
        callbacks::event(next, &self.failure);
    }
    fn crash(&mut self, reason: &str) {
        if self.state != state::CRASHED {
            self.failure = reason.into();
            self.transition(state::CRASHED);
        }
    }
}

struct Start {
    dir: PathBuf,
    jar: String,
    options: embedding::Options,
    tcp: bool,
    inherit: bool,
    vars: Vec<(String, String)>,
}
fn hang(details: &str) {
    if let Some(slot) = lock().slot.as_mut() {
        slot.crash(details);
        if let Some(control) = &slot.control {
            control.stop();
        }
    }
}
pub(super) fn start(options: *const StartOptions, out: *mut Instance) -> Result {
    let out = input::output(out)?;
    let o = input::record(options)?;
    if !input::boolean(o.eula_accepted)? {
        return Err((status::DENIED, "EULA acceptance required".into()));
    }
    let path = input::text(&o.server_dir, 32768)?;
    if path.is_empty() || o.worker_threads > 1024 {
        return Err(invalid());
    }
    let dir = PathBuf::from(path);
    let cache = input::text(&o.cache_dir, 32768)?;
    let options = embedding::Options {
        cache: if cache.is_empty() {
            dir.join("cache")
        } else {
            cache.into()
        },
        workers: u16::try_from(o.worker_threads).map_err(|_| invalid())?,
        memory_mib: o.memory_limit_mib,
        port: o.tcp_port,
        hang,
    };
    let mut vars = Vec::new();
    for p in input::properties(o.properties)? {
        if !p.name.starts_with("HYBRID_") || p.signature.is_some() {
            return Err(invalid());
        }
        vars.push((p.name, p.value));
    }
    let args = Start {
        dir,
        jar: input::text(&o.server_jar, 32768)?.into(),
        options,
        tcp: input::boolean(o.tcp)?,
        inherit: input::boolean(o.env_overrides)?,
        vars,
    };
    let mut registry = lock();
    if registry.slot.is_some() {
        return Err((status::BUSY, "release the previous instance first".into()));
    }
    let id = registry.next()?;
    callbacks::install()?;
    let hooks = callbacks::Hooks::from(o);
    let thread = hybrid_platform::thread::named("Embedded server".into())
        .spawn(move || run(id, args, hooks))
        .map_err(|e| (status::ERROR, e.to_string()))?;
    registry.slot = Some(Slot {
        id,
        thread: Some(thread),
        state: state::STARTING,
        finished: false,
        failure: String::new(),
        control: None,
        opener: None,
        port: None,
        connections: BTreeMap::new(),
    });
    out.put(id);
    Ok(())
}

fn run(id: Instance, args: Start, hooks: callbacks::Hooks) {
    {
        let mut registry = lock();
        let Ok(slot) = registry.slot(id) else { return };
        callbacks::begin(hooks);
        callbacks::event(state::STARTING, "");
        if slot.state == state::STOPPING {
            callbacks::event(state::STOPPING, "");
        }
    }
    let outcome = std::panic::catch_unwind(|| serve(id, args))
        .unwrap_or_else(|_| Err("server thread panicked".into()));
    let mut registry = lock();
    if let Ok(slot) = registry.slot(id) {
        slot.connections.clear();
        slot.control = None;
        slot.opener = None;
        if let Err(message) = outcome {
            slot.crash(&message);
        } else if slot.state != state::CRASHED {
            slot.transition(state::STOPPED);
        }
        callbacks::end();
        slot.finished = true;
        CHANGE.notify_all();
    }
}

fn serve(id: Instance, args: Start) -> std::result::Result<(), String> {
    let _session = embedding::Session::begin(args.options, args.inherit, args.vars)
        .ok_or("worker group already active")?;
    callbacks::start_file(&args.dir).map_err(|e| e.to_string())?;
    let mut builder = ServerBuilder::new(&args.dir);
    builder.network(args.tcp).plugins(false).sleep(false);
    if !args.jar.is_empty() {
        builder.vanilla_pack(VanillaPack::Jar(args.jar.into()));
    }
    let server = builder.start().map_err(|e| e.to_string())?;
    callbacks::hide_ips(!server.config().properties.log_ips);
    {
        let mut registry = lock();
        let slot = registry.slot(id).map_err(|e| e.1)?;
        let control = server.handle();
        if slot.state == state::STARTING {
            slot.port = server.local_addr().filter(|_| args.tcp).map(|a| a.port());
            slot.opener = server.virtual_opener();
            slot.transition(state::READY);
        } else {
            control.stop();
        }
        slot.control = Some(control);
    }
    let code = server.run();
    if code == 0 {
        Ok(())
    } else {
        Err(format!("server exited with code {code}"))
    }
}

fn wait(id: Instance, ms: u32, stop: bool) -> Result {
    let mut registry = lock();
    let slot = registry.slot(id)?;
    if stop && matches!(slot.state, state::STARTING | state::READY) {
        slot.transition(state::STOPPING);
        if let Some(control) = &slot.control {
            control.stop();
        }
    }
    let (mut registry, _) = CHANGE
        .wait_timeout_while(registry, Duration::from_millis(ms.into()), |r| {
            r.slot(id).is_ok_and(|s| {
                if stop {
                    !s.finished
                } else {
                    s.state == state::STARTING
                }
            })
        })
        .unwrap_or_else(PoisonError::into_inner);
    let slot = registry.slot(id)?;
    if stop && slot.finished {
        return join(slot);
    }
    if !stop {
        match slot.state {
            state::READY => return Ok(()),
            state::CRASHED => return Err((status::CRASHED, slot.failure.clone())),
            state::STARTING => {}
            _ => return Err(phase()),
        }
    }
    Err((status::TIMEOUT, "deadline expired".into()))
}
fn join(slot: &mut Slot) -> Result {
    if let Some(thread) = slot.thread.take() {
        thread
            .join()
            .map_err(|_| (status::CRASHED, "server thread failed".into()))?;
    }
    Ok(())
}
pub(super) fn wait_ready(id: Instance, ms: u32) -> Result {
    wait(id, ms, false)
}
pub(super) fn stop(id: Instance, ms: u32) -> Result {
    wait(id, ms, true)
}
pub(super) fn release(id: Instance) -> Result {
    let mut registry = lock();
    let slot = registry.slot(id)?;
    if !slot.finished {
        return Err(phase());
    }
    join(slot)?;
    registry.slot = None;
    Ok(())
}
pub(super) fn state(id: Instance, out: *mut u32) -> Result {
    input::output(out)?.put(lock().slot(id)?.state);
    Ok(())
}
pub(super) fn local_port(id: Instance, out: *mut u16) -> Result {
    input::output(out)?.put(
        lock()
            .slot(id)?
            .port
            .ok_or_else(|| (status::NOT_FOUND, "no TCP listener".into()))?,
    );
    Ok(())
}
pub(super) fn command(id: Instance, line: Str) -> Result {
    let line = input::text(&line, 32767)?;
    if line.is_empty() || line.contains(['\n', '\r']) {
        return Err(invalid());
    }
    let mut registry = lock();
    let slot = registry.slot(id)?;
    if slot.state != state::READY {
        return Err(phase());
    }
    slot.control
        .as_ref()
        .ok_or_else(phase)?
        .console(line.into());
    Ok(())
}
