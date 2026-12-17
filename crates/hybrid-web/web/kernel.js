// The kernel: the one worker that owns the server's descriptors. It serves the WASI preview 1
// calls the thread workers forward (files, folders, sockets, polling) and the web shell's own
// imports (`hybrid_web.connect`, `hybrid_web.http`, `hybrid_web.event`), on the module's shared memory. A
// call is answered when it is done; the calling thread waits meanwhile, the kernel never does.
//
// Files live in a storage backend (`storage-opfs.js` in the browser, `storage-node.js` for the
// tests). A file `<dir>.folder.zip` there is the read-only folder `<dir>`, served from memory
// (`hybrid_platform::fs::folder_archive`): the Vanilla data's ten thousand small files are one
// file in the storage, which writes and opens each file slowly. Streams to other hosts are WebSockets to the relay's gateway. The listening socket
// the server takes at the start never accepts a connection: players come through the tunnel.

import { CALLS, CTL_ARGS, E, EVENT, FDFLAGS, FILETYPE, OFLAGS, RIGHTS_ALL, nowNanos, onMessage, parentPort, text, utf8 } from './wasi.js';
import { unzip } from './zip.js';

const port = await parentPort();

// The longest a poll with descriptors waits before it returns empty: tokio cannot wake its
// driver on WASI, so work handed to it by another thread waits for the next return.
const POLL_SLICE_MS = 3;
// A socket takes no more writes while this much is queued in its WebSocket.
const SEND_LIMIT = 4 << 20;

let memory;
let storage;
let gateway = 'wss://{host}:25581/';
// The gateway of the relay chosen for streams to `host` (`{ host, url }`), tried before
// `gateway`; dropped for the session once it fails, so a stream then goes the usual way.
let preferred = null;
// Mojang's APIs answer browsers without CORS headers: their requests go through the relay's
// gateway (`<apiRelay><encoded URL>`, a plain GET) when `apiRelay` is set.
const CORS_LESS = new Set(['sessionserver.mojang.com', 'api.minecraftservices.com', 'api.mojang.com']);
let apiRelay = '';
const fds = new Map();
const files = new Map();
const waiters = new Set();
let stdin = { chunks: [], closed: false };

class KernelError extends Error {
  constructor(errno) {
    super(`errno ${errno}`);
    this.errno = errno;
  }
}
const fail = (errno) => {
  throw new KernelError(errno);
};

onMessage(port, async (message) => {
  if (message.init) {
    const init = message.init;
    memory = init.memory;
    gateway = init.gateway || gateway;
    preferred = init.preferredGateway?.url ? init.preferredGateway : null;
    apiRelay = init.apiRelay || '';
    storage = await mounted(init.storage, init.mounts ?? []);
    fds.set(0, { kind: 'stdin' });
    fds.set(1, { kind: 'out', stream: 'stdout' });
    fds.set(2, { kind: 'out', stream: 'stderr' });
    fds.set(3, { kind: 'dir', path: '', preopen: '/' });
    fds.set(4, { kind: 'listener', flags: 0 });
    port.postMessage({ ready: true });
  } else if (message.thread) {
    serveThread(message.thread);
  } else if (message.files) {
    const { id, op, args } = message.files;
    filesCall(op, args).then(
      (result) => port.postMessage({ answer: { id, result } }),
      (error) => port.postMessage({ answer: { id, error: { message: String(error && error.message), errno: errnoOf(error) } } }),
    );
  } else if (message.stdin !== undefined) {
    if (message.stdin === null) stdin.closed = true;
    else stdin.chunks.push(utf8(message.stdin));
    wake();
  }
});

// A thread's port: its control block first, then a message for each call.
function serveThread(threadPort) {
  let ctl;
  let args;
  onMessage(threadPort, (message) => {
    if (message && message.ctl) {
      ctl = new Int32Array(message.ctl);
      args = new BigInt64Array(message.ctl);
      return;
    }
    const name = CALLS[ctl[1]];
    const values = Array.from({ length: CTL_ARGS }, (_, i) => args[1 + i]);
    let result;
    try {
      result = handlers[name](...values);
    } catch (error) {
      answer(ctl, errnoOf(error));
      return;
    }
    if (result instanceof Promise) {
      result.then((errno) => answer(ctl, errno), (error) => answer(ctl, errnoOf(error)));
    } else {
      answer(ctl, result);
    }
  });
}

function answer(ctl, errno) {
  ctl[1] = errno ?? E.SUCCESS;
  Atomics.store(ctl, 0, 2);
  Atomics.notify(ctl, 0);
}

function errnoOf(error) {
  if (error instanceof KernelError) return error.errno;
  if (error && typeof error.errno === 'number') return error.errno;
  console.error('kernel:', error);
  return E.IO;
}

// ----- storage -----

// The storage the descriptors see: the backend `root` (the server folder), with the backends of
// `mounts` ([{ at, storage }]) as the folders `at` in it (the shared Vanilla data cache, the
// temporary files), so a run never names files of another server.
async function mounted(root, mounts) {
  const open = async (options) => (await import(options.module)).create(options);
  const base = await open(root);
  const table = [];
  for (const mount of mounts) table.push({ at: mount.at.split('/').filter(Boolean).join('/'), backend: await open(mount.storage) });
  table.sort((a, b) => b.at.length - a.at.length);
  const route = (path) => {
    for (const { at, backend } of table) {
      if (path === at) return { backend, rel: '', at };
      if (path.startsWith(`${at}/`)) return { backend, rel: path.slice(at.length + 1), at };
    }
    return { backend: base, rel: path, at: null };
  };
  const via = (name) => (path, ...rest) => {
    const { backend, rel } = route(path);
    return backend[name](rel, ...rest);
  };
  const point = (path) => {
    const { rel, at } = route(path);
    if (at !== null && rel === '') throw Object.assign(new Error('mount point'), { errno: E.BUSY });
  };
  return {
    stat: via('stat'),
    open: via('open'),
    async mkdir(path) {
      if (route(path).at === path) throw Object.assign(new Error('exists'), { errno: E.EXIST });
      return via('mkdir')(path);
    },
    async rmdir(path) {
      point(path);
      return via('rmdir')(path);
    },
    unlink: via('unlink'),
    async rename(from, to) {
      point(from);
      point(to);
      const source = route(from);
      const target = route(to);
      if (source.backend !== target.backend) throw Object.assign(new Error('other mount'), { errno: E.XDEV });
      return source.backend.rename(source.rel, target.rel);
    },
    async readdir(path) {
      const list = await via('readdir')(path);
      const prefix = path ? `${path}/` : '';
      for (const { at } of table) {
        const name = at.slice(prefix.length);
        if ((at.startsWith(prefix) && name && !name.includes('/')) && !list.some((e) => e.name === name)) {
          list.push({ name, type: 'dir' });
        }
      }
      return list.sort((a, b) => (a.name < b.name ? -1 : 1));
    },
    // Whether `path` is a mount point or inside one (left out of exports and mirrors).
    mountedAt: (path) => route(path).at,
  };
}

// The runtime's file calls while the server runs (`host.js` `files`): the server folder as the
// storage has it, without the mounts; files the server holds open are read through its handle.
async function filesCall(op, [path, at, length]) {
  if (op === 'list') {
    const list = await storage.readdir(path);
    return list.filter((entry) => storage.mountedAt(path ? `${path}/${entry.name}` : entry.name) === null);
  }
  if (op === 'stat') {
    const shared = files.get(path);
    if (shared && shared.handle) return { type: 'file', size: shared.handle.size(), mtimeMs: shared.mtimeMs ?? Date.now() };
    return storage.stat(path);
  }
  if (op === 'read') {
    const shared = await openShared(path, {});
    try {
      const buffer = new Uint8Array(length);
      const n = shared.handle.read(buffer, at);
      return buffer.subarray(0, n);
    } finally {
      release({ path, shared });
    }
  }
  throw new Error(`unknown file call ${op}`);
}

// ----- memory -----

const u32 = (v) => Number(BigInt.asUintN(32, v));
const view = () => new DataView(memory.buffer);
const bytes = () => new Uint8Array(memory.buffer);
const readString = (ptr, len) => text(bytes().subarray(u32(ptr), u32(ptr) + u32(len)));

function iovecs(ptr, count) {
  const v = view();
  const list = [];
  for (let i = 0; i < u32(count); i++) {
    const at = u32(ptr) + i * 8;
    list.push([v.getUint32(at, true), v.getUint32(at + 4, true)]);
  }
  return list;
}

// The bytes of the iovecs, copied out of shared memory.
function gather(ptr, count) {
  const parts = iovecs(ptr, count);
  const total = parts.reduce((n, [, len]) => n + len, 0);
  const out = new Uint8Array(total);
  const b = bytes();
  let at = 0;
  for (const [base, len] of parts) {
    out.set(b.subarray(base, base + len), at);
    at += len;
  }
  return out;
}

// Copies `data` into the iovecs; returns the bytes copied.
function scatter(ptr, count, data) {
  const b = bytes();
  let at = 0;
  for (const [base, len] of iovecs(ptr, count)) {
    const n = Math.min(len, data.length - at);
    if (n <= 0) break;
    b.set(data.subarray(at, at + n), base);
    at += n;
  }
  return at;
}

const capacity = (ptr, count) => iovecs(ptr, count).reduce((n, [, len]) => n + len, 0);
const setU32 = (ptr, value) => view().setUint32(u32(ptr), value, true);
const setU64 = (ptr, value) => view().setBigUint64(u32(ptr), BigInt(value), true);

// ----- descriptors -----

function fd(number, ...kinds) {
  const entry = fds.get(u32(number));
  if (!entry) fail(E.BADF);
  if (kinds.length && !kinds.includes(entry.kind)) {
    fail(entry.kind === 'dir' ? E.ISDIR : kinds.includes('dir') ? E.NOTDIR : E.BADF);
  }
  return entry;
}

function allocate(entry) {
  let n = 5;
  while (fds.has(n)) n++;
  fds.set(n, entry);
  return n;
}

function resolve(dirFd, ptr, len) {
  const base = fd(dirFd, 'dir').path;
  const parts = base ? base.split('/') : [];
  for (const part of readString(ptr, len).split('/')) {
    if (part === '' || part === '.') continue;
    if (part === '..') {
      if (!parts.length) fail(E.PERM);
      parts.pop();
    } else parts.push(part);
  }
  return parts.join('/');
}

// The shared handle of an open file: one per path (OPFS allows one), counted by descriptors.
async function openShared(path, options) {
  let shared = files.get(path);
  let before = null;
  if (!shared) {
    // The file's time before the server writes to it (the runtime's mirror compares it).
    before = await storage.stat(path).catch(() => null);
    shared = files.get(path);
  }
  if (!shared) {
    shared = { refs: 0, ready: storage.open(path, options), mtimeMs: options.truncate || !before ? Date.now() : before.mtimeMs };
    files.set(path, shared);
    try {
      shared.handle = await shared.ready;
    } catch (error) {
      files.delete(path);
      throw error;
    }
  } else {
    shared.handle = await shared.ready;
    if (options.exclusive) fail(E.EXIST);
    if (options.truncate) {
      shared.handle.truncate(0);
      shared.mtimeMs = Date.now();
    }
  }
  shared.refs++;
  return shared;
}

function release(entry) {
  const shared = files.get(entry.path);
  if (!shared || shared !== entry.shared) return;
  shared.refs--;
  if (shared.refs === 0) {
    files.delete(entry.path);
    shared.handle.close();
  }
}

// Closes the shared handles under `path` (a rename or removal needs them closed) and returns a
// function that opens them again under `to`.
async function detach(path, to) {
  const moved = [];
  for (const [p, shared] of files) {
    if (p === path || p.startsWith(path + '/')) {
      shared.handle.flush();
      shared.handle.close();
      files.delete(p);
      moved.push([p, shared]);
    }
  }
  return async () => {
    for (const [p, shared] of moved) {
      const target = to === null ? null : to + p.slice(path.length);
      if (target === null) {
        const data = shared.data;
        shared.handle = memoryFile(data ?? new Uint8Array(0));
        continue;
      }
      shared.handle = await storage.open(target, {});
      shared.ready = Promise.resolve(shared.handle);
      files.set(target, shared);
      for (const entry of fds.values()) {
        if (entry.shared === shared) entry.path = target;
      }
    }
  };
}

function memoryFile(initial) {
  let data = initial;
  return {
    read(buffer, at) {
      const part = data.subarray(at, at + buffer.length);
      buffer.set(part);
      return part.length;
    },
    write(buffer, at) {
      if (at + buffer.length > data.length) {
        const grown = new Uint8Array(at + buffer.length);
        grown.set(data);
        data = grown;
      }
      data.set(buffer, at);
      return buffer.length;
    },
    size: () => data.length,
    truncate(size) {
      const next = new Uint8Array(size);
      next.set(data.subarray(0, size));
      data = next;
    },
    flush() {},
    close() {},
  };
}

function filestat(ptr, type, size, mtimeNanos) {
  const v = view();
  const at = u32(ptr);
  for (let i = 0; i < 64; i += 8) v.setBigUint64(at + i, 0n, true);
  v.setUint8(at + 16, type);
  v.setBigUint64(at + 24, 1n, true);
  v.setBigUint64(at + 32, BigInt(size), true);
  v.setBigUint64(at + 40, mtimeNanos, true);
  v.setBigUint64(at + 48, mtimeNanos, true);
  v.setBigUint64(at + 56, mtimeNanos, true);
}

const typeOf = (entry) =>
  ({ dir: FILETYPE.DIR, file: FILETYPE.FILE, mem: FILETYPE.FILE, socket: FILETYPE.STREAM, listener: FILETYPE.STREAM })[entry.kind] ??
  FILETYPE.CHAR;

async function pathStat(path) {
  const hit = archiveOf(path);
  if (hit) return archiveStat(hit);
  const shared = files.get(path);
  if (shared && shared.handle) {
    return { type: 'file', size: shared.handle.size(), mtimeMs: shared.mtimeMs ?? Date.now() };
  }
  const stat = await storage.stat(path);
  if (stat) return stat;
  const found = await findArchive(path);
  return found && archiveStat(found);
}

// ----- folder archives -----

// The name ending of a folder archive (`FOLDER_ARCHIVE` in hybrid-platform's `browser.rs`).
const FOLDER_ARCHIVE = '.folder.zip';
// The folders served from their archives, by path: { files: Map, dirs: Map, mtimeMs }.
const archives = new Map();
// The paths that were looked at for an archive and have none.
const probed = new Set();

// The archive that serves `path`, and `path` inside it.
function archiveOf(path) {
  for (const [root, archive] of archives) {
    if (path === root) return { archive, rel: '' };
    if (path.startsWith(`${root}/`)) return { archive, rel: path.slice(root.length + 1) };
  }
  return null;
}

function archiveStat({ archive, rel }) {
  const file = archive.files.get(rel);
  if (file) return { type: 'file', size: file.length, mtimeMs: archive.mtimeMs };
  return archive.dirs.has(rel) ? { type: 'dir', size: 0, mtimeMs: archive.mtimeMs } : null;
}

// Looks for an archive that serves the missing `path` (at it or at one of its parents), once per
// folder until an archive is written there.
async function findArchive(path) {
  const parts = path.split('/');
  for (let i = 1; i <= parts.length; i++) {
    const dir = parts.slice(0, i).join('/');
    if (probed.has(dir)) continue;
    probed.add(dir);
    const stat = await storage.stat(dir + FOLDER_ARCHIVE).catch(() => null);
    if (stat && stat.type === 'file') {
      archives.set(dir, await loadArchive(dir + FOLDER_ARCHIVE, stat.mtimeMs));
      return archiveOf(path);
    }
  }
  return null;
}

async function loadArchive(file, mtimeMs) {
  const shared = files.get(file);
  const handle = shared ? shared.handle : await storage.open(file, {});
  let data;
  try {
    data = readAll(handle);
  } finally {
    if (!shared) handle.close();
  }
  const archive = { files: new Map(), dirs: new Map([['', new Map()]]), mtimeMs };
  for (const [name, bytes] of await unzip(data.buffer)) {
    const parts = name.split('/').filter((p) => p && p !== '.' && p !== '..');
    for (let i = 0; i < parts.length; i++) {
      const dir = parts.slice(0, i).join('/');
      if (!archive.dirs.has(dir)) archive.dirs.set(dir, new Map());
      archive.dirs.get(dir).set(parts[i], i === parts.length - 1 ? 'file' : 'dir');
    }
    archive.files.set(parts.join('/'), bytes);
  }
  for (const [dir, names] of archive.dirs) {
    const list = [...names].map(([name, type]) => ({ name, type }));
    archive.dirs.set(dir, list.sort((a, b) => (a.name < b.name ? -1 : 1)));
  }
  return archive;
}

// Forgets the folder of the archive `file` when it is written, renamed or removed.
function forgetArchive(file) {
  if (!file.endsWith(FOLDER_ARCHIVE)) return;
  const dir = file.slice(0, -FOLDER_ARCHIVE.length);
  archives.delete(dir);
  probed.delete(dir);
}

// Fails a change inside a folder served from its archive.
function writable(...paths) {
  if (paths.some((path) => archiveOf(path))) fail(E.ROFS);
}

// The entries of the folder `path`; a folder archive shows as its folder too.
async function listFolder(path) {
  const hit = archiveOf(path);
  if (hit) return hit.archive.dirs.get(hit.rel) ?? fail(E.NOTDIR);
  const list = await storage.readdir(path);
  const names = new Set(list.map((item) => item.name));
  for (const item of [...list]) {
    const dir = item.name.slice(0, -FOLDER_ARCHIVE.length);
    if (item.type === 'file' && item.name.endsWith(FOLDER_ARCHIVE) && dir && !names.has(dir)) {
      list.push({ name: dir, type: 'dir' });
    }
  }
  return list.sort((a, b) => (a.name < b.name ? -1 : 1));
}

// ----- sockets -----

function socketEntry(ws) {
  const entry = { kind: 'socket', ws, chunks: [], closed: false, flags: 0 };
  ws.binaryType = 'arraybuffer';
  ws.onmessage = (event) => {
    if (typeof event.data !== 'string') {
      entry.chunks.push(new Uint8Array(event.data));
      wake();
    }
  };
  ws.onclose = () => {
    entry.closed = true;
    wake();
  };
  ws.onerror = () => {
    entry.closed = true;
    wake();
  };
  return entry;
}

// A status event of the server (one JSON object), passed on in order with the output.
function event(ptr, len) {
  port.postMessage({ event: text(bytes().subarray(u32(ptr), u32(ptr) + u32(len))) });
  return E.SUCCESS;
}

// A WebSocket that fails before it opens is tried once more after this pause: the browser's
// first one to the gateway after a start can fail where the next one opens.
const CONNECT_RETRY_MS = 1000;

function connect(hostPtr, hostLen, portNumber, fdPtr) {
  const host = readString(hostPtr, hostLen);
  const url = gateway.replaceAll('{host}', host).replaceAll('{port}', String(u32(portNumber)));
  if (preferred?.host !== host) return dial(url, fdPtr);
  return dial(preferred.url, fdPtr, PREFERRED_TIMEOUT_MS).then((errno) => {
    if (errno === E.SUCCESS) return errno;
    preferred = null;
    return dial(url, fdPtr);
  });
}

// How long the preferred gateway may take before the usual one is tried.
const PREFERRED_TIMEOUT_MS = 8000;

function dial(url, fdPtr, timeoutMs = 15000) {
  return new Promise((done) => {
    let ws = null;
    let ended = false;
    const end = (errno) => {
      if (ended) return;
      ended = true;
      clearTimeout(timer);
      done(errno);
    };
    const timer = setTimeout(() => {
      ws?.close();
      end(E.TIMEDOUT);
    }, timeoutMs);
    const open = (retries) => {
      try {
        ws = new WebSocket(url);
      } catch {
        end(E.CONNREFUSED);
        return;
      }
      ws.onopen = () => {
        if (ended) return ws.close();
        setU32(fdPtr, allocate(socketEntry(ws)));
        end(E.SUCCESS);
      };
      ws.onerror = ws.onclose = () => {
        if (ended) return;
        ws.onerror = ws.onclose = null;
        if (retries > 0) setTimeout(() => !ended && open(retries - 1), CONNECT_RETRY_MS);
        else end(E.CONNREFUSED);
      };
    };
    open(1);
  });
}

function takeChunks(entry, max) {
  const out = new Uint8Array(Math.min(max, entry.chunks.reduce((n, c) => n + c.length, 0)));
  let at = 0;
  while (at < out.length) {
    const chunk = entry.chunks[0];
    const n = Math.min(chunk.length, out.length - at);
    out.set(chunk.subarray(0, n), at);
    at += n;
    if (n === chunk.length) entry.chunks.shift();
    else entry.chunks[0] = chunk.subarray(n);
  }
  return out;
}

// Waits until `ready()` holds (a blocking read); answers right away when it does.
function until(ready) {
  if (ready()) return Promise.resolve();
  return new Promise((done) => {
    const waiter = { check: () => ready() && (waiters.delete(waiter), done(), true) };
    waiters.add(waiter);
  });
}

function wake() {
  for (const waiter of [...waiters]) waiter.check();
}

async function socketRead(entry, iovPtr, iovCount, nreadPtr) {
  const ready = () => entry.chunks.length > 0 || entry.closed;
  if (!ready()) {
    if (entry.flags & FDFLAGS.NONBLOCK) return E.AGAIN;
    await until(ready);
  }
  const data = takeChunks(entry, capacity(iovPtr, iovCount));
  setU32(nreadPtr, scatter(iovPtr, iovCount, data));
  return E.SUCCESS;
}

function socketWrite(entry, iovPtr, iovCount, nwrittenPtr) {
  if (entry.closed || entry.ws.readyState !== 1) return E.PIPE;
  if (entry.ws.bufferedAmount > SEND_LIMIT && entry.flags & FDFLAGS.NONBLOCK) return E.AGAIN;
  const data = gather(iovPtr, iovCount);
  if (data.length) entry.ws.send(data);
  setU32(nwrittenPtr, data.length);
  return E.SUCCESS;
}

// ----- standard input and output -----

async function stdinRead(iovPtr, iovCount, nreadPtr) {
  await until(() => stdin.chunks.length > 0 || stdin.closed);
  const data = takeChunks(stdin, capacity(iovPtr, iovCount));
  setU32(nreadPtr, scatter(iovPtr, iovCount, data));
  return E.SUCCESS;
}

function outWrite(entry, iovPtr, iovCount, nwrittenPtr) {
  const data = gather(iovPtr, iovCount);
  port.postMessage({ out: text(data), stream: entry.stream });
  setU32(nwrittenPtr, data.length);
  return E.SUCCESS;
}

// ----- files -----

function fileRead(entry, iovPtr, iovCount, at) {
  const buffer = new Uint8Array(capacity(iovPtr, iovCount));
  const n = entry.kind === 'mem' ? memRead(entry, buffer, at) : entry.shared.handle.read(buffer, at);
  return scatter(iovPtr, iovCount, buffer.subarray(0, n));
}

function memRead(entry, buffer, at) {
  const part = entry.data.subarray(at, at + buffer.length);
  buffer.set(part);
  return part.length;
}

function fileWrite(entry, iovPtr, iovCount, at) {
  if (entry.kind !== 'file') fail(E.BADF);
  const data = gather(iovPtr, iovCount);
  const n = entry.shared.handle.write(data, at);
  entry.shared.mtimeMs = Date.now();
  return n;
}

const sizeOf = (entry) => (entry.kind === 'mem' ? entry.data.length : entry.shared.handle.size());

// ----- polling -----

function readiness(entry, type) {
  if (!entry) return { ready: true, error: E.BADF };
  switch (entry.kind) {
    case 'socket':
      if (type === EVENT.FD_READ) {
        const queued = entry.chunks.reduce((n, c) => n + c.length, 0);
        return { ready: queued > 0 || entry.closed, nbytes: queued, hangup: entry.closed };
      }
      return {
        ready: entry.closed || (entry.ws.readyState === 1 && entry.ws.bufferedAmount <= SEND_LIMIT),
        nbytes: SEND_LIMIT,
        hangup: entry.closed,
      };
    case 'listener':
      return { ready: false };
    case 'stdin':
      return { ready: type !== EVENT.FD_READ || stdin.chunks.length > 0 || stdin.closed, nbytes: 0 };
    default:
      return { ready: true, nbytes: 0 };
  }
}

function pollOneoff(inPtr, outPtr, count, neventsPtr) {
  const v = view();
  const subs = [];
  for (let i = 0; i < u32(count); i++) {
    const at = u32(inPtr) + i * 48;
    const sub = { userdata: v.getBigUint64(at, true), type: v.getUint8(at + 8) };
    if (sub.type === EVENT.CLOCK) {
      const timeout = v.getBigUint64(at + 24, true);
      const absolute = (v.getUint16(at + 40, true) & 1) === 1;
      sub.due = absolute ? timeout : nowNanos() + timeout;
    } else {
      sub.fd = v.getUint32(at + 16, true);
    }
    subs.push(sub);
  }
  const emit = (events) => {
    const w = view();
    events.forEach((event, i) => {
      const at = u32(outPtr) + i * 32;
      for (let k = 0; k < 32; k += 8) w.setBigUint64(at + k, 0n, true);
      w.setBigUint64(at, event.userdata, true);
      w.setUint16(at + 8, event.error ?? E.SUCCESS, true);
      w.setUint8(at + 10, event.type);
      w.setBigUint64(at + 16, BigInt(event.nbytes ?? 0), true);
      w.setUint16(at + 24, event.hangup ? 1 : 0, true);
    });
    setU32(neventsPtr, events.length);
    return E.SUCCESS;
  };
  const ready = () => {
    const events = [];
    for (const sub of subs) {
      if (sub.type === EVENT.CLOCK) {
        if (sub.due <= nowNanos()) events.push({ userdata: sub.userdata, type: EVENT.CLOCK });
      } else {
        const state = readiness(fds.get(sub.fd), sub.type);
        if (state.ready) events.push({ userdata: sub.userdata, type: sub.type, ...state });
      }
    }
    return events;
  };
  const now = ready();
  if (now.length) return emit(now);
  const clocks = subs.filter((s) => s.type === EVENT.CLOCK).map((s) => s.due);
  const due = clocks.length ? clocks.reduce((a, b) => (a < b ? a : b)) : null;
  let wait = due === null ? Infinity : Math.max(0, Number(due - nowNanos()) / 1e6);
  if (subs.some((s) => s.type !== EVENT.CLOCK)) wait = Math.min(wait, POLL_SLICE_MS);
  return new Promise((done) => {
    const finish = (events) => {
      waiters.delete(waiter);
      clearTimeout(timer);
      done(emit(events));
    };
    const waiter = {
      check: () => {
        const events = ready();
        if (events.length) finish(events);
        return events.length > 0;
      },
    };
    const timer = wait === Infinity ? null : setTimeout(() => finish(ready()), wait);
    waiters.add(waiter);
  });
}

// ----- HTTP -----

async function http(reqPtr, reqLen, headPtr, headCap, headLenPtr, bodyPtr) {
  const request = bytes().slice(u32(reqPtr), u32(reqPtr) + u32(reqLen));
  const end = findHeadEnd(request);
  const head = new TextDecoder().decode(request.subarray(0, end)).split('\n');
  const [method, url, timeout] = head[0].split(' ');
  const headers = new Headers();
  for (const line of head.slice(1)) {
    const colon = line.indexOf(':');
    if (colon <= 0) continue;
    try {
      headers.append(line.slice(0, colon).trim(), line.slice(colon + 1).trim());
    } catch {
      // A header the browser does not let a page set (`User-Agent` in some): left out.
    }
  }
  const body = request.subarray(end + 2);
  let target = url;
  let options = { method, headers, body: body.length && method !== 'GET' && method !== 'HEAD' ? body : undefined };
  if (apiRelay && method === 'GET' && CORS_LESS.has(hostname(url))) {
    target = apiRelay + encodeURIComponent(url);
    options = {};
  }
  if (Number(timeout) > 0) options.signal = AbortSignal.timeout(Number(timeout));
  let response;
  try {
    response = await fetch(target, options);
  } catch {
    return E.CONNREFUSED;
  }
  const data = new Uint8Array(await response.arrayBuffer());
  let answer = `${response.status}\n`;
  response.headers.forEach((value, name) => {
    answer += `${name}: ${value}\n`;
  });
  const encoded = utf8(answer).subarray(0, u32(headCap));
  bytes().set(encoded, u32(headPtr));
  setU32(headLenPtr, encoded.length);
  setU32(bodyPtr, allocate({ kind: 'mem', data, pos: 0, flags: 0 }));
  return E.SUCCESS;
}

function hostname(url) {
  try {
    return new URL(url).hostname;
  } catch {
    return '';
  }
}

function findHeadEnd(request) {
  for (let i = 0; i + 1 < request.length; i++) {
    if (request[i] === 10 && request[i + 1] === 10) return i;
  }
  return request.length;
}

// ----- the calls -----

const handlers = {
  fd_advise: () => E.SUCCESS,
  fd_allocate: (n, offset, len) => {
    const entry = fd(n, 'file');
    const size = Number(offset + len);
    if (entry.shared.handle.size() < size) entry.shared.handle.truncate(size);
    return E.SUCCESS;
  },
  fd_close: (n) => {
    const entry = fd(n);
    if (u32(n) <= 4) return E.SUCCESS;
    fds.delete(u32(n));
    if (entry.kind === 'file') release(entry);
    if (entry.kind === 'socket') entry.ws.close();
    return E.SUCCESS;
  },
  fd_datasync: (n) => handlers.fd_sync(n),
  fd_fdstat_get: (n, ptr) => {
    const entry = fd(n);
    const v = view();
    const at = u32(ptr);
    v.setUint8(at, typeOf(entry));
    v.setUint16(at + 2, entry.flags ?? 0, true);
    v.setBigUint64(at + 8, RIGHTS_ALL, true);
    v.setBigUint64(at + 16, RIGHTS_ALL, true);
    return E.SUCCESS;
  },
  fd_fdstat_set_flags: (n, flags) => {
    fd(n).flags = u32(flags);
    return E.SUCCESS;
  },
  fd_fdstat_set_rights: () => E.SUCCESS,
  fd_filestat_get: async (n, ptr) => {
    const entry = fd(n);
    if (entry.kind === 'dir') {
      filestat(ptr, FILETYPE.DIR, 0, nowNanos());
    } else if (entry.kind === 'file' || entry.kind === 'mem') {
      const mtime = BigInt(Math.round((entry.shared?.mtimeMs ?? entry.mtimeMs ?? Date.now()) * 1e6));
      filestat(ptr, FILETYPE.FILE, sizeOf(entry), mtime);
    } else {
      filestat(ptr, typeOf(entry), 0, nowNanos());
    }
    return E.SUCCESS;
  },
  fd_filestat_set_size: (n, size) => {
    const entry = fd(n, 'file');
    entry.shared.handle.truncate(Number(size));
    entry.shared.mtimeMs = Date.now();
    return E.SUCCESS;
  },
  fd_filestat_set_times: () => E.SUCCESS,
  fd_pread: (n, iov, count, offset, nreadPtr) => {
    const entry = fd(n, 'file', 'mem');
    setU32(nreadPtr, fileRead(entry, iov, count, Number(offset)));
    return E.SUCCESS;
  },
  fd_prestat_get: (n, ptr) => {
    const entry = fds.get(u32(n));
    if (!entry || !entry.preopen) return E.BADF;
    view().setUint8(u32(ptr), 0);
    setU32(BigInt(u32(ptr) + 4), utf8(entry.preopen).length);
    return E.SUCCESS;
  },
  fd_prestat_dir_name: (n, ptr, len) => {
    const entry = fds.get(u32(n));
    if (!entry || !entry.preopen) return E.BADF;
    bytes().set(utf8(entry.preopen).subarray(0, u32(len)), u32(ptr));
    return E.SUCCESS;
  },
  fd_pwrite: (n, iov, count, offset, nwrittenPtr) => {
    const entry = fd(n, 'file');
    setU32(nwrittenPtr, fileWrite(entry, iov, count, Number(offset)));
    return E.SUCCESS;
  },
  fd_read: (n, iov, count, nreadPtr) => {
    const entry = fd(n);
    if (entry.kind === 'socket') return socketRead(entry, iov, count, nreadPtr);
    if (entry.kind === 'stdin') return stdinRead(iov, count, nreadPtr);
    if (entry.kind !== 'file' && entry.kind !== 'mem') return E.BADF;
    const read = fileRead(entry, iov, count, entry.pos);
    entry.pos += read;
    setU32(nreadPtr, read);
    return E.SUCCESS;
  },
  fd_readdir: async (n, buf, len, cookie, usedPtr) => {
    const entry = fd(n, 'dir');
    if (cookie === 0n || !entry.listing) {
      entry.listing = await listFolder(entry.path);
    }
    const b = bytes();
    const start = u32(buf);
    const end = start + u32(len);
    let at = start;
    for (let i = Number(cookie); i < entry.listing.length && at < end; i++) {
      const item = entry.listing[i];
      const name = utf8(item.name);
      const record = new Uint8Array(24 + name.length);
      const rv = new DataView(record.buffer);
      rv.setBigUint64(0, BigInt(i + 1), true);
      rv.setBigUint64(8, BigInt(i + 1), true);
      rv.setUint32(16, name.length, true);
      rv.setUint8(20, item.type === 'dir' ? FILETYPE.DIR : FILETYPE.FILE);
      record.set(name, 24);
      const n2 = Math.min(record.length, end - at);
      b.set(record.subarray(0, n2), at);
      at += n2;
    }
    setU32(usedPtr, at - start);
    return E.SUCCESS;
  },
  fd_renumber: (from, to) => {
    const entry = fd(from);
    const old = fds.get(u32(to));
    if (old && old.kind === 'file') release(old);
    fds.set(u32(to), entry);
    fds.delete(u32(from));
    return E.SUCCESS;
  },
  fd_seek: (n, offset, whence, newPtr) => {
    const entry = fd(n);
    if (entry.kind !== 'file' && entry.kind !== 'mem') return E.SPIPE;
    const base = [0, entry.pos, sizeOf(entry)][u32(whence)];
    if (base === undefined) return E.INVAL;
    const next = base + Number(BigInt.asIntN(64, offset));
    if (next < 0) return E.INVAL;
    entry.pos = next;
    setU64(newPtr, next);
    return E.SUCCESS;
  },
  fd_sync: (n) => {
    const entry = fd(n);
    if (entry.kind === 'file') entry.shared.handle.flush();
    return E.SUCCESS;
  },
  fd_tell: (n, ptr) => {
    const entry = fd(n, 'file', 'mem');
    setU64(ptr, entry.pos);
    return E.SUCCESS;
  },
  fd_write: (n, iov, count, nwrittenPtr) => {
    const entry = fd(n);
    if (entry.kind === 'out') return outWrite(entry, iov, count, nwrittenPtr);
    if (entry.kind === 'socket') return socketWrite(entry, iov, count, nwrittenPtr);
    if (entry.kind !== 'file') return E.BADF;
    if (entry.flags & FDFLAGS.APPEND) entry.pos = entry.shared.handle.size();
    const written = fileWrite(entry, iov, count, entry.pos);
    entry.pos += written;
    setU32(nwrittenPtr, written);
    return E.SUCCESS;
  },
  path_create_directory: async (dirFd, ptr, len) => {
    const path = resolve(dirFd, ptr, len);
    writable(path);
    await storage.mkdir(path);
    return E.SUCCESS;
  },
  path_filestat_get: async (dirFd, flags, ptr, len, out) => {
    const path = resolve(dirFd, ptr, len);
    const stat = path === '' ? { type: 'dir', size: 0, mtimeMs: Date.now() } : await pathStat(path);
    if (!stat) return E.NOENT;
    const type = stat.type === 'dir' ? FILETYPE.DIR : FILETYPE.FILE;
    filestat(out, type, stat.size, BigInt(Math.round(stat.mtimeMs * 1e6)));
    return E.SUCCESS;
  },
  path_filestat_set_times: () => E.SUCCESS,
  path_link: () => E.NOTSUP,
  path_open: async (dirFd, dirflags, ptr, len, oflags, base, inheriting, fdflags, fdPtr) => {
    const path = resolve(dirFd, ptr, len);
    const o = u32(oflags);
    const stat = path === '' ? { type: 'dir' } : await pathStat(path);
    if (stat && stat.type === 'dir') {
      if (o & (OFLAGS.CREAT | OFLAGS.EXCL) && o & OFLAGS.EXCL) return E.EXIST;
      setU32(fdPtr, allocate({ kind: 'dir', path, flags: 0 }));
      return E.SUCCESS;
    }
    if (o & OFLAGS.DIRECTORY) return stat ? E.NOTDIR : E.NOENT;
    if (!stat && !(o & OFLAGS.CREAT)) return E.NOENT;
    if (stat && o & OFLAGS.EXCL) return E.EXIST;
    const hit = archiveOf(path);
    if (hit) {
      // Rights without `fd_write` (bit 6): opened for reading.
      if (o & (OFLAGS.CREAT | OFLAGS.TRUNC) || BigInt.asUintN(64, base) & 64n) return E.ROFS;
      const data = hit.archive.files.get(hit.rel);
      setU32(fdPtr, allocate({ kind: 'mem', data, pos: 0, flags: u32(fdflags), mtimeMs: hit.archive.mtimeMs }));
      return E.SUCCESS;
    }
    if (o & OFLAGS.CREAT) forgetArchive(path);
    const shared = await openShared(path, {
      create: (o & OFLAGS.CREAT) !== 0,
      exclusive: (o & OFLAGS.EXCL) !== 0,
      truncate: (o & OFLAGS.TRUNC) !== 0,
    });
    setU32(fdPtr, allocate({ kind: 'file', path, shared, pos: 0, flags: u32(fdflags) }));
    return E.SUCCESS;
  },
  path_readlink: () => E.INVAL,
  path_remove_directory: async (dirFd, ptr, len) => {
    const path = resolve(dirFd, ptr, len);
    writable(path);
    await storage.rmdir(path);
    return E.SUCCESS;
  },
  path_rename: async (fromFd, fromPtr, fromLen, toFd, toPtr, toLen) => {
    const from = resolve(fromFd, fromPtr, fromLen);
    const to = resolve(toFd, toPtr, toLen);
    if (from === to) return E.SUCCESS;
    writable(from, to);
    forgetArchive(from);
    forgetArchive(to);
    const target = files.get(to);
    if (target) {
      // The file renamed over stays open under no name: its descriptors keep their bytes.
      target.data = readAll(target.handle);
      await (await detach(to, null))();
    }
    const reopen = await detach(from, to);
    try {
      await storage.rename(from, to);
    } finally {
      await reopen().catch(() => {});
    }
    return E.SUCCESS;
  },
  path_symlink: () => E.NOTSUP,
  path_unlink_file: async (dirFd, ptr, len) => {
    const path = resolve(dirFd, ptr, len);
    writable(path);
    forgetArchive(path);
    const shared = files.get(path);
    if (shared) {
      shared.data = readAll(shared.handle);
      await (await detach(path, null))();
    }
    await storage.unlink(path);
    return E.SUCCESS;
  },
  poll_oneoff: pollOneoff,
  sock_accept: (n) => {
    const entry = fd(n, 'listener', 'socket');
    if (entry.kind !== 'listener') return E.NOTSUP;
    return E.AGAIN;
  },
  sock_recv: (n, iov, count, flags, nreadPtr, roFlagsPtr) => {
    const entry = fd(n, 'socket');
    setU32(roFlagsPtr, 0);
    return socketRead(entry, iov, count, nreadPtr);
  },
  sock_send: (n, iov, count, flags, nwrittenPtr) => socketWrite(fd(n, 'socket'), iov, count, nwrittenPtr),
  sock_shutdown: (n, how) => {
    const entry = fd(n, 'socket');
    if (u32(how) & 2) entry.ws.close();
    return E.SUCCESS;
  },
  web_connect: connect,
  web_http: http,
  web_event: event,
};

function readAll(handle) {
  const data = new Uint8Array(handle.size());
  handle.read(data, 0);
  return data;
}
